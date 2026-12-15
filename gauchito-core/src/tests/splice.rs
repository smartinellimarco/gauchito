use crate::splice::Splice;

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
