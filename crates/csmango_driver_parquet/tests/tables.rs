use std::fs;
use std::path::PathBuf;

use csmango_driver_parquet::open_table_driver;
use csmango_engine::{
    Column, ColumnKind, ColumnSpec, DriverError, Groups, MatchId, Packing, Reason, RowGroup,
    StoredTable, TableRead, TableSpec, TableWrite,
};

const fn column(name: &'static str, kind: ColumnKind, packing: Packing) -> ColumnSpec {
    ColumnSpec {
        name,
        kind,
        packing,
    }
}

/// Every kind of column, and every way of packing one.
static SAMPLES: TableSpec = TableSpec {
    file: "samples.parquet",
    columns: &[
        column("tick", ColumnKind::Ints, Packing::Deltas),
        column("x", ColumnKind::Floats, Packing::SplitBytes),
        column("health", ColumnKind::Ints, Packing::Dictionary),
        column("steam_id", ColumnKind::Longs, Packing::Plain),
        column("alive", ColumnKind::Flags, Packing::Plain),
        column("weapon", ColumnKind::Texts, Packing::Dictionary),
    ],
};

static SAMPLES_AND_ONE_MORE: TableSpec = TableSpec {
    file: "samples.parquet",
    columns: &[
        column("tick", ColumnKind::Ints, Packing::Deltas),
        column("armor", ColumnKind::Ints, Packing::Dictionary),
    ],
};

static TICKS_ALONE: TableSpec = TableSpec {
    file: "samples.parquet",
    columns: &[column("tick", ColumnKind::Ints, Packing::Deltas)],
};

fn group(first_tick: i32, rows: i32) -> RowGroup {
    let ticks = first_tick..first_tick + rows;
    vec![
        Column::Ints(ticks.clone().collect()),
        Column::Floats(
            ticks
                .clone()
                .map(|tick| tick as f32 * 0.25 - 900.0)
                .collect(),
        ),
        Column::Ints(ticks.clone().map(|tick| 100 - tick % 3).collect()),
        Column::Longs(
            ticks
                .clone()
                .map(|tick| 76_561_198_000_000_000 + i64::from(tick))
                .collect(),
        ),
        Column::Flags(ticks.clone().map(|tick| tick % 2 == 0).collect()),
        Column::Texts(ticks.map(|tick| format!("weapon {}", tick % 4)).collect()),
    ]
}

/// A file in a folder of its own under the build's scratch space, empty at
/// the start of each test.
fn scratch_file(test: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("the scratch folder can be made");
    folder.join(SAMPLES.file)
}

fn write(file: &PathBuf, groups: Vec<RowGroup>) -> Result<(), DriverError> {
    open_table_driver().write_table(&TableWrite {
        file,
        match_id: MatchId([0xcd; 32]),
        table: &StoredTable {
            spec: &SAMPLES,
            groups,
        },
    })
}

fn read(
    file: &PathBuf,
    spec: &'static TableSpec,
    groups: Groups,
) -> Result<Vec<RowGroup>, DriverError> {
    open_table_driver().read_table(&TableRead { file, spec, groups })
}

fn is_damaged(read: &Result<Vec<RowGroup>, DriverError>) -> bool {
    matches!(
        read,
        Err(DriverError {
            reason: Reason::StoredMatchDamaged(_)
        })
    )
}

#[test]
fn a_table_reads_back_as_written_whole_or_one_group_at_a_time() {
    let file = scratch_file("reads_back");
    let groups = vec![group(0, 5000), group(5000, 300), group(5300, 1)];
    write(&file, groups.clone()).expect("the table is written");
    assert_eq!(
        read(&file, &SAMPLES, Groups::All),
        Ok(groups.clone()),
        "every group reads back with every column as written"
    );
    assert_eq!(
        read(&file, &SAMPLES, Groups::One(1)),
        Ok(vec![groups[1].clone()]),
        "the second group is read on its own"
    );
}

#[test]
fn a_table_with_no_rows_reads_back_as_one_empty_group() {
    let file = scratch_file("no_rows");
    write(&file, vec![group(0, 0)]).expect("an empty table is written");
    assert_eq!(
        read(&file, &SAMPLES, Groups::All),
        Ok(vec![group(0, 0)]),
        "the group is there and holds no rows"
    );
}

#[test]
fn a_reader_that_declares_fewer_columns_reads_those_alone() {
    let file = scratch_file("fewer_columns");
    write(&file, vec![group(10, 4)]).expect("the table is written");
    assert_eq!(
        read(&file, &TICKS_ALONE, Groups::All),
        Ok(vec![vec![Column::Ints(vec![10, 11, 12, 13])]]),
        "columns are found by name, so the rest of the file is not read"
    );
}

#[test]
fn a_file_that_lacks_a_declared_column_or_group_is_damaged() {
    let file = scratch_file("lacks_a_column");
    write(&file, vec![group(0, 4)]).expect("the table is written");
    assert!(
        is_damaged(&read(&file, &SAMPLES_AND_ONE_MORE, Groups::All)),
        "the file has no armor column"
    );
    assert!(
        is_damaged(&read(&file, &SAMPLES, Groups::One(1))),
        "the file has one row group, so there is no second one"
    );
}

#[test]
fn a_file_that_is_not_a_table_is_damaged_and_a_missing_one_is_unreadable() {
    let file = scratch_file("not_a_table");
    fs::write(&file, b"not a parquet file").expect("the scratch file is written");
    assert!(
        is_damaged(&read(&file, &SAMPLES, Groups::All)),
        "bytes that are not Parquet are a damaged table"
    );
    fs::remove_file(&file).expect("the scratch file is removed");
    assert!(
        matches!(
            read(&file, &SAMPLES, Groups::All),
            Err(DriverError {
                reason: Reason::LibraryReadFailed(_)
            })
        ),
        "a file that is not there cannot be read"
    );
}

#[test]
fn a_table_that_does_not_hold_its_declared_columns_is_not_written() {
    let file = scratch_file("not_as_declared");
    let mut short_a_column = group(0, 4);
    short_a_column.pop();
    assert!(
        matches!(
            write(&file, vec![short_a_column]),
            Err(DriverError {
                reason: Reason::Unclaimed(_)
            })
        ),
        "five columns for a table that declares six is a bug, not a disk failure"
    );
    assert!(!file.exists(), "nothing was written");
}
