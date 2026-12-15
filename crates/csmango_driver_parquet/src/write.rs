use std::fs::File;
use std::io::Write;

use csmango_engine::{Column, DriverError, MatchId, RowGroup, StoredTable, TableWrite};
use parquet::data_type::{BoolType, ByteArray, ByteArrayType, FloatType, Int32Type, Int64Type};
use parquet::errors::ParquetError;
use parquet::file::writer::{SerializedFileWriter, SerializedRowGroupWriter};

use crate::failure::{damage, not_as_declared, not_created, write_failure};
use crate::schema::{schema_of, writer_properties};

pub(crate) fn write_table(write: &TableWrite<'_>) -> Result<(), DriverError> {
    if !holds_declared_columns(write.table) {
        return Err(not_as_declared(write.file));
    }
    let file = File::create(write.file).map_err(|error| not_created(write.file, &error))?;
    write_groups(file, write).map_err(|error| write_failure(write.file, &error))
}

fn holds_declared_columns(table: &StoredTable) -> bool {
    table.groups.iter().all(|group| {
        let rows = rows_in(group);
        group.len() == table.spec.columns.len()
            && group
                .iter()
                .zip(table.spec.columns)
                .all(|(column, declared)| column.kind() == declared.kind && column.rows() == rows)
    })
}

fn rows_in(group: &RowGroup) -> usize {
    group.first().map_or(0, Column::rows)
}

fn write_groups(file: File, write: &TableWrite<'_>) -> Result<(), ParquetError> {
    let spec = write.table.spec;
    let mut writer = SerializedFileWriter::new(file, schema_of(spec)?, writer_properties(spec)?)?;
    for group in &write.table.groups {
        let mut rows = writer.next_row_group()?;
        write_match_id(&mut rows, write.match_id, rows_in(group))?;
        for column in group {
            write_column(&mut rows, column)?;
        }
        rows.close()?;
    }
    // The bundle is committed by a rename, which must not outrun its files.
    let file = writer.into_inner()?;
    file.sync_all().map_err(ParquetError::from)
}

fn write_match_id<W: Write + Send>(
    rows: &mut SerializedRowGroupWriter<'_, W>,
    match_id: MatchId,
    row_count: usize,
) -> Result<(), ParquetError> {
    let hex = ByteArray::from(match_id.hex().into_bytes());
    let mut writer = rows
        .next_column()?
        .ok_or_else(|| damage("the schema has no match ID column"))?;
    writer
        .typed::<ByteArrayType>()
        .write_batch(&vec![hex; row_count], None, None)?;
    writer.close()
}

fn write_column<W: Write + Send>(
    rows: &mut SerializedRowGroupWriter<'_, W>,
    column: &Column,
) -> Result<(), ParquetError> {
    let mut writer = rows
        .next_column()?
        .ok_or_else(|| damage("the group has more columns than the schema"))?;
    match column {
        Column::Floats(values) => writer
            .typed::<FloatType>()
            .write_batch(values, None, None)?,
        Column::Ints(values) => writer
            .typed::<Int32Type>()
            .write_batch(values, None, None)?,
        Column::Longs(values) => writer
            .typed::<Int64Type>()
            .write_batch(values, None, None)?,
        Column::Flags(values) => writer.typed::<BoolType>().write_batch(values, None, None)?,
        Column::Texts(values) => {
            writer
                .typed::<ByteArrayType>()
                .write_batch(&byte_arrays(values), None, None)?
        }
    };
    writer.close()
}

fn byte_arrays(texts: &[String]) -> Vec<ByteArray> {
    texts
        .iter()
        .map(|text| ByteArray::from(text.as_str()))
        .collect()
}
