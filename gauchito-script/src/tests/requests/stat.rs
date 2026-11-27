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
fn stat_never_sees_a_write_halfway() {
    run(async {
        let dir = scratch_dir("stat-during-write");
        let path = dir.join("big.txt");
        std::fs::write(&path, "a line of text\n".repeat(300_000)).unwrap();
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local bytes, stamp = coroutine.yield({ 'read', path })
                    before = stamp
                    coroutine.yield(coroutine.create(function()
                        coroutine.yield({ 'sleep', 1 })
                        seen = coroutine.yield({ 'stat', path })
                    end))
                    written = coroutine.yield({ 'write', path, 'x' .. bytes, expected = stamp })
                    while seen == nil do coroutine.yield({ 'sleep', 10 }) end
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert!(eval::<bool>(&rt, "return seen == written or seen == before"));
    })
}
