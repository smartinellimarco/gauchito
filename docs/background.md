# Background work

## Why

Your main function spends its time waiting for keys. Some things need to wait for something else
at the same time: watching the file for changes, a formatter that takes a second, a search that
runs while the user keeps typing. Each of those runs in a coroutine of its own, in the
**background**, while the main function keeps reading keys.

## Starting a coroutine

Create a coroutine and yield it. `gau` starts it, and your function continues right away:

```lua
local co = coroutine.create(function()
    coroutine.yield({ 'sleep', 1000 })
    -- one second later, this runs, while the main loop kept reading keys
end)
coroutine.yield(co)
```

It must be made with `coroutine.create`. `coroutine.wrap` makes a coroutine too, but hands you a
function that resumes it, and keeps the coroutine itself hidden; `gau` needs the coroutine, so
yielding that function stops yours with `unknown request`. `wrap` is for coroutines you drive
yourself, like a generator you loop over:

```lua
local function words(text)
    return coroutine.wrap(function()
        for word in text:gmatch('%S+') do coroutine.yield(word) end
    end)
end

for word in words('hola mundo') do ... end
```

There `coroutine.yield(word)` goes to the `for` loop, which is driving that coroutine, and never
reaches `gau`; [Your own coroutines](#your-own-coroutines) below says more.

All coroutines share your variables and take turns on the same thread: one runs until its next
yield, then another. So between two yields, nobody else touches your state.

## Telling the main loop

Only one coroutine at a time may wait on `{ 'input' }`; a second one stops with
`input: another coroutine is reading`. That one is your main loop. A background coroutine reports
back by **posting** an event, a table with a `kind` you choose, to the same queue keys arrive in:

```lua
coroutine.yield({ 'post', { kind = 'formatted', text = out.stdout } })
```

The main loop receives it from `{ 'input' }`, in order with the keys, as the same table you posted:

```lua
local ev = coroutine.yield({ 'input' })
if ev.kind == 'formatted' then ... end
```

A background coroutine can also change your state directly. If it does, it has to call your
`show()` itself, since nothing tells the main loop.

## Watching a file

[Files](files.md#noticing-changes-on-disk) introduced `changed`. Here it is in a coroutine that
waits for changes and posts them, using the `file` table from that page:

```lua
local function watch()
    local since = file.stamp
    while true do
        local now = coroutine.yield({ 'changed', file.path, since = since })
        since = now
        coroutine.yield({ 'post', { kind = 'changed', stamp = now } })
    end
end

local watcher = coroutine.create(watch)
coroutine.yield(watcher)
```

Your own saves change the file too, so the watcher also posts after each of them. Those are easy
to tell apart: `file.save` stores the stamp it wrote, so the event of your own save carries the
stamp you already hold.

```lua
elseif ev.kind == 'changed' and ev.stamp ~= file.stamp then
    -- someone else changed the file; ev.stamp == false means it was deleted
end
```

`gau` keeps nothing running for the watcher: each `changed` request answers once, and it is the
`while true` loop that asks again, forever. When you close the file, or save it under another name,
cancel it (see [Cancelling](#cancelling)) and start a new one for the new path; otherwise it keeps
watching a file you no longer have open.

## What editors do when a file changes

There is no right answer to "the file changed on disk while it was open", and every editor picks
its own. Here are four, written as configs. They use the `file` table from
[Files](files.md#a-file-table), the watcher above, and this small question helper:

```lua
local function ask(question)
    message = question            -- something show() draws
    show()
    local key = coroutine.yield({ 'input', only = 'key' })
    message = nil
    if key.code ~= 'esc' then return key.ch end
end
```

**Helix: find out when saving.** No watcher at all. Saving refuses, and `:w!` writes over the
change.

```lua
local function save(force)
    local ok, err = file.save(force)
    if err == 'changed on disk' then
        message = 'file modified by an external process, use :w! to overwrite'
    end
end
```

**micro: ask on the next key.** On the first key after the change, micro asks whether to reload.
`y` reloads and loses unsaved changes, `n` keeps your text and accepts the change on disk, so the
next save writes over it, and `esc` also stops asking for this file.

```lua
local pending, never

-- in the main loop
elseif ev.kind == 'changed' and ev.stamp ~= file.stamp then
    if never then file.stamp = ev.stamp else pending = ev.stamp end
elseif ev.kind == 'key' then
    handle(ev)
    if pending then
        local stamp = pending
        pending = nil
        local answer = ask('The file on disk has changed. Reload file? (y,n,esc)')
        if answer == 'y' then
            file.reload()
        else
            file.stamp = stamp
            never = answer == nil
        end
    end
```

**Zed: reload when it's safe, ask when saving.** A file with no unsaved changes reloads at once.
One with unsaved changes is only marked, and `show()` draws a warning on it; saving then asks.

```lua
local conflict = false

-- in the main loop
elseif ev.kind == 'changed' and ev.stamp ~= file.stamp then
    if file.modified() then conflict = true else file.reload() end

local function save()
    if not conflict then return file.save() end
    local answer = ask('This file has changed on disk since you started editing it. '
        .. 'Do you want to overwrite it? (o)verwrite, (d)iscard edits, (c)ancel')
    if answer == 'o' then
        file.save(true)
    elseif answer == 'd' then
        file.reload()
    else
        return
    end
    conflict = false
end
```

**Vim: check when you come back.** Vim checks the file when its terminal window gets the focus
back, and when you run a shell command from it. `gau` doesn't report focus, so a config can't do
the first. `:checktime`, checking on demand, is a command that reads the file and compares the
stamp it answers with yours.

## When a background coroutine fails

An error in a background coroutine stops only that coroutine. The main loop receives an event
`{ kind = 'error', message = ... }` with the error and where it happened, and everything else goes
on. Show it, or ignore it.

A background coroutine that finishes tells nobody, and no request waits for another coroutine to
finish. If something waits for its result, post it before returning.

## Cancelling

`coroutine.yield({ 'cancel', co })` stops a background coroutine: whatever it waits on is
abandoned, a program it started is killed, and the coroutine is closed. A write it started still
finishes, so no file is left half written.

Use this instead of Lua's `coroutine.close`: `gau` doesn't hear about that one, and the work it
was waiting on would go on. A coroutine can't cancel itself, and cancelling your main function
quits `gau`.

`run` has no timeout: to give up on a program that hangs, cancel its coroutine. When `gau` quits,
writes in progress finish and everything else is cancelled.

Search as you type cancels the previous search on every key:

```lua
local searching

local function search_as_you_type(query)
    if searching then coroutine.yield({ 'cancel', searching }) end
    searching = coroutine.create(function()
        local hits = coroutine.yield({ 'search', buf, query })
        coroutine.yield({ 'post', { kind = 'hits', hits = hits } })
    end)
    coroutine.yield(searching)
end
```

## Answers about an old text

A request that works on a buffer, like a search, works on a copy of the text as it was when you
asked. If the user typed meanwhile, the answer's positions describe the old text. Keep the
[version](edits.md#versions) from when you asked, and when the answer comes, either drop it:

```lua
local v = buf.version
local hits = coroutine.yield({ 'search', buf, 'TODO' })
if buf.version ~= v then return end   -- the text changed, search again later
```

or move its positions to the current text with [`buf:map`](undo.md#answers-that-arrive-late).

## Timers

`coroutine.yield({ 'sleep', ms })` waits that many milliseconds. Waiting for a pause in typing
before doing something, a **debounce**, is a background coroutine that sleeps and that each new key
cancels and starts again.

## Your own coroutines

`gau` only answers requests from the coroutines it runs: your main function and the ones you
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
