use ropey::RopeSlice;

use crate::movement::LINES;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Indent {
    Tabs,
    Spaces(usize),
}

const MAX_INDENT: usize = 8;

pub fn line_ending(text: &RopeSlice) -> Option<&'static str> {
    let first = text.bytes().position(|b| b == b'\n' || b == b'\r')?;

    if text.byte(first) == b'\n' {
        return Some("lf");
    }

    if first + 1 < text.len() && text.byte(first + 1) == b'\n' { Some("crlf") } else { Some("cr") }
}

pub fn indent(text: &RopeSlice) -> Option<Indent> {
    let mut votes = [0usize; MAX_INDENT + 1];
    let mut previous = (false, 0);

    for line in text.lines(LINES).take(1000) {
        let mut chars = line.chars().peekable();
        let tabs = chars.peek() == Some(&'\t');
        let lead = if tabs { '\t' } else { ' ' };
        let mut width = 0;

        while chars.peek() == Some(&lead) {
            chars.next();
            width += 1;
        }

        let rest = chars.find(|c| *c != ' ' && *c != '\t');

        if matches!(rest, None | Some('\n' | '\r')) {
            continue;
        }

        let (was_tabs, was_width) = previous;

        if width > was_width && (was_tabs == tabs || was_width == 0) {
            if tabs {
                votes[0] += 1;
            } else if width - was_width <= MAX_INDENT {
                votes[width - was_width] += 1;
            }
        }

        previous = (tabs, width);
    }

    votes[0] *= 2;

    if votes[1] > 1 {
        votes[1] /= 2;
    }

    let (best, &most) = votes.iter().enumerate().max_by_key(|(_, v)| **v)?;
    let runner_up = votes.iter().enumerate().filter(|(i, _)| *i != best).map(|(_, v)| *v).max().unwrap_or(0);

    if most == 0 || runner_up * 3 >= most * 2 {
        return None;
    }

    Some(if best == 0 { Indent::Tabs } else { Indent::Spaces(best) })
}

pub fn ends_with_newline(text: &RopeSlice) -> bool {
    let len = text.len();

    len > 0 && matches!(text.byte(len - 1), b'\n' | b'\r')
}

#[cfg(test)]
#[path = "tests/style.rs"]
mod tests;
