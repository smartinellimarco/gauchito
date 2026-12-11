+++
title = "File picker"
weight = 21
+++

A list of the project's files, filtered as the user types, best match first. `picker` is a table
`show()` draws while it is set, and `open(path)` is the config's function that loads a file, like
the start of the tutorial's main function.

```lua,check
local picker

local function pick_file()
    local files = coroutine.yield({ 'walk', gauchito.cwd, ignore = true, exclude = { '.git' } })
    local matcher = gauchito.matcher.new(files, { paths = true })
    picker = { files = files, query = '', selected = 1 }
    picker.hits = coroutine.yield({ 'match', matcher, '', 50 })
    while true do
        show()
        local key = coroutine.yield({ 'input', only = 'key' })
        if key.code == 'esc' then break end
        if key.code == 'enter' then
            local hit = picker.hits[picker.selected]
            if hit then open(files[hit.index]) end
            break
        elseif key.code == 'down' then
            picker.selected = math.min(picker.selected + 1, #picker.hits)
        elseif key.code == 'up' then
            picker.selected = math.max(picker.selected - 1, 1)
        elseif key.code == 'backspace' and #picker.query > 0 then
            picker.query = picker.query:sub(1, utf8.offset(picker.query, -1) - 1)
        elseif key.ch then
            picker.query = picker.query .. key.ch
        end
        picker.hits = coroutine.yield({ 'match', matcher, picker.query, 50 })
    end
    picker = nil
end
```

`walk` lists folders too, ending in `/`; a picker that wants only files filters them out before
making the matcher.

## Drawing it

The picker goes in a region over the text, cleared first so the text doesn't show through. The
selected row is reversed, and the matched characters are underlined:

```lua
local function draw_picker(f)
    local box = f:region(2, 1, f.w - 4, f.h - 3)
    box:clear()
    box:text(0, 0, '> ' .. picker.query)
    for i, hit in ipairs(picker.hits) do
        if i > box.h - 1 then break end
        local path = picker.files[hit.index]
        box:text(0, i, path, i == picker.selected and { reverse = true } or nil)
        for _, p in ipairs(hit.positions) do
            local x = gauchito.width(path:sub(1, p))
            box:text(x, i, path:sub(p + 1, p + 1), { underline = true })
        end
    end
    f:cursor(4 + gauchito.width(picker.query), 1, 'bar')   -- the box's x, then '> '
end

-- at the end of show(), before f:draw()
if picker then draw_picker(f) end
```

`hit.positions` are byte positions in the path, so the column of each is the width of what comes
before it. Underlining one byte is right for ASCII paths; for others, take the whole character
starting at `p`.
