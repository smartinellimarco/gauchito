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

#[test]
fn realpath_answers_one_name_for_every_path_to_a_file() {
    run(async {
        let dir = scratch_dir("realpath");
        let real = std::fs::canonicalize(&dir).unwrap();
        std::fs::write(dir.join("here.txt"), "here\n").unwrap();
        std::fs::create_dir(dir.join("sub")).unwrap();
        std::os::unix::fs::symlink(dir.join("here.txt"), dir.join("link.txt")).unwrap();
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local dir = gauchito.argv[1]
                    names = {
                        coroutine.yield({ 'realpath', dir .. '/link.txt' }),
                        coroutine.yield({ 'realpath', dir .. '/./sub/../here.txt' }),
                        coroutine.yield({ 'realpath', dir .. '/new/one.txt' }),
                    }
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        let here = real.join("here.txt").display().to_string();
        let new = real.join("new/one.txt").display().to_string();
        assert_eq!(eval::<Vec<String>>(&rt, "return names"), vec![here.clone(), here, new]);
    })
}
