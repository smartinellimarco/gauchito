use super::*;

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
