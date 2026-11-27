use super::*;

#[test]
fn width_counts_the_cells_text_takes() {
    let (rt, _keys) = runtime(vec![]);
    assert_eq!(eval::<i64>(&rt, "return gauchito.width('añ日👍🏽e\\u{301}\\t')"), 7);
}
