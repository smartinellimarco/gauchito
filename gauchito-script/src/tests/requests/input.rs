use super::*;

#[test]
fn keys_sent_before_anyone_asks_are_kept_in_order() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        for c in "abc".chars() {
            keys.send(key(c)).unwrap();
        }
        boot(&rt, EDITOR).unwrap();
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return buf:slice(0, buf:len())"), "abc");
    })
}

#[test]
fn the_end_of_the_terminal_ends_nothing_and_its_signal_still_arrives() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        keys.send(key('a')).unwrap();
        drop(keys);
        boot(
            &rt,
            "return function()
                 seen = coroutine.yield({ 'input' }).ch
                 seen = seen .. coroutine.yield({ 'input' }).name
             end",
        )
        .unwrap();
        settle(&rt).await;
        assert!(!rt.done());
        rt.host.post(crate::Event::Signal("hup"));
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "ahup");
    })
}

#[test]
fn only_leaves_the_other_kinds_queued_in_order() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                seen = {}
                return function()
                    coroutine.yield({ 'post', { kind = 'first' } })
                    coroutine.yield({ 'post', { kind = 'second' } })
                    local key = coroutine.yield({ 'input', only = 'key' })
                    table.insert(seen, key.ch)
                    table.insert(seen, coroutine.yield({ 'input' }).kind)
                    table.insert(seen, coroutine.yield({ 'input' }).kind)
                end
                "#,
        )
        .unwrap();
        keys.send(key('a')).unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return table.concat(seen, ' ')"), "a first second");
    })
}

#[test]
fn a_timeout_answers_nil_and_an_event_in_time_stops_it() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                return function()
                    timed_out = coroutine.yield({ 'input', timeout = 5 }) == nil
                    coroutine.yield({ 'start', function()
                        coroutine.yield({ 'post', { kind = 'key', ch = 'a' } })
                    end })
                    got = coroutine.yield({ 'input', timeout = 5000 }).ch
                end
                "#,
        )
        .unwrap();
        let started = tokio::time::Instant::now();
        settle(&rt).await;
        assert!(eval::<bool>(&rt, "return timed_out"));
        assert_eq!(eval::<String>(&rt, "return got"), "a");
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(rt.done());
    })
}

#[test]
fn a_second_reader_is_an_error_of_that_coroutine() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                return function()
                    coroutine.yield({ 'start', function()
                        coroutine.yield({ 'sleep', 1 })
                        coroutine.yield({ 'input' })
                        reached = true
                    end })
                    failure = coroutine.yield({ 'input', only = 'error' }).message
                    got = coroutine.yield({ 'input' }).ch
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert!(eval::<bool>(&rt, "return reached == nil"));
        assert!(eval::<String>(&rt, "return failure").contains("another coroutine"));
        keys.send(key('a')).unwrap();
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return got"), "a");
    })
}

#[test]
fn a_key_carries_its_code_char_and_modifiers() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        let config = r#"
            seen = {}
            return function()
                while #seen < 4 do
                    local k = coroutine.yield({ 'input' })
                    local flags = (k.shift and 'S' or '') .. (k.alt and 'A' or '') .. (k.ctrl and 'C' or '')
                    seen[#seen + 1] = k.code .. ':' .. (k.ch or '') .. ':' .. flags
                end
            end
        "#;
        boot(&rt, config).unwrap();
        for key in [
            KeyEvent::new(KeyCode::Char('x'), Modifiers::ALT | Modifiers::CONTROL),
            KeyEvent::new(KeyCode::Char('A'), Modifiers::SHIFT),
            KeyEvent::new(KeyCode::BackTab, Modifiers::NONE),
            KeyEvent::new(KeyCode::Function(5), Modifiers::NONE),
        ] {
            keys.send(key).unwrap();
        }
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return table.concat(seen, ' ')"), "char:x:AC char:A:S tab::S f5::");
    })
}

#[test]
fn a_mouse_event_says_what_happened_and_where() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            "seen = {}
             return function()
                 gauchito.mouse(true)
                 for _ = 1, 2 do
                     local m = coroutine.yield({ 'input', only = 'mouse' })
                     seen[#seen + 1] = table.concat({ m.action, tostring(m.button), tostring(m.direction),
                         m.x, m.y, tostring(m.ctrl) }, ' ')
                 end
             end",
        )
        .unwrap();
        for (kind, modifiers) in
            [(MouseEventKind::Down(MouseButton::Left), Modifiers::CONTROL), (MouseEventKind::ScrollUp, Modifiers::NONE)]
        {
            let mouse = MouseEvent { kind, column: 4, row: 2, modifiers };
            keys.0.send(Input::Mouse(mouse)).unwrap();
        }
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(
            eval::<String>(&rt, "return table.concat(seen, '|')"),
            "press left nil 4 2 true|scroll nil up 4 2 false"
        );
    })
}

#[test]
fn a_resize_arrives_as_an_event_with_the_new_size() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            "return function()
                 local ev = coroutine.yield({ 'input', only = 'resize' })
                 seen = ev.kind .. ' ' .. ev.w .. 'x' .. ev.h
             end",
        )
        .unwrap();
        keys.0.send(Input::Resize(100, 30)).unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "resize 100x30");
    })
}

#[test]
fn a_signal_reaches_the_reader_as_an_event() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, "return function() name = coroutine.yield({ 'input', only = 'signal' }).name end").unwrap();
        rt.host.post(crate::Event::Signal("term"));
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return name"), "term");
    })
}

#[test]
fn a_paste_arrives_whole_as_one_event() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            "return function()
                 local ev = coroutine.yield({ 'input', only = 'paste' })
                 seen = ev.kind .. ' ' .. ev.text
             end",
        )
        .unwrap();
        keys.send(key('a')).unwrap();
        keys.0.send(Input::Paste("uno\rdos ñ".into())).unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "paste uno\rdos ñ");
    })
}
