use super::Marks;
use crate::buffer::Buffer;
use crate::marks::{MarkId, Namespace, Spec};
use crate::splice::{Gravity, Splice};

const KEEP: (Gravity, Gravity) = (Gravity::Right, Gravity::Left);
const GROW: (Gravity, Gravity) = (Gravity::Left, Gravity::Right);

fn spec(from: usize, to: usize, gravity: (Gravity, Gravity)) -> Spec<()> {
    Spec { from, to, gravity, data: None }
}

fn buffer(text: &str) -> Buffer {
    Buffer::from_utf8(text.as_bytes()).unwrap()
}

fn mark(marks: &mut Marks<()>, buf: &Buffer, ns: &Namespace, specs: Vec<Spec<()>>) -> Vec<MarkId> {
    marks.mark(buf, ns, specs)
}

fn ranges(marks: &mut Marks<()>, buf: &Buffer, ns: &Namespace, from: usize, to: usize) -> Vec<(usize, usize)> {
    marks.marks_in(buf, ns, from, to).iter().map(|r| (r.from, r.to)).collect()
}

#[test]
fn a_mark_grows_at_its_edges_only_when_asked() {
    let mut buf = buffer("hola");
    let mut marks = Marks::default();
    let ns = Namespace::new();

    mark(&mut marks, &buf, &ns, vec![spec(1, 3, KEEP), spec(1, 3, GROW)]);

    buf.apply(&[Splice::new(3, 3, "X".into()), Splice::new(1, 1, "X".into())]);

    assert_eq!(buf.text().to_string(), "hXolXa");
    assert_eq!(ranges(&mut marks, &buf, &ns, 0, 10), [(1, 5), (2, 4)]);
}

#[test]
fn an_emptied_mark_stays_and_text_typed_into_it_doesnt_grow_it() {
    let mut buf = buffer("hola");
    let mut marks = Marks::default();
    let ns = Namespace::new();

    mark(&mut marks, &buf, &ns, vec![spec(1, 3, KEEP), spec(1, 3, GROW)]);

    buf.apply(&[Splice::new(1, 3, String::new())]);
    assert_eq!(ranges(&mut marks, &buf, &ns, 0, 10), [(1, 1), (1, 1)]);

    buf.apply(&[Splice::new(1, 1, "XY".into())]);
    assert_eq!(ranges(&mut marks, &buf, &ns, 0, 10), [(1, 1), (1, 3)]);
}

#[test]
fn marks_in_takes_what_starts_in_the_window_or_reaches_into_it() {
    let buf = buffer("0123456789");
    let mut marks = Marks::default();
    let ns = Namespace::new();

    mark(
        &mut marks,
        &buf,
        &ns,
        vec![spec(1, 3, KEEP), spec(3, 3, KEEP), spec(2, 8, KEEP), spec(6, 6, KEEP), spec(6, 9, KEEP)],
    );

    assert_eq!(ranges(&mut marks, &buf, &ns, 3, 6), [(2, 8), (3, 3), (6, 6), (6, 9)]);
    assert_eq!(ranges(&mut marks, &buf, &ns, 3, 5), [(2, 8), (3, 3)]);
}

#[test]
fn an_empty_mark_at_the_start_of_a_window_is_found_behind_one_that_ends_there() {
    let buf = buffer("0123456789");
    let mut marks = Marks::default();
    let ns = Namespace::new();

    mark(&mut marks, &buf, &ns, vec![spec(1, 3, KEEP), spec(3, 3, KEEP)]);

    assert_eq!(ranges(&mut marks, &buf, &ns, 3, 6), [(3, 3)]);
}

#[test]
fn a_mark_named_twice_is_removed_once() {
    let buf = buffer("0123456789");
    let mut marks = Marks::default();
    let ns = Namespace::new();
    let ids = mark(&mut marks, &buf, &ns, vec![spec(1, 2, KEEP), spec(4, 5, KEEP)]);

    assert_eq!(marks.unmark(&ns, &[ids[0], ids[0]]), Ok(()));
    assert_eq!(ranges(&mut marks, &buf, &ns, 0, 10), [(4, 5)]);
}

#[test]
fn a_line_s_window_is_its_start_and_its_end() {
    let buf = buffer("ab\ncd");
    let mut marks = Marks::default();
    let ns = Namespace::new();

    mark(
        &mut marks,
        &buf,
        &ns,
        vec![spec(0, 3, KEEP), spec(2, 2, KEEP), spec(2, 3, KEEP), spec(3, 3, KEEP), spec(5, 5, KEEP)],
    );

    assert_eq!(ranges(&mut marks, &buf, &ns, 0, 2), [(0, 3), (2, 2), (2, 3)]);
    assert_eq!(ranges(&mut marks, &buf, &ns, 3, 5), [(3, 3), (5, 5)]);
}

#[test]
fn a_mark_with_both_ends_off_the_window_is_found() {
    let mut buf = buffer(&"x".repeat(100_000));
    let mut marks = Marks::default();
    let ns = Namespace::new();
    let noise = Namespace::new();
    let around: Vec<_> = (0..5_000).map(|i| spec(i * 20, i * 20 + 1, KEEP)).collect();

    mark(&mut marks, &buf, &noise, around);
    mark(&mut marks, &buf, &ns, vec![spec(10, 90_000, KEEP)]);

    buf.apply(&[Splice::new(0, 0, "abc".into())]);

    assert_eq!(ranges(&mut marks, &buf, &ns, 50_000, 50_040), [(13, 90_003)]);
}

#[test]
fn a_namespace_reads_and_clears_only_its_own_marks() {
    let buf = buffer("0123456789");
    let mut marks = Marks::default();
    let (search, diagnostics) = (Namespace::new(), Namespace::new());
    let found = mark(&mut marks, &buf, &search, vec![spec(1, 2, KEEP), spec(4, 5, KEEP)]);

    mark(&mut marks, &buf, &diagnostics, vec![spec(1, 5, KEEP)]);

    marks.unmark(&search, &found[..1]).unwrap();
    assert_eq!(ranges(&mut marks, &buf, &search, 0, 10), [(4, 5)]);

    marks.clear(&search);
    assert_eq!(ranges(&mut marks, &buf, &search, 0, 10), []);
    assert_eq!(ranges(&mut marks, &buf, &diagnostics, 0, 10), [(1, 5)]);
}

#[test]
fn unmark_refuses_an_id_that_isnt_a_live_mark_of_its_namespace_and_keeps_every_mark() {
    let buf = buffer("0123456789");
    let mut marks = Marks::default();
    let (search, diagnostics) = (Namespace::new(), Namespace::new());
    let found = mark(&mut marks, &buf, &search, vec![spec(1, 2, KEEP), spec(4, 5, KEEP)]);
    let other = mark(&mut marks, &buf, &diagnostics, vec![spec(1, 5, KEEP)]);

    assert_eq!(marks.unmark(&search, &[found[0], other[0]]), Err(other[0]));
    assert_eq!(ranges(&mut marks, &buf, &search, 0, 10), [(1, 2), (4, 5)]);

    marks.unmark(&search, &found[..1]).unwrap();
    assert_eq!(marks.unmark(&search, &found[..1]), Err(found[0]));
}

#[test]
fn marks_reads_by_id_in_the_order_asked() {
    let mut buf = buffer("0123456789");
    let mut marks = Marks::default();
    let (ns, other) = (Namespace::new(), Namespace::new());
    let ids = mark(&mut marks, &buf, &ns, vec![spec(1, 2, KEEP), spec(5, 8, KEEP)]);
    let theirs = mark(&mut marks, &buf, &other, vec![spec(0, 1, KEEP)]);

    buf.apply(&[Splice::new(0, 0, "ab".into())]);

    let read: Vec<_> = marks.marks(&buf, &ns, &[ids[1], ids[0]]).unwrap().iter().map(|r| (r.from, r.to)).collect();

    assert_eq!(read, [(7, 10), (3, 4)]);
    assert!(marks.marks(&buf, &ns, &theirs).is_err());
}

#[test]
fn a_namespace_nobody_holds_takes_its_marks_and_pins_with_it() {
    let buf = buffer("0123456789");
    let mut marks = Marks::default();
    let kept = Namespace::new();
    let gone = Namespace::new();

    mark(&mut marks, &buf, &kept, vec![spec(1, 2, KEEP)]);
    mark(&mut marks, &buf, &gone, vec![spec(3, 4, KEEP), spec(5, 6, KEEP)]);

    drop(gone);
    mark(&mut marks, &buf, &kept, vec![spec(7, 8, KEEP)]);

    assert_eq!(ranges(&mut marks, &buf, &kept, 0, 10), [(1, 2), (7, 8)]);
    assert_eq!(marks.lanes.len(), 1);
}

#[test]
fn a_reload_moves_marks_like_any_edit() {
    let mut buf = buffer("uno\ndos\ntres\n");
    let mut marks = Marks::default();
    let ns = Namespace::new();

    mark(&mut marks, &buf, &ns, vec![spec(8, 12, KEEP)]);

    buf.replace(b"cero\nuno\nDOS\ntres\n").unwrap();

    assert_eq!(ranges(&mut marks, &buf, &ns, 0, 100), [(13, 17)]);
}

#[test]
fn an_empty_mark_is_found_where_it_reads_after_text_is_typed_at_it() {
    let mut buf = buffer("hola");
    let mut marks = Marks::default();
    let ns = Namespace::new();

    mark(&mut marks, &buf, &ns, vec![spec(2, 2, KEEP)]);
    buf.apply(&[Splice::new(2, 2, "X\nY".into())]);

    assert_eq!(ranges(&mut marks, &buf, &ns, 0, 7), [(2, 2)]);
    assert_eq!(ranges(&mut marks, &buf, &ns, 0, 3), [(2, 2)]);
}

#[test]
fn a_window_agrees_with_a_plain_filter_whatever_was_edited() {
    let mut seed = 0x9e3779b97f4a7c15_u64;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;

        (seed % n as u64) as usize
    };

    for round in 0..40 {
        let mut buf = buffer(&"x".repeat(60));
        let mut marks = Marks::default();
        let ns = Namespace::new();
        let mut ids = Vec::new();

        for _ in 0..1 + next(120) {
            let from = next(61);
            let to = from + next(61 - from).min(next(8));
            let gravity = match next(4) {
                0 => (Gravity::Left, Gravity::Left),
                1 => (Gravity::Right, Gravity::Right),
                2 => KEEP,
                _ => GROW,
            };

            ids.extend(mark(&mut marks, &buf, &ns, vec![spec(from, to, gravity)]));
        }

        for step in 0..30 {
            let len = buf.text().len();
            let p = next(len + 1);
            let q = p + next(len + 1 - p).min(next(6));

            if next(3) > 0 {
                buf.apply(&[Splice::new(p, q, "ab".repeat(next(3)))]);
            }

            let len = buf.text().len();
            let from = next(len + 1);
            let to = from + next(len + 1 - from);
            let mut plain = Vec::new();

            for read in marks.marks(&buf, &ns, &ids).unwrap() {
                let starts_in_it = from <= read.from && read.from <= to;
                let reaches_into_it = read.from < from && from < read.to;

                if starts_in_it || reaches_into_it {
                    plain.push((read.from, read.to, read.id));
                }
            }

            plain.sort();

            let found: Vec<_> = marks.marks_in(&buf, &ns, from, to).iter().map(|r| (r.from, r.to, r.id)).collect();

            assert_eq!(found, plain, "round {round} step {step} window {from}..{to}");
        }
    }
}

#[test]
fn an_index_kept_across_edits_undos_and_merges_agrees_with_reading_every_mark() {
    let mut seed = 0x9e3779b97f4a7c15_u64;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;

        (seed % n as u64) as usize
    };
    let gravities = [Gravity::Left, Gravity::Right];
    let mut windows = 0;

    for run in 0..60 {
        let mut buf = buffer(&"b".repeat(40));
        let mut marks = Marks::default();
        let mut other = Buffer::new();
        let ns = Namespace::new();
        let mut ids = Vec::new();
        let mut versions = Vec::new();

        other.merge(&buf.ops(None)).unwrap();

        for round in 0..40 {
            let len = buf.text().len();

            if round % 8 == 0 {
                let mut specs = Vec::new();

                for _ in 0..12 {
                    let from = next(len + 1);
                    let to = (from + next(4)).min(len);

                    specs.push(spec(from, to, (gravities[next(2)], gravities[next(2)])));
                }

                ids.extend(mark(&mut marks, &buf, &ns, specs));
                marks.marks_in(&buf, &ns, 0, len);
            }

            match next(5) {
                0 if !versions.is_empty() => {
                    let v = versions[next(versions.len())];

                    versions.extend(buf.undo(&[v]).map(|(v, _)| v));
                }
                1 => {
                    let at = next(other.text().len() + 1);

                    other.apply(&[Splice::new(at, at, "o".repeat(1 + next(2)))]);
                    buf.merge(&other.ops_past(&buf.vector()).unwrap()).unwrap();
                    other.merge(&buf.ops_past(&other.vector()).unwrap()).unwrap();
                }
                2 => {
                    let p = next(len + 1);
                    let q = (p + next(3)).min(len);

                    versions.extend(buf.apply(&[Splice::new(p, q, String::new())]).map(|(v, _)| v));
                }
                _ => {
                    let at = next(len + 1);

                    versions.extend(buf.apply(&[Splice::new(at, at, "x".repeat(1 + next(2)))]).map(|(v, _)| v));
                }
            }

            buf.check();

            let len = buf.text().len();
            let from = next(len + 1);
            let to = (from + next(6)).min(len);
            let mut plain = Vec::new();

            for read in marks.marks(&buf, &ns, &ids).unwrap() {
                let starts_in_it = from <= read.from && read.from <= to;
                let reaches_into_it = read.from < from && from < read.to;

                if starts_in_it || reaches_into_it {
                    plain.push((read.from, read.to, read.id));
                }
            }

            plain.sort();

            let found: Vec<_> = marks.marks_in(&buf, &ns, from, to).iter().map(|r| (r.from, r.to, r.id)).collect();

            assert_eq!(found, plain, "run {run} round {round} window {from}..{to}");
            windows += 1;
        }
    }

    assert!(windows > 2000);
}
