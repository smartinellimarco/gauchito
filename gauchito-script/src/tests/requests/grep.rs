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
fn grep_sends_the_lines_it_finds_into_a_channel() {
    let seen = answered(
        "local found = gauchito.channel()
         coroutine.yield(coroutine.create(function()
             coroutine.yield({ 'grep', gauchito.argv[1], 'hola', into = found })
             coroutine.yield({ 'close', found })
         end))
         local count, last = 0, nil
         while true do
             local lines = coroutine.yield({ 'recv', found })
             if not lines then break end
             count, last = count + #lines, lines[#lines]
         end
         seen = count .. ' ' .. last.path .. ':' .. last.line",
    );
    assert_eq!(seen, "2 a.txt:1");
}
