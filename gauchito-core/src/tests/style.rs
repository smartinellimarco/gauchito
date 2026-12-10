use ropey::Rope;

use super::*;

#[test]
fn line_ending_and_final_newline_come_from_the_text() {
    let text = Rope::new();

    assert_eq!(line_ending(&text.slice(..)), None);
    assert!(!ends_with_newline(&text.slice(..)));

    let text = Rope::from_str("a\r\nb\nc");

    assert_eq!(line_ending(&text.slice(..)), Some("crlf"));
    assert!(!ends_with_newline(&text.slice(..)));

    let text = Rope::from_str("a\nb\r\n");

    assert_eq!(line_ending(&text.slice(..)), Some("lf"));
    assert!(ends_with_newline(&text.slice(..)));
}

#[test]
fn a_lone_carriage_return_is_a_line_ending_of_its_own() {
    let text = Rope::from_str("a\rb\nc");

    assert_eq!(line_ending(&text.slice(..)), Some("cr"));

    let text = Rope::from_str("a\rb\r");

    assert_eq!(line_ending(&text.slice(..)), Some("cr"));
    assert!(ends_with_newline(&text.slice(..)));
}

fn indent_of(text: &str) -> Option<Indent> {
    indent(&Rope::from_str(text).slice(..))
}

#[test]
fn indent_reads_spaces_and_their_width() {
    let code = "fn a() {\n    if x {\n        y();\n    }\n}\n\nfn b() {\n    z();\n}\n";

    assert_eq!(indent_of(code), Some(Indent::Spaces(4)));

    let yaml = "a:\n  b:\n    c: 1\n  d: 2\n";

    assert_eq!(indent_of(yaml), Some(Indent::Spaces(2)));
}

#[test]
fn indent_reads_tabs() {
    let code = "func a() {\n\tif x {\n\t\ty()\n\t}\n}\n";

    assert_eq!(indent_of(code), Some(Indent::Tabs));
}

#[test]
fn indent_is_unknown_without_indented_lines_or_a_clear_winner() {
    assert_eq!(indent_of("uno\ndos\ntres\n"), None);
    assert_eq!(indent_of(""), None);

    let mixed = "a\n  b\nc\n    d\ne\n  f\ng\n    h\n";

    assert_eq!(indent_of(mixed), None);
}

#[test]
fn indent_skips_blank_lines_and_discounts_one_space_steps() {
    let commented = "/**\n * doc\n * more\n */\nfn a() {\n\n    b();\n    c();\n}\nfn d() {\n    e();\n}\n";

    assert_eq!(indent_of(commented), Some(Indent::Spaces(4)));
}
