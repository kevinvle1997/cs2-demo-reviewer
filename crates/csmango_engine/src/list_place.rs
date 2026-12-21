#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListStep {
    Next,
    Previous,
}

pub fn place_after(place: Option<usize>, step: ListStep, len: usize) -> Option<usize> {
    let last = len.checked_sub(1)?;
    let to = match (place, step) {
        (None, ListStep::Next | ListStep::Previous) => 0,
        (Some(place), ListStep::Next) => place.saturating_add(1),
        (Some(place), ListStep::Previous) => place.saturating_sub(1),
    };
    Some(to.min(last))
}
