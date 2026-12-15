use ropey::Rope;

use crate::buffer::Buffer;
use crate::selection::{Range, Selection};
use crate::splice::{Gravity, Splice};

const LEFT: (Gravity, Gravity) = (Gravity::Left, Gravity::Left);
const RIGHT: (Gravity, Gravity) = (Gravity::Right, Gravity::Right);

fn span(anchor: usize, head: usize) -> Range {
    Range { anchor, head, gravity: LEFT }
}

fn buffer(text: &str) -> Buffer {
    Buffer::from_rope(Rope::from_str(text))
}

fn read(sel: &Selection, buf: &Buffer) -> (Vec<Range>, usize) {
    sel.ranges(buf)
}

#[test]
fn a_selection_starts_as_one_cursor() {
    let buf = buffer("hola");
    let sel = Selection::new(&buf, 0);

    assert_eq!(read(&sel, &buf), (vec![span(0, 0)], 0));
}

#[test]
fn set_sorts_the_ranges_and_keeps_their_direction() {
    let buf = buffer("hola mundo");
    let mut sel = Selection::new(&buf, 0);

    sel.set(&buf, &[span(9, 7), span(1, 3)], 0);
    assert_eq!(read(&sel, &buf), (vec![span(1, 3), span(9, 7)], 1));
}

#[test]
fn set_merges_ranges_that_overlap_and_keeps_the_ones_that_touch() {
    let buf = buffer("hola mundo");
    let mut sel = Selection::new(&buf, 0);

    sel.set(&buf, &[span(0, 2), span(2, 4), span(3, 5), span(7, 8)], 2);
    assert_eq!(read(&sel, &buf), (vec![span(0, 2), span(2, 5), span(7, 8)], 1));
}

#[test]
fn cursors_merge_where_they_start_together_and_stay_apart_at_an_edge() {
    let buf = buffer("hola mundo");
    let mut sel = Selection::new(&buf, 0);

    sel.set(&buf, &[span(4, 4), span(4, 4), span(0, 2), span(2, 2), span(6, 9), span(6, 6)], 3);
    assert_eq!(read(&sel, &buf), (vec![span(0, 2), span(2, 2), span(4, 4), span(6, 9)], 1));
}

#[test]
fn a_primary_that_merges_is_the_range_it_merged_into() {
    let buf = buffer("hola mundo");
    let mut sel = Selection::new(&buf, 0);

    sel.set(&buf, &[span(0, 2), span(2, 2), span(2, 5)], 1);
    assert_eq!(read(&sel, &buf), (vec![span(0, 2), span(2, 5)], 1));
}

#[test]
fn a_merged_range_points_backward_only_when_both_did() {
    let buf = buffer("hola mundo");
    let mut sel = Selection::new(&buf, 0);

    sel.set(&buf, &[span(5, 0), span(3, 8)], 0);
    assert_eq!(read(&sel, &buf).0, vec![span(0, 8)]);

    sel.set(&buf, &[span(5, 0), span(8, 3)], 0);
    assert_eq!(read(&sel, &buf).0, vec![span(8, 0)]);
}

#[test]
#[should_panic]
fn set_refuses_an_empty_list() {
    let buf = buffer("hola");
    let mut sel = Selection::new(&buf, 0);

    sel.set(&buf, &[], 0);
}

#[test]
fn an_edit_before_moves_both_ends_and_one_inside_moves_the_head() {
    let mut buf = buffer("hola mundo");
    let mut sel = Selection::new(&buf, 0);

    sel.set(&buf, &[span(2, 7)], 0);

    buf.apply(&[Splice::new(0, 0, "XX".into())]);
    assert_eq!(read(&sel, &buf).0, vec![span(4, 9)]);

    buf.apply(&[Splice::new(5, 5, "X".into())]);
    assert_eq!(read(&sel, &buf).0, vec![span(4, 10)]);
}

#[test]
fn a_cursor_holds_still_for_text_typed_at_it_until_it_is_set_past_it() {
    let mut buf = buffer("hola mundo");
    let mut mine = Selection::new(&buf, 0);
    let mut theirs = Selection::new(&buf, 0);

    mine.set(&buf, &[span(5, 5)], 0);
    theirs.set(&buf, &[span(5, 5)], 0);

    buf.apply(&[Splice::new(5, 5, "XY".into())]);
    assert_eq!(read(&mine, &buf).0, vec![span(5, 5)]);

    mine.set(&buf, &[span(7, 7)], 0);
    assert_eq!(read(&mine, &buf).0, vec![span(7, 7)]);
    assert_eq!(read(&theirs, &buf).0, vec![span(5, 5)]);
}

#[test]
fn an_end_with_right_gravity_goes_after_text_typed_at_it() {
    let mut buf = buffer("hola mundo");
    let mut sel = Selection::new(&buf, 0);
    let grows = (Gravity::Left, Gravity::Right);

    sel.set(&buf, &[Range { anchor: 2, head: 2, gravity: RIGHT }, Range { anchor: 5, head: 7, gravity: grows }], 0);

    buf.apply(&[Splice::new(2, 2, "X".into()), Splice::new(5, 5, "Y".into()), Splice::new(7, 7, "Z".into())]);

    assert_eq!(buf.text().to_string(), "hoXla YmuZndo");
    assert_eq!(
        read(&sel, &buf).0,
        vec![Range { anchor: 3, head: 3, gravity: RIGHT }, Range { anchor: 6, head: 10, gravity: grows }]
    );
}

#[test]
fn ranges_that_merge_keep_at_each_end_the_gravity_it_had() {
    let buf = buffer("hola mundo");
    let mut sel = Selection::new(&buf, 0);
    let grows = (Gravity::Left, Gravity::Right);

    sel.set(&buf, &[Range { anchor: 1, head: 4, gravity: RIGHT }, Range { anchor: 3, head: 8, gravity: grows }], 0);

    assert_eq!(read(&sel, &buf).0, vec![Range { anchor: 1, head: 8, gravity: (Gravity::Right, Gravity::Right) }]);
}

#[test]
fn ranges_an_edit_pushed_together_read_as_one_and_come_apart_with_an_undo() {
    let mut buf = buffer("hola mundo");
    let mut sel = Selection::new(&buf, 0);

    sel.set(&buf, &[span(2, 2), span(7, 7)], 1);

    let (cut, _) = buf.apply(&[Splice::new(2, 7, String::new())]).unwrap();

    assert_eq!(read(&sel, &buf), (vec![span(2, 2)], 0));

    buf.undo(&[cut]);
    assert_eq!(read(&sel, &buf), (vec![span(2, 2), span(7, 7)], 1));
}

#[test]
fn a_cursor_left_inside_a_grapheme_reads_as_its_start_and_comes_back_with_the_text() {
    let mut buf = buffer("👍a🏽");
    let mut sel = Selection::new(&buf, 0);

    sel.set(&buf, &[span(4, 4)], 0);

    buf.apply(&[Splice::new(4, 5, String::new())]);
    assert_eq!(buf.text().to_string(), "👍🏽");
    assert_eq!(read(&sel, &buf).0, vec![span(0, 0)]);

    buf.apply(&[Splice::new(4, 4, "a".into())]);
    assert_eq!(read(&sel, &buf).0, vec![span(4, 4)]);
}

#[test]
fn a_range_that_ends_inside_a_grapheme_reads_as_covering_it() {
    let mut buf = buffer("x👍a🏽");
    let mut sel = Selection::new(&buf, 0);

    sel.set(&buf, &[span(5, 0)], 0);

    buf.apply(&[Splice::new(5, 6, String::new())]);

    assert_eq!(read(&sel, &buf).0, vec![span(9, 0)]);
}
