//! The one crate that touches Parquet. It writes and reads columns as the
//! engine declares them and knows nothing of what a table means.

mod failure;
mod read;
mod schema;
mod write;

use csmango_engine::{DriverError, RowGroup, TableDriver, TableRead, TableWrite};

pub fn open_table_driver() -> Box<dyn TableDriver> {
    Box::new(ParquetTables)
}

struct ParquetTables;

impl TableDriver for ParquetTables {
    fn write_table(&self, write: &TableWrite<'_>) -> Result<(), DriverError> {
        write::write_table(write)
    }

    fn read_table(&self, read: &TableRead<'_>) -> Result<Vec<RowGroup>, DriverError> {
        read::read_table(read)
    }
}
