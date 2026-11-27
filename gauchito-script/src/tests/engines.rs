use super::*;

fn answered(source: &str) -> String {
    run(async {
        let dir = scratch_dir("engines");
        std::fs::write(dir.join("a.txt"), "hola\nchau hola\n").unwrap();
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        boot(&rt, &format!("return function() {source} end")).unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        eval::<String>(&rt, "return seen")
    })
}

#[test]
fn search_answers_the_spans_of_each_match_in_a_range() {
    let seen = answered(
        "local buf = gauchito.buf.new('año uno año dos')
         local all = coroutine.yield({ 'search', buf, 'a\\\\w+' })
         local some = coroutine.yield({ 'search', buf, '\\\\w+', 5, 12 })
         local none, err = coroutine.yield({ 'search', buf, '(' })
         seen = all[1].from .. '-' .. all[1].to .. ' ' .. all[2].from .. ' ' .. #some .. ' '
             .. tostring(none) .. ' ' .. tostring(err ~= nil)",
    );
    assert_eq!(seen, "0-4 9 2 nil true");
}

#[test]
fn a_search_from_inside_a_char_is_an_error() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let source = "return function()
            coroutine.yield({ 'search', gauchito.buf.new('ñ'), 'x', 1 })
        end";
        boot(&rt, source).unwrap();
        until_done(&rt).await;
        let error = rt.error().unwrap();
        assert!(error.contains("position 1 is not a char boundary"), "{error}");
    })
}

#[test]
fn match_ranks_the_items_the_matcher_holds() {
    let seen = answered(
        "local m = gauchito.matcher.new({ 'src/main.rs', 'src/lib.rs', 'lib/x' }, { paths = true })
         local hits, total = coroutine.yield({ 'match', m, 'lib', 1 })
         seen = m.len .. ' ' .. total .. ' ' .. hits[1].index .. ' ' .. table.concat(hits[1].positions, ',')",
    );
    assert_eq!(seen, "3 2 2 4,5,6");
}

#[test]
fn grep_answers_the_lines_that_match_under_a_folder() {
    let seen = answered(
        "local lines = coroutine.yield({ 'grep', gauchito.argv[1], 'hola' })
         local l = lines[2]
         seen = #lines .. ' ' .. l.path .. ':' .. l.line .. ':' .. l.column .. ' ' .. l.text",
    );
    assert_eq!(seen, "2 a.txt:1:5 chau hola");
}

#[test]
fn cancelling_a_match_stops_its_worker() {
    let seen = answered(
        "local items = {}
         for i = 1, 200000 do items[i] = 'item number ' .. i end
         local m = gauchito.matcher.new(items)
         local co = coroutine.create(function() coroutine.yield({ 'match', m, 'nmbr', 5 }) seen = 'answered' end)
         coroutine.yield(co)
         coroutine.yield({ 'cancel', co })
         coroutine.yield({ 'sleep', 50 })
         seen = seen or 'cancelled'",
    );
    assert_eq!(seen, "cancelled");
}
