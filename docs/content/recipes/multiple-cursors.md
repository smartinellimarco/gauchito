+++
title = "Multiple cursors"
weight = 17
+++

With several ranges in the selection, an edit is one splice per range, all in one batch.

## Editing at every cursor

```lua,check
local function insert(text)
    local splices, ranges = {}, {}
    for i, r in ipairs(sel.ranges) do
        local at = r.head + i * #text
        splices[i] = gauchito.splice(r.head, r.head, text)
        ranges[i] = { anchor = at, head = at }
    end
    buf:apply(splices)
    sel:set(ranges, sel.primary)
end

local function backspace()
    local splices = {}
    local last = 0
    for _, r in ipairs(sel.ranges) do
        local from, to = math.min(r.anchor, r.head), math.max(r.anchor, r.head)
        -- nothing selected: delete the char before
        if from == to and from > 0 then from = buf:left(to) end
        from = math.max(from, last)
        splices[#splices + 1] = gauchito.splice(from, to, '')
        last = to
    end
    buf:apply(splices)
end
```

Text typed at a cursor goes after it, so `insert` moves each cursor to where its text ended.
`sel.ranges` lists the cursors left to right, so cursor `i` is pushed by its own text and by the
text of every cursor before it. Two cursors on one spot each get their text, in that order. A delete
needs nothing, since a cursor on deleted text stays where the text was. A cursor right after a
selection would delete a char the selection already deletes, and two splices that overlap make
`apply` fail, so `last` keeps each delete from reaching into the one before. If deleting the text between
two cursors leaves them on the same spot, they become one.

## Adding a cursor below

```lua,check
local function add_cursor_below()
    local ranges = sel.ranges
    local last = ranges[#ranges].head
    local n = buf:line_at(last) + 1
    if n >= buf:line_count() then return end
    local pos = buf:byte_of(n, buf:col_of(last, TAB), TAB)
    ranges[#ranges + 1] = { anchor = pos, head = pos }
    sel:set(ranges, #ranges)
end
```

`sel.ranges` is a copy, so adding to it changes nothing until [`sel:set`](../../reference/selections/#sel-set).

## Drawing every cursor

A terminal has one cursor. The primary one goes on [`f:cursor`](../../reference/drawing/#f-cursor), and the others are drawn as cells
with a style, through spans:

```lua
local function cursor_spans()
    local spans = {}
    for i, r in ipairs(sel.ranges) do
        if i ~= sel.primary then
            spans[#spans + 1] = { at = r.head, style = { reverse = true } }
        end
    end
    return spans
end

-- in show(), for every line
local x = f:line(0, row, buf, n, 0, TAB, cursor_spans(), n == line and head or nil)
```

A span with `at` colors the cell its position is on, also at the end of a line or of the text (see
[Spans](@/concepts/drawing.md#spans)).
