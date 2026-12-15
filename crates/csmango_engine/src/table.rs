use std::fmt;

/// How a stored table is declared: its file and its columns, in order. The
/// table driver builds the file's schema from this and nothing else, so the
/// writer, the reader and the manifest cannot drift apart.
#[derive(Debug, PartialEq)]
pub struct TableSpec {
    pub file: &'static str,
    pub columns: &'static [ColumnSpec],
}

#[derive(Debug, PartialEq)]
pub struct ColumnSpec {
    pub name: &'static str,
    pub kind: ColumnKind,
    pub packing: Packing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    Floats,
    Ints,
    Longs,
    Flags,
    Texts,
}

/// How a column's values are packed on disk, picked for how they repeat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packing {
    Plain,
    /// For floats that drift from row to row: positions, angles.
    SplitBytes,
    /// For whole numbers that step by small amounts: ticks.
    Deltas,
    /// For a few values in long runs: names, weapons, health.
    Dictionary,
}

/// One column's values for one group of rows.
#[derive(Clone, PartialEq)]
pub enum Column {
    Floats(Vec<f32>),
    Ints(Vec<i32>),
    Longs(Vec<i64>),
    Flags(Vec<bool>),
    Texts(Vec<String>),
}

impl Column {
    pub fn kind(&self) -> ColumnKind {
        match self {
            Self::Floats(_) => ColumnKind::Floats,
            Self::Ints(_) => ColumnKind::Ints,
            Self::Longs(_) => ColumnKind::Longs,
            Self::Flags(_) => ColumnKind::Flags,
            Self::Texts(_) => ColumnKind::Texts,
        }
    }

    pub fn rows(&self) -> usize {
        match self {
            Self::Floats(values) => values.len(),
            Self::Ints(values) => values.len(),
            Self::Longs(values) => values.len(),
            Self::Flags(values) => values.len(),
            Self::Texts(values) => values.len(),
        }
    }
}

impl fmt::Debug for Column {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{:?} x {}", self.kind(), self.rows())
    }
}

/// A group of rows, one column per entry of the table's declaration. A group
/// is read from disk on its own, so the tick table keeps one per round.
pub type RowGroup = Vec<Column>;

/// A table as it goes to disk.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredTable {
    pub spec: &'static TableSpec,
    pub groups: Vec<RowGroup>,
}

impl StoredTable {
    pub fn rows(&self) -> u64 {
        self.groups
            .iter()
            .filter_map(|group| group.first())
            .map(|column| column.rows() as u64)
            .sum()
    }
}

/// Why a stored table could not be turned back into what it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damage(pub &'static str);

/// Hands out a group's columns in declared order, each as the kind its
/// reader expects.
pub(crate) struct Reading {
    columns: std::vec::IntoIter<Column>,
}

impl Reading {
    pub(crate) fn of(group: RowGroup) -> Self {
        Self {
            columns: group.into_iter(),
        }
    }

    pub(crate) fn floats(&mut self) -> Result<Vec<f32>, Damage> {
        match self.columns.next() {
            Some(Column::Floats(values)) => Ok(values),
            Some(_) | None => Err(Damage("a column of floats is missing")),
        }
    }

    pub(crate) fn ints(&mut self) -> Result<Vec<i32>, Damage> {
        match self.columns.next() {
            Some(Column::Ints(values)) => Ok(values),
            Some(_) | None => Err(Damage("a column of whole numbers is missing")),
        }
    }

    pub(crate) fn longs(&mut self) -> Result<Vec<i64>, Damage> {
        match self.columns.next() {
            Some(Column::Longs(values)) => Ok(values),
            Some(_) | None => Err(Damage("a column of long numbers is missing")),
        }
    }

    pub(crate) fn flags(&mut self) -> Result<Vec<bool>, Damage> {
        match self.columns.next() {
            Some(Column::Flags(values)) => Ok(values),
            Some(_) | None => Err(Damage("a column of flags is missing")),
        }
    }

    pub(crate) fn texts(&mut self) -> Result<Vec<String>, Damage> {
        match self.columns.next() {
            Some(Column::Texts(values)) => Ok(values),
            Some(_) | None => Err(Damage("a column of text is missing")),
        }
    }
}
