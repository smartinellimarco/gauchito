use super::{Replies, replies};

#[test]
fn replies_read_mode_2027_the_cursor_and_the_end() {
    let ghostty = replies(b"\x1b[?2027;2$y\x1b[1;3R\x1b[?62;22c");
    assert_eq!(ghostty, Replies { mode: Some(2), column: Some(3), done: true });

    let xterm = replies(b"\x1b[1;5R\x1b[?65;1;9c");
    assert_eq!(xterm, Replies { mode: None, column: Some(5), done: true });

    let halfway = replies(b"\x1b[?2027;0$y\x1b[1;");
    assert_eq!(halfway, Replies { mode: Some(0), column: None, done: false });
}
