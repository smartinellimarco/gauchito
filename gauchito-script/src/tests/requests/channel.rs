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
         coroutine.yield(coroutine.create(function()
             coroutine.yield({ 'sleep', 10 })
             coroutine.yield({ 'send', ch, sent })
         end))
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
         coroutine.yield(coroutine.create(function()
             coroutine.yield({ 'sleep', 10 })
             coroutine.yield({ 'close', ch })
         end))
         local got = coroutine.yield({ 'recv', ch })
         seen = tostring(got)",
    );

    assert_eq!(seen, "nil");
}

#[test]
fn a_cancelled_reader_leaves_the_value_for_the_next_one() {
    let seen = answered(
        "local ch = gauchito.channel()
         local reader = coroutine.create(function()
             coroutine.yield({ 'recv', ch })
         end)
         coroutine.yield(reader)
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
         coroutine.yield(coroutine.create(function()
             while true do
                 local line = coroutine.yield({ 'recv', cat, upto = '\\n' })
                 local id, text = line:match('^(%d+) (.*)\\n$')
                 coroutine.yield({ 'send', pending[tonumber(id)], text })
             end
         end))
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
fn two_coroutines_cant_read_the_same_channel() {
    let error = failed(
        "local ch = gauchito.channel()
         coroutine.yield(coroutine.create(function()
             coroutine.yield({ 'recv', ch })
         end))
         coroutine.yield({ 'sleep', 10 })
         coroutine.yield({ 'recv', ch })",
    );

    assert!(error.contains("recv: another coroutine is reading"), "{error}");
}

#[test]
fn sending_nothing_is_an_error() {
    let error = failed("coroutine.yield({ 'send', gauchito.channel() })");

    assert!(error.contains("send: nothing to send"), "{error}");
}
