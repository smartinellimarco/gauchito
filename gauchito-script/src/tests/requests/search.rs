use super::*;

#[test]
fn search_answers_the_spans_of_each_match_in_a_range() {
    let seen = answered(
        "local buf = gauchito.buffer('año uno año dos')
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
            coroutine.yield({ 'search', gauchito.buffer('ñ'), 'x', 1 })
        end";
        boot(&rt, source).unwrap();
        until_done(&rt).await;
        let error = rt.error().unwrap();
        assert!(error.contains("position 1 is not a char boundary"), "{error}");
    })
}

#[test]
fn a_search_takes_the_first_or_the_last_matches() {
    let seen = answered(
        "local buf = gauchito.buffer('a1 a2 a3')
         local first = coroutine.yield({ 'search', buf, 'a\\\\d', first = 1 })
         local last = coroutine.yield({ 'search', buf, 'a\\\\d', last = 2 })
         seen = first[1].from .. ' ' .. #first .. ' ' .. last[1].from .. ' ' .. #last",
    );
    assert_eq!(seen, "0 1 3 2");
}

#[test]
fn a_search_with_first_and_last_is_an_error() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let source = "return function()
            coroutine.yield({ 'search', gauchito.buffer('a'), 'a', first = 1, last = 1 })
        end";
        boot(&rt, source).unwrap();
        until_done(&rt).await;
        let error = rt.error().unwrap();
        assert!(error.contains("search: first or last, not both"), "{error}");
    })
}
