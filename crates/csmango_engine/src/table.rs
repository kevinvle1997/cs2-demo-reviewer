use std::fmt;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packing {
    Plain,
    SplitBytes,
    Deltas,
    Dictionary,
}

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

pub type RowGroup = Vec<Column>;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Damage(pub &'static str);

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
