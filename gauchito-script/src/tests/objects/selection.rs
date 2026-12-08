use super::*;

#[test]
fn a_selection_reads_sorted_merged_ranges_and_a_one_based_primary() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, "hola mundo") })
            local sel = gauchito.selection.new(buf)
            local out = { #sel.ranges, sel.primary, sel.ranges[1].head }
            sel:set({ { anchor = 7, head = 9 }, { anchor = 0, head = 2 }, { anchor = 2, head = 4 } }, 1)
            for _, r in ipairs(sel.ranges) do
                out[#out + 1] = r.anchor .. '-' .. r.head
            end
            out[#out + 1] = sel.primary
            out[#out + 1] = tostring(pcall(function() sel:set({}) end))
            return table.concat(out, ' ')
            "#,
    );
    assert_eq!(seen, "1 1 0 0-2 2-4 7-9 3 false");
}

#[test]
fn a_cursor_set_past_what_it_typed_stays_there_and_nobody_elses_moves() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, "hola") })
            local mine = gauchito.selection.new(buf)
            local theirs = gauchito.selection.new(buf)
            mine:set({ { anchor = 2, head = 2 } })
            theirs:set({ { anchor = 2, head = 2 } })
            local _, edits = buf:apply({ gauchito.splice.new(2, 2, "XY") })
            mine:set({ { anchor = edits[1].new_to, head = edits[1].new_to } })
            buf:apply({ gauchito.splice.new(0, 0, "!") })
            return mine.ranges[1].head .. ' ' .. theirs.ranges[1].head
            "#,
    );
    assert_eq!(seen, "5 3");
}

#[test]
fn a_cursor_left_inside_a_grapheme_reads_where_it_is_drawn() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, "👍a🏽") })
            local sel = gauchito.selection.new(buf)
            sel:set({ { anchor = 4, head = 4 } })
            buf:apply({ gauchito.splice.new(4, 5, "") })
            return sel.ranges[1].head .. ' ' .. buf:col_of(4, 8)
            "#,
    );
    assert_eq!(seen, "0 0");
}

#[test]
fn a_range_whose_table_edits_the_buffer_is_read_before_the_buffer_is_taken() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new('hola')
            local sel = gauchito.selection.new(buf)
            local range = setmetatable({ anchor = 0 }, {
                __index = function(_, key)
                    if key == 'head' then
                        buf:apply({ gauchito.splice.new(0, 0, 'ab') })
                        return 2
                    end
                end,
            })
            sel:set({ range })
            local r = sel.ranges[1]
            return buf:slice(0, buf:len()) .. ' ' .. r.anchor .. '-' .. r.head
            "#,
    );
    assert_eq!(seen, "abhola 0-2");
}
