use crate::buffer::Buffer;
use crate::marks::{Namespace, Spec};
use crate::splice::{Gravity, Splice};

const KEEP: (Gravity, Gravity) = (Gravity::Right, Gravity::Left);
const GROW: (Gravity, Gravity) = (Gravity::Left, Gravity::Right);

fn spec(from: usize, to: usize, gravity: (Gravity, Gravity)) -> Spec {
    Spec { from, to, gravity, data: None }
}

fn buffer(text: &str) -> Buffer {
    Buffer::from_utf8(text.as_bytes()).unwrap()
}

fn mark(buf: &mut Buffer, ns: &Namespace, specs: Vec<Spec>) -> Vec<crate::marks::MarkId> {
    buf.marks.mark(&mut buf.pins, ns.id(), specs)
}

fn ranges(buf: &mut Buffer, ns: &Namespace, from: usize, to: usize) -> Vec<(usize, usize)> {
    buf.marks
        .marks_in(&mut buf.pins, ns.id(), from, to)
        .iter()
        .map(|r| (r.from, r.to))
        .collect()
}

#[test]
fn a_mark_grows_at_its_edges_only_when_asked() {
    let mut buf = buffer("hola");
    let ns = Namespace::new();
    mark(&mut buf, &ns, vec![spec(1, 3, KEEP), spec(1, 3, GROW)]);

    buf.apply(&[Splice::new(3, 3, "X".into()), Splice::new(1, 1, "X".into())], None, &[]);

    assert_eq!(buf.text.to_string(), "hXolXa");
    assert_eq!(ranges(&mut buf, &ns, 0, 10), [(1, 5), (2, 4)]);
}

#[test]
fn an_emptied_mark_stays_and_text_typed_into_it_doesnt_grow_it() {
    let mut buf = buffer("hola");
    let ns = Namespace::new();
    mark(&mut buf, &ns, vec![spec(1, 3, KEEP), spec(1, 3, GROW)]);

    buf.apply(&[Splice::new(1, 3, String::new())], None, &[]);
    assert_eq!(ranges(&mut buf, &ns, 0, 10), [(1, 1), (1, 1)]);

    buf.apply(&[Splice::new(1, 1, "XY".into())], None, &[]);
    assert_eq!(ranges(&mut buf, &ns, 0, 10), [(1, 1), (1, 3)]);
}

#[test]
fn marks_in_takes_what_overlaps_and_an_empty_mark_from_its_start() {
    let mut buf = buffer("0123456789");
    let ns = Namespace::new();
    mark(&mut buf, &ns,
        vec![spec(1, 3, KEEP), spec(3, 3, KEEP), spec(2, 8, KEEP), spec(6, 6, KEEP), spec(6, 9, KEEP)],
    );

    assert_eq!(ranges(&mut buf, &ns, 3, 6), [(2, 8), (3, 3)]);
}

#[test]
fn a_mark_with_both_ends_off_the_window_is_found() {
    let mut buf = buffer(&"x".repeat(100_000));
    let ns = Namespace::new();
    let noise = Namespace::new();
    let around: Vec<_> = (0..5_000).map(|i| spec(i * 20, i * 20 + 1, KEEP)).collect();
    mark(&mut buf, &noise, around);
    mark(&mut buf, &ns, vec![spec(10, 90_000, KEEP)]);

    buf.apply(&[Splice::new(0, 0, "abc".into())], None, &[]);

    assert_eq!(ranges(&mut buf, &ns, 50_000, 50_040), [(13, 90_003)]);
}

#[test]
fn a_namespace_reads_and_clears_only_its_own_marks() {
    let mut buf = buffer("0123456789");
    let (search, diagnostics) = (Namespace::new(), Namespace::new());
    let found = mark(&mut buf, &search, vec![spec(1, 2, KEEP), spec(4, 5, KEEP)]);
    mark(&mut buf, &diagnostics, vec![spec(1, 5, KEEP)]);

    buf.marks.unmark(search.id(), &found[..1]).unwrap();
    assert_eq!(ranges(&mut buf, &search, 0, 10), [(4, 5)]);

    buf.marks.clear(search.id());
    assert_eq!(ranges(&mut buf, &search, 0, 10), []);
    assert_eq!(ranges(&mut buf, &diagnostics, 0, 10), [(1, 5)]);
}

#[test]
fn unmark_refuses_an_id_that_isnt_a_live_mark_of_its_namespace_and_keeps_every_mark() {
    let mut buf = buffer("0123456789");
    let (search, diagnostics) = (Namespace::new(), Namespace::new());
    let found = mark(&mut buf, &search, vec![spec(1, 2, KEEP), spec(4, 5, KEEP)]);
    let other = mark(&mut buf, &diagnostics, vec![spec(1, 5, KEEP)]);

    assert_eq!(buf.marks.unmark(search.id(), &[found[0], other[0]]), Err(other[0]));
    assert_eq!(ranges(&mut buf, &search, 0, 10), [(1, 2), (4, 5)]);

    buf.marks.unmark(search.id(), &found[..1]).unwrap();
    assert_eq!(buf.marks.unmark(search.id(), &found[..1]), Err(found[0]));
}

#[test]
fn marks_reads_by_id_in_the_order_asked() {
    let mut buf = buffer("0123456789");
    let (ns, other) = (Namespace::new(), Namespace::new());
    let ids = mark(&mut buf, &ns, vec![spec(1, 2, KEEP), spec(5, 8, KEEP)]);
    let theirs = mark(&mut buf, &other, vec![spec(0, 1, KEEP)]);
    buf.apply(&[Splice::new(0, 0, "ab".into())], None, &[]);

    let read: Vec<_> = buf.marks.marks(&buf.pins, ns.id(), &[ids[1], ids[0]]).unwrap().iter().map(|r| (r.from, r.to)).collect();
    assert_eq!(read, [(7, 10), (3, 4)]);
    assert!(buf.marks.marks(&buf.pins, ns.id(), &theirs).is_err());
}

#[test]
fn a_namespace_nobody_holds_takes_its_marks_and_pins_with_it() {
    let mut buf = buffer("0123456789");
    let kept = Namespace::new();
    let gone = Namespace::new();
    mark(&mut buf, &kept, vec![spec(1, 2, KEEP)]);
    mark(&mut buf, &gone, vec![spec(3, 4, KEEP), spec(5, 6, KEEP)]);

    drop(gone);

    assert_eq!(ranges(&mut buf, &kept, 0, 10), [(1, 2)]);
    assert_eq!(buf.pins.len(), 2);
}

#[test]
fn a_reload_moves_marks_like_any_edit() {
    let mut buf = buffer("uno\ndos\ntres\n");
    let ns = Namespace::new();
    mark(&mut buf, &ns, vec![spec(8, 12, KEEP)]);

    buf.replace(b"cero\nuno\nDOS\ntres\n").unwrap();

    assert_eq!(ranges(&mut buf, &ns, 0, 100), [(13, 17)]);
}
