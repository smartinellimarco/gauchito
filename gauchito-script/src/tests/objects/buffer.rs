use super::*;

fn error(rt: &ScriptRuntime, source: &str) -> String {
    rt.lua.load(source).set_environment(rt.env.clone()).exec().unwrap_err().to_string()
}

#[test]
fn the_buffer_queries_read_lines_and_ends_the_way_the_motions_expect() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buffer()
            buf:apply({ gauchito.splice(0, 0, "uno\r\ndos\n") })
            return table.concat({
                buf:line_count(),
                buf:char(0), buf:char(3) == '\r' and 'cr' or '?', '[' .. buf:char(9) .. ']',
                buf:slice(5, 8),
                buf:line(0), buf:line(1), '[' .. buf:line(2) .. ']',
                buf:bol(1), buf:bol(2), buf:eol(0),
                buf:line_at(0), buf:line_at(6), buf:line_at(9),
                buf:char_class(0), buf:char_class(3), buf:char_class(9),
                buf:len(),
            }, ' ')
            "#,
    );
    assert_eq!(seen, "3 u cr [] dos uno dos [] 5 9 3 0 1 2 word eol eol 9");
}

#[test]
fn a_position_or_a_line_past_the_end_and_a_range_backwards_are_lua_errors() {
    let (rt, _keys) = runtime(vec![]);
    let cases = [
        ("buf:char(4)", "position 4 is not a char boundary"),
        ("buf:char_class(4)", "position 4 is not a char boundary"),
        ("buf:line_at(4)", "position 4 is not a char boundary"),
        ("buf:right(4)", "position 4 is not a char boundary"),
        ("buf:slice(0, 4)", "position 4 is not a char boundary"),
        ("buf:slice(2, 1)", "buf:slice: from 2 is past to 1"),
        ("buf:marks_in(ns, 2, 1)", "buf:marks_in: from 2 is past to 1"),
        ("buf:marks_in(ns, 0, 4)", "position 4 is not a char boundary"),
        ("buf:line(2)", "line 2 is past the last line"),
        ("buf:bol(2)", "line 2 is past the last line"),
        ("buf:eol(2)", "line 2 is past the last line"),
        ("buf:byte_of(2, 0, 4)", "line 2 is past the last line"),
        ("sel:set({ { anchor = 0, head = 0 } }, 2)", "sel:set: primary 2 is not one of 1 ranges"),
        ("sel:set({ { anchor = 0, head = 0 } }, 0)", "sel:set: primary 0 is not one of 1 ranges"),
    ];

    eval::<()>(&rt, "buf = gauchito.buffer('a\\nb') ns = gauchito.namespace() sel = gauchito.selection(buf)");

    for (call, message) in cases {
        let error = rt.lua.load(call).set_environment(rt.env.clone()).exec().unwrap_err().to_string();

        assert!(error.contains(message), "{call}: {error}");
    }

    assert_eq!(
        eval::<String>(&rt, "return buf:char(3) .. buf:char_class(3) .. buf:line_at(3) .. buf:line(1)"),
        "eol1b"
    );
}

#[test]
fn mapping_a_position_inside_a_char_is_a_lua_error() {
    let (rt, _keys) = runtime(vec![]);
    let error = rt
        .lua
        .load("local buf = gauchito.buffer('ñ') return buf:map(1, buf.version, 'left')")
        .set_environment(rt.env.clone())
        .exec()
        .unwrap_err();

    assert!(error.to_string().contains("position 1 is not a char boundary"), "{error}");
}

#[test]
fn map_takes_the_positions_of_the_text_of_that_version_whatever_was_deleted_since() {
    let (rt, _keys) = runtime(vec![]);

    rt.lua.load("buf = gauchito.buffer('ñb') v = buf.version").set_environment(rt.env.clone()).exec().unwrap();
    rt.lua
        .load("buf:apply({ gauchito.splice(0, 2, '') }) buf:apply({ gauchito.splice(1, 1, 'cdef') })")
        .set_environment(rt.env.clone())
        .exec()
        .unwrap();

    assert_eq!(
        eval::<String>(
            &rt,
            "return buf:map(0, v, 'left') .. buf:map(2, v, 'left') .. buf:map(3, v, 'left') .. buf:map(3, v, 'right')"
        ),
        "0015"
    );
    assert!(error(&rt, "buf:map(1, v, 'left')").contains("position 1 is not a char boundary"));
    assert!(error(&rt, "buf:map(4, v, 'left')").contains("position 4 is not a char boundary"));
}

#[test]
fn indent_comes_back_as_a_style_and_a_size() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buffer()
            buf:apply({ gauchito.splice(0, 0, "a\n  b\n    c\n") })
            local spaces = buf:indent()
            local tabs = gauchito.buffer()
            tabs:apply({ gauchito.splice(0, 0, "a\n\tb\n") })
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
                local buf = gauchito.buffer()
                buf:apply({ gauchito.splice(0, 0, "ñ") })
                buf:apply({ gauchito.splice(1, 1, "x") })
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
            local buf = gauchito.buffer()
            buf:apply({ gauchito.splice(0, 0, "ñandú añejo") })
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
            local buf = gauchito.buffer()
            buf:apply({ gauchito.splice(0, 0, '\tb') })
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
            buf = gauchito.buffer()
            buf:apply({ gauchito.splice(0, 0, 'hola mundo') })
            buf:apply({ gauchito.splice(2, 2, '!'), gauchito.splice(7, 7, '?') })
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
            buf = gauchito.buffer()
            buf:apply({ gauchito.splice(0, 0, 'abc') })
            local ok, err = pcall(function()
                buf:apply({ gauchito.splice(0, 2, 'x'), gauchito.splice(1, 3, 'y') })
            end)
            return tostring(err)
            "#,
    );
    assert!(message.contains("overlap"), "{message}");
    assert_eq!(eval::<String>(&rt, "return buf:slice(0, buf:len())"), "abc");
}

#[test]
fn the_version_only_compares_and_moves_once_per_batch() {
    let (rt, _keys) = runtime(vec![]);
    let same = eval::<bool>(
        &rt,
        r#"
            buf = gauchito.buffer()
            before = buf.version
            return before == buf.version
            "#,
    );
    assert!(same);
    let moved = eval::<bool>(
        &rt,
        r#"
            buf:apply({ gauchito.splice(0, 0, 'a'), gauchito.splice(0, 0, 'b') })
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
            buf = gauchito.buffer('hola')
            local v = buf:apply({ gauchito.splice(0, 0, 'x') })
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
                    local buf = gauchito.buffer((coroutine.yield({ 'read', path })))
                    local sel = gauchito.selection(buf)
                    sel:set({ { anchor = 5, head = 5 } })
                    coroutine.yield({ 'input' })
                    local v, edits = buf:replace((coroutine.yield({ 'read', path })))
                    local edit = edits[1]
                    seen = tostring(v == buf.version) .. '|' .. edit.from .. '-' .. edit.new_to .. '|'
                        .. buf:slice(0, buf:len()) .. '|' .. sel.ranges[sel.primary].head
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        std::fs::write(&path, "cero\nuno\ndos\n").unwrap();
        keys.send(key('x')).unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "true|0-5|cero\nuno\ndos\n|10");
    })
}

#[test]
fn an_undo_brings_back_the_text_and_the_marks_it_cut() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            buf = gauchito.buffer('hola mundo')
            local ns = gauchito.namespace()
            local id = buf:mark(ns, { { from = 5, to = 10 } })[1]
            local v = buf:apply({ gauchito.splice(4, 10, '') })
            local cut = buf:marks(ns, { id })[1]
            local back = buf:undo({ v })
            local m = buf:marks(ns, { id })[1]
            local redo = buf:undo({ back })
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
            buf = gauchito.buffer('hola mundo')
            local v = buf:apply({ gauchito.splice(5, 5, 'XX') })
            buf:apply({ gauchito.splice(6, 6, '!') })
            buf:undo({ v })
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
            buf = gauchito.buffer('uno\n')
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
            buf = gauchito.buffer('hola mundo')
            local v = buf.version
            buf:apply({ gauchito.splice(0, 0, 'ay ') })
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
            local a, b = gauchito.buffer('hola'), gauchito.buffer('chau')
            local v = a:apply({ gauchito.splice(0, 0, 'x') })
            b:undo({ v })
            "#,
    );
    assert!(e.contains("buf:undo: a version of another buffer"), "{e}");
}

#[test]
fn the_text_a_buffer_starts_with_is_a_batch_and_a_gravity_is_left_or_right() {
    let (rt, _keys) = runtime(vec![]);
    let text = eval::<String>(
        &rt,
        r#"
            local b = gauchito.buffer('hola')
            local start = b.version
            b:apply({ gauchito.splice(4, 4, '!') })
            b:undo({ start })
            return b:slice(0, b:len())
            "#,
    );
    assert_eq!(text, "!");
    let e = error(&rt, "local b = gauchito.buffer('hola'); b:map(0, b.version, 'up')");
    assert!(e.contains("buf:map: gravity is 'left' or 'right', not 'up'"), "{e}");
}

#[test]
fn a_mark_follows_the_text_and_gives_its_data_back() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buffer('hola mundo')
            local ns = gauchito.namespace()
            local ids = buf:mark(ns, {
                { from = 5, to = 10, data = { severity = 'error', lines = { 1, 2 }, fixable = true } },
                { from = 0, to = 4, gravity = { 'left', 'right' } },
            })
            buf:apply({ gauchito.splice(0, 0, '¡') })
            buf:apply({ gauchito.splice(6, 6, '!') })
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
    let setup = "local buf = gauchito.buffer('hola') local ns = gauchito.namespace() ";
    let cases = [
        ("buf:mark(ns, { { from = 3, to = 1 } })", "from 3 is past to 1"),
        ("buf:mark(ns, { { from = 0, to = 9 } })", "not a char boundary"),
        (
            "buf:mark(ns, { { from = 0, to = 1, gravity = { 'left', 'up' } } })",
            "buf:mark: gravity is 'left' or 'right', not 'up'",
        ),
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
            local buf = gauchito.buffer('hola')
            local ns = gauchito.namespace()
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
            local buf = gauchito.buffer('hola')
            local search, diagnostics = gauchito.namespace(), gauchito.namespace()
            local found = buf:mark(search, { { from = 0, to = 1 } })
            buf:mark(diagnostics, { { from = 1, to = 2 } })
            buf:unmark(diagnostics, found)
            "#,
    );
    assert!(err.contains("is not a mark of this namespace"), "{err}");
    let err = error(
        &rt,
        r#"
            local buf = gauchito.buffer('hola')
            local ns = gauchito.namespace()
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
            local buf = gauchito.buffer('hola')
            local kept = gauchito.namespace()
            buf:mark(kept, { { from = 0, to = 1 } })
            do
                local gone = gauchito.namespace()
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
            local buf = gauchito.buffer('hola')
            local ns = gauchito.namespace()
            local mark = setmetatable({ to = 1 }, {
                __index = function(_, key)
                    if key == 'from' then
                        buf:apply({ gauchito.splice(0, 0, 'ab') })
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
            local buf = gauchito.buffer('hola')
            local ns = gauchito.namespace()
            local marks = {}
            for i = 1, 200 do marks[i] = { from = 0, to = 4, data = { n = i, s = string.rep('x', 64) } } end
            buf:mark(ns, marks)
            collectgarbage('incremental', 0, 1000)
            local edits = 0
            for _ = 1, 50 do
                setmetatable({}, { __gc = function()
                    buf:apply({ gauchito.splice(0, 0, '') })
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
fn a_finalizer_that_edits_the_buffer_runs_whatever_the_buffer_is_answering() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<i64>(
        &rt,
        r#"
            local buf = gauchito.buffer(string.rep('a', 400))
            local other = gauchito.buffer()
            local batch = {}
            for i = 1, 200 do batch[i] = gauchito.splice(i, i, 'x') end
            collectgarbage('incremental', 0, 1000)
            local edits = 0
            local function finalizer()
                setmetatable({}, { __gc = function()
                    buf:apply({ gauchito.splice(0, 0, '') })
                    other:apply({ gauchito.splice(0, 0, '') })
                    edits = edits + 1
                end })
            end
            for _ = 1, 20 do
                finalizer()
                local v = buf:apply(batch)
                finalizer()
                buf:undo({ v })
                finalizer()
                local ops = buf:ops(other:vector())
                finalizer()
                other:merge(ops)
                finalizer()
                buf:replace(string.rep('ab', 200))
                buf:replace(string.rep('a', 400))
            end
            collectgarbage()
            return edits
            "#,
    );
    assert_eq!(seen, 100);
}

#[test]
fn apply_undo_and_replace_answer_their_version_and_edits_and_nothing_changed_is_nil_and_none() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local function show(v, edits)
                local out = { tostring(v ~= nil) }
                for _, e in ipairs(edits) do
                    table.insert(out, e.from .. ':' .. e.removed .. ':' .. e.new_to)
                end
                return table.concat(out, ' ')
            end

            local buf = gauchito.buffer('abcdef')
            local v, edits = buf:apply({ gauchito.splice(4, 5, 'XY'), gauchito.splice(1, 1, 'Z') })
            local applied = show(v, edits)
            local undone = show(buf:undo({ v }))
            local empty = show(buf:apply({}))
            local same = show(buf:replace('abcdef'))
            local version, changes, err = buf:replace('\xff')
            local refused = tostring(version) .. ' ' .. tostring(changes) .. ' ' .. err

            return table.concat({ applied, undone, empty, same, refused }, '|')
        "#,
    );

    assert_eq!(seen, "true 1::2 5:e:7|true 1:Z:1 4:XY:5|false|false|nil nil not utf-8");
}

#[test]
fn two_replicas_that_swap_their_ops_hold_the_same_text() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local a = gauchito.buffer('hola mundo')
            local b = gauchito.buffer()
            b:merge(a:ops())
            local sent_a, sent_b = a:vector(), b:vector()
            local sel = gauchito.selection(b)
            sel:set({ { anchor = 5, head = 5 } })

            a:apply({ gauchito.splice(0, 4, 'chau') })
            local mine = b:apply({ gauchito.splice(10, 10, '!') })
            local v, edits = b:merge(a:ops(sent_a))
            local named = #v == 1 and v[1] == b.version
            a:merge(b:ops(sent_b))
            b:undo({ mine })
            a:merge(b:ops(sent_b))

            return table.concat({
                a:slice(0, a:len()), b:slice(0, b:len()),
                tostring(named), #edits, edits[1].from, edits[1].removed, edits[1].new_to,
                sel.ranges[1].head, #a:ops(a:vector()),
            }, '|')
            "#,
    );
    assert_eq!(seen, "chau mundo|chau mundo|true|1|0|hola|4|5|0");
}

#[test]
fn a_merge_of_what_is_not_ops_or_comes_out_of_order_answers_why_and_changes_nothing() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local a = gauchito.buffer('abc')
            local b = gauchito.buffer('abc')
            local start = a:vector()
            a:apply({ gauchito.splice(3, 3, 'd') })

            local v1, e1, why1 = b:merge(a:ops(start))
            local v2, e2, why2 = b:merge('\255\255')
            local v3, e3, why3 = a:merge(a:ops())

            return table.concat({
                tostring(v1), tostring(e1), why1, tostring(v2), tostring(e2), why2,
                #v3, #e3, tostring(why3), b:slice(0, b:len()),
            }, '|')
            "#,
    );
    assert_eq!(seen, "nil|nil|out of order|nil|nil|not ops|0|0|nil|abc");
}

#[test]
fn a_pin_travels_to_a_replica_and_lands_on_the_same_text() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local a = gauchito.buffer('año nuevo')
            local b = gauchito.buffer()
            b:merge(a:ops())
            local sent = a:vector()
            b:apply({ gauchito.splice(0, 0, '¡') })
            a:apply({ gauchito.splice(10, 10, '!') })

            local word, tail = a:pin(5, 'right'), a:pin(11, 'left')
            local early, why = b:place(tail)
            b:merge(a:ops(sent))
            local nothing, what = b:place('\9')

            return table.concat({
                b:place(word), tostring(early), why, b:place(tail), tostring(nothing), what,
                b:place(a:pin(0, 'left')), b:place(a:pin(11, 'right')), b:len(),
            }, '|')
            "#,
    );
    assert_eq!(seen, "7|nil|out of order|13|nil|not a pin|0|13|13");
    assert!(error(&rt, "gauchito.buffer('año'):pin(2, 'left')").contains("position 2 is not a char boundary"));
    assert!(error(&rt, "gauchito.buffer():pin(0, 'up')").contains("buf:pin: gravity is 'left' or 'right', not 'up'"));
}

#[test]
fn two_buffers_that_meet_swap_what_each_other_s_vector_lacks() {
    let (rt, _keys) = runtime(vec![]);
    let seen: String = eval(
        &rt,
        "local a = gauchito.buffer('hola')
         local b = gauchito.buffer()
         local empty = b:vector()
         b:merge(a:ops(empty))
         local same = a:vector() == b:vector()
         a:apply({ gauchito.splice(4, 4, '!') })
         b:apply({ gauchito.splice(0, 0, '¡') })
         local changed = a:vector() ~= b:vector()
         local for_b, for_a = a:ops(b:vector()), b:ops(a:vector())
         b:merge(for_b)
         a:merge(for_a)
         local none, why = a:ops('hola')
         return table.concat({
             empty, tostring(same), tostring(changed), a:slice(0, a:len()), tostring(a:vector() == b:vector()),
             #a:ops(b:vector()), tostring(none), why, tostring(b:place(a:pin(2, 'left')))
         }, '|')",
    );

    assert_eq!(seen, "|true|true|¡hola!|true|0|nil|not a vector|2");
}

#[test]
fn a_buffer_made_from_another_keeps_its_text_and_does_not_follow_it() {
    let (rt, _keys) = runtime(vec![]);
    let seen: String = eval(
        &rt,
        "local buf = gauchito.buffer('hola mundo')
         local whole, part = gauchito.buffer(buf), gauchito.buffer({ buf, 5, 10 })
         buf:apply({ gauchito.splice(0, 4, 'chau') })
         whole:apply({ gauchito.splice(0, 0, '>') })
         return table.concat({ buf:slice(0, buf:len()), whole:slice(0, whole:len()), part:slice(0, part:len()) }, '|')",
    );

    assert_eq!(seen, "chau mundo|>hola mundo|mundo");

    for wrong in ["1", "gauchito.namespace()", "{ gauchito.namespace() }", "{ 1 }", "{}"] {
        let e = error(&rt, &format!("gauchito.buffer({wrong})"));

        assert!(e.contains("buffer: a string, a buffer or { buf, from, to }"), "{wrong}: {e}");
    }
}

#[test]
fn a_batch_has_the_same_name_in_every_replica() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local a = gauchito.buffer('abc')
            local b = gauchito.buffer()
            b:merge(a:ops())
            local sent = a:vector()
            local typed = a:apply({ gauchito.splice(3, 3, '1') })
            local name = a:name_of(typed)

            local early, why = b:version_of(name)
            local versions = b:merge(a:ops(sent))
            local nothing, what = b:version_of('x')
            b:undo({ b:version_of(name) })
            local empty = gauchito.buffer()

            return table.concat({
                tostring(early), why, tostring(b:version_of(name) == versions[1]), tostring(nothing), what,
                tostring(b:name_of(versions[1]) == name), b:slice(0, b:len()), tostring(empty:name_of(empty.version)),
            }, '|')
            "#,
    );
    assert_eq!(seen, "nil|out of order|true|nil|not a name|true|abc|nil");
    assert!(
        error(&rt, "gauchito.buffer('a'):name_of(gauchito.buffer('b').version)")
            .contains("buf:name_of: a version of another buffer")
    );
}
