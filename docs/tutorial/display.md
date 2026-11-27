# Showing a buffer

This step shows a text with a cursor, and quits on ctrl-q:

```lua
local TAB = 8
local buf, sel

local function show()
    local f = gauchito.frame()
    local head = sel.ranges[sel.primary].head
    local line = buf:line_at(head)
    for row = 0, f.h - 1 do
        if row >= buf:line_count() then break end
        local x = f:line(0, row, f.w, buf, row, 0, TAB, nil, row == line and head or nil)
        if x then f:cursor(x, row, 'bar') end
    end
    f:draw()
end

return function()
    buf = gauchito.buf.new('hola\nmundo\n')
    sel = gauchito.selection.new(buf)
    show()

    while true do
        local event = coroutine.yield({ 'input' })
        if event.kind == 'signal' then return end
        if event.kind == 'resize' then show() end
        if event.kind == 'key' then
            if event.ctrl and event.ch == 'q' then return end
            show()
        end
    end
end
```

## The buffer

`gauchito.buf.new(text)` makes a **buffer**, the text being edited. It has no path or name; the
config keeps those next to it. `buf:line_count()` is how many lines it has, and `buf:line_at(pos)`
the line a position is on. Lines count from 0.

## The cursor

`gauchito.selection.new(buf)` makes a **selection** on the buffer, which holds the cursor.
`sel.ranges[sel.primary].head` is where the cursor is, as a position in the text. A selection can
hold several ranges, for multiple cursors; `sel.primary` is the one to follow.

## Drawing

`show()` draws the whole screen from scratch. `f:line(x, y, w, buf, n, col, tw, spans, at)` draws
line `n` of the buffer at row `y`, with tabs `TAB` cells wide. Given a position in `at`, it answers
the screen column where that position landed, and `f:cursor` puts the terminal's cursor there.

Nothing draws on its own: the screen changes only when `f:draw()` runs. It sends only the cells
that changed, so redrawing everything after each event is cheap.

## The loop

`{ 'input' }` answers one event at a time:

- a `key`, with ctrl-q checked as `event.ctrl and event.ch == 'q'`
- a `resize`, after which the screen needs drawing again at the new size
- a `signal`, when the terminal closes or the system asks `gau` to stop. `gau` keeps running until
  the function returns, so the config returns.

See [Text](../concepts/text.md), [Selections](../concepts/selections.md),
[Drawing](../concepts/drawing.md) and [Input](../concepts/input.md).
