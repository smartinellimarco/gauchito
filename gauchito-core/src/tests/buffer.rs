use ropey::Rope;

use crate::buffer::{Buffer, is_batch};
use crate::marks::{MarkId, Marks, Namespace, Spec};
use crate::splice::{Edit, Gravity, Splice};

impl Buffer {
    pub(crate) fn check(&self) {
        let out = self.undo.out_at(&self.log, self.log.version());

        assert_eq!(self.undo.out(), &out, "what is out now is the rule read at the latest version");
        self.fragments.check(self.undo.out());
    }
}

fn place_of(marks: &Marks<()>, buf: &Buffer, ns: &Namespace, pin: MarkId) -> usize {
    marks.marks(buf, ns, &[pin]).unwrap()[0].from
}

fn pin(marks: &mut Marks<()>, buf: &Buffer, ns: &Namespace, at: usize, gravity: Gravity) -> MarkId {
    marks.mark(buf, ns, vec![Spec { from: at, to: at, gravity: (gravity, gravity), data: None }])[0]
}

#[test]
fn apply_edits_the_text_moves_the_pins_and_the_version() {
    let mut buf = Buffer::from_rope(Rope::from_str("hello"));
    let ns = Namespace::new();
    let mut marks = Marks::default();
    let pin = pin(&mut marks, &buf, &ns, 4, Gravity::Right);

    buf.apply(&[Splice::new(1, 1, "XY".into())]);

    assert_eq!(buf.text().to_string(), "hXYello");
    assert_eq!(place_of(&marks, &buf, &ns, pin), 6);
    assert_eq!(buf.version(), 2);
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
    let mut marks = Marks::default();
    let on_tres = pin(&mut marks, &buf, &ns, 8, Gravity::Left);
    let on_uno = pin(&mut marks, &buf, &ns, 1, Gravity::Left);

    buf.replace(b"cero\nuno\ndos\ntres\n").unwrap();

    assert_eq!(buf.text().to_string(), "cero\nuno\ndos\ntres\n");
    assert_eq!(place_of(&marks, &buf, &ns, on_uno), 6);
    assert_eq!(place_of(&marks, &buf, &ns, on_tres), 13);
    assert_eq!(buf.version(), 2);
}

#[test]
fn replace_with_the_same_text_changes_nothing() {
    let mut buf = Buffer::from_utf8(b"igual\n").unwrap();

    buf.replace(b"igual\n").unwrap();
    assert_eq!(buf.version(), 1);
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
fn every_buffer_is_a_replica_of_its_own() {
    assert_ne!(Buffer::new().replica(), Buffer::new().replica());
}

#[test]
fn a_text_put_in_where_a_cut_starts_stays_before_what_the_cut_took() {
    let mut buf = Buffer::from_rope(Rope::from_str("abcdef"));
    let (both, _) = buf.apply(&[Splice::new(2, 2, "X".into()), Splice::new(2, 4, String::new())]).unwrap();

    assert_eq!(buf.text().to_string(), "abXef");

    buf.apply(&[Splice::new(2, 2, "Y".into())]);
    buf.undo(&[both]);

    assert_eq!(buf.text().to_string(), "abYcdef");
}

#[test]
fn a_cut_that_comes_back_inside_a_later_one_lands_after_the_text_put_in_before_it() {
    let mut buf = Buffer::from_rope(Rope::from_str("abcXd"));
    let (cut, _) = buf.apply(&[Splice::new(3, 4, String::new())]).unwrap();

    buf.apply(&[Splice::new(0, 2, "J".into()), Splice::new(2, 4, String::new())]);
    assert_eq!(buf.text().to_string(), "J");

    buf.undo(&[cut]);
    assert_eq!(buf.text().to_string(), "JX");
}

#[test]
fn a_position_on_a_removed_byte_sits_at_the_start_of_what_replaced_it() {
    let mut buf = Buffer::from_rope(Rope::from_str("hola"));
    let ns = Namespace::new();
    let mut marks = Marks::default();
    let left = pin(&mut marks, &buf, &ns, 3, Gravity::Left);
    let right = pin(&mut marks, &buf, &ns, 3, Gravity::Right);

    buf.apply(&[Splice::new(0, 2, "X".into()), Splice::new(2, 4, "Y".into())]);

    assert_eq!(buf.text().to_string(), "XY");
    assert_eq!((place_of(&marks, &buf, &ns, left), place_of(&marks, &buf, &ns, right)), (1, 1));
}

#[test]
fn a_position_on_a_removed_byte_stays_after_a_text_put_in_where_the_cut_starts() {
    let mut buf = Buffer::from_rope(Rope::from_str("hola"));
    let ns = Namespace::new();
    let mut marks = Marks::default();
    let left = pin(&mut marks, &buf, &ns, 3, Gravity::Left);
    let right = pin(&mut marks, &buf, &ns, 3, Gravity::Right);

    buf.apply(&[Splice::new(2, 2, "X".into()), Splice::new(2, 4, String::new())]);

    assert_eq!(buf.text().to_string(), "hoX");
    assert_eq!((place_of(&marks, &buf, &ns, left), place_of(&marks, &buf, &ns, right)), (3, 3));
}

#[test]
fn a_batch_that_changes_nothing_makes_no_version_and_no_op() {
    let mut buf = Buffer::from_rope(Rope::from_str("abc"));
    let ops = buf.ops("").unwrap();

    assert_eq!(buf.apply(&[Splice::new(1, 1, String::new()), Splice::new(3, 3, String::new())]), None);
    assert_eq!(buf.version(), 1);
    assert_eq!(buf.ops("").unwrap(), ops);

    let (version, edits) = buf.apply(&[Splice::new(1, 1, String::new()), Splice::new(3, 3, "d".into())]).unwrap();

    assert_eq!(version, 2);
    assert_eq!(edits, vec![Edit { from: 3, removed: String::new(), new_to: 4 }]);
}
