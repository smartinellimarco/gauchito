use super::*;

#[test]
fn grep_answers_the_lines_that_match_under_a_folder() {
    let seen = answered(
        "local lines = coroutine.yield({ 'recv', coroutine.yield({ 'grep', gauchito.argv[1], 'hola' }), all = true })
         local l = lines[2]
         seen = #lines .. ' ' .. l.path .. ':' .. l.line .. ':' .. l.column .. ' ' .. l.text",
    );
    assert_eq!(seen, "2 a.txt:1:5 chau hola");
}

#[test]
fn grep_fails_as_walk_does_on_what_is_not_a_folder() {
    let seen = answered(
        "local none, missing = coroutine.yield({ 'grep', gauchito.argv[1] .. '/nope', 'hola' })
         local _, file = coroutine.yield({ 'grep', gauchito.argv[1] .. '/a.txt', 'hola' })
         seen = tostring(none) .. ' ' .. missing .. ', ' .. file",
    );
    assert_eq!(seen, "nil missing, is not a folder");
}

#[test]
fn a_pattern_that_doesnt_parse_fails_before_anything_is_read() {
    let seen = answered(
        "local none, why = coroutine.yield({ 'grep', gauchito.argv[1], '(' })
         seen = tostring(none) .. ' ' .. tostring(why:find('unclosed group') ~= nil)",
    );
    assert_eq!(seen, "nil true");
}
