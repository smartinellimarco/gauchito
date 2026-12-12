use super::{Cut, Did, Name, Op, OpId, Pin, decode, decode_pin, encode, encode_pin, replica};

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
        Op { id: typed, did: Did::Edit(vec![cut, start]) },
        Op { id: OpId { lamport: 4, replica: 7 }, did: Did::Undo(vec![typed]) },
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

    assert_eq!(decode(&[9, 0, 0, 0]), None);
    assert_eq!(decode(&[0, 1, 1, 1, 0, 0, 2, 0xff, 0xff]), None);
}

#[test]
fn two_replicas_get_two_ids() {
    assert_ne!(replica(), replica());
}

#[test]
fn pins_read_back_as_written() {
    let name = Name { op: OpId { lamport: 3, replica: 9 }, cut: 1, at: 200 };

    for pin in [Pin::Start, Pin::End, Pin::After(name), Pin::Before(name)] {
        assert_eq!(decode_pin(&encode_pin(pin)), Some(pin));
    }

    assert_eq!(decode_pin(&[]), None);
    assert_eq!(decode_pin(&[0, 0]), None);
    assert_eq!(decode_pin(&[2, 3]), None);
}
