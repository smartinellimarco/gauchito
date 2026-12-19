use std::os::unix::fs::PermissionsExt;

use super::*;

const WATCH: &str = r#"
        return function()
            local path = gauchito.argv[1]
            local _, stamp = coroutine.yield({ 'read', path })
            coroutine.yield({ 'input' })
            local now = coroutine.yield({ 'changed', path, since = stamp })
            seen = now == false and 'removed' or 'modified'
        end
    "#;

#[test]
fn changed_answers_once_the_file_is_written() {
    run(async {
        let dir = scratch_dir("changed");
        let path = dir.join("watched.txt");
        std::fs::write(&path, "before\n").unwrap();
        let (rt, keys) = runtime(vec![path.display().to_string()]);
        boot(&rt, WATCH).unwrap();
        keys.send(key('x')).unwrap();
        settle(&rt).await;
        assert!(!rt.done());

        std::fs::write(&path, "after, and longer\n").unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "modified");
    })
}

#[test]
fn changed_answers_false_once_the_file_is_gone() {
    run(async {
        let dir = scratch_dir("removed");
        let path = dir.join("doomed.txt");
        std::fs::write(&path, "bye\n").unwrap();
        let (rt, keys) = runtime(vec![path.display().to_string()]);
        boot(&rt, WATCH).unwrap();
        keys.send(key('x')).unwrap();
        settle(&rt).await;

        std::fs::remove_file(&path).unwrap();
        until_done(&rt).await;
        assert_eq!(eval::<String>(&rt, "return seen"), "removed");
    })
}

#[test]
fn changed_answers_once_a_folder_gains_an_entry() {
    run(async {
        let dir = scratch_dir("changed-folder");
        let folder = dir.join("watched");
        std::fs::create_dir(&folder).unwrap();
        let (rt, keys) = runtime(vec![folder.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local stamp = coroutine.yield({ 'stat', path })
                    coroutine.yield({ 'input' })
                    local now = coroutine.yield({ 'changed', path, since = stamp })
                    seen = now ~= stamp
                end
                "#,
        )
        .unwrap();
        keys.send(key('x')).unwrap();
        settle(&rt).await;
        assert!(!rt.done());

        std::fs::write(folder.join("new.txt"), "").unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert!(eval::<bool>(&rt, "return seen"));
    })
}

#[test]
fn changed_through_a_dangling_link_answers_once_the_file_it_names_appears() {
    run(async {
        let dir = scratch_dir("dangling");
        let here = dir.join("here");
        let there = dir.join("there");
        std::fs::create_dir(&here).unwrap();
        std::fs::create_dir(&there).unwrap();
        std::os::unix::fs::symlink(there.join("target.txt"), here.join("link.txt")).unwrap();
        let (rt, keys) = runtime(vec![here.join("link.txt").display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    coroutine.yield({ 'input' })
                    local now = coroutine.yield({ 'changed', gauchito.argv[1], since = false })
                    seen = now and 'appeared' or 'gone'
                end
                "#,
        )
        .unwrap();
        keys.send(key('x')).unwrap();
        settle(&rt).await;
        assert!(!rt.done());

        std::fs::write(there.join("target.txt"), "here\n").unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "appeared");
    })
}

#[test]
fn changed_answers_right_away_for_a_file_already_changed() {
    run(async {
        let dir = scratch_dir("changed-before");
        let path = dir.join("early.txt");
        std::fs::write(&path, "before\n").unwrap();
        let (rt, keys) = runtime(vec![path.display().to_string()]);
        boot(&rt, WATCH).unwrap();
        settle(&rt).await;
        std::fs::write(&path, "changed before anyone watched\n").unwrap();
        keys.send(key('x')).unwrap();
        until_done(&rt).await;
        assert_eq!(eval::<String>(&rt, "return seen"), "modified");
    })
}

#[test]
fn asking_since_the_last_answer_waits_for_the_next_change() {
    run(async {
        let dir = scratch_dir("once");
        let path = dir.join("watched.txt");
        std::fs::write(&path, "before\n").unwrap();
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                count = 0
                return function()
                    local path = gauchito.argv[1]
                    local _, since = coroutine.yield({ 'read', path })
                    coroutine.yield(coroutine.create(function()
                        while true do
                            since = coroutine.yield({ 'changed', path, since = since })
                            count = count + 1
                        end
                    end))
                    coroutine.yield({ 'input' })
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;

        replace_whole(&path, "after\n!");
        for _ in 0..50 {
            settle(&rt).await;
            if eval::<i64>(&rt, "return count") == 1 {
                break;
            }
        }
        settle(&rt).await;
        assert_eq!(eval::<i64>(&rt, "return count"), 1);

        replace_whole(&path, "and again, longer\n");
        for _ in 0..50 {
            settle(&rt).await;
            if eval::<i64>(&rt, "return count") == 2 {
                break;
            }
        }
        assert_eq!(eval::<i64>(&rt, "return count"), 2);
        assert_eq!(rt.error(), None);
    })
}

#[test]
fn a_write_right_after_its_own_is_reported() {
    run(async {
        let dir = scratch_dir("after-write");
        let path = dir.join("mine.txt");
        std::fs::write(&path, "mine\n").unwrap();
        let (rt, keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local written = coroutine.yield({ 'write', path, 'still mine\n', force = true })
                    coroutine.yield({ 'input' })
                    local now = coroutine.yield({ 'changed', path, since = written })
                    seen = tostring(now ~= written)
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        std::fs::write(&path, "theirs, written after\n").unwrap();
        keys.send(key('x')).unwrap();
        until_done(&rt).await;
        assert_eq!(eval::<String>(&rt, "return seen"), "true");
    })
}

#[test]
fn changed_never_sees_a_write_halfway() {
    run(async {
        let dir = scratch_dir("ask-during-write");
        let path = dir.join("big.txt");
        std::fs::write(&path, "a line of text\n".repeat(300_000)).unwrap();
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local bytes, stamp = coroutine.yield({ 'read', path })
                    coroutine.yield(coroutine.create(function()
                        coroutine.yield({ 'sleep', 1 })
                        seen = coroutine.yield({ 'changed', path, since = stamp })
                    end))
                    written = coroutine.yield({ 'write', path, 'x' .. bytes, expected = stamp })
                    while seen == nil do coroutine.yield({ 'sleep', 10 }) end
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert!(eval::<bool>(&rt, "return seen == written"));
    })
}

#[test]
fn a_write_answers_before_a_watcher_hears_of_it() {
    run(async {
        let dir = scratch_dir("answer-first");
        let path = dir.join("mine.txt");
        std::fs::write(&path, "mine\n").unwrap();
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    _, stamp = coroutine.yield({ 'read', path })
                    coroutine.yield(coroutine.create(function()
                        local now = coroutine.yield({ 'changed', path, since = stamp })
                        seen = tostring(now == stamp)
                    end))
                    stamp = coroutine.yield({ 'write', path, 'still mine\n', expected = stamp })
                    while not seen do coroutine.yield({ 'sleep', 10 }) end
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "true");
    })
}

#[test]
fn cancelling_a_wait_on_changed_stops_watching_its_folder() {
    run(async {
        let dir = scratch_dir("cancel-changed");
        let path = dir.join("watched.txt");
        std::fs::write(&path, "before\n").unwrap();
        let (rt, keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local _, stamp = coroutine.yield({ 'read', path })
                    local watcher = coroutine.create(function()
                        coroutine.yield({ 'changed', path, since = stamp })
                    end)
                    coroutine.yield(watcher)
                    coroutine.yield({ 'input' })
                    coroutine.yield({ 'cancel', watcher })
                    coroutine.yield({ 'input' })
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert_eq!(rt.host.files.watcher.borrow().as_ref().map(|watcher| watcher.watching()), Some(1));

        keys.send(key('x')).unwrap();
        settle(&rt).await;
        assert_eq!(rt.host.files.watcher.borrow().as_ref().map(|watcher| watcher.watching()), Some(0));
    })
}

#[test]
fn changed_waits_only_for_the_writes_in_its_folder() {
    run(async {
        let dir = std::fs::canonicalize(scratch_dir("changed-elsewhere")).unwrap();
        let path = dir.join("watched.txt");
        let elsewhere = [dir.join("elsewhere")];
        let here = [dir.clone()];
        std::fs::write(&path, "before\n").unwrap();
        let (rt, keys) = runtime(vec![path.display().to_string()]);
        boot(&rt, WATCH).unwrap();
        settle(&rt).await;

        rt.host.files.enter(&elsewhere);
        rt.host.files.enter(&here);
        std::fs::write(&path, "after, and longer\n").unwrap();
        keys.send(key('x')).unwrap();
        settle(&rt).await;
        assert!(!rt.done());

        rt.host.files.leave(&here);
        rt.host.files.recheck();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "modified");
    })
}

#[test]
fn changed_answers_the_systems_message_once_its_file_cant_be_looked_at() {
    run(async {
        let dir = scratch_dir("changed-closed");
        let path = dir.join("watched.txt");
        std::fs::write(&path, "before\n").unwrap();
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local stamp = coroutine.yield({ 'stat', path })
                    local now, err = coroutine.yield({ 'changed', path, since = stamp })
                    seen = tostring(now) .. ' ' .. tostring(err)
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert!(!rt.done());

        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
        rt.host.files.recheck();
        until_done(&rt).await;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "nil Permission denied (os error 13)");
    })
}

fn replace_whole(path: &Path, text: &str) {
    let aside = path.with_extension("new");

    std::fs::write(&aside, text).unwrap();
    std::fs::rename(&aside, path).unwrap();
}
