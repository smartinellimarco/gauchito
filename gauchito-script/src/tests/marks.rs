use super::*;

fn error(rt: &ScriptRuntime, source: &str) -> String {
    rt.lua.load(source).set_environment(rt.env.clone()).exec().unwrap_err().to_string()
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
