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
    local function until_seen(w, wanted)
        local seen = {}
        while true do
            for _, change in ipairs(coroutine.yield({ 'recv', w })) do
                local entry = change.path .. ':' .. change.kind
                table.insert(seen, entry)
                if change.path == wanted or entry == wanted then return seen end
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
             seen = table.concat(until_seen(w, 'sub/a.txt'), ' ')"
        ),
    );

    assert!(seen.ends_with("sub/a.txt:created") || seen.ends_with("sub/a.txt:changed"), "{seen}");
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
         coroutine.yield({ 'start', function()
             coroutine.yield({ 'sleep', 10 })
             coroutine.yield({ 'close', w })
         end })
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

#[test]
fn watch_names_a_change_by_its_path_from_the_folder_asked() {
    let dir = scratch_dir("watch-names");

    let seen = watched(
        &dir,
        &format!(
            "{UNTIL_SEEN}
             local w = coroutine.yield({{ 'watch', dir }})
             coroutine.yield({{ 'mkdir', dir .. '/sub' }})
             coroutine.yield({{ 'write', dir .. '/sub/a.txt', 'hola', expected = false }})
             local made = until_seen(w, 'sub/a.txt')
             coroutine.yield({{ 'remove', dir .. '/sub' }})
             local gone = until_seen(w, 'sub:removed')
             seen = table.concat(made, ' ') .. ' | ' .. table.concat(gone, ' ')"
        ),
    );

    assert!(seen.contains("sub/:created"), "{seen}");
    assert!(seen.contains("sub:removed"), "{seen}");
    assert!(!seen.contains("sub/:removed"), "{seen}");
    assert!(!seen.contains(&dir.display().to_string()), "{seen}");
}

#[test]
fn watch_takes_the_options_of_walk() {
    let dir = scratch_dir("watch-options");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join(".gitignore"), "*.log\n").unwrap();
    std::fs::create_dir(dir.join("x")).unwrap();

    let seen = watched(
        &dir,
        &format!(
            "{UNTIL_SEEN}
             local w = coroutine.yield({{ 'watch', dir, depth = 2, ignore = true, skip_hidden = true, exclude = {{ 'target' }} }})
             for _, path in ipairs({{ 'a.log', '.hidden', 'x/y/deep.txt', 'target/t.txt', 'b.txt' }}) do
                 coroutine.yield({{ 'write', dir .. '/' .. path, 'x', expected = false, parents = true }})
             end
             seen = table.concat(until_seen(w, 'b.txt'), ' ')"
        ),
    );

    assert!(seen.contains("x/y/:created"), "{seen}");

    for left_out in ["a.log", ".hidden", "deep.txt", "target"] {
        assert!(!seen.contains(left_out), "{left_out} in {seen}");
    }
}

#[test]
fn exclude_looks_only_below_the_folder_asked() {
    let dir = scratch_dir("watch-exclude-above");
    std::fs::create_dir_all(dir.join("target/proj")).unwrap();

    let seen = watched(
        &dir.join("target/proj"),
        &format!(
            "{UNTIL_SEEN}
             local w = coroutine.yield({{ 'watch', dir, exclude = {{ 'target' }} }})
             coroutine.yield({{ 'write', dir .. '/a.txt', 'x', expected = false }})
             seen = table.concat(until_seen(w, 'a.txt'), ' ')"
        ),
    );

    assert!(seen.contains("a.txt"), "{seen}");
}

#[test]
fn an_ignore_file_that_changes_is_read_again() {
    let dir = scratch_dir("watch-ignore-again");
    std::fs::create_dir_all(dir.join(".git")).unwrap();

    let seen = watched(
        &dir,
        &format!(
            "{UNTIL_SEEN}
             local w = coroutine.yield({{ 'watch', dir, ignore = true, exclude = {{ '.git' }} }})
             coroutine.yield({{ 'write', dir .. '/b.txt', 'x', expected = false }})
             local all = until_seen(w, 'b.txt')
             coroutine.yield({{ 'write', dir .. '/.gitignore', '*.log', expected = false }})
             for _, entry in ipairs(until_seen(w, '.gitignore')) do table.insert(all, entry) end
             coroutine.yield({{ 'write', dir .. '/a.log', 'x', expected = false }})
             coroutine.yield({{ 'write', dir .. '/c.txt', 'x', expected = false }})
             for _, entry in ipairs(until_seen(w, 'c.txt')) do table.insert(all, entry) end
             seen = table.concat(all, ' ')"
        ),
    );

    assert!(seen.contains("c.txt"), "{seen}");
    assert!(!seen.contains("a.log"), "{seen}");
}

#[test]
fn a_listing_with_its_changes_applied_is_a_new_listing() {
    let dir = scratch_dir("watch-listing");
    std::fs::create_dir_all(dir.join("old/deep")).unwrap();
    std::fs::write(dir.join("old/deep/a.txt"), "x").unwrap();
    std::fs::write(dir.join("gone.txt"), "x").unwrap();
    std::fs::write(dir.join("moved.txt"), "x").unwrap();
    std::fs::write(dir.join("kept.txt"), "x").unwrap();

    let seen = watched(
        &dir,
        &format!(
            "{UNTIL_SEEN}
             local function listing()
                 local set = {{}}
                 for _, path in ipairs(coroutine.yield({{ 'recv', coroutine.yield({{ 'walk', dir }}), all = true }})) do set[path] = true end
                 return set
             end
             local function text(set)
                 local paths = {{}}
                 for path in pairs(set) do table.insert(paths, path) end
                 table.sort(paths)
                 return table.concat(paths, ' ')
             end

             local w = assert(coroutine.yield({{ 'watch', dir }}))
             local list = listing()

             coroutine.yield({{ 'remove', dir .. '/gone.txt' }})
             coroutine.yield({{ 'rename', dir .. '/moved.txt', dir .. '/there.txt' }})
             coroutine.yield({{ 'rename', dir .. '/old', dir .. '/new' }})
             coroutine.yield({{ 'write', dir .. '/made/b.txt', 'x', expected = false, parents = true }})
             coroutine.yield({{ 'write', dir .. '/last.txt', 'x', expected = false }})

             local changes = until_seen(w, 'last.txt:created')
             for _, entry in ipairs(changes) do
                 local path, kind = entry:match('^(.*):(%a+)$')
                 if kind == 'created' then
                     list[path] = true
                     if path:sub(-1) == '/' then
                         local found, why = coroutine.yield({{ 'walk', dir .. '/' .. path }})
                         assert(found or why == 'missing', why)
                         for _, inside in ipairs(found and coroutine.yield({{ 'recv', found, all = true }}) or {{}}) do list[path .. inside] = true end
                     end
                 elseif kind == 'removed' then
                     for listed in pairs(list) do
                         if listed == path or listed:sub(1, #path + 1) == path .. '/' then list[listed] = nil end
                     end
                 end
             end

             seen = text(list) .. ' | ' .. text(listing()) .. ' | ' .. table.concat(changes, ' ')"
        ),
    );

    let parts: Vec<&str> = seen.split(" | ").collect();

    assert_eq!(parts[0], parts[1], "{}", parts[2]);
}
