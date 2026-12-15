use super::Vector;

#[test]
fn a_vector_counts_the_ops_of_each_replica() {
    let mut vector = Vector::default();

    vector.add(7);
    vector.add(0xff);
    vector.add(7);

    assert_eq!(vector.count(7), 2);
    assert_eq!(vector.count(0xff), 1);
    assert_eq!(vector.count(8), 0);
}

#[test]
fn a_vector_reads_back_from_its_text_which_two_equal_ones_share() {
    let mut one = Vector::default();
    let mut other = Vector::default();

    one.add(0xff);
    one.add(7);
    other.add(7);
    other.add(0xff);

    assert_eq!(one.to_string(), "7:1 ff:1");
    assert_eq!(one.to_string(), other.to_string());
    assert_eq!(Vector::parse(&one.to_string()), Some(one));
    assert_eq!(Vector::parse(""), Some(Vector::default()));
}

#[test]
fn text_that_is_not_a_vector_is_refused() {
    for text in ["7", "7:", ":1", "g:1", "7:x", "7:0", "7:1 7:2", "7:-1"] {
        assert_eq!(Vector::parse(text), None, "{text}");
    }
}

#[test]
fn a_vector_is_text_only_as_it_prints() {
    for text in ["FF:1", "07:1", "+7:1", "7:01", "7:+1", "ff:1 7:1", "7:1  ff:1", " 7:1", "7:1 "] {
        assert_eq!(Vector::parse(text), None, "{text}");
    }
}
