use super::*;

fn error(rt: &ScriptRuntime, source: &str) -> String {
    rt.lua
        .load(source)
        .set_environment(rt.env.clone())
        .exec()
        .unwrap_err()
        .to_string()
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
            local back = buf:apply(buf:inverse({ v }), sel)
            local m = buf:marks(ns, { id })[1]
            local redo = buf:apply(buf:inverse({ back }), sel)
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
            buf:apply(buf:inverse({ v }), mine)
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
            buf:apply(buf:inverse({ buf.version }))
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
fn an_inverse_made_before_another_edit_is_refused() {
    let (rt, _keys) = runtime(vec![]);
    let e = error(
        &rt,
        r#"
            buf = gauchito.buf.new('hola')
            local v = buf:apply({ gauchito.splice.new(0, 0, 'x') })
            local undo = buf:inverse({ v })
            buf:apply({ gauchito.splice.new(0, 0, 'y') })
            buf:apply(undo)
            "#,
    );
    assert!(e.contains("buf:apply: the inverse is older than the text"), "{e}");
}

#[test]
fn a_version_or_an_inverse_of_another_buffer_is_refused() {
    let (rt, _keys) = runtime(vec![]);
    let e = error(
        &rt,
        r#"
            local a, b = gauchito.buf.new('hola'), gauchito.buf.new('chau')
            local v = a:apply({ gauchito.splice.new(0, 0, 'x') })
            b:inverse({ v })
            "#,
    );
    assert!(e.contains("buf:inverse: a version of another buffer"), "{e}");
    let e = error(
        &rt,
        r#"
            local a, b = gauchito.buf.new('hola'), gauchito.buf.new('chau')
            local v = a:apply({ gauchito.splice.new(0, 0, 'x') })
            b:apply(a:inverse({ v }))
            "#,
    );
    assert!(e.contains("buf:apply: an inverse of another buffer"), "{e}");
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
            buf:inverse({ v })
            "#,
    );
    assert!(e.contains("buf:inverse: that version was forgotten"), "{e}");
    let e = error(&rt, "local b = gauchito.buf.new('hola'); b:inverse({ b.version })");
    assert!(e.contains("buf:inverse: the version a buffer starts at has no batch"), "{e}");
    let e = error(&rt, "local b = gauchito.buf.new('hola'); b:map(0, b.version, 'up')");
    assert!(e.contains("buf:map: gravity is 'left' or 'right', not 'up'"), "{e}");
}
