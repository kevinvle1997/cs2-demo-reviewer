use std::fs::File;

use csmango_engine::{Column, ColumnSpec, DriverError, Groups, RowGroup, TableRead, TableSpec};
use parquet::column::reader::{ColumnReader, ColumnReaderImpl};
use parquet::data_type::{ByteArray, DataType};
use parquet::errors::ParquetError;
use parquet::file::reader::{FileReader, RowGroupReader, SerializedFileReader};
use parquet::schema::types::{ColumnDescPtr, SchemaDescriptor};

use crate::failure::{damage, not_opened, read_failure};
use crate::schema::physical_type;

pub(crate) fn read_table(read: &TableRead<'_>) -> Result<Vec<RowGroup>, DriverError> {
    let file = File::open(read.file).map_err(|error| not_opened(read.file, &error))?;
    read_groups(file, read).map_err(|error| read_failure(read.file, &error))
}

fn read_groups(file: File, read: &TableRead<'_>) -> Result<Vec<RowGroup>, ParquetError> {
    let reader = SerializedFileReader::new(file)?;
    let places = places_of(reader.metadata().file_metadata().schema_descr(), read.spec)?;
    let groups_in_file = reader.num_row_groups();
    let wanted = match read.groups {
        Groups::All => 0..groups_in_file,
        Groups::One(place) => place..place + 1,
    };
    if wanted.end > groups_in_file {
        return Err(damage("the file has no such row group"));
    }
    wanted
        .map(|group| read_group(reader.get_row_group(group)?.as_ref(), &places))
        .collect()
}

/// Where each declared column sits in the file. Columns are found by name
/// and type, so a file may hold more columns than a reader knows of.
fn places_of(schema: &SchemaDescriptor, spec: &TableSpec) -> Result<Vec<usize>, ParquetError> {
    let place = |declared: &ColumnSpec| {
        let is_the_column = |column: &ColumnDescPtr| {
            column.name() == declared.name && column.physical_type() == physical_type(declared.kind)
        };
        schema
            .columns()
            .iter()
            .position(is_the_column)
            .ok_or_else(|| damage("a declared column is missing or of another type"))
    };
    spec.columns.iter().map(place).collect()
}

fn read_group(rows: &dyn RowGroupReader, places: &[usize]) -> Result<RowGroup, ParquetError> {
    let row_count = usize::try_from(rows.metadata().num_rows())
        .map_err(|_| damage("a row group states a negative row count"))?;
    places
        .iter()
        .map(|place| read_column(rows.get_column_reader(*place)?, row_count))
        .collect()
}

/// A column's type was matched to its declared kind when it was found, so
/// the three types no kind maps to cannot arrive here from a sound file.
fn read_column(reader: ColumnReader, rows: usize) -> Result<Column, ParquetError> {
    match reader {
        ColumnReader::FloatColumnReader(reader) => Ok(Column::Floats(all_values(reader, rows)?)),
        ColumnReader::Int32ColumnReader(reader) => Ok(Column::Ints(all_values(reader, rows)?)),
        ColumnReader::Int64ColumnReader(reader) => Ok(Column::Longs(all_values(reader, rows)?)),
        ColumnReader::BoolColumnReader(reader) => Ok(Column::Flags(all_values(reader, rows)?)),
        ColumnReader::ByteArrayColumnReader(reader) => {
            texts(&all_values(reader, rows)?).map(Column::Texts)
        }
        ColumnReader::Int96ColumnReader(_)
        | ColumnReader::DoubleColumnReader(_)
        | ColumnReader::FixedLenByteArrayColumnReader(_) => {
            Err(damage("a column is of a type no table declares"))
        }
    }
}

fn all_values<T: DataType>(
    mut reader: ColumnReaderImpl<T>,
    rows: usize,
) -> Result<Vec<T::T>, ParquetError> {
    let mut values = Vec::with_capacity(rows);
    while values.len() < rows {
        let (records, _, _) = reader.read_records(rows - values.len(), None, None, &mut values)?;
        if records == 0 {
            return Err(damage("a column is shorter than its row group"));
        }
    }
    Ok(values)
}

fn texts(values: &[ByteArray]) -> Result<Vec<String>, ParquetError> {
    values
        .iter()
        .map(|value| value.as_utf8().map(str::to_owned))
        .collect()
}
