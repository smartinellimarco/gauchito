use super::*;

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
