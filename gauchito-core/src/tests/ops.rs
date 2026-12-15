use super::{Anchor, Byte, Cut, Did, Op, OpId, decode, encode, replica};
use crate::names::{Insert, Run};

fn byte(op: OpId, cut: usize, at: usize) -> Byte {
    Byte { insert: Insert { op, cut }, at }
}

fn sample() -> Vec<Op> {
    let base = OpId { lamport: 0, replica: 7 };
    let typed = OpId { lamport: 3, replica: u64::MAX };
    let cut = Cut { after: Some(byte(base, 0, 4)), removed: vec![Run { from: byte(base, 0, 5), len: 2 }] };
    let start = Cut { after: None, removed: Vec::new() };
    let texts = vec!["año".to_string(), String::new()];

    vec![
        Op { id: typed, seq: 300, did: Did::Edit(vec![cut, start]), texts },
        Op { id: OpId { lamport: 4, replica: 7 }, seq: 1, did: Did::Undo(vec![typed]), texts: Vec::new() },
    ]
}

#[test]
fn the_bytes_of_an_op_are_the_ones_a_history_kept_in_a_file_has() {
    let written = [
        0, 3, 255, 255, 255, 255, 255, 255, 255, 255, 255, 1, 172, 2, 2, 1, 0, 7, 0, 4, 1, 0, 7, 0, 5, 2, 4, 97, 195,
        177, 111, 0, 0, 0, 1, 4, 7, 1, 1, 3, 255, 255, 255, 255, 255, 255, 255, 255, 255, 1,
    ];

    assert_eq!(encode(&sample()), written);
    assert_eq!(decode(&written), Some(sample()));
}

#[test]
fn ops_read_back_as_written() {
    assert_eq!(decode(&encode(&sample())), Some(sample()));
    assert_eq!(decode(&[]), Some(Vec::new()));
}

#[test]
fn two_lists_of_ops_joined_are_one_list() {
    let ops = sample();
    let mut joined = encode(&ops[..1]);

    joined.extend(encode(&ops[1..]));
    assert_eq!(decode(&joined), Some(ops));
}

#[test]
fn bytes_that_are_not_ops_are_refused() {
    let whole = encode(&sample());

    for len in 1..whole.len() {
        let cut = decode(&whole[..len]);

        assert!(cut.is_none_or(|ops| ops.len() < 2), "cut at {len}");
    }

    assert_eq!(decode(&[9, 0, 0, 0, 0]), None);
    assert_eq!(decode(&[0, 1, 1, 0, 1, 0, 0, 2, 0xff, 0xff]), None);
}

#[test]
fn two_replicas_get_two_ids() {
    assert_ne!(replica(), replica());
}

#[test]
fn pins_read_back_from_their_text() {
    let name = byte(OpId { lamport: 3, replica: u64::MAX }, 1, 200);

    for pin in [Anchor::Start, Anchor::End, Anchor::After(name), Anchor::Before(name)] {
        assert_eq!(Anchor::parse(&pin.to_string()), Some(pin));
    }

    assert_eq!(Anchor::After(name).to_string(), "after ffffffffffffffff:3:1:200");

    for text in
        ["", "start ", "after", "after 1:2:3", "after 1:2:3:4:5", "after g:2:3:4", "over 1:2:3:4", "before 1:-2:3:4"]
    {
        assert_eq!(Anchor::parse(text), None, "{text}");
    }
}

#[test]
fn a_name_is_text_only_as_its_value_prints_it() {
    assert_eq!(OpId::parse("ff:3"), Some(OpId { lamport: 3, replica: 0xff }));

    for text in ["FF:3", "0ff:3", "+ff:3", "ff:03", "ff:+3", "ff: 3"] {
        assert_eq!(OpId::parse(text), None, "{text}");
    }

    for text in ["after FF:2:3:4", "after 01:2:3:4", "after 1:2:03:4", "after 1:2:3:+4", "after  1:2:3:4", "Start"] {
        assert_eq!(Anchor::parse(text), None, "{text}");
    }
}
