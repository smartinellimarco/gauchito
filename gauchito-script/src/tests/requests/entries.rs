use super::*;

#[test]
fn folders_and_files_are_made_moved_copied_and_removed_by_requests() {
    run(async {
        let dir = scratch_dir("entries-all");
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local dir = gauchito.argv[1]
                    local answers = {}
                    local function ask(request)
                        local ok, err = coroutine.yield(request)
                        table.insert(answers, tostring(ok or err))
                    end

                    ask({ 'mkdir', dir .. '/a/b', parents = true })
                    ask({ 'mkdir', dir .. '/a' })
                    coroutine.yield({ 'write', dir .. '/a/b/f.txt', 'f', expected = false })
                    ask({ 'copy', dir .. '/a', dir .. '/c' })
                    ask({ 'rename', dir .. '/c/b/f.txt', dir .. '/a/b/f.txt' })
                    ask({ 'rename', dir .. '/c/b/f.txt', dir .. '/d/g.txt', parents = true })
                    ask({ 'rename', dir .. '/a', dir .. '/a/inner' })
                    ask({ 'remove', dir .. '/a' })
                    ask({ 'remove', dir .. '/a' })
                    seen = table.concat(answers, '|')
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "true|exists|true|exists|true|inside itself|true|missing");
        assert_eq!(std::fs::read_to_string(dir.join("d/g.txt")).unwrap(), "f");
        assert!(dir.join("c/b").is_dir());
        assert!(!dir.join("a").exists());
    })
}

#[test]
fn a_rename_of_a_symlink_moves_the_link_and_leaves_its_target() {
    run(async {
        let dir = scratch_dir("entries-link");
        std::fs::write(dir.join("target.txt"), "t").unwrap();
        std::os::unix::fs::symlink(dir.join("target.txt"), dir.join("link")).unwrap();
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local dir = gauchito.argv[1]
                    seen = tostring(coroutine.yield({ 'rename', dir .. '/link', dir .. '/moved' }))
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "true");
        assert_eq!(std::fs::read_link(dir.join("moved")).unwrap(), dir.join("target.txt"));
        assert_eq!(std::fs::read_to_string(dir.join("target.txt")).unwrap(), "t");
    })
}
