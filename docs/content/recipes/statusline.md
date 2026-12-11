+++
title = "Status line"
weight = 29
+++

A status line with the file on the left and the cursor's place on the right. Each part is a function
that answers a string, so adding one is adding a function to a list:

```lua,check
local function position()
    local head = sel.ranges[sel.primary].head
    local n = buf:line_at(head)
    return (n + 1) .. ':' .. (buf:col_of(head, TAB) + 1)
end

local function progress()
    local n = buf:line_at(sel.ranges[sel.primary].head)
    return math.floor((n + 1) * 100 / buf:line_count()) .. '%'
end

local function name()
    return file.path .. (buf.version ~= file.saved and ' [+]' or '')
end

local LEFT, RIGHT = { name, function() return message end }, { progress, position }

local function joined(parts)
    local texts = {}
    for _, part in ipairs(parts) do
        local text = part()
        if text ~= '' then texts[#texts + 1] = text end
    end
    return table.concat(texts, '  ')
end

local function statusline(f)
    local bar = f:region(0, f.h - 1, f.w, 1)
    local right = joined(RIGHT)
    bar:style({ reverse = true })
    bar:text(1, 0, joined(LEFT))
    bar:text(math.max(f.w - 1 - gauchito.width(right), 0), 0, right)
end
```

`show()` calls `statusline(f)` in place of the four lines that draw the tutorial's status.
[`gauchito.width`](../../reference/drawing/#gauchito-width) counts cells, so the right side lines up with wide chars in it too. The column is
the screen column, the one [`f:line`](../../reference/drawing/#f-line) draws at, so a tab counts as the cells it takes.
