use super::*;

#[test]
fn editorconfig_answers_the_properties_for_a_path() {
    run(async {
        let dir = scratch_dir("editorconfig");
        std::fs::write(
            dir.join(".editorconfig"),
            "root = true\n[*.txt]\nend_of_line = CRLF\nindent_style = tab\n[*.md]\ntab_width = 8\n",
        )
        .unwrap();
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local ec = coroutine.yield({ 'editorconfig', gauchito.argv[1] .. '/notes.txt' })
                    txt = ec.end_of_line .. '|' .. ec.indent_style .. '|' .. ec.indent_size .. '|' .. tostring(ec.tab_width)
                    other = next(coroutine.yield({ 'editorconfig', gauchito.argv[1] .. '/a.rs' })) == nil
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return txt"), "crlf|tab|tab|nil");
        assert!(eval::<bool>(&rt, "return other"));
    })
}

#[test]
fn a_broken_editorconfig_answers_nil_and_a_message() {
    run(async {
        let dir = scratch_dir("editorconfig-broken");
        std::fs::write(dir.join(".editorconfig"), "root = true\n[*.txt]\n= value\n").unwrap();
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local ec, err = coroutine.yield({ 'editorconfig', gauchito.argv[1] .. '/notes.txt' })
                    seen = tostring(ec) .. '|' .. tostring(err ~= nil)
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "nil|true");
    })
}
