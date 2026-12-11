+++
title = "A small editor"
weight = 1
+++

This page builds an editor of about a hundred lines: it opens one file, shows it, moves a cursor,
types, saves, and quits. The recipes add to it and use its names: `buf`, `sel`, `file`, `message`,
`top`, `TAB`, `place`, `replace`, `show` and `handle`.

Save each step into `~/.config/gauchito/init.lua` and run `gau notes.txt`.

## A config that quits

A config returns a function, and `gau` quits when it returns (see [The runtime](@/concepts/runtime.md)):

```lua
return function()
    coroutine.yield({ 'input', only = 'key' })
end
```

This one waits for a key and quits. Nothing shows: `gau` draws only what the config draws.

<img class="light" src="../demos/tutorial-quits.gif" alt="Running gau clears the screen and shows nothing, and a key press gives the shell back">
<img class="dark" src="../demos/tutorial-quits-dark.gif" alt="Running gau clears the screen and shows nothing, and a key press gives the shell back">

## Opening the file

The file to edit is the first argument. Reading it is a request, and `buffer = true` makes the
[buffer](@/concepts/text.md) without passing the text through Lua. A file that doesn't exist yet
starts as an empty buffer:

```lua
local buf, sel
local file = {}

return function()
    file.path = gauchito.argv[1] or 'notes.txt'

    local loaded, how = coroutine.yield({ 'read', file.path, buffer = true })
    if loaded then
        buf, file.stamp = loaded, how
    elseif how == 'missing' then
        buf, file.stamp = gauchito.buffer(), false
    else
        error(file.path .. ': ' .. how)
    end
    file.saved = buf.version
    sel = gauchito.selection(buf)

    coroutine.yield({ 'send', gauchito.stdio, file.path .. ': ' .. buf:len() .. ' bytes\n' })
end
```

`file` keeps what the buffer doesn't know: its path, its [stamp](@/concepts/files.md#stamps), and
the [version](@/concepts/edits.md#versions) the buffer had when it was last saved. A selection holds
the cursor, at position 0 to start.

The last line is there to see that it worked. This config never asks for a key or a frame, so
`gau` leaves the terminal alone and the config can print to it: [`gauchito.stdio`](../reference/programs/#gauchito-stdio) is `gau`'s own
output (see [Standard input and output](@/concepts/tools.md#standard-input-and-output)). The next
step puts the main loop in its place.

<img class="light" src="../demos/tutorial-opening.gif" alt="Running gau with a file prints its name and its size in bytes, and with a file that doesn't exist it prints 0 bytes">
<img class="dark" src="../demos/tutorial-opening-dark.gif" alt="Running gau with a file prints its name and its size in bytes, and with a file that doesn't exist it prints 0 bytes">

## Drawing

`show()` makes a frame, draws the lines that fit, a status line under them, and the cursor:

```lua
local TAB = 4
local message = ''
local top = 0

local function show()
    local f = gauchito.frame()
    local rows = f.h - 1
    local head = sel.ranges[sel.primary].head
    local line = buf:line_at(head)

    if line < top then top = line end
    if line >= top + rows then top = line - rows + 1 end

    for row = 0, rows - 1 do
        local n = top + row
        if n >= buf:line_count() then break end
        local x = f:line(0, row, buf, n, 0, TAB, nil, n == line and head or nil)
        if x then f:cursor(x, row, 'bar') end
    end

    local status = f:region(0, f.h - 1, f.w, 1)
    local modified = buf.version ~= file.saved and ' [+]' or ''
    status:style({ reverse = true })
    status:text(1, 0, file.path .. modified .. '  ' .. message)

    f:draw()
end
```

`top` is the first line on screen, moved so the cursor's line shows. [`f:line`](../reference/drawing/#f-line) answers the cell
where `head` landed, and the cursor goes there (see [Drawing](@/concepts/drawing.md)).

<img class="light" src="../demos/tutorial-drawing.gif" alt="The editor showing a file of four lines, with the cursor at its start and the file's name on a reversed status line at the bottom">
<img class="dark" src="../demos/tutorial-drawing-dark.gif" alt="The editor showing a file of four lines, with the cursor at its start and the file's name on a reversed status line at the bottom">

## Moving and typing

Two helpers change the text and the cursor. `place` puts the cursor at a position. `replace`
changes the text from `from` to `to` and puts the cursor after what it put in, which the
[edits](@/concepts/edits.md#what-changed) say:

```lua
local function place(pos)
    sel:set({ { anchor = pos, head = pos } })
end

local function replace(from, to, text)
    local _, edits = buf:apply({ gauchito.splice(from, to, text) })
    if edits[1] then place(edits[1].new_to) end
end
```

Moving up and down keeps the column, counting tabs and wide chars:

```lua
local function vertical(head, dir)
    local n = buf:line_at(head) + dir
    if n < 0 or n >= buf:line_count() then return end
    place(buf:byte_of(n, buf:col_of(head, TAB), TAB))
end
```

`handle` does what a key says. A key that types a char inserts it:

```lua
local function handle(key, head)
    if key.ctrl and key.ch == 's' then
        save()
    elseif key.code == 'left' then
        place(buf:left(head))
    elseif key.code == 'right' then
        place(buf:right(head))
    elseif key.code == 'up' then
        vertical(head, -1)
    elseif key.code == 'down' then
        vertical(head, 1)
    elseif key.code == 'home' then
        place(buf:bol(buf:line_at(head)))
    elseif key.code == 'end' then
        place(buf:eol(buf:line_at(head)))
    elseif key.code == 'enter' then
        replace(head, head, '\n')
    elseif key.code == 'tab' then
        replace(head, head, '\t')
    elseif key.code == 'backspace' then
        replace(buf:left(head), head, '')
    elseif key.code == 'del' then
        replace(head, buf:right(head), '')
    elseif key.ch and not key.ctrl and not key.alt then
        replace(head, head, key.ch)
    end
end
```

[`buf:left`](../reference/buffers/#buf-left) and [`buf:right`](../reference/buffers/#buf-right) step over whole characters, so backspace never cuts `ñ` or an emoji in
half (see [Positions](@/concepts/text.md#positions)).

<img class="light" src="../demos/tutorial-typing.gif" alt="The cursor moves down two lines and to the end, types a word, opens a new line and types on it, then deletes a word with backspace and types another">
<img class="dark" src="../demos/tutorial-typing-dark.gif" alt="The cursor moves down two lines and to the end, types a word, opens a new line and types on it, then deletes a word with backspace and types another">

## Saving

A write says which file it expects to find, the stamp from the last read or write, and refuses if
someone else changed it since (see [Writing](@/concepts/files.md#writing)):

```lua
local function save()
    local v = buf.version
    local stamp, err = coroutine.yield({ 'write', file.path, buf, expected = file.stamp })
    if not stamp then
        message = err
        return
    end
    file.stamp, file.saved = stamp, v
    message = 'saved'
end
```

<img class="light" src="../demos/tutorial-saving.gif" alt="Typing marks the file as changed with a plus on the status line, and ctrl-s takes the mark away and says saved">
<img class="dark" src="../demos/tutorial-saving-dark.gif" alt="Typing marks the file as changed with a plus on the status line, and ctrl-s takes the mark away and says saved">

## The main loop

The function reads events and draws after each one. Ctrl-q quits, and asks for a second ctrl-q
when there are unsaved changes. A paste arrives whole, with its line breaks as the terminal sent
them:

```lua
    local quitting = false
    show()
    while true do
        local event = coroutine.yield({ 'input' })
        local head = sel.ranges[sel.primary].head

        if event.kind == 'key' and event.ctrl and event.ch == 'q' then
            if buf.version == file.saved or quitting then return end
            quitting = true
            message = 'unsaved changes, ctrl-q again to quit'
        elseif event.kind == 'key' then
            quitting = false
            message = ''
            handle(event, head)
        elseif event.kind == 'paste' then
            replace(head, head, (event.text:gsub('\r\n?', '\n')))
        elseif event.kind == 'signal' then
            return
        end

        show()
    end
```

A resize needs nothing of its own: every event ends in `show()`, and a new frame has the new size.

<img class="light" src="../demos/tutorial-quitting.gif" alt="With a change not saved, ctrl-q stays in the editor and the status line asks for ctrl-q again to quit">
<img class="dark" src="../demos/tutorial-quitting-dark.gif" alt="With a change not saved, ctrl-q stays in the editor and the status line asks for ctrl-q again to quit">

## The whole file

```lua
local TAB = 4

local buf, sel
local file = {}
local message = ''
local top = 0

local function place(pos)
    sel:set({ { anchor = pos, head = pos } })
end

local function replace(from, to, text)
    local _, edits = buf:apply({ gauchito.splice(from, to, text) })
    if edits[1] then place(edits[1].new_to) end
end

local function show()
    local f = gauchito.frame()
    local rows = f.h - 1
    local head = sel.ranges[sel.primary].head
    local line = buf:line_at(head)

    if line < top then top = line end
    if line >= top + rows then top = line - rows + 1 end

    for row = 0, rows - 1 do
        local n = top + row
        if n >= buf:line_count() then break end
        local x = f:line(0, row, buf, n, 0, TAB, nil, n == line and head or nil)
        if x then f:cursor(x, row, 'bar') end
    end

    local status = f:region(0, f.h - 1, f.w, 1)
    local modified = buf.version ~= file.saved and ' [+]' or ''
    status:style({ reverse = true })
    status:text(1, 0, file.path .. modified .. '  ' .. message)

    f:draw()
end

local function vertical(head, dir)
    local n = buf:line_at(head) + dir
    if n < 0 or n >= buf:line_count() then return end
    place(buf:byte_of(n, buf:col_of(head, TAB), TAB))
end

local function save()
    local v = buf.version
    local stamp, err = coroutine.yield({ 'write', file.path, buf, expected = file.stamp })
    if not stamp then
        message = err
        return
    end
    file.stamp, file.saved = stamp, v
    message = 'saved'
end

local function handle(key, head)
    if key.ctrl and key.ch == 's' then
        save()
    elseif key.code == 'left' then
        place(buf:left(head))
    elseif key.code == 'right' then
        place(buf:right(head))
    elseif key.code == 'up' then
        vertical(head, -1)
    elseif key.code == 'down' then
        vertical(head, 1)
    elseif key.code == 'home' then
        place(buf:bol(buf:line_at(head)))
    elseif key.code == 'end' then
        place(buf:eol(buf:line_at(head)))
    elseif key.code == 'enter' then
        replace(head, head, '\n')
    elseif key.code == 'tab' then
        replace(head, head, '\t')
    elseif key.code == 'backspace' then
        replace(buf:left(head), head, '')
    elseif key.code == 'del' then
        replace(head, buf:right(head), '')
    elseif key.ch and not key.ctrl and not key.alt then
        replace(head, head, key.ch)
    end
end

return function()
    file.path = gauchito.argv[1] or 'notes.txt'

    local loaded, how = coroutine.yield({ 'read', file.path, buffer = true })
    if loaded then
        buf, file.stamp = loaded, how
    elseif how == 'missing' then
        buf, file.stamp = gauchito.buffer(), false
    else
        error(file.path .. ': ' .. how)
    end
    file.saved = buf.version
    sel = gauchito.selection(buf)

    local quitting = false
    show()
    while true do
        local event = coroutine.yield({ 'input' })
        local head = sel.ranges[sel.primary].head

        if event.kind == 'key' and event.ctrl and event.ch == 'q' then
            if buf.version == file.saved or quitting then return end
            quitting = true
            message = 'unsaved changes, ctrl-q again to quit'
        elseif event.kind == 'key' then
            quitting = false
            message = ''
            handle(event, head)
        elseif event.kind == 'paste' then
            replace(head, head, (event.text:gsub('\r\n?', '\n')))
        elseif event.kind == 'signal' then
            return
        end

        show()
    end
end
```

It has no undo, no search, no mouse and no second file. Each is a recipe.
