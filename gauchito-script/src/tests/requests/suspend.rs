use super::*;

#[test]
fn suspend_hands_the_screen_over_and_goes_on_after() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(&rt, "return function() coroutine.yield({ 'suspend' }) seen = 'back' end");
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(drawn.borrow()[0].symbols, "suspended");
        assert_eq!(eval::<String>(&rt, "return seen"), "back");
    })
}
