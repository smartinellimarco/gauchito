use super::*;

#[test]
fn grep_answers_the_lines_that_match_under_a_folder() {
    let seen = answered(
        "local lines = coroutine.yield({ 'grep', gauchito.argv[1], 'hola' })
         local l = lines[2]
         seen = #lines .. ' ' .. l.path .. ':' .. l.line .. ':' .. l.column .. ' ' .. l.text",
    );
    assert_eq!(seen, "2 a.txt:1:5 chau hola");
}
