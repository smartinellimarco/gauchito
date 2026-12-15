use ropey::Rope;

use crate::buffer::{Buffer, is_batch};
use crate::marks::{MarkId, Namespace, Spec};
use crate::splice::{Edit, Gravity, Splice};

fn pin(buf: &mut Buffer, ns: &Namespace, at: usize, gravity: Gravity) -> MarkId {
    buf.mark(ns, vec![Spec { from: at, to: at, gravity: (gravity, gravity), data: None }])[0]
}

#[test]
fn apply_edits_the_text_moves_the_pins_and_the_version() {
    let mut buf = Buffer::from_rope(Rope::from_str("hello"));
    let ns = Namespace::new();
    let pin = pin(&mut buf, &ns, 4, Gravity::Right);

    buf.apply(&[Splice::new(1, 1, "XY".into())]);

    assert_eq!(buf.text().to_string(), "hXYello");
    assert_eq!(buf.ends(&ns, pin).0, 6);
    assert_eq!(buf.version(), 1);
}

#[test]
fn apply_counts_bytes_and_says_what_it_removed() {
    let mut buf = Buffer::from_rope(Rope::from_str("añb"));
    let (_, edits) = buf.apply(&[Splice::new(1, 3, "üé".into())]).unwrap();

    assert_eq!(buf.text().to_string(), "aüéb");
    assert_eq!(edits, vec![Edit { from: 1, removed: "ñ".into(), new_to: 5 }]);
}

#[test]
fn a_batch_moves_the_version_once() {
    let mut buf = Buffer::new();

    buf.apply(&[Splice::new(0, 0, "ab".into())]);
    buf.apply(&[Splice::new(2, 2, "d".into()), Splice::new(1, 1, "c".into())]);
    assert_eq!(buf.text().to_string(), "acbd");
    assert_eq!(buf.version(), 2);
}

#[test]
fn an_empty_batch_changes_nothing() {
    let mut buf = Buffer::new();

    buf.apply(&[]);
    assert_eq!(buf.version(), 0);
}

#[test]
fn a_batch_takes_any_order_and_no_overlap() {
    let right = Splice::new(4, 6, String::new());
    let left = Splice::new(1, 4, String::new());
    let overlapping = Splice::new(1, 5, String::new());

    assert!(is_batch(&[right.clone(), left.clone()]));
    assert!(is_batch(&[left, right.clone()]));
    assert!(!is_batch(&[right, overlapping]));
}

#[test]
fn every_offset_of_a_batch_speaks_about_the_text_before_it() {
    let mut buf = Buffer::new();

    buf.apply(&[Splice::new(0, 0, "hola mundo".into())]);
    buf.apply(&[Splice::new(2, 2, "!".into()), Splice::new(7, 7, "?".into())]);
    assert_eq!(buf.text().to_string(), "ho!la mu?ndo");
}

#[test]
fn inserts_at_one_spot_keep_the_order_they_came_in_and_follow_a_cut_there() {
    let mut buf = Buffer::new();

    buf.apply(&[Splice::new(0, 0, "hola".into())]);
    buf.apply(&[Splice::new(2, 2, "a".into()), Splice::new(2, 4, String::new()), Splice::new(2, 2, "b".into())]);
    assert_eq!(buf.text().to_string(), "hoab");
}

#[test]
fn replace_moves_the_pins_with_the_edits_and_leaves_the_rest() {
    let mut buf = Buffer::from_utf8(b"uno\ndos\ntres\n").unwrap();
    let ns = Namespace::new();
    let on_tres = pin(&mut buf, &ns, 8, Gravity::Left);
    let on_uno = pin(&mut buf, &ns, 1, Gravity::Left);

    buf.replace(b"cero\nuno\ndos\ntres\n").unwrap();

    assert_eq!(buf.text().to_string(), "cero\nuno\ndos\ntres\n");
    assert_eq!(buf.ends(&ns, on_uno).0, 6);
    assert_eq!(buf.ends(&ns, on_tres).0, 13);
    assert_eq!(buf.version(), 1);
}

#[test]
fn replace_with_the_same_text_changes_nothing() {
    let mut buf = Buffer::from_utf8(b"igual\n").unwrap();

    buf.replace(b"igual\n").unwrap();
    assert_eq!(buf.version(), 0);
}

#[test]
fn bytes_that_are_not_utf8_are_refused() {
    let latin1 = [b'a', 0xf1, b'b'];
    let utf16 = [0xff, 0xfe, b'a', 0];

    assert_eq!(Buffer::from_utf8(&latin1).err().unwrap().to_string(), "not utf-8");
    assert_eq!(Buffer::from_utf8(&utf16).err().unwrap().to_string(), "not utf-8");

    let mut buf = Buffer::from_utf8(b"kept").unwrap();

    assert_eq!(buf.replace(&latin1).unwrap_err().to_string(), "not utf-8");
    assert_eq!(buf.text().to_string(), "kept");
}

#[test]
fn a_nul_byte_and_a_byte_order_mark_are_text_like_any_other() {
    let buf = Buffer::from_utf8("\u{feff}a\0b".as_bytes()).unwrap();

    assert_eq!(buf.text().to_string(), "\u{feff}a\0b");
    assert_eq!(buf.text().len(), 6);
}

#[test]
fn every_buffer_gets_its_own_id() {
    assert_ne!(Buffer::new().id, Buffer::new().id);
}
