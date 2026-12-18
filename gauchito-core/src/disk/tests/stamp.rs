use std::time::{Duration, UNIX_EPOCH};

use crate::disk::Stamp;

#[test]
fn a_stamp_reads_back_from_its_text() {
    let after = Stamp { modified: UNIX_EPOCH + Duration::new(1_700_000_000, 123_456_789), len: 42 };
    let before = Stamp { modified: UNIX_EPOCH - Duration::new(5, 1), len: 0 };

    assert_eq!(after.to_string().parse::<Stamp>().ok(), Some(after));
    assert_eq!(before.to_string().parse::<Stamp>().ok(), Some(before));
    assert_ne!(after.to_string(), before.to_string());
}

#[test]
fn text_that_is_not_a_stamp_is_refused() {
    for text in ["", "12", ":", "a:1", "1:b", "1:-2", "--1:2", "1:2:3", "340282366920938463463374607431768211455:1"] {
        assert!(text.parse::<Stamp>().is_err(), "{text}");
    }
}
