use super::*;

#[test]
fn col_of_and_byte_of_use_the_tab_width_they_are_given() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, '\tb') })
            local zero = pcall(function() return buf:col_of(1, 0) end)
            return buf:col_of(1, 4) .. ',' .. buf:byte_of(0, 2, 4) .. '|'
                .. buf:col_of(1, 2) .. ',' .. buf:byte_of(0, 2, 2) .. '|' .. tostring(zero)
            "#,
    );
    assert_eq!(seen, "4,0|2,1|false");
}
