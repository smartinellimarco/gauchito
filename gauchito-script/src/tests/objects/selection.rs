use super::*;

#[test]
fn a_selection_reads_sorted_merged_ranges_and_a_one_based_primary() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buffer()
            buf:apply({ gauchito.splice(0, 0, "hola mundo") })
            local sel = gauchito.selection(buf)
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
            local buf = gauchito.buffer()
            buf:apply({ gauchito.splice(0, 0, "hola") })
            local mine = gauchito.selection(buf)
            local theirs = gauchito.selection(buf)
            mine:set({ { anchor = 2, head = 2 } })
            theirs:set({ { anchor = 2, head = 2 } })
            local _, edits = buf:apply({ gauchito.splice(2, 2, "XY") })
            mine:set({ { anchor = edits[1].new_to, head = edits[1].new_to } })
            buf:apply({ gauchito.splice(0, 0, "!") })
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
            local buf = gauchito.buffer()
            buf:apply({ gauchito.splice(0, 0, "👍a🏽") })
            local sel = gauchito.selection(buf)
            sel:set({ { anchor = 4, head = 4 } })
            buf:apply({ gauchito.splice(4, 5, "") })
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
            local buf = gauchito.buffer('hola')
            local sel = gauchito.selection(buf)
            local range = setmetatable({ anchor = 0 }, {
                __index = function(_, key)
                    if key == 'head' then
                        buf:apply({ gauchito.splice(0, 0, 'ab') })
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

#[test]
fn an_end_goes_before_or_after_what_is_typed_at_it_by_the_gravity_it_was_set_with() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buffer('hola mundo')
            local sel = gauchito.selection(buf)
            local out = { table.concat(sel.ranges[1].gravity, ',') }

            sel:set({
                { anchor = 2, head = 2, gravity = { 'right', 'right' } },
                { anchor = 5, head = 7, gravity = { 'left', 'right' } },
                { anchor = 9, head = 9 },
            })
            buf:apply({ gauchito.splice(2, 2, 'X'), gauchito.splice(5, 5, 'Y'), gauchito.splice(7, 7, 'Z'), gauchito.splice(9, 9, 'W') })

            for _, r in ipairs(sel.ranges) do
                out[#out + 1] = r.anchor .. '-' .. r.head .. ' ' .. table.concat(r.gravity, ',')
            end

            sel:set(sel.ranges)
            out[#out + 1] = table.concat(sel.ranges[1].gravity, ',')
            local function refused(gravity)
                local _, err = pcall(sel.set, sel, { { anchor = 0, head = 0, gravity = gravity } })

                return tostring(err):match('sel:set: [^\n]*')
            end

            out[#out + 1] = refused({ 'up', 'left' })
            out[#out + 1] = refused({ 'left' })
            return table.concat(out, '|')
            "#,
    );

    assert_eq!(
        seen,
        "left,left|3-3 right,right|6-10 left,right|12-12 left,left|right,right|\
         sel:set: gravity is 'left' or 'right', not 'up'|sel:set: gravity is the anchor's and the head's"
    );
}

#[test]
fn a_selection_dumps_the_pins_its_ranges_hold_on_to() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buffer('hola mundo')
            local sel = gauchito.selection(buf)

            sel:set({ { anchor = 7, head = 2 } })

            local cut = buf:apply({ gauchito.splice(0, 5, '') })
            local held = sel:dump()[1]
            local gone = buf:place(held.anchor) .. ' ' .. buf:place(held.head)

            buf:undo({ cut })
            return gone .. ' ' .. buf:place(held.anchor) .. ' ' .. buf:place(held.head)
            "#,
    );

    assert_eq!(seen, "2 0 7 2");
}
