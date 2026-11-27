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
