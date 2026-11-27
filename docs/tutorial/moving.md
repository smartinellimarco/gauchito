# Moving

This step adds the arrows, home, end and scrolling. Two variables and two functions come first:

```lua
local top = 0
local goal_column

local function place(position)
    sel:set({ { anchor = position, head = position } })
end

local function vertical(lines, head)
    goal_column = goal_column or buf:col_of(head, TAB)
    local line = buf:line_at(head) + lines
    if line >= 0 and line < buf:line_count() then
        place(buf:byte_of(line, goal_column, TAB))
    end
end
```

`handle` starts with up and down, and gets four more branches before the editing ones:

```lua
local function handle(key, head)
    if key.code == 'up' then return vertical(-1, head) end
    if key.code == 'down' then return vertical(1, head) end
    goal_column = nil

    if key.code == 'left' then
        place(buf:left(head))
    elseif key.code == 'right' then
        place(buf:right(head))
    elseif key.code == 'home' then
        place(buf:bol(buf:line_at(head)))
    elseif key.code == 'end' then
        place(buf:line_end_of(head))
    elseif key.code == 'enter' then
        -- the editing branches from the last step
    end
end
```

`show()` scrolls to keep the cursor on screen:

```lua
local function show()
    local f = gauchito.frame()
    local height = f.h
    local head = sel.ranges[sel.primary].head
    local line = buf:line_at(head)
    if line < top then top = line end
    if line >= top + height then top = line - height + 1 end

    for row = 0, height - 1 do
        local n = top + row
        if n >= buf:line_count() then break end
        local x = f:line(0, row, f.w, buf, n, 0, TAB, nil, n == line and head or nil)
        if x then f:cursor(x, row, 'bar') end
    end
    f:draw()
end
```

## Placing the cursor

`sel:set` replaces the selection's ranges. A range has an `anchor` and a `head`: the head is the
end that moves, the anchor the end that stays while extending a selection. When both are equal,
the range is a plain cursor.

## Lines

`buf:bol(n)` is where line `n` begins, and `buf:line_end_of(pos)` where the line `pos` is on ends,
before its line break.

## Columns

On screen, a tab takes cells up to the next tab stop, `日` takes two, and an accent mark none. The
**column** of a position is the cell where it shows. `buf:col_of(pos, TAB)` answers it, and
`buf:byte_of(n, col, TAB)` answers the position at column `col` of line `n`, or the end of the
line when it is shorter.

Moving up and down remembers the column it started from, the **goal column**, so passing through
a short line doesn't lose it. Any other key clears it.

## Scrolling

`top` is the line on row 0. `show()` moves it just enough to keep the cursor's line visible.
Scrolling and wrapping are up to the config: to wrap, a long line is drawn on several rows, each
with a different `col` and `w`.

See [Text](../concepts/text.md#columns) and [Selections](../concepts/selections.md).
