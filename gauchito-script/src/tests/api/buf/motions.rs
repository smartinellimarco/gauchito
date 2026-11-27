use super::*;

#[test]
fn kernels_walk_multibyte_text_by_byte_offsets() {
    let (rt, _keys) = runtime(vec![]);
    eval::<()>(
        &rt,
        r#"
            local buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, "ñandú añejo") })
            assert(buf:char_class(0) == 'word')
            assert(buf:right(7) == 8)
            assert(buf:right(8) == 9)
            assert(buf:left(11) == 9)
            assert(buf:char_class(7) == 'whitespace')
            assert(buf:col_of(11, 8) == 8)
            "#,
    );
}
