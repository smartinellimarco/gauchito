+++
title = "Background work"
weight = 12
+++

## Overview

The main function waits for keys. Work that waits on something else at the same time, like
watching the file, a slow formatter or a search while the user types, runs in a coroutine of its
own, in the **background**.

## Starting a coroutine

Create a coroutine and yield it. `gau` starts it, and your function continues right away:

```lua
local co = coroutine.create(function()
    coroutine.yield({ 'sleep', 1000 })
    -- one second later, this runs, while the main loop kept reading keys
end)
coroutine.yield(co)
```

It must be made with `coroutine.create`, and yielded once, before it ever ran. Yielding it again,
or yielding one you already started with `coroutine.resume`, stops yours with
`a coroutine starts once`. Yielding a function from `coroutine.wrap` stops yours with
`unknown request`; `wrap` is for coroutines you drive yourself (see
[Your own coroutines](#your-own-coroutines)).

All coroutines share your variables and take turns on the same thread: one runs until its next
yield, then another. So between two yields, nobody else touches your state.

## Posting events

Only one coroutine at a time may wait on `{ 'input' }`; a second one stops with
`input: another coroutine is reading`. That one is the main loop. A background coroutine reports
back by **posting** an event, a table with a `kind` you choose, to the same queue keys arrive in:

```lua
coroutine.yield({ 'post', { kind = 'formatted', text = out.stdout } })
```

The main loop receives it from `{ 'input' }`, in order with the keys, as the same table:

```lua
local ev = coroutine.yield({ 'input' })
if ev.kind == 'formatted' then ... end
```

A background coroutine can also change your state directly. If it does, it has to call `show()`
itself, since nothing tells the main loop.

## Channels

`post` reaches the main loop. To hand a value to any other coroutine, use a **channel**: one
coroutine waits on it with `recv`, and any other `send`s to it.

```lua
local answers = gauchito.channel()

coroutine.yield(coroutine.create(function()
    local out = coroutine.yield({ 'run', 'git', 'status', '--short' })
    coroutine.yield({ 'send', answers, out.stdout })
end))

local status = coroutine.yield({ 'recv', answers })
```

| Request | What |
|---|---|
| `send` | puts any value but `nil` in the channel and answers `true` at once; the reader gets the same value, a table as the same table |
| `recv` | answers the oldest value, waiting for one if there is none; `nil` once the channel is closed and empty |
| `close` | no more sends: what was sent stays to be read, and a reader waiting on an empty channel gets `nil` |

A channel has no limit, so `send` never waits. After `close`, a `send` answers `nil` and
`'closed'`.

Several coroutines can wait on one channel. Each value goes to one of them, the one that waits
longest, and a cancelled one gives its place to the one behind it. So a channel that holds one
value is a lock: whoever takes the value goes on, the others wait in line, and sending it back
lets the next one in.

```lua,check
local lock, log = gauchito.channel(), {}
coroutine.yield({ 'send', lock, true })

for name = 1, 2 do
    coroutine.yield(coroutine.create(function()
        coroutine.yield({ 'recv', lock })
        log[#log + 1] = name .. ' in'
        coroutine.yield({ 'sleep', 1 })
        log[#log + 1] = name .. ' out'
        coroutine.yield({ 'send', lock, true })
    end))
end

coroutine.yield({ 'sleep', 20 })
assert(table.concat(log, ', ') == '1 in, 1 out, 2 in, 2 out')
```

The same `send`, `recv` and `close` talk to a program started with `spawn` (see
[Tools](@/concepts/tools.md#talking-to-a-program)). One coroutine reads the program and sends each answer on
the channel of whoever asked for it:

```lua
local pending = {}

coroutine.yield(coroutine.create(function()
    while true do
        local line = coroutine.yield({ 'recv', program, upto = '\n' })
        local id, text = line:match('^(%d+) (.*)\n$')
        coroutine.yield({ 'send', pending[tonumber(id)], text })
    end
end))

local function ask(id, text)
    pending[id] = gauchito.channel()
    coroutine.yield({ 'send', program, id .. ' ' .. text .. '\n' })
    return coroutine.yield({ 'recv', pending[id] })
end
```

## When a background coroutine fails

An error in a background coroutine stops only that coroutine. The main loop receives an event
`{ kind = 'error', message = ... }` with the error and where it happened, and everything else goes
on.

A background coroutine that finishes tells nobody, and no request waits for another coroutine to
finish. If something waits for its result, post it or send it on a [channel](#channels) before
returning.

## Cancelling

`coroutine.yield({ 'cancel', co })` stops a background coroutine: whatever it waits on is
abandoned, a program it waits on with `run` is killed, and the coroutine is closed. A write it
started still finishes, so no file is left half written, and so does a `send`, so no program gets
half a message. A program started with `spawn` lives as long as its handle, whatever coroutine
started it.

Use this instead of Lua's `coroutine.close`: `gau` doesn't hear about that one, and the work it
was waiting on would go on. A coroutine can't cancel itself, and cancelling the main function
quits `gau`.

What a coroutine holds that isn't a request of its own, as a job it asked another process for,
it lets go of with Lua's `<close>`: a variable declared so has its `__close` called when the
coroutine ends, cancelled or not. A cancelled coroutine is closed from outside, so its `__close`
can't yield. It leaves a note, and a coroutine that lives on does what takes a request:

```lua,check
local dropped = {}

local function held(job)
    return setmetatable({}, { __close = function() dropped[#dropped + 1] = job end })
end

local waiting = coroutine.create(function()
    local mine <close> = held('search 7')
    coroutine.yield({ 'sleep', 60000 })
end)
coroutine.yield(waiting)
coroutine.yield({ 'sleep', 1 })

coroutine.yield({ 'cancel', waiting })
assert(dropped[1] == 'search 7')
```

So whoever cancels needs to know nothing of what the coroutine was doing.

`run` has no timeout: to give up on a program that hangs, cancel its coroutine. When `gau` quits,
writes in progress finish and everything else is cancelled.

## Timers

`coroutine.yield({ 'sleep', ms })` waits that many milliseconds. Waiting for a pause in typing
before doing something, a **debounce**, is a background coroutine that sleeps and that each new key
cancels and starts again.

## Stale results

Only positions in a selection or a mark follow the text. A request that works on a buffer, like a
search, runs on a copy of the text as it was when you asked, and answers plain numbers. If the user
typed meanwhile, they point at the old text. Keep the [version](@/concepts/edits.md#versions) from when you
asked, and when the answer comes, either drop it:

```lua
local v = buf.version
local hits = coroutine.yield({ 'search', buf, 'TODO' })
if buf.version ~= v then return end   -- the text changed, search again later
```

or move each position to the current text with `buf:map(pos, v, gravity)`:

```lua,check
local buf = gauchito.buffer('hola mundo')
local v = buf.version
buf:apply({ gauchito.splice(0, 0, '¡') })   -- 2 bytes at 0
assert(buf:map(10, v, 'right') == 12)
```

`gravity` decides where it goes if text was inserted exactly at that position: `'left'` before the
new text, `'right'` after. To keep the positions around, make them [marks](@/concepts/marks.md), which follow
the text from then on.

An answer that speaks in lines and columns, as a language server's does, has to be read against
the text it was asked about. `gauchito.buffer(buf)` keeps that text: a buffer with what `buf` holds
now, which costs a pointer and doesn't follow it. Read the answer there, then map it:

```lua,check
local buf = gauchito.buffer('uno\ndos\n')
local asked, v = gauchito.buffer(buf), buf.version

buf:apply({ gauchito.splice(0, 0, 'cero\n') })   -- typed while the answer was on its way

local pos = asked:bol(1)                         -- the answer said line 1, as it was
assert(buf:map(pos, v, 'right') == buf:bol(2))
```

## Your own coroutines

`gau` only answers requests from the coroutines it runs: the main function and the ones you
started by yielding them. A coroutine you create and `coroutine.resume` yourself is plain Lua: its
yields come back to you. If it makes a request, you get the request, and you pass it on and hand
the answer back:

```lua
local co = coroutine.create(function()
    local bytes = coroutine.yield({ 'read', path })
    ...
end)
local _, request = coroutine.resume(co)
coroutine.resume(co, coroutine.yield(request))
```
