use super::*;

#[test]
fn match_ranks_the_items_the_matcher_holds() {
    let seen = answered(
        "local m = gauchito.matcher({ 'src/main.rs', 'src/lib.rs', 'lib/x' }, { paths = true })
         local hits, total = coroutine.yield({ 'match', m, 'lib', 1 })
         seen = m.len .. ' ' .. total .. ' ' .. hits[1].index .. ' ' .. table.concat(hits[1].positions, ',')",
    );
    assert_eq!(seen, "3 2 2 4,5,6");
}

#[test]
fn a_matcher_takes_more_items_after_it_was_made() {
    let seen = answered(
        "local m = gauchito.matcher({ 'src/main.rs' })
         m:add({ 'src/lib.rs', 'lib/x' })
         local hits, total = coroutine.yield({ 'match', m, 'x', 5 })
         seen = m.len .. ' ' .. total .. ' ' .. hits[1].index",
    );
    assert_eq!(seen, "3 1 3");
}

#[test]
fn cancelling_a_match_stops_its_worker() {
    let seen = answered(
        "local items = {}
         for i = 1, 200000 do items[i] = 'item number ' .. i end
         local m = gauchito.matcher(items)
         local co = coroutine.create(function() coroutine.yield({ 'match', m, 'nmbr', 5 }) seen = 'answered' end)
         coroutine.yield(co)
         coroutine.yield({ 'cancel', co })
         coroutine.yield({ 'sleep', 50 })
         seen = seen or 'cancelled'",
    );
    assert_eq!(seen, "cancelled");
}
