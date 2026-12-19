use super::*;

fn failed(source: &str) -> String {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, &format!("return function() {source} end")).unwrap();
        settle(&rt).await;
        rt.error().unwrap()
    })
}

#[test]
fn recv_waits_for_what_another_coroutine_sends_and_gets_the_same_table() {
    let seen = answered(
        "local ch = gauchito.channel()
         local sent = { n = 1 }
         coroutine.yield({ 'start', function()
             coroutine.yield({ 'sleep', 10 })
             coroutine.yield({ 'send', ch, sent })
         end })
         local got = coroutine.yield({ 'recv', ch })
         seen = tostring(got == sent)",
    );

    assert_eq!(seen, "true");
}

#[test]
fn values_sent_before_anyone_reads_come_out_in_order() {
    let seen = answered(
        "local ch = gauchito.channel()
         coroutine.yield({ 'send', ch, 'uno' })
         coroutine.yield({ 'send', ch, 'dos' })
         local first = coroutine.yield({ 'recv', ch })
         local second = coroutine.yield({ 'recv', ch })
         seen = first .. second",
    );

    assert_eq!(seen, "unodos");
}

#[test]
fn close_lets_the_reader_drain_what_is_left_and_then_answers_nil() {
    let seen = answered(
        "local ch = gauchito.channel()
         coroutine.yield({ 'send', ch, 'uno' })
         coroutine.yield({ 'close', ch })
         local first = coroutine.yield({ 'recv', ch })
         local after = coroutine.yield({ 'recv', ch })
         local ok, err = coroutine.yield({ 'send', ch, 'dos' })
         seen = first .. '|' .. tostring(after) .. '|' .. tostring(ok) .. '|' .. err",
    );

    assert_eq!(seen, "uno|nil|nil|closed");
}

#[test]
fn close_wakes_a_reader_that_waits_with_nil() {
    let seen = answered(
        "local ch = gauchito.channel()
         coroutine.yield({ 'start', function()
             coroutine.yield({ 'sleep', 10 })
             coroutine.yield({ 'close', ch })
         end })
         local got = coroutine.yield({ 'recv', ch })
         seen = tostring(got)",
    );

    assert_eq!(seen, "nil");
}

#[test]
fn a_cancelled_reader_leaves_the_value_for_the_next_one() {
    let seen = answered(
        "local ch = gauchito.channel()
         local reader = coroutine.yield({ 'start', function()
             coroutine.yield({ 'recv', ch })
         end })
         coroutine.yield({ 'sleep', 10 })
         coroutine.yield({ 'cancel', reader })
         coroutine.yield({ 'send', ch, 'uno' })
         seen = coroutine.yield({ 'recv', ch })",
    );

    assert_eq!(seen, "uno");
}

#[test]
fn a_reader_spreads_a_program_s_answers_to_whoever_asked() {
    let seen = answered(
        "local cat = coroutine.yield({ 'spawn', 'cat' })
         local pending = {}
         coroutine.yield({ 'start', function()
             while true do
                 local line = coroutine.yield({ 'recv', cat, upto = '\\n' })
                 local id, text = line:match('^(%d+) (.*)\\n$')
                 coroutine.yield({ 'send', pending[tonumber(id)], text })
             end
         end })
         local function ask(id, text)
             pending[id] = gauchito.channel()
             coroutine.yield({ 'send', cat, id .. ' ' .. text .. '\\n' })
             return coroutine.yield({ 'recv', pending[id] })
         end
         seen = ask(1, 'hola') .. ask(2, 'chau')",
    );

    assert_eq!(seen, "holachau");
}

#[test]
fn each_value_goes_to_the_reader_that_waits_longest() {
    let seen = answered(
        "local ch, got = gauchito.channel(), {}
         for name = 1, 3 do
             coroutine.yield({ 'start', function()
                 local value = coroutine.yield({ 'recv', ch })
                 got[#got + 1] = name .. value
             end })
         end
         coroutine.yield({ 'sleep', 10 })
         coroutine.yield({ 'send', ch, 'a' })
         coroutine.yield({ 'send', ch, 'b' })
         coroutine.yield({ 'send', ch, 'c' })
         coroutine.yield({ 'sleep', 10 })
         seen = table.concat(got, ' ')",
    );

    assert_eq!(seen, "1a 2b 3c");
}

#[test]
fn a_cancelled_reader_gives_its_place_to_the_one_behind_it() {
    let seen = answered(
        "local ch = gauchito.channel()
         local first = coroutine.yield({ 'start', function()
             coroutine.yield({ 'recv', ch })
         end })
         coroutine.yield({ 'start', function()
             seen = coroutine.yield({ 'recv', ch })
         end })
         coroutine.yield({ 'sleep', 10 })
         coroutine.yield({ 'cancel', first })
         coroutine.yield({ 'send', ch, 'uno' })
         coroutine.yield({ 'sleep', 10 })",
    );

    assert_eq!(seen, "uno");
}

#[test]
fn a_value_given_to_a_reader_that_is_cancelled_goes_back_to_its_place() {
    let seen = answered(
        "local lock, log = gauchito.channel(), {}
         local waits = coroutine.yield({ 'start', function()
             coroutine.yield({ 'recv', lock })
             log[#log + 1] = 'cancelled'
         end })
         coroutine.yield({ 'sleep', 1 })
         coroutine.yield({ 'send', lock, 'uno' })
         coroutine.yield({ 'send', lock, 'dos' })
         coroutine.yield({ 'cancel', waits })
         log[#log + 1] = coroutine.yield({ 'recv', lock })
         log[#log + 1] = coroutine.yield({ 'recv', lock })
         seen = table.concat(log, ' ')",
    );

    assert_eq!(seen, "uno dos");
}

#[test]
fn close_wakes_every_reader_that_waits() {
    let seen = answered(
        "local ch, woke = gauchito.channel(), 0
         for _ = 1, 2 do
             coroutine.yield({ 'start', function()
                 if coroutine.yield({ 'recv', ch }) == nil then woke = woke + 1 end
             end })
         end
         coroutine.yield({ 'sleep', 10 })
         coroutine.yield({ 'close', ch })
         coroutine.yield({ 'sleep', 10 })
         seen = tostring(woke)",
    );

    assert_eq!(seen, "2");
}

#[test]
fn a_channel_with_one_token_is_a_lock() {
    let seen = answered(
        "local lock, log = gauchito.channel(), {}
         coroutine.yield({ 'send', lock, true })
         for name = 1, 3 do
             coroutine.yield({ 'start', function()
                 coroutine.yield({ 'recv', lock })
                 log[#log + 1] = 'in' .. name
                 coroutine.yield({ 'sleep', 5 })
                 log[#log + 1] = 'out' .. name
                 coroutine.yield({ 'send', lock, true })
             end })
         end
         coroutine.yield({ 'sleep', 60 })
         seen = table.concat(log, ' ')",
    );

    assert_eq!(seen, "in1 out1 in2 out2 in3 out3");
}

#[test]
fn sending_nothing_is_an_error() {
    let error = failed("coroutine.yield({ 'send', gauchito.channel() })");

    assert!(error.contains("send: nothing to send"), "{error}");
}
