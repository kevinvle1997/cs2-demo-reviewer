use csmango_engine::{ListStep, place_after};

#[test]
fn a_step_through_a_list_starts_at_the_top_and_stops_at_either_end() {
    let step = |place, step| place_after(place, step, 3);
    assert_eq!(
        step(None, ListStep::Next),
        Some(0),
        "the first step picks the top row"
    );
    assert_eq!(
        step(None, ListStep::Previous),
        Some(0),
        "whichever way it goes"
    );
    assert_eq!(step(Some(0), ListStep::Next), Some(1), "then one row down");
    assert_eq!(step(Some(1), ListStep::Previous), Some(0), "and one row up");
    assert_eq!(
        step(Some(2), ListStep::Next),
        Some(2),
        "the last row stays picked"
    );
    assert_eq!(
        step(Some(0), ListStep::Previous),
        Some(0),
        "and so does the first"
    );
}

#[test]
fn a_list_that_shrank_brings_the_row_back_inside_it_and_an_empty_one_has_none() {
    assert_eq!(
        place_after(Some(7), ListStep::Next, 3),
        Some(2),
        "a row past the end comes back to the last one"
    );
    assert_eq!(
        place_after(Some(7), ListStep::Previous, 3),
        Some(2),
        "whichever way the step goes"
    );
    assert_eq!(
        place_after(None, ListStep::Next, 0),
        None,
        "an empty list has no row to pick"
    );
}
