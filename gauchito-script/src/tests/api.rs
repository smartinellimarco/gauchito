use super::*;

#[test]
fn the_config_sees_argv_and_version() {
    let (rt, _keys) = runtime(vec!["--version".into()]);
    assert_eq!(eval::<String>(&rt, "return gauchito.argv[1]"), "--version");
    assert_eq!(eval::<String>(&rt, "return gauchito.version"), env!("CARGO_PKG_VERSION"));
}

#[test]
fn the_config_sees_the_language_and_none_of_the_host_libraries() {
    let (rt, _keys) = runtime(vec![]);
    for name in ["string", "table", "utf8", "math", "coroutine", "pcall"] {
        assert!(eval::<bool>(&rt, &format!("return {name} ~= nil")), "{name}");
    }
    for name in [
        "io",
        "debug",
        "package",
        "require",
        "load",
        "dofile",
        "loadfile",
        "_G",
        "print",
        "warn",
        "os.execute",
        "os.exit",
    ] {
        assert!(eval::<bool>(&rt, &format!("return {name} == nil")), "{name}");
    }
}

#[test]
fn cwd_is_where_gau_started() {
    let (rt, _keys) = runtime(vec![]);
    let cwd = std::env::current_dir().unwrap();
    assert_eq!(eval::<String>(&rt, "return gauchito.cwd"), cwd.to_string_lossy());
}

#[test]
fn without_a_screen_the_terminal_calls_are_lua_errors() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        rt.load(
            r#"
                return function()
                    local _, frame = pcall(gauchito.frame)
                    local _, mouse = pcall(gauchito.mouse, true)
                    errors = { tostring(frame), tostring(mouse) }
                    coroutine.yield({ 'suspend' })
                end
                "#,
        )
        .unwrap();
        rt.start(None).unwrap();
        settle(&rt).await;
        let errors = eval::<Vec<String>>(&rt, "return errors");
        let suspend = rt.error().unwrap();
        for (error, what) in [&errors[0], &errors[1], &suspend].into_iter().zip(["frame", "mouse", "suspend"]) {
            assert!(
                error.contains(&format!("{what}: no terminal at the top level, or when stdout isn't one")),
                "{error}"
            );
        }
    })
}

fn error(rt: &ScriptRuntime, source: &str) -> String {
    rt.lua.load(source).set_environment(rt.env.clone()).exec().unwrap_err().to_string()
}

#[test]
fn the_buffer_queries_read_lines_and_ends_the_way_the_motions_expect() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, "uno\r\ndos\n") })
            return table.concat({
                buf:line_count(),
                buf:char(0), buf:char(3) == '\r' and 'cr' or '?', '[' .. buf:char(9) .. ']',
                buf:slice(0, 100) == buf:slice(0, buf:len()) and 'clamped' or '?',
                '[' .. buf:slice(5, 2) .. ']',
                buf:line(0), buf:line(1), '[' .. buf:line(2) .. ']', '[' .. buf:line(9) .. ']',
                buf:bol(1), buf:bol(9), buf:eol(0),
                buf:line_at(0), buf:line_at(6), buf:line_at(9),
                buf:char_class(0), buf:char_class(3), buf:char_class(9),
                buf:doc_end(),
            }, ' ')
            "#,
    );
    assert_eq!(seen, "3 u cr [] clamped [] uno dos [] [] 5 9 3 0 1 2 word eol eol 9");
}

#[test]
fn indent_comes_back_as_a_style_and_a_size() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, "a\n  b\n    c\n") })
            local spaces = buf:indent()
            local tabs = gauchito.buf.new()
            tabs:apply({ gauchito.splice.new(0, 0, "a\n\tb\n") })
            return spaces.style .. spaces.size .. '|' .. tabs:indent().style .. tostring(tabs:indent().size)
            "#,
    );
    assert_eq!(seen, "spaces2|tabsnil");
}

#[test]
fn positions_inside_a_char_are_a_lua_error() {
    let (rt, _keys) = runtime(vec![]);
    let err = rt
        .lua
        .load(
            r#"
                local buf = gauchito.buf.new()
                buf:apply({ gauchito.splice.new(0, 0, "ñ") })
                buf:apply({ gauchito.splice.new(1, 1, "x") })
                "#,
        )
        .set_environment(rt.env.clone())
        .exec()
        .unwrap_err();
    assert!(err.to_string().contains("not a char boundary"), "{err}");
}

#[test]
fn kernels_walk_multibyte_text_by_byte_offsets() {
    let (rt, _keys) = runtime(vec![]);
    eval::<()>(
        &rt,
        r#"
            local buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, "ñandú añejo") })
            assert(buf:char_class(0) == 'word')
            assert(buf:right(7) == 8)
            assert(buf:right(8) == 9)
            assert(buf:left(11) == 9)
            assert(buf:char_class(7) == 'whitespace')
            assert(buf:col_of(11, 8) == 8)
            "#,
    );
}

#[test]
fn col_of_and_byte_of_use_the_tab_width_they_are_given() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, '\tb') })
            local zero = pcall(function() return buf:col_of(1, 0) end)
            return buf:col_of(1, 4) .. ',' .. buf:byte_of(0, 2, 4) .. '|'
                .. buf:col_of(1, 2) .. ',' .. buf:byte_of(0, 2, 2) .. '|' .. tostring(zero)
            "#,
    );
    assert_eq!(seen, "4,0|2,1|false");
}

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

#[test]
fn a_mark_follows_the_text_and_gives_its_data_back() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new('hola mundo')
            local ns = gauchito.ns()
            local ids = buf:mark(ns, {
                { from = 5, to = 10, data = { severity = 'error', lines = { 1, 2 }, fixable = true } },
                { from = 0, to = 4, gravity = { 'left', 'right' } },
            })
            buf:apply({ gauchito.splice.new(0, 0, '¡') })
            buf:apply({ gauchito.splice.new(6, 6, '!') })
            local out = { #ids }
            for _, m in ipairs(buf:marks_in(ns, 0, buf:len())) do
                table.insert(out, m.from .. '-' .. m.to)
                if m.data then
                    table.insert(out, m.data.severity .. m.data.lines[2] .. tostring(m.data.fixable))
                end
            end
            return table.concat(out, ' ')
            "#,
    );
    assert_eq!(seen, "2 0-7 8-13 error2true");
}

#[test]
fn a_mark_asked_the_wrong_way_is_a_lua_error_and_makes_nothing() {
    let (rt, _keys) = runtime(vec![]);
    let setup = "local buf = gauchito.buf.new('hola') local ns = gauchito.ns() ";
    let cases = [
        ("buf:mark(ns, { { from = 3, to = 1 } })", "from 3 is past to 1"),
        ("buf:mark(ns, { { from = 0, to = 9 } })", "not a char boundary"),
        ("buf:mark(ns, { { from = 0, to = 1, gravity = { 'left', 'up' } } })", "unknown gravity up"),
        ("buf:mark(ns, { { from = 0, to = 1, data = { f = function() end } } })", "not a function"),
        ("buf:mark(ns, { { from = 0, to = 1, data = { buf = buf } } })", "not a userdata"),
        ("local t = {} t.t = t buf:mark(ns, { { from = 0, to = 1, data = t } })", "data holds itself"),
    ];
    for (call, message) in cases {
        let err = error(&rt, &format!("{setup}{call}"));
        assert!(err.contains(message), "{call}: {err}");
    }
    let made = eval::<usize>(
        &rt,
        r#"
            local buf = gauchito.buf.new('hola')
            local ns = gauchito.ns()
            pcall(buf.mark, buf, ns, { { from = 0, to = 1 }, { from = 2, to = 0 } })
            return #buf:marks_in(ns, 0, 4)
            "#,
    );
    assert_eq!(made, 0);
}

#[test]
fn unmark_takes_only_live_marks_of_its_namespace() {
    let (rt, _keys) = runtime(vec![]);
    let err = error(
        &rt,
        r#"
            local buf = gauchito.buf.new('hola')
            local search, diagnostics = gauchito.ns(), gauchito.ns()
            local found = buf:mark(search, { { from = 0, to = 1 } })
            buf:mark(diagnostics, { { from = 1, to = 2 } })
            buf:unmark(diagnostics, found)
            "#,
    );
    assert!(err.contains("is not a mark of this namespace"), "{err}");
    let err = error(
        &rt,
        r#"
            local buf = gauchito.buf.new('hola')
            local ns = gauchito.ns()
            local ids = buf:mark(ns, { { from = 0, to = 1 } })
            buf:clear(ns)
            buf:unmark(ns, ids)
            "#,
    );
    assert!(err.contains("is not a mark of this namespace"), "{err}");
}

#[test]
fn a_namespace_the_collector_takes_takes_its_marks() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new('hola')
            local kept = gauchito.ns()
            buf:mark(kept, { { from = 0, to = 1 } })
            do
                local gone = gauchito.ns()
                buf:mark(gone, { { from = 1, to = 2 }, { from = 2, to = 3 } })
            end
            collectgarbage('collect')
            return #buf:marks_in(kept, 0, 4) .. ' ' .. buf:len()
            "#,
    );
    assert_eq!(seen, "1 4");
}

#[test]
fn a_mark_whose_table_edits_the_buffer_is_read_before_the_buffer_is_taken() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new('hola')
            local ns = gauchito.ns()
            local mark = setmetatable({ to = 1 }, {
                __index = function(_, key)
                    if key == 'from' then
                        buf:apply({ gauchito.splice.new(0, 0, 'ab') })
                        return 0
                    end
                end,
            })
            buf:mark(ns, { mark })
            local found = buf:marks_in(ns, 0, buf:len())
            return buf:slice(0, buf:len()) .. ' ' .. #found
            "#,
    );
    assert_eq!(seen, "abhola 1");
}

#[test]
fn a_finalizer_that_edits_the_buffer_runs_after_the_marks_are_read() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<i64>(
        &rt,
        r#"
            local buf = gauchito.buf.new('hola')
            local ns = gauchito.ns()
            local marks = {}
            for i = 1, 200 do marks[i] = { from = 0, to = 4, data = { n = i, s = string.rep('x', 64) } } end
            buf:mark(ns, marks)
            collectgarbage('incremental', 0, 1000)
            local edits = 0
            for _ = 1, 50 do
                setmetatable({}, { __gc = function()
                    buf:apply({ gauchito.splice.new(0, 0, '') })
                    edits = edits + 1
                end })
                buf:marks_in(ns, 0, buf:len())
            end
            collectgarbage()
            return edits
            "#,
    );
    assert_eq!(seen, 50);
}

#[test]
fn a_selection_reads_sorted_merged_ranges_and_a_one_based_primary() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, "hola mundo") })
            local sel = gauchito.selection.new(buf)
            local out = { #sel.ranges, sel.primary, sel.ranges[1].head }
            sel:set({ { anchor = 7, head = 9 }, { anchor = 0, head = 2 }, { anchor = 2, head = 4 } }, 1)
            for _, r in ipairs(sel.ranges) do
                out[#out + 1] = r.anchor .. '-' .. r.head
            end
            out[#out + 1] = sel.primary
            out[#out + 1] = tostring(pcall(function() sel:set({}) end))
            return table.concat(out, ' ')
            "#,
    );
    assert_eq!(seen, "1 1 0 0-2 2-4 7-9 3 false");
}

#[test]
fn an_edit_by_a_selection_moves_its_cursor_and_nobody_elses() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, "hola") })
            local mine = gauchito.selection.new(buf)
            local theirs = gauchito.selection.new(buf)
            mine:set({ { anchor = 2, head = 2 } })
            theirs:set({ { anchor = 2, head = 2 } })
            buf:apply({ gauchito.splice.new(2, 2, "XY") }, mine)
            buf:apply({ gauchito.splice.new(0, 0, "!") })
            return mine.ranges[1].head .. ' ' .. theirs.ranges[1].head
            "#,
    );
    assert_eq!(seen, "5 3");
}

#[test]
fn a_cursor_left_inside_a_grapheme_reads_where_it_is_drawn() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, "👍a🏽") })
            local sel = gauchito.selection.new(buf)
            sel:set({ { anchor = 4, head = 4 } })
            buf:apply({ gauchito.splice.new(4, 5, "") })
            return sel.ranges[1].head .. ' ' .. buf:col_of(4, 8)
            "#,
    );
    assert_eq!(seen, "0 0");
}

#[test]
fn a_range_whose_table_edits_the_buffer_is_read_before_the_buffer_is_taken() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new('hola')
            local sel = gauchito.selection.new(buf)
            local range = setmetatable({ anchor = 0 }, {
                __index = function(_, key)
                    if key == 'head' then
                        buf:apply({ gauchito.splice.new(0, 0, 'ab') })
                        return 2
                    end
                end,
            })
            sel:set({ range })
            local r = sel.ranges[1]
            return buf:slice(0, buf:len()) .. ' ' .. r.anchor .. '-' .. r.head
            "#,
    );
    assert_eq!(seen, "abhola 0-2");
}

#[test]
fn a_frame_at_the_top_level_is_a_lua_error() {
    let (rt, _keys) = runtime(vec![]);
    let error = rt.load("gauchito.frame()").unwrap_err().to_string();
    assert!(error.contains("frame: no terminal at the top level, or when stdout isn't one"));
}

#[test]
fn nothing_reaches_the_screen_until_draw() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r#"
                return function()
                    local f = gauchito.frame()
                    f:text(1, 0, 'hi')
                    f:text(0, 9, 'off screen')
                    f:text(8, 1, 'clipped')
                    size = f.w * 100 + f.h
                    coroutine.yield({ 'sleep', 1 })
                    before = true
                    f:cursor(3, 1, 'bar')
                    f:draw()
                end
                "#,
        );
        assert!(drawn.borrow().is_empty());
        settle(&rt).await;
        assert_eq!(eval::<i64>(&rt, "return size"), 1002);
        let frames = drawn.borrow();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].symbols, " hi               cl");
        let cursor = Cursor { x: 3, y: 1, shape: CursorShape::Bar };
        assert_eq!(frames[0].cursor, Some(cursor));
    })
}

#[test]
fn line_draws_from_col_and_says_where_a_byte_landed() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r#"
                return function()
                    local buf = gauchito.buf.new()
                    buf:apply({ gauchito.splice.new(0, 0, 'a\tb\nlast') })
                    local f = gauchito.frame()
                    tab = f:line(0, 0, buf, 0, 0, 8, nil, 2)
                    gone = f:region(0, 1, 2, 1):line(0, 0, buf, 1, 2, 8, nil, 0)
                    eol = f:line(0, 1, buf, 1, 2, 8, nil, 8)
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        assert_eq!(eval::<i64>(&rt, "return tab"), 8);
        assert!(eval::<bool>(&rt, "return gone == nil"));
        assert_eq!(eval::<i64>(&rt, "return eol"), 2);
        assert_eq!(drawn.borrow()[0].symbols, "a       b st        ");
    })
}

#[test]
fn a_byte_on_another_line_lands_nowhere() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot_drawing(
            &rt,
            r#"
                return function()
                    local buf = gauchito.buf.new()
                    buf:apply({ gauchito.splice.new(0, 0, 'año\n\tx日') })
                    local f = gauchito.frame()
                    after = f:line(0, 0, buf, 0, 0, 8, nil, 7)
                    before = f:line(0, 1, buf, 1, 0, 8, nil, 3)
                    past = f:line(0, 2, buf, 2, 0, 8, nil, buf:len())
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        assert!(eval::<bool>(&rt, "return after == nil"));
        assert!(eval::<bool>(&rt, "return before == nil"));
        assert!(eval::<bool>(&rt, "return past == nil"));
    })
}

#[test]
fn line_draws_tabs_with_the_tab_width_it_is_given() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r#"
                return function()
                    local buf = gauchito.buf.new()
                    buf:apply({ gauchito.splice.new(0, 0, '\tb') })
                    local f = gauchito.frame()
                    f:line(0, 0, buf, 0, 0, 2)
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        assert!(drawn.borrow()[0].symbols.starts_with("  b "));
    })
}

#[test]
fn a_span_draws_in_its_style() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r#"
                return function()
                    local buf = gauchito.buf.new()
                    buf:apply({ gauchito.splice.new(0, 0, 'abcd') })
                    local f = gauchito.frame()
                    f:line(0, 0, buf, 0, 0, 8, { { from = 1, to = 3, style = { reverse = true } } })
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        assert_eq!(drawn.borrow()[0].reversed, [1, 2]);
    })
}

#[test]
fn a_span_over_the_line_break_paints_the_cell_after_the_line() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r#"
                return function()
                    local buf = gauchito.buf.new()
                    buf:apply({ gauchito.splice.new(0, 0, 'ab\ncd') })
                    local f = gauchito.frame()
                    f:line(0, 0, buf, 0, 0, 8, { { from = 1, to = 3, style = { reverse = true } } })
                    f:line(0, 1, buf, 1, 0, 8, { { from = 5, to = 6, style = { reverse = true } } })
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        assert_eq!(drawn.borrow()[0].reversed, [1, 2, 12]);
    })
}

#[test]
fn text_and_spans_draw_with_the_style_they_are_given() {
    use gauchito_ui::{Color, Modifier};
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r##"
                return function()
                    local buf = gauchito.buf.new('abcd')
                    local f = gauchito.frame()
                    f:line(0, 0, buf, 0, 0, 8, {
                        { from = 0, to = 4, style = { reverse = true } },
                        { from = 1, to = 2, style = { fg = 'red', bold = true } },
                    })
                    f:text(0, 1, 'xy', { bg = '#102030', underline = true })
                    f:text(2, 1, 'z', { fg = 12 })
                    f:draw()
                end
                "##,
        );
        settle(&rt).await;
        let shown = &drawn.borrow()[0];
        assert_eq!(shown.reversed, [0, 1, 2, 3]);
        assert_eq!(shown.styles[1].fg, Some(Color::Red));
        assert!(shown.styles[1].add_modifier.contains(Modifier::BOLD));
        assert_eq!(shown.styles[10].bg, Some(Color::Rgb(0x10, 0x20, 0x30)));
        assert!(shown.styles[11].add_modifier.contains(Modifier::UNDERLINED));
        assert_eq!(shown.styles[12].fg, Some(Color::Indexed(12)));
    })
}

#[test]
fn drawing_over_a_cell_keeps_what_the_new_style_leaves_out() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r#"
                return function()
                    local buf = gauchito.buf.new('abcd')
                    local plain = gauchito.buf.new('xy')
                    local f = gauchito.frame()
                    f:line(0, 0, buf, 0, 0, 8, { { from = 0, to = 4, style = { reverse = true, fg = 'red' } } })
                    f:text(0, 0, '-')
                    f:text(1, 0, '+', { reverse = false, fg = 'reset' })
                    f:line(2, 0, plain, 0, 0, 8)
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        use gauchito_ui::Color;
        let shown = &drawn.borrow()[0];
        assert_eq!(shown.reversed, [0, 2, 3]);
        assert_eq!(&shown.symbols[..4], "-+xy");
        assert_eq!((shown.styles[0].fg, shown.styles[1].fg), (Some(Color::Red), Some(Color::Reset)));
    })
}

#[test]
fn an_unknown_color_is_an_error() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot_drawing(&rt, "return function() gauchito.frame():text(0, 0, 'x', { fg = 'nope' }) end");
        settle(&rt).await;
        let error = rt.error().unwrap();
        assert!(error.contains("fg: unknown color nope"), "{error}");
    })
}

#[test]
fn a_wide_char_cut_by_the_window_shows_as_spaces() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r#"
                return function()
                    local buf = gauchito.buf.new()
                    buf:apply({ gauchito.splice.new(0, 0, '漢x') })
                    local f = gauchito.frame()
                    f:line(0, 0, buf, 0, 1, 8)
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        assert_eq!(&drawn.borrow()[0].symbols[..2], " x");
    })
}

#[test]
fn a_flag_lands_in_one_cell() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r#"
                return function()
                    local buf = gauchito.buf.new()
                    buf:apply({ gauchito.splice.new(0, 0, '🇦🇷x') })
                    local f = gauchito.frame()
                    f:line(0, 0, buf, 0, 0, 8)
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        assert!(drawn.borrow()[0].symbols.starts_with("🇦🇷 x"));
    })
}

#[test]
fn a_terminal_that_doesnt_cluster_gets_each_code_point_in_its_own_cells() {
    // A wide symbol leaves the next cell as it was, blank here.
    for (clusters, row, columns) in [(true, "👍🏽 x       ", "3 2"), (false, "👍 🏽 x     ", "5 4")] {
        run(async {
            let (rt, _keys) = runtime(vec![]);
            let drawn = boot_on(
                &rt,
                r#"
                    return function()
                        local buf = gauchito.buf.new('👍🏽x')
                        local f = gauchito.frame()
                        f:line(0, 0, buf, 0, 0, 8)
                        f:text(0, 1, '👍🏽x')
                        seen = buf:col_of(buf:len(), 8) .. ' ' .. gauchito.width('👍🏽')
                        f:draw()
                    end
                    "#,
                clusters,
            );
            settle(&rt).await;
            let shown = &drawn.borrow()[0];
            assert_eq!(shown.symbols, row.repeat(2));
            assert_eq!(eval::<String>(&rt, "return seen"), columns);
        })
    }
}

#[test]
fn a_region_draws_relative_to_where_it_sits_and_only_inside_it() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r#"
                return function()
                    local f = gauchito.frame()
                    local r = f:region(2, 0, 4, 2)
                    r:text(0, 0, 'abcdefg')
                    r:region(3, 1, 5, 1):text(0, 0, 'xyz')
                    local wide = gauchito.buf.new()
                    wide:apply({ gauchito.splice.new(0, 0, '日本') })
                    landed = f:region(7, 1, 5, 1):line(0, 0, wide, 0, 0, 8, nil, 3)
                    size = r.w * 100 + r.h
                    r:cursor(1, 1, 'block')
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<i64>(&rt, "return size"), 402);
        assert_eq!(eval::<i64>(&rt, "return landed"), 2);
        let frames = drawn.borrow();
        assert_eq!(frames[0].symbols, "  abcd         x 日  ");
        let cursor = Cursor { x: 3, y: 1, shape: CursorShape::Block };
        assert_eq!(frames[0].cursor, Some(cursor));
    })
}

#[test]
fn a_cursor_where_its_region_doesnt_show_is_hidden() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r#"
                return function()
                    local f = gauchito.frame()
                    f:cursor(0, 0, 'bar')
                    f:region(8, 0, 5, 1):cursor(3, 0, 'bar')
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        assert_eq!(drawn.borrow()[0].cursor, None);
    })
}

#[test]
fn clear_blanks_only_the_cells_its_region_shows() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r#"
                return function()
                    local f = gauchito.frame()
                    f:text(0, 0, 'abcdefghij', { reverse = true })
                    f:text(0, 1, 'klmnopqrst', { reverse = true })
                    f:region(2, 0, 3, 5):clear()
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        let shown = &drawn.borrow()[0];
        assert_eq!(shown.symbols, "ab   fghijkl   pqrst");
        assert_eq!(shown.reversed, [0, 1, 5, 6, 7, 8, 9, 10, 11, 15, 16, 17, 18, 19]);
    })
}

#[test]
fn style_patches_the_cells_its_region_shows_and_keeps_their_symbols() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r#"
                return function()
                    local f = gauchito.frame()
                    f:text(0, 0, 'abcdefghij', { underline = true })
                    f:region(2, 0, 3, 5):style({ reverse = true })
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        use gauchito_ui::Modifier;
        let shown = &drawn.borrow()[0];
        assert_eq!(&shown.symbols[..10], "abcdefghij");
        assert_eq!(shown.reversed, [2, 3, 4, 12, 13, 14]);
        assert!(shown.styles[3].add_modifier.contains(Modifier::UNDERLINED));
    })
}

#[test]
fn width_counts_the_cells_text_takes() {
    let (rt, _keys) = runtime(vec![]);
    assert_eq!(eval::<i64>(&rt, "return gauchito.width('añ日👍🏽e\\u{301}\\t')"), 7);
}

#[test]
fn os_is_the_clock_and_nothing_else() {
    let (rt, _keys) = runtime(vec![]);
    assert!(eval::<bool>(&rt, "return os.time() > 0 and os.clock() >= 0"));
    assert_eq!(eval::<String>(&rt, "return os.date('!%Y', 0)"), "1970");
}
