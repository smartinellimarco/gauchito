use ropey::Rope;

use crate::buffer::Buffer;
use crate::marks::Namespace;
use crate::selection::{Selection, Span};
use crate::splice::Splice;

fn span(anchor: usize, head: usize) -> Span {
    Span { anchor, head }
}

fn buffer(text: &str) -> Buffer {
    Buffer::from_rope(Rope::from_str(text))
}

fn ranges(buf: &Buffer) -> usize {
    buf.marks.marks.len()
}

fn read(sel: &Selection, buf: &Buffer) -> (Vec<Span>, usize) {
    sel.spans(buf)
}

#[test]
fn a_selection_starts_as_one_cursor() {
    let mut buf = buffer("hola");
    let sel = Selection::new(&mut buf, 0);

    assert_eq!(read(&sel, &buf), (vec![span(0, 0)], 0));
}

#[test]
fn set_sorts_the_ranges_and_keeps_their_direction() {
    let mut buf = buffer("hola mundo");
    let mut sel = Selection::new(&mut buf, 0);

    sel.set(&mut buf, &[span(9, 7), span(1, 3)], 0);
    assert_eq!(read(&sel, &buf), (vec![span(1, 3), span(9, 7)], 1));
}

#[test]
fn set_merges_ranges_that_overlap_and_keeps_the_ones_that_touch() {
    let mut buf = buffer("hola mundo");
    let mut sel = Selection::new(&mut buf, 0);

    sel.set(&mut buf, &[span(0, 2), span(2, 4), span(3, 5), span(7, 8)], 2);
    assert_eq!(read(&sel, &buf), (vec![span(0, 2), span(2, 5), span(7, 8)], 1));
}

#[test]
fn cursors_merge_where_they_start_together_and_stay_apart_at_an_edge() {
    let mut buf = buffer("hola mundo");
    let mut sel = Selection::new(&mut buf, 0);

    sel.set(&mut buf, &[span(4, 4), span(4, 4), span(0, 2), span(2, 2), span(6, 9), span(6, 6)], 3);
    assert_eq!(read(&sel, &buf), (vec![span(0, 2), span(2, 2), span(4, 4), span(6, 9)], 1));
}

#[test]
fn a_primary_past_the_end_is_the_last_range() {
    let mut buf = buffer("hola mundo");
    let mut sel = Selection::new(&mut buf, 0);

    sel.set(&mut buf, &[span(1, 1), span(5, 5)], 9);
    assert_eq!(read(&sel, &buf).1, 1);
}

#[test]
#[should_panic]
fn set_refuses_an_empty_list() {
    let mut buf = buffer("hola");
    let mut sel = Selection::new(&mut buf, 0);

    sel.set(&mut buf, &[], 0);
}

#[test]
fn an_edit_before_moves_both_ends_and_one_inside_moves_the_head() {
    let mut buf = buffer("hola mundo");
    let mut sel = Selection::new(&mut buf, 0);

    sel.set(&mut buf, &[span(2, 7)], 0);

    buf.apply(&[Splice::new(0, 0, "XX".into())]);
    assert_eq!(read(&sel, &buf).0, vec![span(4, 9)]);

    buf.apply(&[Splice::new(5, 5, "X".into())]);
    assert_eq!(read(&sel, &buf).0, vec![span(4, 10)]);
}

#[test]
fn a_cursor_holds_still_for_text_typed_at_it_until_it_is_set_past_it() {
    let mut buf = buffer("hola mundo");
    let mut mine = Selection::new(&mut buf, 0);
    let mut theirs = Selection::new(&mut buf, 0);

    mine.set(&mut buf, &[span(5, 5)], 0);
    theirs.set(&mut buf, &[span(5, 5)], 0);

    buf.apply(&[Splice::new(5, 5, "XY".into())]);
    assert_eq!(read(&mine, &buf).0, vec![span(5, 5)]);

    mine.set(&mut buf, &[span(7, 7)], 0);
    assert_eq!(read(&mine, &buf).0, vec![span(7, 7)]);
    assert_eq!(read(&theirs, &buf).0, vec![span(5, 5)]);
}

#[test]
fn ranges_an_edit_pushed_together_read_as_one() {
    let mut buf = buffer("hola mundo");
    let mut sel = Selection::new(&mut buf, 0);

    sel.set(&mut buf, &[span(2, 2), span(7, 7)], 1);

    buf.apply(&[Splice::new(2, 7, String::new())]);

    assert_eq!(read(&sel, &buf), (vec![span(2, 2)], 0));
    assert_eq!(ranges(&buf), 2);
}

#[test]
fn a_cursor_left_inside_a_grapheme_reads_as_its_start_and_comes_back_with_the_text() {
    let mut buf = buffer("👍a🏽");
    let mut sel = Selection::new(&mut buf, 0);

    sel.set(&mut buf, &[span(4, 4)], 0);

    buf.apply(&[Splice::new(4, 5, String::new())]);
    assert_eq!(buf.text().to_string(), "👍🏽");
    assert_eq!(read(&sel, &buf).0, vec![span(0, 0)]);

    buf.apply(&[Splice::new(4, 4, "a".into())]);
    assert_eq!(read(&sel, &buf).0, vec![span(4, 4)]);
}

#[test]
fn a_range_that_ends_inside_a_grapheme_reads_as_covering_it() {
    let mut buf = buffer("x👍a🏽");
    let mut sel = Selection::new(&mut buf, 0);

    sel.set(&mut buf, &[span(5, 0)], 0);

    buf.apply(&[Splice::new(5, 6, String::new())]);

    assert_eq!(read(&sel, &buf).0, vec![span(9, 0)]);
}

#[test]
fn a_dropped_selection_gives_its_pins_back_even_while_the_buffer_is_borrowed() {
    let mut buf = buffer("hola");
    let sel = Selection::new(&mut buf, 0);

    assert_eq!(ranges(&buf), 1);

    let borrowed = buf.text();

    drop(sel);
    assert_eq!(borrowed.len(), 4);
    buf.clear(&Namespace::new());
    assert_eq!(ranges(&buf), 0);
}
