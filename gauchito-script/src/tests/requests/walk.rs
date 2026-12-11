use super::*;

#[test]
fn walk_answers_the_paths_under_a_folder() {
    run(async {
        let dir = scratch_dir("walk");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub/a.txt"), "").unwrap();
        std::fs::write(dir.join(".hidden"), "").unwrap();
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        boot(
            &rt,
            "return function()
                 local paths = coroutine.yield({ 'walk', gauchito.argv[1], skip_hidden = true, exclude = { 'out' } })
                 seen = table.concat(paths, ' ')
                 local none, err = coroutine.yield({ 'walk', gauchito.argv[1] .. '/nope' })
                 seen = seen .. '|' .. tostring(none) .. ' ' .. err
             end",
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "sub/ sub/a.txt|nil missing");
    })
}

#[test]
fn walk_sends_what_it_finds_into_a_channel_and_answers_when_it_is_done() {
    run(async {
        let dir = scratch_dir("walk-into");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub/a.txt"), "").unwrap();
        std::fs::write(dir.join("b.txt"), "").unwrap();
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        boot(
            &rt,
            "return function()
                 local found = gauchito.channel()
                 coroutine.yield(coroutine.create(function()
                     done = coroutine.yield({ 'walk', gauchito.argv[1], into = found })
                     coroutine.yield({ 'close', found })
                 end))
                 local all = {}
                 while true do
                     local paths = coroutine.yield({ 'recv', found })
                     if not paths then break end
                     for _, path in ipairs(paths) do all[#all + 1] = path end
                 end
                 seen = table.concat(all, ' ') .. ' ' .. tostring(done)
                 local closed = gauchito.channel()
                 coroutine.yield({ 'close', closed })
                 seen = seen .. ' ' .. tostring(coroutine.yield({ 'walk', gauchito.argv[1], into = closed }))
                 local none, err = coroutine.yield({ 'walk', gauchito.argv[1] .. '/nope', into = gauchito.channel() })
                 seen = seen .. ' ' .. tostring(none) .. ' ' .. err
             end",
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "b.txt sub/ sub/a.txt true true nil missing");
    })
}

#[test]
fn walk_into_something_that_is_not_a_channel_is_an_error() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, "return function() coroutine.yield({ 'walk', '.', into = gauchito.stdio }) end").unwrap();
        settle(&rt).await;
        assert!(rt.error().unwrap().contains("walk: into takes a channel"), "{:?}", rt.error());
    })
}
