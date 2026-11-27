use crate::splice::{Author, Gravity, Splice, phi};
use ropey::Rope;

const L: Gravity = Gravity::Left;
const R: Gravity = Gravity::Right;

fn buf(s: &str) -> Rope {
    Rope::from_str(s)
}

#[test]
fn apply_pure_insert() {
    let mut b = buf("hello");
    let inv = Splice::new(2, 2, "XY".into()).apply(&mut b);

    assert_eq!(b.to_string(), "heXYllo");
    assert_eq!(inv, Splice::new(2, 4, "".into()));
}

#[test]
fn apply_pure_delete() {
    let mut b = buf("hello");
    let inv = Splice::new(1, 4, "".into()).apply(&mut b);

    assert_eq!(b.to_string(), "ho");
    assert_eq!(inv, Splice::new(1, 1, "ell".into()));
}

#[test]
fn apply_replace() {
    let mut b = buf("hello");
    let inv = Splice::new(1, 4, "XYZ".into()).apply(&mut b);

    assert_eq!(b.to_string(), "hXYZo");
    assert_eq!(inv, Splice::new(1, 4, "ell".into()));
}

#[test]
fn invert_roundtrips_insert() {
    let mut b = buf("hello");
    let inv = Splice::new(2, 2, "XY".into()).apply(&mut b);

    inv.apply(&mut b);
    assert_eq!(b.to_string(), "hello");
}

#[test]
fn invert_roundtrips_delete() {
    let mut b = buf("hello");
    let inv = Splice::new(1, 4, "".into()).apply(&mut b);

    inv.apply(&mut b);
    assert_eq!(b.to_string(), "hello");
}

#[test]
fn invert_roundtrips_replace() {
    let mut b = buf("hello");
    let inv = Splice::new(1, 4, "WORLD".into()).apply(&mut b);

    inv.apply(&mut b);
    assert_eq!(b.to_string(), "hello");
}

#[test]
fn phi_pure_insert_right_gravity() {
    let m = Splice::new(5, 5, "XY".into());

    assert_eq!(phi(&m, None, 3, R), 3);
    assert_eq!(phi(&m, None, 5, R), 7);
    assert_eq!(phi(&m, None, 8, R), 10);
}

#[test]
fn phi_pure_delete_right_gravity() {
    let m = Splice::new(3, 7, "".into());

    assert_eq!(phi(&m, None, 2, R), 2);
    assert_eq!(phi(&m, None, 3, R), 3);
    assert_eq!(phi(&m, None, 5, R), 3);
    assert_eq!(phi(&m, None, 7, R), 3);
    assert_eq!(phi(&m, None, 9, R), 5);
}

#[test]
fn phi_replace_shrinks_right_gravity() {
    let m = Splice::new(3, 7, "AB".into());

    assert_eq!(phi(&m, None, 2, R), 2);
    assert_eq!(phi(&m, None, 3, R), 5);
    assert_eq!(phi(&m, None, 5, R), 5);
    assert_eq!(phi(&m, None, 7, R), 5);
    assert_eq!(phi(&m, None, 9, R), 7);
}

#[test]
fn phi_replace_grows_right_gravity() {
    let m = Splice::new(3, 5, "ABCD".into());

    assert_eq!(phi(&m, None, 2, R), 2);
    assert_eq!(phi(&m, None, 3, R), 7);
    assert_eq!(phi(&m, None, 4, R), 7);
    assert_eq!(phi(&m, None, 5, R), 7);
    assert_eq!(phi(&m, None, 8, R), 10);
}

#[test]
fn phi_pure_insert_left_gravity_stays() {
    let m = Splice::new(5, 5, "XY".into());

    assert_eq!(
        phi(&m, None, 5, L),
        5,
        "insert at pin → left gravity keeps pin in place"
    );
    assert_eq!(
        phi(&m, None, 8, L),
        10,
        "outside range: gravity-independent"
    );
}

#[test]
fn phi_replace_left_gravity_collapses_left() {
    let m = Splice::new(3, 7, "AB".into());

    assert_eq!(phi(&m, None, 3, L), 3);
    assert_eq!(phi(&m, None, 5, L), 3);
    assert_eq!(phi(&m, None, 7, L), 3);
}

#[test]
fn identity() {
    assert!(Splice::new(3, 3, "".into()).is_identity());
    assert!(!Splice::new(3, 3, "x".into()).is_identity());
    assert!(!Splice::new(3, 4, "".into()).is_identity());
}

#[test]
#[should_panic]
fn new_rejects_q_less_than_p() {
    let _ = Splice::new(5, 3, "".into());
}

#[test]
fn phi_author_gravity_follows_its_own_author() {
    let me = Author::next();
    let m = Splice::new(5, 5, "XY".into());

    assert_eq!(phi(&m, Some(me), 5, Gravity::Author(me)), 7);
}

#[test]
fn phi_author_gravity_stays_on_anyone_elses_insert() {
    let me = Author::next();
    let m = Splice::new(5, 5, "XY".into());

    assert_eq!(phi(&m, Some(Author::next()), 5, Gravity::Author(me)), 5);
    assert_eq!(phi(&m, None, 5, Gravity::Author(me)), 5);
    assert_eq!(phi(&m, None, 8, Gravity::Author(me)), 10);
}

#[test]
fn apply_counts_bytes_and_inverse_restores_multibyte_text() {
    let mut b = buf("añb");
    let inverse = Splice::new(1, 3, "üé".into()).apply(&mut b);

    assert_eq!(b.to_string(), "aüéb");
    assert_eq!(inverse, Splice::new(1, 5, "ñ".into()));
    inverse.apply(&mut b);
    assert_eq!(b.to_string(), "añb");
}

#[test]
fn phi_shifts_by_byte_length() {
    let m = Splice::new(0, 0, "ñ".into());

    assert_eq!(phi(&m, None, 3, R), 5);
}
