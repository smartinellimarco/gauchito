+++
title = "External file changes"
weight = 23
+++

## File helpers

Four functions that keep the path, the stamp and the version last saved, for one buffer `buf`.
They replace the inline reading and saving of the tutorial:

```lua,check
local file = {}

function file.open(path)
    local new, how = coroutine.yield({ 'read', path, buffer = true })
    if not new and how ~= 'missing' then return nil, how end
    local stamp = new and how or false       -- a missing file is expected not to exist on save
    new = new or gauchito.buffer()
    file.path, file.stamp, file.saved = path, stamp, new.version
    return new
end

function file.modified()
    return buf.version ~= file.saved
end

function file.save(force)
    local v = buf.version
    local stamp, err =
        coroutine.yield({ 'write', file.path, buf, expected = file.stamp, force = force })
    if not stamp then return nil, err end
    file.stamp, file.saved = stamp, v
    return true
end

function file.reload()
    local new, stamp = coroutine.yield({ 'read', file.path, buffer = true })
    if not new then return nil, stamp end
    buf:replace(new)
    file.stamp, file.saved = stamp, buf.version
    return true
end
```

`file.reload` uses [`buf:replace`](../../reference/buffers/#buf-replace), so cursors on lines that didn't change stay where they were.

## The watcher

A background coroutine waits for the file's stamp to change and posts each change to the main
loop. Another program that saves the file empties it first and writes it after, and `changed` can
answer in between, so `settled` waits until the stamp stays the same for 50 ms before it posts:

```lua,check
local function settled(path, now)
    while true do
        coroutine.yield({ 'sleep', 50 })
        local later = coroutine.yield({ 'stat', path })
        if later == now or later == nil then return now end
        now = later
    end
end

local function watch()
    local since = file.stamp
    while true do
        local now = coroutine.yield({ 'changed', file.path, since = since })
        if now == nil then return end
        since = settled(file.path, now)
        coroutine.yield({ 'post', { kind = 'changed', stamp = since } })
    end
end
```

The main function starts it once the file is open:

```lua
local watcher = coroutine.create(watch)
coroutine.yield(watcher)
```

Your own saves change the file too, so the watcher also posts after each of them. `file.save`
stores the stamp it wrote, so the event of your own save carries the stamp you already hold:

```lua
elseif ev.kind == 'changed' and ev.stamp ~= file.stamp then
    -- someone else changed the file; ev.stamp == false means it was deleted
end
```

`gau` keeps nothing running for the watcher: each `changed` request answers once, and the
`while true` loop asks again. When the config closes the file, or saves it under another name, it
cancels the watcher with `{ 'cancel', watcher }` and starts a new one for the new path.

## Policies

Four policies from other editors for a file that changed on disk while open. They use the helpers,
the watcher, and this question helper:

```lua
local function ask(question)
    message = question
    show()
    local key = coroutine.yield({ 'input', only = 'key' })
    message = ''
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
stamp it answers with `file.stamp`.
