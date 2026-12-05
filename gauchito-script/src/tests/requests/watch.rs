use super::*;

fn watched(dir: &std::path::Path, source: &str) -> String {
    run(async {
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        boot(&rt, &format!("return function() local dir = gauchito.argv[1] {source} end")).unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        eval::<String>(&rt, "return seen")
    })
}

const UNTIL_SEEN: &str = "
    local function until_seen(w, name)
        local seen = {}
        while true do
            for _, change in ipairs(coroutine.yield({ 'recv', w })) do
                local base = change.path:match('[^/]+$')
                table.insert(seen, base .. ':' .. change.kind)
                if base == name then return seen end
            end
        end
    end
";

#[test]
fn watch_answers_what_changed_under_a_folder_and_its_subfolders() {
    let dir = scratch_dir("watch-tree");
    std::fs::create_dir_all(dir.join("sub")).unwrap();

    let seen = watched(
        &dir,
        &format!(
            "{UNTIL_SEEN}
             local w = coroutine.yield({{ 'watch', dir }})
             coroutine.yield({{ 'write', dir .. '/sub/a.txt', 'hola', expected = false }})
             seen = table.concat(until_seen(w, 'a.txt'), ' ')"
        ),
    );

    assert!(seen.ends_with("a.txt:created") || seen.ends_with("a.txt:changed"), "{seen}");
}

#[test]
fn a_rename_is_the_old_name_removed_and_the_new_one_created() {
    let dir = scratch_dir("watch-rename");
    std::fs::write(dir.join("old.txt"), "x").unwrap();

    let seen = watched(
        &dir,
        &format!(
            "{UNTIL_SEEN}
             local w = coroutine.yield({{ 'watch', dir }})
             coroutine.yield({{ 'rename', dir .. '/old.txt', dir .. '/new.txt' }})
             local all = until_seen(w, 'new.txt')
             if not table.concat(all, ' '):find('old.txt:removed') then all = until_seen(w, 'old.txt') end
             seen = table.concat(all, ' ')"
        ),
    );

    assert!(seen.contains("old.txt:removed"), "{seen}");
    assert!(seen.contains("new.txt:created"), "{seen}");
}

#[test]
fn exclude_leaves_out_what_is_under_a_name() {
    let dir = scratch_dir("watch-exclude");
    std::fs::create_dir_all(dir.join("target")).unwrap();

    let seen = watched(
        &dir,
        &format!(
            "{UNTIL_SEEN}
             local w = coroutine.yield({{ 'watch', dir, exclude = {{ 'target' }} }})
             coroutine.yield({{ 'write', dir .. '/target/build.txt', 'x', expected = false }})
             coroutine.yield({{ 'write', dir .. '/a.txt', 'x', expected = false }})
             seen = table.concat(until_seen(w, 'a.txt'), ' ')"
        ),
    );

    assert!(!seen.contains("build.txt"), "{seen}");
}

#[test]
fn after_close_a_waiting_recv_is_nil_once_what_came_before_is_read() {
    let dir = scratch_dir("watch-close");

    let seen = watched(
        &dir,
        "local w = coroutine.yield({ 'watch', dir })
         coroutine.yield(coroutine.create(function()
             coroutine.yield({ 'sleep', 10 })
             coroutine.yield({ 'close', w })
         end))
         while coroutine.yield({ 'recv', w }) do end
         seen = 'nil'",
    );

    assert_eq!(seen, "nil");
}

#[test]
fn watching_a_missing_folder_or_a_file_is_nil_and_why() {
    let dir = scratch_dir("watch-missing");
    std::fs::write(dir.join("file.txt"), "x").unwrap();

    let seen = watched(
        &dir,
        "local _, missing = coroutine.yield({ 'watch', dir .. '/nope' })
         local _, file = coroutine.yield({ 'watch', dir .. '/file.txt' })
         seen = missing .. '|' .. file",
    );

    assert_eq!(seen, "missing|is not a folder");
}
