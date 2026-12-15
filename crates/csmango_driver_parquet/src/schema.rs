use std::sync::Arc;

use csmango_engine::{ColumnKind, ColumnSpec, Packing, TableSpec};
use parquet::basic::{
    Compression, Encoding, LogicalType, Repetition, Type as PhysicalType, ZstdLevel,
};
use parquet::errors::ParquetError;
use parquet::file::properties::{WriterProperties, WriterPropertiesBuilder, WriterPropertiesPtr};
use parquet::schema::types::{ColumnPath, Type, TypePtr};

/// Every table file opens with this column, so that a query across the
/// library's files can tell the matches apart.
pub(crate) const MATCH_ID_COLUMN: &str = "match_id";

/// The spec measured level 3 as the knee: most of the saving at a small
/// share of the time.
const ZSTD_LEVEL: i32 = 3;

pub(crate) fn schema_of(spec: &TableSpec) -> Result<TypePtr, ParquetError> {
    let match_id = field(MATCH_ID_COLUMN, ColumnKind::Texts);
    let declared = spec
        .columns
        .iter()
        .map(|column| field(column.name, column.kind));
    let fields = std::iter::once(match_id)
        .chain(declared)
        .collect::<Result<Vec<_>, _>>()?;
    let table = Type::group_type_builder("table")
        .with_fields(fields)
        .build()?;
    Ok(Arc::new(table))
}

fn field(name: &str, kind: ColumnKind) -> Result<TypePtr, ParquetError> {
    let text = (kind == ColumnKind::Texts).then_some(LogicalType::String);
    let field = Type::primitive_type_builder(name, physical_type(kind))
        .with_repetition(Repetition::REQUIRED)
        .with_logical_type(text)
        .build()?;
    Ok(Arc::new(field))
}

pub(crate) fn physical_type(kind: ColumnKind) -> PhysicalType {
    match kind {
        ColumnKind::Floats => PhysicalType::FLOAT,
        ColumnKind::Ints => PhysicalType::INT32,
        ColumnKind::Longs => PhysicalType::INT64,
        ColumnKind::Flags => PhysicalType::BOOLEAN,
        ColumnKind::Texts => PhysicalType::BYTE_ARRAY,
    }
}

/// A dictionary is used only where the declaration asks for one: on a
/// column of drifting floats it costs space and time and never pays.
pub(crate) fn writer_properties(spec: &TableSpec) -> Result<WriterPropertiesPtr, ParquetError> {
    let unpacked = WriterProperties::builder()
        .set_compression(Compression::ZSTD(ZstdLevel::try_new(ZSTD_LEVEL)?))
        .set_dictionary_enabled(false)
        .set_column_dictionary_enabled(ColumnPath::from(MATCH_ID_COLUMN), true);
    let packed = spec.columns.iter().fold(unpacked, packed_as_declared);
    Ok(Arc::new(packed.build()))
}

fn packed_as_declared(
    properties: WriterPropertiesBuilder,
    column: &ColumnSpec,
) -> WriterPropertiesBuilder {
    let path = ColumnPath::from(column.name);
    match column.packing {
        Packing::Plain => properties,
        Packing::SplitBytes => properties.set_column_encoding(path, Encoding::BYTE_STREAM_SPLIT),
        Packing::Deltas => properties.set_column_encoding(path, Encoding::DELTA_BINARY_PACKED),
        Packing::Dictionary => properties.set_column_dictionary_enabled(path, true),
    }
}
