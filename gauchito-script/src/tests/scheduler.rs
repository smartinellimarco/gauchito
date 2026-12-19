use super::*;

#[test]
fn a_coroutine_handed_over_runs_while_the_caller_goes_on() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                log = {}
                local function job()
                    coroutine.yield({ 'sleep', 30 })
                    table.insert(log, 'job done')
                end
                return function()
                    while true do
                        local key = coroutine.yield({ 'input' })
                        table.insert(log, key.ch)
                        if key.ch == 's' then coroutine.yield(coroutine.create(job)) end
                        if key.ch == 'q' then return end
                    end
                end
                "#,
        )
        .unwrap();
        keys.send(key('s')).unwrap();
        keys.send(key('a')).unwrap();
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return table.concat(log, ',')"), "s,a,job done");

        keys.send(key('q')).unwrap();
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return table.concat(log, ',')"), "s,a,job done,q");
        assert!(rt.done());
    })
}

#[test]
fn returning_from_the_function_ends_the_run_while_others_wait() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                local function forever()
                    while true do coroutine.yield({ 'sleep', 1000000 }) end
                end
                return function()
                    coroutine.yield(coroutine.create(forever))
                    return
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert!(rt.done());
    })
}

#[test]
fn an_error_in_a_background_coroutine_leaves_the_main_one_running() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                return function()
                    coroutine.yield(coroutine.create(function() error('boom') end))
                    failure = coroutine.yield({ 'input' }).message
                    got = coroutine.yield({ 'input' }).ch
                end
                "#,
        )
        .unwrap();
        keys.send(key('a')).unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert!(eval::<String>(&rt, "return failure").contains("boom"));
        assert_eq!(eval::<String>(&rt, "return got"), "a");
    })
}

#[test]
fn a_failing_coroutine_reports_its_error() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, "return function() error('boom') end").unwrap();
        assert!(rt.error().unwrap().contains("boom"));
    })
}

#[test]
fn pcall_catches_an_error_raised_after_a_wait() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                caught = nil
                return function()
                    local ok, err = pcall(function()
                        coroutine.yield({ 'sleep', 5 })
                        error('after the wait')
                    end)
                    caught = not ok and err:match('after the wait')
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert!(rt.done());
        assert_eq!(eval::<String>(&rt, "return caught"), "after the wait");
    })
}

#[test]
fn a_coroutine_of_the_config_keeps_plain_lua_semantics() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                got = {}
                return function()
                    local numbers = coroutine.wrap(function()
                        for i = 1, 3 do coroutine.yield(i) end
                    end)
                    for _ = 1, 3 do table.insert(got, numbers()) end
                end
                "#,
        )
        .unwrap();
        assert!(rt.done());
        assert_eq!(eval::<String>(&rt, "return table.concat(got, ',')"), "1,2,3");
    })
}

#[test]
fn cancel_stops_the_wait_and_closes_the_coroutine() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                reached = false
                return function()
                    local co = coroutine.create(function()
                        coroutine.yield({ 'sleep', 5 })
                        reached = true
                    end)
                    coroutine.yield(co)
                    coroutine.yield({ 'cancel', co })
                    status = coroutine.status(co)
                    coroutine.yield({ 'sleep', 20 })
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return status"), "dead");
        assert!(!eval::<bool>(&rt, "return reached"));
    })
}

#[test]
fn cancel_kills_the_process_and_frees_the_reader() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                return function()
                    local running = coroutine.create(function()
                        coroutine.yield({ 'run', 'sleep', '30' })
                    end)
                    local reading = coroutine.create(function()
                        coroutine.yield({ 'input' })
                    end)
                    coroutine.yield(running)
                    coroutine.yield(reading)
                    coroutine.yield({ 'sleep', 1 })
                    coroutine.yield({ 'cancel', running })
                    coroutine.yield({ 'cancel', reading })
                    got = coroutine.yield({ 'input' }).ch
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        keys.send(key('a')).unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return got"), "a");
    })
}

#[test]
fn a_coroutine_cant_cancel_itself() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, "return function() coroutine.yield({ 'cancel', coroutine.running() }) end").unwrap();
        settle(&rt).await;
        assert!(rt.error().unwrap().contains("can't cancel itself"));
    })
}

#[test]
fn handing_over_a_coroutine_that_already_started_is_an_error() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                return function()
                    local co = coroutine.create(function() coroutine.yield({ 'sleep', 1000000 }) end)
                    coroutine.yield(co)
                    coroutine.yield(co)
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert!(rt.error().unwrap().contains("a coroutine starts once"));
    })
}

#[test]
fn handing_over_a_coroutine_resumed_by_hand_is_an_error() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                return function()
                    local co = coroutine.create(function() coroutine.yield() end)
                    coroutine.resume(co)
                    coroutine.yield(co)
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert!(rt.error().unwrap().contains("a coroutine starts once"));
    })
}

#[test]
fn handing_over_a_finished_coroutine_is_an_error() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                return function()
                    local co = coroutine.create(function() end)
                    coroutine.resume(co)
                    coroutine.yield(co)
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert!(rt.error().unwrap().contains("a coroutine starts once"));
    })
}

#[test]
fn a_coroutine_is_closed_however_it_ends() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        rt.load(
            r#"
                closed = {}
                local function hold(name)
                    return setmetatable({}, { __close = function() table.insert(closed, name) end })
                end
                local function job(name, last)
                    coroutine.yield(coroutine.create(function()
                        local held <close> = hold(name)
                        last()
                    end))
                end
                return function()
                    job('returned', function() end)
                    coroutine.yield({ 'sleep', 1 })
                    job('failed', function() error('boom') end)
                    coroutine.yield({ 'sleep', 1 })
                    job('malformed', function() coroutine.yield({ 'sleep', 1, ms = 1 }) end)
                    coroutine.yield({ 'sleep', 1 })
                    job('waiting', function() coroutine.yield({ 'sleep', 1000000 }) end)
                    coroutine.yield({ 'sleep', 1 })
                end
                "#,
        )
        .unwrap();
        rt.run(None).await.unwrap();
        assert_eq!(eval::<String>(&rt, "return table.concat(closed, ' ')"), "returned failed malformed waiting");
    })
}

#[test]
fn cancel_keeps_working_when_the_config_replaces_close() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                coroutine.close = nil
                return function()
                    local co = coroutine.create(function() coroutine.yield({ 'sleep', 1000000 }) end)
                    coroutine.yield(co)
                    coroutine.yield({ 'cancel', co })
                    status = coroutine.status(co)
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return status"), "dead");
    })
}

#[test]
fn a_cancelled_reader_gives_its_place_at_once() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                return function()
                    local program = coroutine.yield({ 'spawn', 'cat' })
                    local reading = coroutine.create(function() coroutine.yield({ 'recv', program, n = 1 }) end)
                    coroutine.yield(reading)
                    coroutine.yield({ 'sleep', 5 })
                    coroutine.yield({ 'cancel', reading })
                    coroutine.yield({ 'send', program, 'a' })
                    local again = coroutine.create(function() coroutine.yield({ 'recv', program, n = 2 }) end)
                    coroutine.yield(again)
                    coroutine.yield({ 'sleep', 5 })
                    coroutine.yield({ 'cancel', again })
                    got = coroutine.yield({ 'recv', program, n = 1 })
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return got"), "a");
    })
}
