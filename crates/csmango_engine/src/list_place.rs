/// Which way a step through a list goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListStep {
    Next,
    Previous,
}

/// The row a step leads to in a list of `len` rows, counted from 0. With
/// no row picked yet a step goes to the top. At either end the row stays
/// where it is, and a row past the end comes back to the last one. An
/// empty list has no row.
pub fn place_after(place: Option<usize>, step: ListStep, len: usize) -> Option<usize> {
    let last = len.checked_sub(1)?;
    let to = match (place, step) {
        (None, ListStep::Next | ListStep::Previous) => 0,
        (Some(place), ListStep::Next) => place.saturating_add(1),
        (Some(place), ListStep::Previous) => place.saturating_sub(1),
    };
    Some(to.min(last))
}
