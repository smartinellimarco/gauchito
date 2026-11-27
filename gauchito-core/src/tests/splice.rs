use crate::splice::Splice;
use ropey::Rope;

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
fn apply_counts_bytes_and_inverse_restores_multibyte_text() {
    let mut b = buf("añb");
    let inverse = Splice::new(1, 3, "üé".into()).apply(&mut b);

    assert_eq!(b.to_string(), "aüéb");
    assert_eq!(inverse, Splice::new(1, 5, "ñ".into()));
    inverse.apply(&mut b);
    assert_eq!(b.to_string(), "añb");
}
