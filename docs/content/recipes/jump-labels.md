+++
title = "Jump labels"
weight = 31
+++

Jumping to a place on screen in two keys, as leap and flash do in Neovim: type a char, every place
it shows gets a letter, and typing the letter goes there.

## Targets

The places are the matches of the char in the lines on screen. `search` takes the range, so a big
file costs the same as a small one:

```lua,check
local LABELS = 'asdfghjklqwertyuiopzxcvbnm'

local function targets(ch, rows)
    local last = math.min(top + rows, buf:line_count()) - 1
    local escaped = ch:gsub('%p', '\\%0')
    local found = {}
    for _, hit in ipairs(coroutine.yield({ 'search', buf, escaped, buf:bol(top), buf:eol(last) })) do
        if #found == #LABELS then break end
        found[#found + 1] = hit.from
    end
    return found
end
```

## Jumping

`labels` is what `show()` draws while it is set. The second key picks one, and any other key
cancels:

```lua,check
local labels

local function jump(ch, rows)
    labels = targets(ch, rows)
    show()
    local key = coroutine.yield({ 'input', only = 'key' })
    local picked = key.ch and LABELS:find(key.ch, 1, true)
    if picked and labels[picked] then place(labels[picked]) end
    labels = nil
end
```

## Drawing the labels

Each label goes over the char it names. Its cell comes from the line and the column of the
position, the same way the mouse recipe goes from a cell to a position:

```lua
local function draw_labels(f)
    for i, pos in ipairs(labels) do
        local row = buf:line_at(pos) - top
        f:text(buf:col_of(pos, TAB), row, LABELS:sub(i, i), { fg = 'black', bg = 'yellow' })
    end
end

-- at the end of show(), before f:draw()
if labels then draw_labels(f) end
```

The main loop calls `jump(key.ch, f.h - 1)` after the key that starts a jump, with the char that
follows it.
