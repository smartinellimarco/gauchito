use ropey::Rope;
use unicode_segmentation::UnicodeSegmentation;

use crate::grapheme::{next_grapheme_boundary, prev_grapheme_boundary};

fn rope(s: &str) -> Rope {
    Rope::from_str(s)
}

#[test]
fn a_combining_accent_stays_with_its_letter() {
    let r = rope("e\u{301}x");
    assert_eq!(next_grapheme_boundary(&r.slice(..), 0), 3);
    assert_eq!(prev_grapheme_boundary(&r.slice(..), 3), 0);
}

#[test]
fn flags_pair_up_from_the_start_of_the_run() {
    let r = rope("🇦🇷🇨🇭🇺");
    let s = r.slice(..);
    assert_eq!(next_grapheme_boundary(&s, 0), 8);
    assert_eq!(next_grapheme_boundary(&s, 8), 16);
    assert_eq!(next_grapheme_boundary(&s, 16), 20);
    assert_eq!(prev_grapheme_boundary(&s, 20), 16);
    assert_eq!(prev_grapheme_boundary(&s, 16), 8);
    assert_eq!(prev_grapheme_boundary(&s, 8), 0);
}

#[test]
fn an_emoji_zwj_sequence_is_one_grapheme() {
    let r = rope("a👩🏽‍🚀b");
    assert_eq!(next_grapheme_boundary(&r.slice(..), 1), 16);
    assert_eq!(prev_grapheme_boundary(&r.slice(..), 16), 1);
}

#[test]
fn crlf_is_one_grapheme() {
    let r = rope("a\r\nb");
    assert_eq!(next_grapheme_boundary(&r.slice(..), 1), 3);
    assert_eq!(prev_grapheme_boundary(&r.slice(..), 3), 1);
}

// xorshift: deterministic, so a failure reproduces.
fn random(state: &mut u64, bound: usize) -> usize {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state % bound as u64) as usize
}

#[test]
fn boundaries_agree_with_a_walk_over_the_whole_text() {
    // One code point of every grapheme break class.
    const PALETTE: [&str; 24] = [
        "a", "\r", "\n", "\u{301}", "\u{200D}", "\u{200C}", "\u{FE0F}", "🇦", "🇷", "👩", "🏽", "❤",
        "🚀", "\u{915}", "\u{94D}", "\u{93F}", "\u{600}", "\u{1CF5}", "\u{1100}", "\u{1161}",
        "\u{11A8}", "\u{AC00}", "\u{AC01}", "\u{7}",
    ];
    let mut state = 1;

    for _ in 0..100 {
        let mut text = String::new();
        let mut r = Rope::new();

        // Chunks hold up to 1024 bytes; inserting at random spots spreads the text over several.
        for _ in 0..random(&mut state, 1500) {
            let piece = PALETTE[random(&mut state, PALETTE.len())];
            let mut pos = random(&mut state, text.len() + 1);
            while !text.is_char_boundary(pos) {
                pos -= 1;
            }
            text.insert_str(pos, piece);
            r.insert(pos, piece);
        }

        let mut boundaries: Vec<usize> = text.grapheme_indices(true).map(|(i, _)| i).collect();
        boundaries.push(text.len());

        let s = r.slice(..);
        for pos in (0..=text.len()).filter(|&p| text.is_char_boundary(p)) {
            let after = boundaries
                .get(boundaries.partition_point(|&b| b <= pos))
                .copied()
                .unwrap_or(text.len());
            let below = boundaries[..boundaries.partition_point(|&b| b < pos)]
                .last()
                .copied()
                .unwrap_or(0);
            assert_eq!(
                next_grapheme_boundary(&s, pos),
                after,
                "next from {pos} in {text:?}"
            );
            assert_eq!(
                prev_grapheme_boundary(&s, pos),
                below,
                "prev from {pos} in {text:?}"
            );
        }
    }
}

#[test]
fn floor_and_ceil_leave_a_boundary_alone_and_step_out_of_a_grapheme() {
    let rope = Rope::from_str("x👍🏽y");
    let text = rope.slice(..);
    for boundary in [0, 1, 9, 10] {
        assert_eq!(super::floor_grapheme_boundary(&text, boundary), boundary);
        assert_eq!(super::ceil_grapheme_boundary(&text, boundary), boundary);
    }
    assert_eq!(super::floor_grapheme_boundary(&text, 5), 1);
    assert_eq!(super::ceil_grapheme_boundary(&text, 5), 9);
}
