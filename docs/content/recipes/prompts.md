+++
title = "Prompts"
weight = 15
+++

## Asking a question

A command can read keys itself, in the middle of running. A question waits for the answer and goes
on:

```lua
local function confirm(question)
    message = question
    show()
    local key = coroutine.yield({ 'input', only = 'key' })
    message = ''
    return key.ch == 'y'
end

-- in the main loop, in place of the tutorial's ctrl-q twice
if event.ctrl and event.ch == 'q' then
    if buf.version == file.saved or confirm('quit without saving? y/n') then return end
end
```

`only = 'key'` takes the next key and leaves every other event in the queue. A resize that arrives
while the question waits is still there for the main loop afterwards.

## Reading a line

A prompt that reads a line, like a search or a command, collects keys until enter or esc:

```lua,check
local function prompt(label)
    local text = ''
    while true do
        message = label .. text
        show()
        local key = coroutine.yield({ 'input', only = 'key' })
        if key.code == 'esc' then message = '' return nil end
        if key.code == 'enter' then message = '' return text end
        if key.code == 'backspace' and #text > 0 then
            text = text:sub(1, utf8.offset(text, -1) - 1)
        elseif key.ch and not key.ctrl and not key.alt then
            text = text .. key.ch
        end
    end
end
```

`utf8.offset(text, -1)` finds where the last character starts, so backspace never cuts a
character in half.

## Nested key readers

Commands that read keys can nest: a prompt opens a picker, which reads its own keys. If a signal
arrives while one of them waits, every level has to unwind back to the main loop. One way: keep a
`quitting` flag, have the function that reads keys answer `esc` while it is set, and let each
level cancel on `esc` as it already does.

```lua,check
local quitting = false
local ESC = { kind = 'key', code = 'esc', ctrl = false, alt = false, shift = false }

local function next_key()
    if quitting then return ESC end
    while true do
        local ev = coroutine.yield({ 'input' })
        if ev.kind == 'key' then return ev end
        if ev.kind == 'signal' then quitting = true return next_key() end
        show()
    end
end
```

Every prompt calls `next_key()` instead of yielding `{ 'input', only = 'key' }`, and the main loop
returns once it sees `quitting`.
