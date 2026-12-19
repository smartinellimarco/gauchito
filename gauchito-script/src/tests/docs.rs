use super::*;

struct Example {
    place: String,
    code: String,
}

pub(super) fn docs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/content")
}

pub(super) fn pages(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();

    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();

        if path.is_dir() {
            found.extend(pages(&path));
        } else if path.extension().is_some_and(|e| e == "md") {
            found.push(path);
        }
    }

    found.sort();

    found
}

fn checked(page: &Path) -> Vec<Example> {
    let text = std::fs::read_to_string(page).unwrap();
    let mut examples = Vec::new();
    let mut open: Option<Example> = None;

    for (n, line) in text.lines().enumerate() {
        if let Some(example) = open.as_mut() {
            if line == "```" {
                examples.extend(open.take());
            } else {
                example.code.push_str(line);
                example.code.push('\n');
            }
        } else if line == "```lua,check" {
            open = Some(Example { place: format!("{}:{}", page.display(), n + 1), code: String::new() });
        }
    }

    examples
}

fn tutorial() -> String {
    let text = std::fs::read_to_string(docs().join("tutorial.md")).unwrap();
    let (_, whole) = text.split_once("## The whole file").unwrap();
    let (_, code) = whole.split_once("```lua\n").unwrap();
    let (code, _) = code.split_once("```").unwrap();

    code.to_string()
}

fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), Modifiers::CONTROL)
}

#[test]
fn every_checked_example_of_the_concepts_runs() {
    let examples: Vec<Example> = pages(&docs().join("concepts")).iter().flat_map(|page| checked(page)).collect();

    assert!(!examples.is_empty());

    for example in examples {
        run(async {
            let (rt, _keys) = runtime(vec![]);

            boot(&rt, &format!("return function()\n{}end", example.code)).unwrap();
            until_done(&rt).await;
            assert_eq!(rt.error(), None, "{}", example.place);
        })
    }
}

#[test]
fn the_tutorial_types_saves_and_quits() {
    run(async {
        let path = scratch_dir("tutorial").join("notes.txt");
        let (rt, keys) = runtime(vec![path.display().to_string()]);

        boot(&rt, &tutorial()).unwrap();

        for key in [key('h'), key('ñ'), KeyEvent::new(KeyCode::Left, Modifiers::NONE), key('i')] {
            keys.send(key).unwrap();
        }

        keys.send(ctrl('s')).unwrap();
        keys.send(ctrl('q')).unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "hiñ");
    })
}

#[test]
fn every_checked_recipe_loads_into_the_tutorial() {
    let tutorial = tutorial();
    let (top, main) = tutorial.split_once("return function()").unwrap();
    let examples: Vec<Example> = pages(&docs().join("recipes")).iter().flat_map(|page| checked(page)).collect();

    assert!(!examples.is_empty());

    for example in examples {
        let source = format!("{top}{}return function(){main}", example.code);

        run(async {
            let (rt, _keys) = runtime(vec![]);

            boot(&rt, &source).unwrap();
            assert_eq!(rt.error(), None, "{}", example.place);
        });
    }
}

fn recipe(page: &str) -> String {
    let mut code = String::new();

    for example in checked(&docs().join("recipes").join(page)) {
        code.push_str(&example.code);
    }

    code
}

async fn drive(page: &str, driver: &str, argv: Vec<String>, typed: Vec<KeyEvent>) {
    let tutorial = tutorial();
    let (top, _) = tutorial.split_once("return function()").unwrap();
    let source = format!("{top}{}return function()\n{driver}\nend\n", recipe(page));
    let (rt, keys) = runtime(argv);

    for key in typed {
        keys.send(key).unwrap();
    }

    boot(&rt, &source).unwrap();
    until_done(&rt).await;
    assert_eq!(rt.error(), None, "{page}");
}

fn named(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, Modifiers::NONE)
}

fn typed(text: &str) -> Vec<KeyEvent> {
    text.chars().map(key).collect()
}

#[test]
fn the_keymaps_recipe_names_keys_and_switches_modes() {
    run(drive(
        "keymaps.md",
        r#"
            local function k(code, ch, mods)
                mods = mods or {}
                return { kind = 'key', code = code, ch = ch, ctrl = mods.ctrl or false, alt = mods.alt or false, shift = mods.shift or false }
            end
            assert(name(k('char', 'a')) == 'a')
            assert(name(k('char', 'A', { shift = true })) == 'A')
            assert(name(k('char', 's', { ctrl = true })) == 'C-s')
            assert(name(k('char', 'x', { alt = true })) == 'A-x')
            assert(name(k('tab', nil, { shift = true })) == 'S-tab')
            assert(name(k('enter')) == 'ret')

            buf = gauchito.buffer('ab')
            sel = gauchito.selection(buf)
            handle(k('char', 'i'), 0)
            assert(mode == 'insert')
            handle(k('char', 'x'), 0)
            assert(buf:slice(0, buf:len()) == 'xab')
            handle(k('esc'), 1)
            assert(mode == 'normal')
            handle(k('char', 'l'), 1)
            assert(sel.ranges[1].head == 2)
        "#,
        vec![],
        vec![],
    ))
}

#[test]
fn the_prompts_recipe_reads_a_line_and_unwinds_on_a_signal() {
    let mut keys = typed("ho");

    keys.push(named(KeyCode::Backspace));
    keys.push(key('i'));
    keys.push(named(KeyCode::Enter));

    run(drive(
        "prompts.md",
        r#"
            buf = gauchito.buffer('')
            sel = gauchito.selection(buf)
            file.path, file.saved = 'notes.txt', buf.version
            assert(prompt('> ') == 'hi')

            quitting = true
            assert(next_key().code == 'esc')
        "#,
        vec![],
        keys,
    ))
}

#[test]
fn the_words_and_lines_recipe_moves_selects_trims_and_deletes() {
    run(drive(
        "text.md",
        r#"
            buf = gauchito.buffer('foo_bar  baz\nqux  \nend')
            sel = gauchito.selection(buf)
            assert(next_word(0) == 9)

            sel:set({ { anchor = 2, head = 2 } })
            select_word()
            assert(sel.ranges[1].anchor == 0 and sel.ranges[1].head == 7)

            trim()
            assert(buf:slice(0, buf:len()) == 'foo_bar  baz\nqux\nend')

            delete_line(buf:bol(1))
            assert(buf:slice(0, buf:len()) == 'foo_bar  baz\nend')
        "#,
        vec![],
        vec![],
    ))
}

#[test]
fn the_multiple_cursors_recipe_edits_at_every_cursor() {
    run(drive(
        "multiple-cursors.md",
        r#"
            buf = gauchito.buffer('ab\ncd\n')
            sel = gauchito.selection(buf)
            sel:set({ { anchor = 1, head = 1 }, { anchor = 4, head = 4 } })
            insert('X')
            assert(buf:slice(0, buf:len()) == 'aXb\ncXd\n')
            assert(sel.ranges[1].head == 2 and sel.ranges[2].head == 6)

            backspace()
            assert(buf:slice(0, buf:len()) == 'ab\ncd\n')

            sel:set({ { anchor = 0, head = 2 }, { anchor = 2, head = 2 } })
            insert('X')
            assert(buf:slice(0, buf:len()) == 'abXX\ncd\n')
            assert(#sel.ranges == 2 and sel.ranges[1].head == 3 and sel.ranges[2].head == 4)

            backspace()
            assert(buf:slice(0, buf:len()) == 'ab\ncd\n')

            sel:set({ { anchor = 0, head = 2 }, { anchor = 2, head = 2 } })
            backspace()
            assert(buf:slice(0, buf:len()) == '\ncd\n')

            sel:set({ { anchor = 1, head = 1 } })
            add_cursor_below()
            assert(#sel.ranges == 2 and sel.ranges[2].head == 4)
        "#,
        vec![],
        vec![],
    ))
}

#[test]
fn the_indentation_recipe_lets_the_editorconfig_win() {
    let dir = scratch_dir("indentation");
    let path = dir.join("main.rs");

    std::fs::write(dir.join(".editorconfig"), "root = true\n\n[*]\nindent_style = tab\nend_of_line = crlf\n").unwrap();

    run(drive(
        "indentation.md",
        r#"
            buf = gauchito.buffer('fn main() {\n    if x {\n        y();\n    }\n}\n')
            local opts = options(gauchito.argv[1])
            assert(opts.indent == '\t')
            assert(opts.newline == '\r\n')
            assert(opts.tab_width == 4)

            local plain = options(nil)
            assert(plain.indent == '    ' and plain.newline == '\n')
        "#,
        vec![path.display().to_string()],
        vec![],
    ))
}

#[test]
fn the_undo_history_recipe_undoes_and_redoes_steps() {
    run(drive(
        "undo-history.md",
        r#"
            buf = gauchito.buffer('hola')
            sel = gauchito.selection(buf)
            local function text() return buf:slice(0, buf:len()) end

            edit({ gauchito.splice(4, 4, ' ') })
            edit({ gauchito.splice(5, 5, 'mundo') })
            commit()
            edit({ gauchito.splice(0, 0, '¡') })

            undo()
            assert(text() == 'hola mundo')
            undo()
            assert(text() == 'hola')
            redo()
            assert(text() == 'hola mundo')
            redo()
            assert(text() == '¡hola mundo')
        "#,
        vec![],
        vec![],
    ))
}

#[test]
fn the_search_recipe_finds_wraps_highlights_and_posts() {
    run(drive(
        "search.md",
        r#"
            buf = gauchito.buffer('TODO a\nTODO b\n')
            sel = gauchito.selection(buf)
            search_next('TODO')
            assert(sel.ranges[1].anchor == 0 and sel.ranges[1].head == 4)
            search_next('TODO')
            assert(sel.ranges[1].anchor == 7)
            search_next('TODO')
            assert(sel.ranges[1].anchor == 0)
            search_next('(')
            assert(message ~= '')

            highlight('TODO')
            assert(#buf:marks_in(matches, 0, buf:len()) == 2)

            search_as_you_type('b')
            local ev = coroutine.yield({ 'input', only = 'hits' })
            assert(#ev.hits == 1 and ev.version == buf.version)
        "#,
        vec![],
        vec![],
    ))
}

#[test]
fn the_file_picker_recipe_opens_what_was_typed() {
    let mut keys = typed("cargo.tom");

    keys.push(named(KeyCode::Enter));

    run(drive(
        "file-picker.md",
        r#"
            buf = gauchito.buffer('')
            sel = gauchito.selection(buf)
            file.path, file.saved = 'notes.txt', buf.version
            open = function(path) opened = path end
            pick_file()
            assert(opened == 'Cargo.toml', tostring(opened))
        "#,
        vec![],
        keys,
    ))
}

#[test]
fn the_external_changes_recipe_saves_hears_another_program_and_reloads() {
    let path = scratch_dir("external").join("notes.txt");

    run(drive(
        "external-changes.md",
        r#"
            local path = gauchito.argv[1]
            buf = file.open(path)
            assert(buf and file.stamp == false)
            sel = gauchito.selection(buf)

            buf:apply({ gauchito.splice(0, 0, 'hola') })
            assert(file.modified())
            assert(file.save())
            assert(not file.modified())

            coroutine.yield({ 'start', watch })
            coroutine.yield({ 'run', 'sh', '-c', 'printf chau > "$0"', path })
            local ev = coroutine.yield({ 'input', only = 'changed' })
            assert(ev.stamp ~= file.stamp)

            assert(file.reload())
            assert(buf:slice(0, buf:len()) == 'chau')
        "#,
        vec![path.display().to_string()],
        vec![],
    ))
}

#[test]
fn the_comments_recipe_toggles_the_lines_of_the_selection() {
    run(drive(
        "comments.md",
        r#"
            buf = gauchito.buffer('a\n  b\n\nc')
            sel = gauchito.selection(buf)
            sel:set({ { anchor = 0, head = buf:len() } })
            toggle_comment('--')
            assert(buf:slice(0, buf:len()) == '-- a\n  -- b\n\n-- c')
            toggle_comment('--')
            assert(buf:slice(0, buf:len()) == 'a\n  b\n\nc')
        "#,
        vec![],
        vec![],
    ))
}

#[test]
fn the_auto_pairs_recipe_inserts_steps_over_and_deletes_a_pair() {
    run(drive(
        "autopairs.md",
        r#"
            buf = gauchito.buffer('')
            sel = gauchito.selection(buf)
            type_char(0, '(')
            assert(buf:slice(0, buf:len()) == '()' and sel.ranges[1].head == 1)
            type_char(1, 'x')
            type_char(2, ')')
            assert(buf:slice(0, buf:len()) == '(x)' and sel.ranges[1].head == 3)
            backspace(2)
            backspace(1)
            assert(buf:slice(0, buf:len()) == '')
        "#,
        vec![],
        vec![],
    ))
}

#[test]
fn the_surround_recipe_adds_a_pair_and_takes_one_away() {
    run(drive(
        "surround.md",
        r#"
            buf = gauchito.buffer('hola mundo')
            sel = gauchito.selection(buf)
            sel:set({ { anchor = 0, head = 4 }, { anchor = 7, head = 7 } })
            surround('(', ')')
            assert(buf:slice(0, buf:len()) == '(hola) mu()ndo')
            sel:set({ { anchor = 1, head = 5 } })
            unsurround()
            assert(buf:slice(0, buf:len()) == 'hola mu()ndo')
        "#,
        vec![],
        vec![],
    ))
}

#[test]
fn the_status_line_recipe_says_where_the_cursor_is() {
    run(drive(
        "statusline.md",
        r#"
            buf = gauchito.buffer('uno\n\tdos\ntres\nfin')
            sel = gauchito.selection(buf)
            file.path, file.saved = 'notes.txt', buf.version
            sel:set({ { anchor = 6, head = 6 } })
            assert(position() == '2:6', position())
            assert(progress() == '50%')
            assert(joined(LEFT) == 'notes.txt')
            statusline(gauchito.frame())
        "#,
        vec![],
        vec![],
    ))
}

#[test]
fn the_completion_recipe_offers_the_words_that_start_with_what_was_typed() {
    let keys = vec![named(KeyCode::Down), named(KeyCode::Enter)];

    run(drive(
        "completion.md",
        r#"
            buf = gauchito.buffer('alpha alpine beta al')
            sel = gauchito.selection(buf)
            file.path, file.saved = 'notes.txt', buf.version
            local words, from = candidates(buf:len())
            assert(#words == 2 and from == 18, #words .. ' ' .. from)
            sel:set({ { anchor = buf:len(), head = buf:len() } })
            complete(buf:len())
            assert(buf:slice(18, buf:len()):find('^alp'), buf:slice(0, buf:len()))
            assert(menu == nil)
        "#,
        vec![],
        keys,
    ))
}

#[test]
fn the_jump_labels_recipe_goes_to_the_place_its_letter_names() {
    run(drive(
        "jump-labels.md",
        r#"
            buf = gauchito.buffer('banana\nabc')
            sel = gauchito.selection(buf)
            file.path, file.saved = 'notes.txt', buf.version
            local found = targets('a', 2)
            assert(#found == 4 and found[3] == 5 and found[4] == 7)
            assert(#targets('.', 2) == 0)
            jump('a', 2)
            assert(sel.ranges[1].head == 5, sel.ranges[1].head)
            assert(labels == nil)
        "#,
        vec![],
        typed("d"),
    ))
}

#[test]
fn the_language_server_recipe_frames_messages_and_pairs_answers_by_id() {
    run(drive(
        "lsp.md",
        r#"
            buf = gauchito.buffer('x')
            local echo = coroutine.yield({ 'spawn', 'cat' })
            write(echo, { id = 7, result = 'ñ' })
            local message = read(echo)
            assert(message.id == 7 and message.result == 'ñ' and message.jsonrpc == '2.0')

            coroutine.yield({ 'start', function() listen(echo) end })
            write(echo, { method = 'window/logMessage', params = { message = 'hi' } })
            local said = coroutine.yield({ 'input', only = 'lsp' })
            assert(said.method == 'window/logMessage' and said.params.message == 'hi')

            local answer = gauchito.channel()
            waiting[41] = answer
            write(echo, { id = 41, result = { contents = { value = 'doc' } } })
            assert(coroutine.yield({ 'recv', answer }).result.contents.value == 'doc')
            coroutine.yield({ 'kill', echo })
        "#,
        vec![],
        vec![],
    ))
}

#[test]
fn the_file_picker_recipe_fills_in_as_the_walk_goes() {
    run(drive(
        "file-picker.md",
        r#"
            local files, matcher = {}, gauchito.matcher({}, { paths = true })
            fill(files, matcher)
            repeat
                coroutine.yield({ 'input', only = 'filled' })
                local hits = coroutine.yield({ 'match', matcher, 'cargotoml', 5 })
            until #hits > 0
            assert(matcher.len == #files)
        "#,
        vec![],
        vec![],
    ))
}
