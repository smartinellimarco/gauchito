use super::*;

#[test]
fn the_top_level_draws_and_waits_as_the_function_does() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            "local f = gauchito.frame()
             f:text(0, 0, 'top')
             f:draw()
             coroutine.yield({ 'sleep', 1 })
             waited = true",
        );
        settle(&rt).await;
        assert!(rt.done());
        assert!(drawn.borrow()[0].symbols.starts_with("top"));
        assert!(eval::<bool>(&rt, "return waited"));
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
                    local buf = gauchito.buffer()
                    buf:apply({ gauchito.splice(0, 0, 'a\tb\nlast') })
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
                    local buf = gauchito.buffer()
                    buf:apply({ gauchito.splice(0, 0, 'año\n\tx日') })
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
                    local buf = gauchito.buffer()
                    buf:apply({ gauchito.splice(0, 0, '\tb') })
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
                    local buf = gauchito.buffer()
                    buf:apply({ gauchito.splice(0, 0, 'abcd') })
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
                    local buf = gauchito.buffer()
                    buf:apply({ gauchito.splice(0, 0, 'ab\ncd') })
                    local f = gauchito.frame()
                    f:line(0, 0, buf, 0, 0, 8, { { from = 1, to = 3, style = { reverse = true } } })
                    f:line(0, 1, buf, 1, 0, 8, { { at = 5, style = { reverse = true } } })
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        assert_eq!(drawn.borrow()[0].reversed, [1, 2, 12]);
    })
}

#[test]
fn a_span_at_a_position_paints_its_cell_and_one_with_no_bytes_paints_nothing() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r#"
                return function()
                    local buf = gauchito.buffer('abc\r\nde\u{301}f')
                    local function at(...)
                        local spans = {}
                        for i, p in ipairs({ ... }) do
                            spans[i] = { at = p, style = { reverse = true } }
                        end
                        spans[#spans + 1] = { from = 2, to = 2, style = { reverse = true } }
                        return spans
                    end
                    local f = gauchito.frame()
                    f:line(0, 0, buf, 0, 0, 8, at(1, 3, 5))
                    f:line(0, 1, buf, 1, 0, 8, at(0, 7, buf:len()))
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        assert_eq!(drawn.borrow()[0].reversed, [1, 3, 11, 13]);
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
                    local buf = gauchito.buffer('abcd')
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
                    local buf = gauchito.buffer('abcd')
                    local plain = gauchito.buffer('xy')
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
fn a_span_with_both_bytes_and_a_position_is_an_error() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot_drawing(
            &rt,
            "return function() gauchito.frame():line(0, 0, gauchito.buffer('x'), 0, 0, 8, { { from = 0, at = 0, style = {} } }) end",
        );
        settle(&rt).await;
        let error = rt.error().unwrap();
        assert!(error.contains("f:line: a span is from and to, or at"), "{error}");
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
                    local buf = gauchito.buffer()
                    buf:apply({ gauchito.splice(0, 0, '漢x') })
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
                    local buf = gauchito.buffer()
                    buf:apply({ gauchito.splice(0, 0, '🇦🇷x') })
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
                        local buf = gauchito.buffer('👍🏽x')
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
                    local wide = gauchito.buffer()
                    wide:apply({ gauchito.splice(0, 0, '日本') })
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
fn a_line_scrolled_sideways_stays_out_of_what_is_left_of_it() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r#"
                return function()
                    local buf = gauchito.buffer('abcdefgh')
                    local f = gauchito.frame()
                    f:text(0, 0, '12|')
                    landed = f:line(3, 0, buf, 0, 2, 8, nil, 4)
                    hidden = f:line(3, 0, buf, 0, 2, 8, nil, 1)
                    f:draw()
                end
                "#,
        );
        settle(&rt).await;
        assert_eq!(&drawn.borrow()[0].symbols[..10], "12|cdefgh ");
        assert_eq!(eval::<i64>(&rt, "return landed"), 5);
        assert!(eval::<bool>(&rt, "return hidden == nil"));
    })
}

#[test]
fn what_an_edge_cuts_is_blank_and_the_parts_that_fit_show() {
    for (clusters, row) in [(true, "a 👍🏽xxx"), (false, "a 👍x x")] {
        run(async {
            let (rt, _keys) = runtime(vec![]);
            let drawn = boot_on(
                &rt,
                r#"
                    return function()
                        local f = gauchito.frame()
                        f:text(0, 0, 'xxxxxx')
                        f:region(0, 0, 2, 1):text(0, 0, 'a日')
                        f:region(2, 0, 3, 1):text(0, 0, '👍🏽')
                        f:draw()
                    end
                    "#,
                clusters,
            );
            settle(&rt).await;
            assert_eq!(rt.error(), None);
            let drawn = drawn.borrow();
            println!("{clusters} {:?}", drawn[0].symbols);
            assert!(drawn[0].symbols.starts_with(row), "{clusters} {:?}", drawn[0].symbols);
        })
    }
}

#[test]
fn a_span_takes_positions_of_the_buffer() {
    for (span, wrong) in [
        ("{ from = 0, to = 4, style = {} }", "position 4 is not a char boundary"),
        ("{ from = 2, to = 1, style = {} }", "f:line: from 2 is past to 1"),
        ("{ at = 2, style = {} }", "position 2 is not a char boundary"),
    ] {
        run(async {
            let (rt, _keys) = runtime(vec![]);
            let source = format!(
                "return function() gauchito.frame():line(0, 0, gauchito.buffer('xñ'), 0, 0, 8, {{ {span} }}) end"
            );
            boot_drawing(&rt, &source);
            settle(&rt).await;
            let error = rt.error().unwrap();
            assert!(error.contains(wrong), "{error}");
        })
    }
}

#[test]
fn a_color_is_a_name_of_the_reference_a_number_or_six_hex_digits() {
    use gauchito_ui::Color;
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(
            &rt,
            r##"
                return function()
                    local f = gauchito.frame()
                    for i, fg in ipairs({ 'dark-gray', 'Bright_Red', 'grey', 'reset', '#0aFF10', 200 }) do
                        ok, why = pcall(f.text, f, i, 0, 'x', { fg = fg })
                        refused = (refused or '') .. (ok and '' or tostring(why))
                    end
                    for _, fg in ipairs({ 'silver', '12', '#12345', '#+12345', '', true }) do
                        wrong = (wrong or 0) + (pcall(f.text, f, 0, 0, 'x', { fg = fg }) and 0 or 1)
                    end
                    f:draw()
                end
                "##,
        );
        settle(&rt).await;
        assert_eq!(eval::<i64>(&rt, "return wrong"), 6);
        let colors: Vec<_> = drawn.borrow()[0].styles[1..7].iter().map(|style| style.fg).collect();
        assert_eq!(eval::<String>(&rt, "return refused"), "");
        assert_eq!(
            colors,
            [Color::DarkGray, Color::LightRed, Color::Gray, Color::Reset, Color::Rgb(10, 255, 16), Color::Indexed(200)]
                .map(Some)
        );
    })
}
