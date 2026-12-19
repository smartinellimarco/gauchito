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
                 local found = coroutine.yield({ 'walk', gauchito.argv[1], skip_hidden = true, exclude = { 'out' } })
                 local paths = coroutine.yield({ 'recv', found, all = true })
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
fn a_walk_is_read_in_lists_and_then_nil() {
    let seen = answered(
        "local found, all = coroutine.yield({ 'walk', gauchito.argv[1] }), {}
         while true do
             local paths = coroutine.yield({ 'recv', found })
             if not paths then break end
             assert(#paths > 0)
             for _, path in ipairs(paths) do all[#all + 1] = path end
         end
         local rest = coroutine.yield({ 'recv', found, all = true })
         seen = table.concat(all, ' ') .. ' ' .. #rest",
    );

    assert_eq!(seen, "a.txt 0");
}

#[test]
fn a_closed_walk_gives_what_it_found_and_ends() {
    let seen = answered(
        "local found = coroutine.yield({ 'walk', gauchito.argv[1] })
         coroutine.yield({ 'close', found })
         coroutine.yield({ 'recv', found, all = true })
         seen = tostring(coroutine.yield({ 'recv', found }))",
    );

    assert_eq!(seen, "nil");
}

#[test]
fn a_port_is_let_go_when_the_block_that_holds_it_ends() {
    run(async {
        let (rt, _keys) = runtime(vec![]);

        boot(
            &rt,
            "return function()
                 local kept
                 do
                     local found <close> = coroutine.yield({ 'walk', '.' })
                     kept = found
                 end
                 coroutine.yield({ 'recv', kept })
             end",
        )
        .unwrap();
        until_done(&rt).await;
        assert!(rt.error().unwrap().contains("recv: the block that held it ended"), "{:?}", rt.error());
    })
}
