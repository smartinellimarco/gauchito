use super::{Reader, put, put_all, put_text};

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

#[test]
fn a_number_has_one_form() {
    let mut most = vec![0xff; 9];
    let mut over = vec![0x80; 9];

    most.push(0x01);
    over.push(0x02);

    assert_eq!(Reader::new(&most).number(), Some(u64::MAX));
    assert_eq!(Reader::new(&over).number(), None);
    assert_eq!(Reader::new(&[0x80, 0x00]).number(), None);
    assert_eq!(Reader::new(&[0x81, 0x80, 0x00]).number(), None);
    assert_eq!(Reader::new(&[0x00]).number(), Some(0));
}

#[test]
fn a_list_and_a_text_read_back_as_written() {
    let mut out = Vec::new();

    put_all(&mut out, [3u64, 300, 0].iter(), |out, &n| put(out, n));
    put_text(&mut out, "año");

    let mut reader = Reader::new(&out);

    assert_eq!(reader.list(|reader| reader.number()), Some(vec![3, 300, 0]));
    assert_eq!(reader.text(), Some("año".to_string()));
    assert!(reader.is_empty());
    assert_eq!(Reader::new(&[2, 1]).list(|reader| reader.number()), None);
    assert_eq!(Reader::new(&[2, 0xff, 0xfe]).text(), None);
}
