use super::*;

#[test]
fn os_is_the_clock_and_nothing_else() {
    let (rt, _keys) = runtime(vec![]);
    assert!(eval::<bool>(&rt, "return os.time() > 0 and os.clock() >= 0"));
    assert_eq!(eval::<String>(&rt, "return os.date('!%Y', 0)"), "1970");
}
