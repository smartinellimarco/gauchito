+++
title = "An owner and its windows"
weight = 33
+++

One `gau` can hold the files of a project while another one shows them: the **owner** reads and
writes the disk and has no screen, and the **window** draws and takes the keys. Each has its own
copy of the text, a [replica](@/concepts/replicas.md), so typing never waits for the other side.
The owner is a program the window starts, on this machine or on another one through `ssh`.

Both are the same config. Started with `--owner` it serves; otherwise it is the editor.

## Messages

A message is a line of JSON that says what it is and how many bytes follow it, then those bytes.
The bytes are ops, which are not text, so they travel outside the JSON:

```lua,check
local function put(stream, msg, body)
    body = body or ''
    msg.n = #body
    return coroutine.yield({ 'send', stream, gauchito.json.encode(msg) .. '\n' .. body })
end

local function get(stream)
    local header = coroutine.yield({ 'recv', stream, upto = '\n' })
    if not header then return nil end
    local msg = gauchito.json.decode(header)
    return msg, coroutine.yield({ 'recv', stream, n = msg.n })
end
```

## A link

Each side keeps, for a buffer it shares, the version it last sent from. `push` sends what came
after it. `pull` merges what arrived, and when nothing of its own was waiting to go it moves that
version past the merge, so the ops it just got aren't sent back:

```lua,check
local function link(shared)
    return { buf = shared, sent = shared.version }
end

local function push(l, stream, doc)
    if l.sent == l.buf.version then return end
    local ops = l.buf:ops(l.sent)
    l.sent = l.buf.version
    put(stream, { kind = 'ops', doc = doc }, ops)
end

local function pull(l, ops)
    local nothing_waiting = l.sent == l.buf.version
    local _, edits, err = l.buf:merge(ops)
    if nothing_waiting then l.sent = l.buf.version end
    return edits, err
end
```

## The owner

The owner talks on its own stdin and stdout. It opens a file into a buffer and answers every op
that makes it, takes the window's ops as they come, and writes the file when asked. Only the owner
touches the disk, so only the owner reloads: it takes the new text in with `buf:replace` and the
window gets it as ops (see [Text from outside](@/concepts/replicas.md#text-from-outside)):

```lua,check
local function owner()
    local window, docs = gauchito.stdio, {}

    local function open(path)
        local text, stamp = coroutine.yield({ 'read', path, buffer = true })
        if not text and stamp ~= 'missing' then
            return put(window, { kind = 'failed', err = stamp })
        end
        docs[#docs + 1] = { path = path, stamp = text and stamp or false, link = link(text or gauchito.buffer()) }
        put(window, { kind = 'opened', doc = #docs }, docs[#docs].link.buf:ops())
    end

    local function save(d)
        local stamp, err = coroutine.yield({ 'write', d.path, d.link.buf, expected = d.stamp })
        d.stamp = stamp or d.stamp
        put(window, { kind = 'saved', err = err })
    end

    local function reload(d)
        local text, stamp = coroutine.yield({ 'read', d.path })
        if not text then return put(window, { kind = 'failed', err = stamp }) end
        d.link.buf:replace(text)
        d.stamp = stamp
    end

    while true do
        local msg, body = get(window)
        if not msg then return end

        local d = docs[msg.doc]
        if msg.kind == 'open' then
            open(msg.path)
        elseif msg.kind == 'ops' then
            pull(d.link, body)
        elseif msg.kind == 'save' then
            save(d)
        elseif msg.kind == 'reload' then
            reload(d)
        end

        for doc, each in ipairs(docs) do
            push(each.link, window, doc)
        end
    end
end
```

What a window may ask is what this loop answers: a message it doesn't know does nothing.

## The window

The window starts the owner and asks it for a file. The answer carries every op of the owner's
buffer, and an empty buffer that merges them is its replica:

```lua,check
local remote = {}

local function connect(...)
    remote.owner = coroutine.yield({ 'spawn', ... })
    return remote.owner
end

local function open_remote(path)
    put(remote.owner, { kind = 'open', path = path })
    local msg, ops = get(remote.owner)
    if msg.kind ~= 'opened' then return nil, msg.err end

    local replica = gauchito.buffer()
    replica:merge(ops)
    remote.doc, remote.link = msg.doc, link(replica)
    return replica
end
```

From then on one coroutine reads the owner. It merges the ops that come, and tells the main loop
of each message with an event, so the main loop draws again:

```lua,check
local function listen()
    while true do
        local msg, body = get(remote.owner)
        if not msg then
            return coroutine.yield({ 'post', { kind = 'owner', what = 'gone' } })
        end
        if msg.kind == 'ops' then pull(remote.link, body) end
        coroutine.yield({ 'post', { kind = 'owner', what = msg.kind, err = msg.err } })
    end
end
```

The main loop sends its ops after each key. Saving is sending them and asking: the owner has every
op sent before the request, because a stream keeps its order.

```lua,check
local function sync()
    push(remote.link, remote.owner, remote.doc)
end

local function save_remote()
    sync()
    remote.saving = buf.version
    put(remote.owner, { kind = 'save', doc = remote.doc })
end

local function owner_said(event)
    if event.what == 'saved' and not event.err then
        file.saved = remote.saving
        message = 'saved'
    elseif event.err then
        message = event.err
    end
end
```

On `'changed on disk'` the window asks for a reload with `{ kind = 'reload', doc = remote.doc }`,
and the file's text arrives as ops like any other edit.

## Putting it together

```lua
return function()
    if gauchito.argv[1] == '--owner' then return owner() end

    connect('gau', '--owner')
    buf = open_remote(gauchito.argv[1])
    sel = gauchito.selection(buf)
    coroutine.yield(coroutine.create(listen))

    show()
    while true do
        local event = coroutine.yield({ 'input' })
        if event.kind == 'owner' then
            owner_said(event)
        elseif event.kind == 'key' then
            handle(event, sel.ranges[sel.primary].head)
            sync()
        end
        show()
    end
end
```

## On another machine

The owner is whatever program `connect` starts, so a project on another machine is the same owner
started through `ssh`, with `gau` and this config installed there:

```lua
connect('ssh', 'devbox', 'gau', '--owner')
```

The window keeps its replica, so a key shows at once however slow the line is: only the ops wait
for it. The same goes for `docker exec -i` or `kubectl exec -i`.
