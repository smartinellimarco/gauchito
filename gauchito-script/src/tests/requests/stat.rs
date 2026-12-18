use super::*;

#[test]
fn stat_answers_the_stamp_now_or_false_without_waiting() {
    run(async {
        let dir = scratch_dir("stat");
        let path = dir.join("here.txt");
        std::fs::write(&path, "here\n").unwrap();
        let (rt, _keys) = runtime(vec![path.display().to_string(), dir.join("gone.txt").display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local _, stamp = coroutine.yield({ 'read', gauchito.argv[1] })
                    same = coroutine.yield({ 'stat', gauchito.argv[1] }) == stamp
                    gone = coroutine.yield({ 'stat', gauchito.argv[2] })
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert!(eval::<bool>(&rt, "return same"));
        assert!(eval::<bool>(&rt, "return gone == false"));
    })
}

#[test]
fn a_stamp_crosses_as_text_and_a_write_expects_it() {
    run(async {
        let dir = scratch_dir("stamp-text");
        let path = dir.join("here.txt");
        std::fs::write(&path, "here\n").unwrap();
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local _, stamp = coroutine.yield({ 'read', path })
                    local back = gauchito.stamp(tostring(stamp))
                    same = back == stamp
                    written = coroutine.yield({ 'write', path, 'more', expected = back })
                    old, why = coroutine.yield({ 'write', path, 'again', expected = back })
                    none, err = gauchito.stamp('hola')
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert!(eval::<bool>(&rt, "return same and written ~= nil"));
        assert!(eval::<bool>(&rt, "return old == nil and why == 'changed on disk'"));
        assert!(eval::<bool>(&rt, "return none == nil and err == 'not a stamp'"));
    })
}
