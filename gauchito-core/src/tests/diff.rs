use ropey::Rope;

use crate::buffer::{Buffer, is_batch};
use crate::diff::splices;

fn applied(old: &str, new: &str) -> String {
    let batch = splices(old, new);
    assert!(is_batch(&batch), "{batch:?}");
    let mut buf = Buffer::new();
    buf.text = Rope::from_str(old);
    buf.apply(&batch, None, &[]);
    buf.text.to_string()
}

#[test]
fn the_splices_turn_the_old_text_into_the_new_one() {
    let cases = [
        ("", "hola\n"),
        ("hola\n", ""),
        ("uno\ndos\ntres\n", "uno\nDOS\ntres\ncuatro\n"),
        ("uno\r\ndos\r\n", "uno\r\nsigue\r\ndos\r\n"),
        ("añb\nüé\n", "añxb\né\n"),
        ("same\n", "same\n"),
    ];
    for (old, new) in cases {
        assert_eq!(applied(old, new), new, "{old:?} -> {new:?}");
    }
}

#[test]
fn an_unchanged_text_needs_no_splices() {
    assert!(splices("a\nb\n", "a\nb\n").is_empty());
}

#[test]
fn a_change_inside_a_line_touches_only_the_chars_that_changed() {
    let s = splices("hello world\n", "hello there\n");
    assert!(s.iter().all(|s| s.p() >= "hello ".len()), "{s:?}");
}
