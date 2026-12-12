use super::{Reader, put};

#[test]
fn numbers_and_bytes_read_back_as_written() {
    let numbers = [0, 1, 127, 128, 300, u64::from(u32::MAX), u64::MAX];
    let mut out = Vec::new();

    for &n in &numbers {
        put(&mut out, n);
    }

    out.extend(b"hola");

    let mut reader = Reader::new(&out);

    for &n in &numbers {
        assert_eq!(reader.number(), Some(n));
    }

    assert_eq!(reader.take(4), Some(&b"hola"[..]));
    assert!(reader.is_empty());
}

#[test]
fn reading_past_the_end_answers_nothing() {
    assert_eq!(Reader::new(&[]).number(), None);
    assert_eq!(Reader::new(&[0x80]).number(), None);
    assert_eq!(Reader::new(&[0xff; 11]).number(), None);
    assert_eq!(Reader::new(b"ab").take(3), None);
    assert_eq!(Reader::new(b"ab").take(usize::MAX), None);
}
