use super::*;

const BASE: &str = "hola mundo";

// Splices over BASE, or over `over` when given.
fn delta_on(over: &str, splices: &[(usize, usize, &str)]) -> Delta {
    Delta::from_parts(splices.iter().map(|&(p, q, t)| Part { p, deleted: &over[p..q], inserted: t, pins: Vec::new() }))
}

fn delta(splices: &[(usize, usize, &str)]) -> Delta {
    delta_on(BASE, splices)
}

fn apply(text: &str, d: &Delta) -> String {
    let mut out = text.to_string();
    for (p, cut, t, _) in d.splices().iter().rev() {
        out.replace_range(*p..p + cut, t);
    }
    out
}

// Mine moved past theirs, on "hola mundo".
fn moved(mine: &[(usize, usize, &str)], theirs: &[(usize, usize, &str)]) -> String {
    let base = "hola mundo";
    let (mine, theirs) = (delta(mine), delta(theirs));
    apply(&apply(base, &theirs), &mine.transform(&theirs))
}

#[test]
fn splices_come_back_as_they_went_in() {
    let d = delta(&[(0, 0, "a"), (2, 4, "xy"), (7, 9, "")]);
    let back: Vec<_> = d.splices().into_iter().map(|(p, cut, t, _)| (p, p + cut, t)).collect();
    assert_eq!(back, vec![(0, 0, "a".into()), (2, 4, "xy".into()), (7, 9, String::new())]);
}

#[test]
fn compose_is_one_then_the_other() {
    let first = delta(&[(5, 5, "XYZ")]);
    let then = delta_on("hola XYZmundo", &[(0, 1, "H"), (6, 7, "")]);
    assert_eq!(apply("hola mundo", &first.compose(&then)), apply(&apply("hola mundo", &first), &then));
    assert_eq!(apply("hola mundo", &first.compose(&then)), "Hola XZmundo");
}

#[test]
fn text_inserted_and_then_deleted_never_shows_up_and_leaves_its_pins_where_it_was() {
    let pin = crate::pins::Pins::new().add(0, crate::splice::Gravity::Left).id();
    let carried = Carried { pin, at: 1, version: 1, landed: 0, left: true };
    let first = Delta::from_parts([Part { p: 2, deleted: "", inserted: "abc", pins: vec![carried] }]);
    let then = delta_on("hoabcla mundo", &[(2, 5, "")]);
    let both = first.compose(&then).splices();
    assert_eq!(both, vec![(2, 0, String::new(), vec![Carried { at: 0, ..carried }])]);
}

#[test]
fn a_pin_marked_inside_a_retain_sits_on_a_point() {
    let pin = crate::pins::Pins::new().add(0, crate::splice::Gravity::Left).id();
    let mut d = delta(&[(5, 10, "")]);
    d.mark(3, vec![Carried { pin, at: 0, version: 1, landed: 0, left: true }]);
    let got: Vec<_> = d.splices().into_iter().map(|(p, cut, _, pins)| (p, p + cut, pins.len())).collect();
    assert_eq!(got, vec![(3, 3, 1), (5, 10, 0)]);
}

#[test]
fn before_or_after_mine_i_shift() {
    assert_eq!(moved(&[(5, 9, "")], &[(0, 0, "!!")]), "!!hola o");
    assert_eq!(moved(&[(0, 4, "")], &[(9, 10, "")]), " mund");
}

#[test]
fn their_insert_at_my_start_or_end_stays_out() {
    assert_eq!(moved(&[(5, 10, "")], &[(5, 5, "!")]), "hola !");
    assert_eq!(moved(&[(0, 5, "")], &[(5, 5, "!")]), "!mundo");
}

#[test]
fn their_insert_inside_my_range_splits_it() {
    assert_eq!(moved(&[(5, 10, "")], &[(7, 7, "!")]), "hola !");
}

#[test]
fn my_insert_goes_before_theirs_at_one_spot() {
    assert_eq!(moved(&[(5, 5, "a")], &[(5, 5, "b")]), "hola abmundo");
}

#[test]
fn what_they_deleted_is_skipped() {
    assert_eq!(moved(&[(3, 7, "")], &[(5, 10, "")]), "hol");
}

#[test]
fn my_insert_inside_their_delete_lands_on_its_edge() {
    assert_eq!(moved(&[(7, 7, "XX")], &[(5, 10, "")]), "hola XX");
    // Inside a replace of theirs, after their new text.
    assert_eq!(moved(&[(7, 7, "XX")], &[(5, 10, "!")]), "hola !XX");
}

#[test]
fn a_replace_of_mine_keeps_its_text_where_its_start_lands() {
    assert_eq!(moved(&[(5, 10, "world")], &[(7, 7, "!")]), "hola world!");
}

#[test]
fn an_edit_and_its_undo_in_a_row_cancel_out() {
    let cut = delta(&[(0, 5, "")]);
    let back = delta_on("mundo", &[(0, 0, "hola ")]);
    assert_eq!(cut.compose(&back), Delta::default());
}

#[test]
fn what_a_replace_keeps_at_both_ends_stays() {
    let d = delta(&[(0, 10, "hola, mundo")]);
    let got: Vec<_> = d.splices().into_iter().map(|(p, cut, t, _)| (p, cut, t)).collect();
    assert_eq!(got, vec![(4, 0, ",".to_string())]);
}
