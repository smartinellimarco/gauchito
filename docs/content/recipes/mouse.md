+++
title = "Mouse"
weight = 24
+++

Clicking places the cursor, and the wheel scrolls. The mouse starts off, and turning it on stops
the terminal's own selection:

```lua
-- at the start of the main function
gauchito.mouse(true)

-- in the main loop
if event.kind == 'mouse' then
    if event.action == 'press' and event.button == 'left' then
        local n = top + event.y
        if n < buf:line_count() then place(buf:byte_of(n, event.x, TAB)) end
    elseif event.action == 'scroll' and event.direction == 'down' then
        top = math.min(top + 3, buf:line_count() - 1)
    elseif event.action == 'scroll' and event.direction == 'up' then
        top = math.max(top - 3, 0)
    end
    show()
end
```

`event.x` and `event.y` are cells on screen. Only the config knows what it drew where, so turning a
cell into a position is its job: here the text starts at column 0 of row 0, line `top` is on row 0,
and [`buf:byte_of`](../../reference/buffers/#buf-byte_of) turns the column into a position, counting tabs and wide chars. A config with a
gutter subtracts its width from `x`.

The tutorial's `show()` scrolls back to the cursor's line on every draw. With wheel scrolling, it
should only do that after a key moves the cursor.
