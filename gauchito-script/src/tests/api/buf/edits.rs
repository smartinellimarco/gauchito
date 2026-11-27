use super::*;

#[test]
fn a_batch_speaks_about_the_text_before_it_in_any_order() {
    let (rt, _keys) = runtime(vec![]);
    let text = eval::<String>(
        &rt,
        r#"
            buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, 'hola mundo') })
            buf:apply({ gauchito.splice.new(2, 2, '!'), gauchito.splice.new(7, 7, '?') })
            return buf:slice(0, buf:len())
            "#,
    );
    assert_eq!(text, "ho!la mu?ndo");
}

#[test]
fn a_batch_that_overlaps_is_a_lua_error_and_changes_nothing() {
    let (rt, _keys) = runtime(vec![]);
    let message = eval::<String>(
        &rt,
        r#"
            buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, 'abc') })
            local ok, err = pcall(function()
                buf:apply({ gauchito.splice.new(0, 2, 'x'), gauchito.splice.new(1, 3, 'y') })
            end)
            return tostring(err)
            "#,
    );
    assert!(message.contains("overlap"), "{message}");
    assert_eq!(eval::<String>(&rt, "return buf:slice(0, 9)"), "abc");
}

#[test]
fn the_version_only_compares_and_moves_once_per_batch() {
    let (rt, _keys) = runtime(vec![]);
    let same = eval::<bool>(
        &rt,
        r#"
            buf = gauchito.buf.new()
            before = buf.version
            return before == buf.version
            "#,
    );
    assert!(same);
    let moved = eval::<bool>(
        &rt,
        r#"
            buf:apply({ gauchito.splice.new(0, 0, 'a'), gauchito.splice.new(0, 0, 'b') })
            return before ~= buf.version
            "#,
    );
    assert!(moved);
    let arithmetic = "return pcall(function() return buf.version + 1 end)";
    assert!(!eval::<bool>(&rt, arithmetic));
}

#[test]
fn apply_answers_the_version_and_nothing_for_an_empty_batch() {
    let (rt, _keys) = runtime(vec![]);
    assert!(eval::<bool>(
        &rt,
        r#"
            buf = gauchito.buf.new('hola')
            local v = buf:apply({ gauchito.splice.new(0, 0, 'x') })
            return v == buf.version and buf:apply({}) == nil
            "#,
    ));
}

#[test]
fn a_reload_through_replace_keeps_the_cursor_on_its_text() {
    run(async {
        let dir = scratch_dir("reload");
        let path = dir.join("moving.txt");
        std::fs::write(&path, "uno\ndos\n").unwrap();
        let (rt, keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local buf = gauchito.buf.new((coroutine.yield({ 'read', path })))
                    local sel = gauchito.selection.new(buf)
                    sel:set({ { anchor = 5, head = 5 } })
                    coroutine.yield({ 'input' })
                    local ok = buf:replace((coroutine.yield({ 'read', path })))
                    seen = tostring(ok) .. '|' .. buf:slice(0, buf:len()) .. '|'
                        .. sel.ranges[sel.primary].head
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        std::fs::write(&path, "cero\nuno\ndos\n").unwrap();
        keys.send(key('x')).unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "true|cero\nuno\ndos\n|10");
    })
}

#[test]
fn an_undo_brings_back_the_text_and_the_marks_it_cut() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            buf = gauchito.buf.new('hola mundo')
            local sel = gauchito.selection.new(buf)
            local ns = gauchito.ns()
            local id = buf:mark(ns, { { from = 5, to = 10 } })[1]
            local v = buf:apply({ gauchito.splice.new(4, 10, '') }, sel)
            local cut = buf:marks(ns, { id })[1]
            local back = buf:undo({ v }, sel)
            local m = buf:marks(ns, { id })[1]
            local redo = buf:undo({ back }, sel)
            return table.concat({ cut.from, cut.to, buf:slice(0, buf:len()), m.from, m.to, tostring(redo ~= nil) }, '|')
            "#,
    );
    assert_eq!(seen, "4|4|hola|5|10|true");
}

#[test]
fn an_undo_leaves_what_someone_else_typed() {
    let (rt, _keys) = runtime(vec![]);
    let text = eval::<String>(
        &rt,
        r#"
            buf = gauchito.buf.new('hola mundo')
            local mine, theirs = gauchito.selection.new(buf), gauchito.selection.new(buf)
            local v = buf:apply({ gauchito.splice.new(5, 5, 'XX') }, mine)
            buf:apply({ gauchito.splice.new(6, 6, '!') }, theirs)
            buf:undo({ v }, mine)
            return buf:slice(0, buf:len())
            "#,
    );
    assert_eq!(text, "hola !mundo");
}

#[test]
fn a_reload_is_a_batch_an_undo_can_take_back() {
    let (rt, _keys) = runtime(vec![]);
    let text = eval::<String>(
        &rt,
        r#"
            buf = gauchito.buf.new('uno\n')
            buf:replace('uno\ndos\n')
            buf:undo({ buf.version })
            return buf:slice(0, buf:len())
            "#,
    );
    assert_eq!(text, "uno\n");
}

#[test]
fn map_follows_a_position_to_now() {
    let (rt, _keys) = runtime(vec![]);
    let at = eval::<String>(
        &rt,
        r#"
            buf = gauchito.buf.new('hola mundo')
            local v = buf.version
            buf:apply({ gauchito.splice.new(0, 0, 'ay ') })
            return buf:map(0, v, 'left') .. '|' .. buf:map(0, v, 'right') .. '|' .. buf:map(5, v, 'left')
            "#,
    );
    assert_eq!(at, "0|3|8");
}

#[test]
fn a_version_of_another_buffer_is_refused() {
    let (rt, _keys) = runtime(vec![]);
    let e = error(
        &rt,
        r#"
            local a, b = gauchito.buf.new('hola'), gauchito.buf.new('chau')
            local v = a:apply({ gauchito.splice.new(0, 0, 'x') })
            b:undo({ v })
            "#,
    );
    assert!(e.contains("buf:undo: a version of another buffer"), "{e}");
}

#[test]
fn forget_drops_the_log_up_to_a_version() {
    let (rt, _keys) = runtime(vec![]);
    let e = error(
        &rt,
        r#"
            buf = gauchito.buf.new('hola')
            local v = buf:apply({ gauchito.splice.new(0, 0, 'x') })
            buf:forget(v)
            buf:undo({ v })
            "#,
    );
    assert!(e.contains("buf:undo: that version was forgotten"), "{e}");
    let e = error(&rt, "local b = gauchito.buf.new('hola'); b:undo({ b.version })");
    assert!(e.contains("buf:undo: the version a buffer starts at has no batch"), "{e}");
    let e = error(&rt, "local b = gauchito.buf.new('hola'); b:map(0, b.version, 'up')");
    assert!(e.contains("buf:map: gravity is 'left' or 'right', not 'up'"), "{e}");
}
