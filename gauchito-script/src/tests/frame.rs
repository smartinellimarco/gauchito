use super::*;

fn boot_drawing(rt: &ScriptRuntime, source: &str) -> Drawn {
    boot_on(rt, source, true)
}

fn boot_on(rt: &ScriptRuntime, source: &str, clusters: bool) -> Drawn {
    let drawn = Drawn::default();
    rt.load(source).unwrap();
    rt.start(Box::new(FakeScreen(drawn.clone(), clusters))).unwrap();
    drawn
}

#[test]
fn only_leaves_the_other_kinds_queued_in_order() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                seen = {}
                return function()
                    coroutine.yield({ 'post', { kind = 'first' } })
                    coroutine.yield({ 'post', { kind = 'second' } })
                    local key = coroutine.yield({ 'input', only = 'key' })
                    table.insert(seen, key.ch)
                    table.insert(seen, coroutine.yield({ 'input' }).kind)
                    table.insert(seen, coroutine.yield({ 'input' }).kind)
                end
                "#,
        )
        .unwrap();
        keys.send(key('a')).unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return table.concat(seen, ' ')"), "a first second");
    })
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
                    tab = f:line(0, 0, 10, buf, 0, 0, 8, nil, 2)
                    gone = f:line(0, 1, 2, buf, 1, 2, 8, nil, 0)
                    eol = f:line(0, 1, 10, buf, 1, 2, 8, nil, 8)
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
                    after = f:line(0, 0, 10, buf, 0, 0, 8, nil, 7)
                    before = f:line(0, 1, 10, buf, 1, 0, 8, nil, 3)
                    past = f:line(0, 2, 10, buf, 2, 0, 8, nil, buf:len())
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
                    f:line(0, 0, 10, buf, 0, 0, 8, { { from = 1, to = 3, style = { reverse = true } } })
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
                    f:line(0, 0, 10, buf, 0, 0, 8, { { from = 1, to = 3, style = { reverse = true } } })
                    f:line(0, 1, 10, buf, 1, 0, 8, { { from = 5, to = 6, style = { reverse = true } } })
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        assert_eq!(drawn.borrow()[0].reversed, [1, 2, 12]);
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
                    f:line(0, 0, 10, buf, 0, 0, 8, { { from = 0, to = 4, style = { reverse = true, fg = 'red' } } })
                    f:text(0, 0, '-')
                    f:text(1, 0, '+', { reverse = false, fg = 'reset' })
                    f:line(2, 0, 2, plain, 0, 0, 8)
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        use ratatui::style::Color;
        let shown = &drawn.borrow()[0];
        assert_eq!(shown.reversed, [0, 2, 3]);
        assert_eq!(&shown.symbols[..4], "-+xy");
        assert_eq!((shown.styles[0].fg, shown.styles[1].fg), (Some(Color::Red), Some(Color::Reset)));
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
                    f:line(0, 0, 10, buf, 0, 1, 8)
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
                    f:line(0, 0, 10, buf, 0, 0, 8)
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        assert!(drawn.borrow()[0].symbols.starts_with("🇦🇷 x"));
    })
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
                    f:line(0, 0, 10, buf, 0, 0, 2)
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        assert!(drawn.borrow()[0].symbols.starts_with("  b "));
    })
}

#[test]
fn a_resize_arrives_as_an_event_with_the_new_size() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            "return function()
                 local ev = coroutine.yield({ 'input', only = 'resize' })
                 seen = ev.kind .. ' ' .. ev.w .. 'x' .. ev.h
             end",
        )
        .unwrap();
        keys.0.send(Input::Resize(100, 30)).unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "resize 100x30");
    })
}

#[test]
fn text_and_spans_draw_with_the_style_they_are_given() {
    use ratatui::style::{Color, Modifier};
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r##"
                return function()
                    local buf = gauchito.buf.new('abcd')
                    local f = gauchito.frame()
                    f:line(0, 0, 10, buf, 0, 0, 8, {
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
fn a_mouse_event_says_what_happened_and_where() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            "seen = {}
             return function()
                 gauchito.mouse(true)
                 for _ = 1, 2 do
                     local m = coroutine.yield({ 'input', only = 'mouse' })
                     seen[#seen + 1] = table.concat({ m.action, tostring(m.button), tostring(m.direction),
                         m.x, m.y, tostring(m.ctrl) }, ' ')
                 end
             end",
        )
        .unwrap();
        for (kind, modifiers) in [
            (MouseEventKind::Down(MouseButton::Left), KeyModifiers::CONTROL),
            (MouseEventKind::ScrollUp, KeyModifiers::NONE),
        ] {
            let mouse = MouseEvent { kind, column: 4, row: 2, modifiers };
            keys.0.send(Input::Mouse(mouse)).unwrap();
        }
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(
            eval::<String>(&rt, "return table.concat(seen, '|')"),
            "press left nil 4 2 true|scroll nil up 4 2 false"
        );
    })
}

#[test]
fn suspend_hands_the_screen_over_and_goes_on_after() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(&rt, "return function() coroutine.yield({ 'suspend' }) seen = 'back' end");
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(drawn.borrow()[0].symbols, "suspended");
        assert_eq!(eval::<String>(&rt, "return seen"), "back");
    })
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
                    landed = f:region(7, 1, 5, 1):line(0, 0, 5, wide, 0, 0, 8, nil, 3)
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
fn width_counts_the_cells_text_takes() {
    let (rt, _keys) = runtime(vec![]);
    assert_eq!(eval::<i64>(&rt, "return gauchito.width('añ日👍🏽e\\u{301}\\t')"), 7);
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
                        f:line(0, 0, 10, buf, 0, 0, 8)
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
        use ratatui::style::Modifier;
        let shown = &drawn.borrow()[0];
        assert_eq!(&shown.symbols[..10], "abcdefghij");
        assert_eq!(shown.reversed, [2, 3, 4, 12, 13, 14]);
        assert!(shown.styles[3].add_modifier.contains(Modifier::UNDERLINED));
    })
}
