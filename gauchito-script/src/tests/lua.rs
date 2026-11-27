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
fn os_is_the_clock_and_nothing_else() {
    let (rt, _keys) = runtime(vec![]);
    assert!(eval::<bool>(&rt, "return os.time() > 0 and os.clock() >= 0"));
    assert_eq!(eval::<String>(&rt, "return os.date('!%Y', 0)"), "1970");
}

#[test]
fn keys_edit_the_buffer_through_the_returned_function() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(&rt, EDITOR).unwrap();
        for c in "añb".chars() {
            keys.send(key(c)).unwrap();
        }
        keys.send(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE)).unwrap();
        keys.send(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE)).unwrap();
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return buf:slice(0, buf:len())"), "ab");
        assert!(!rt.done());

        keys.send(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)).unwrap();
        settle(&rt).await;
        assert!(rt.done());
    })
}

#[test]
fn a_key_carries_its_code_char_and_modifiers() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        let config = r#"
            seen = {}
            return function()
                while #seen < 4 do
                    local k = coroutine.yield({ 'input' })
                    local flags = (k.shift and 'S' or '') .. (k.alt and 'A' or '') .. (k.ctrl and 'C' or '')
                    seen[#seen + 1] = k.code .. ':' .. (k.ch or '') .. ':' .. flags
                end
            end
        "#;
        boot(&rt, config).unwrap();
        for key in [
            KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT | KeyModifiers::CONTROL),
            KeyEvent::new(KeyCode::Char('A'), KeyModifiers::SHIFT),
            KeyEvent::new(KeyCode::BackTab, KeyModifiers::NONE),
            KeyEvent::new(KeyCode::F(5), KeyModifiers::NONE),
        ] {
            keys.send(key).unwrap();
        }
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return table.concat(seen, ' ')"), "char:x:AC char:A:S tab::S f5::");
    })
}

#[test]
fn read_that_fails_resumes_with_nil_and_a_message() {
    run(async {
        let dir = scratch_dir("read-fails");
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local bytes, err = coroutine.yield({ 'read', gauchito.argv[1] })
                    seen = tostring(bytes) .. '|' .. err
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return seen"), "nil|is not a file");
    })
}

#[test]
fn a_broken_editorconfig_is_nil_and_a_message() {
    let dir = scratch_dir("editorconfig-broken");
    std::fs::write(dir.join(".editorconfig"), "root = true\n[*.txt]\n= value\n").unwrap();
    let (rt, _keys) = runtime(vec![dir.display().to_string()]);
    let seen = eval::<String>(
        &rt,
        "local ec, err = gauchito.editorconfig(gauchito.argv[1] .. '/notes.txt') \
             return tostring(ec) .. '|' .. tostring(err ~= nil)",
    );
    assert_eq!(seen, "nil|true");
}

#[test]
fn a_failing_coroutine_reports_its_error() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, "return function() error('boom') end").unwrap();
        assert!(rt.error().unwrap().contains("boom"));
    })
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
