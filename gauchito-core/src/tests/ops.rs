use super::{Cut, Did, Name, Op, OpId, Pin, decode, encode, pin_from, pin_text, replica};

fn sample() -> Vec<Op> {
    let base = OpId { lamport: 0, replica: 7 };
    let typed = OpId { lamport: 3, replica: u64::MAX };
    let cut = Cut {
        after: Some(Name { op: base, cut: 0, at: 4 }),
        removed: vec![(Name { op: base, cut: 0, at: 5 }, 2)],
        text: "año".into(),
    };
    let start = Cut { after: None, removed: Vec::new(), text: String::new() };

    vec![
        Op { id: typed, seq: 300, did: Did::Edit(vec![cut, start]) },
        Op { id: OpId { lamport: 4, replica: 7 }, seq: 1, did: Did::Undo(vec![typed]) },
    ]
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
    let name = Name { op: OpId { lamport: 3, replica: u64::MAX }, cut: 1, at: 200 };

    for pin in [Pin::Start, Pin::End, Pin::After(name), Pin::Before(name)] {
        assert_eq!(pin_from(&pin_text(pin)), Some(pin));
    }

    assert_eq!(pin_text(Pin::After(name)), "after ffffffffffffffff:3:1:200");

    for text in
        ["", "start ", "after", "after 1:2:3", "after 1:2:3:4:5", "after g:2:3:4", "over 1:2:3:4", "before 1:-2:3:4"]
    {
        assert_eq!(pin_from(text), None, "{text}");
    }
}
