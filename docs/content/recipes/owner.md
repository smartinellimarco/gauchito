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

The owner talks on its own stdin and stdout. Every request of the window carries an `id`, and the
answer carries it back. The owner opens a file into a buffer and answers every op that makes it,
takes the window's ops as they come, and writes the file when asked. Only the owner touches the
disk, so only the owner reloads: it takes the new text in with `buf:replace` and the window gets
it as ops (see [Text from outside](@/concepts/replicas.md#text-from-outside)).

`ask` runs any other request on the owner's machine, which is how a window lists, greps, renames
or removes what is there. Which requests it runs is this config's choice, in `allowed`:

```lua,check
local allowed = { walk = true, grep = true, mkdir = true, rename = true, copy = true, remove = true }

local function owner()
    local window, docs = gauchito.stdio, {}

    local function reply(msg, answer, body)
        answer.id = msg.id
        put(window, answer, body)
    end

    local function open(msg)
        local text, stamp = coroutine.yield({ 'read', msg.path, buffer = true })
        if not text and stamp ~= 'missing' then return reply(msg, { err = stamp }) end
        docs[#docs + 1] = { path = msg.path, stamp = text and stamp or false, link = link(text or gauchito.buffer()) }
        reply(msg, { kind = 'opened', doc = #docs }, docs[#docs].link.buf:ops())
    end

    local function save(msg, d)
        local stamp, err = coroutine.yield({ 'write', d.path, d.link.buf, expected = d.stamp })
        d.stamp = stamp or d.stamp
        reply(msg, { err = err })
    end

    local function reload(msg, d)
        local text, stamp = coroutine.yield({ 'read', d.path })
        if not text then return reply(msg, { err = stamp }) end
        d.link.buf:replace(text)
        d.stamp = stamp
        push(d.link, window, msg.doc)
        reply(msg, {})
    end

    local function ask(msg)
        local request = msg.options
        for i, value in ipairs(msg.args) do
            request[i] = value
        end
        local result, err = coroutine.yield(request)
        reply(msg, { result = result, err = err })
    end

    while true do
        local msg, body = get(window)
        if not msg then return end

        local d = docs[msg.doc]
        if msg.kind == 'open' then
            open(msg)
        elseif msg.kind == 'ops' then
            pull(d.link, body)
        elseif msg.kind == 'save' then
            save(msg, d)
        elseif msg.kind == 'reload' then
            reload(msg, d)
        elseif msg.kind == 'ask' and allowed[msg.args[1]] then
            coroutine.yield(coroutine.create(function() ask(msg) end))
        elseif msg.id then
            reply(msg, { err = 'not allowed' })
        end
    end
end
```

An `ask` runs in a coroutine of its own, so a long listing doesn't hold back the ops. Each message
goes out in one `send`, so two coroutines that answer at once never mix their bytes.

## The window

One coroutine reads the owner. An answer goes to the channel of whoever asked, by its `id`. Ops
are merged as they come, and the main loop hears of them with an event, to draw again. The answer
to `open` carries every op of the owner's buffer, and an empty buffer that merges them is its
replica; the reader makes it, so ops for that file that come right behind find it there:

```lua,check
local remote = { links = {}, waiting = {}, asked = 0 }

local function listen()
    while true do
        local msg, body = get(remote.owner)
        if not msg then
            return coroutine.yield({ 'post', { kind = 'owner', gone = true } })
        end

        if msg.kind == 'opened' then
            local replica = gauchito.buffer()
            replica:merge(body)
            remote.links[msg.doc] = link(replica)
        elseif msg.kind == 'ops' then
            pull(remote.links[msg.doc], body)
            coroutine.yield({ 'post', { kind = 'owner', doc = msg.doc } })
        end

        if msg.id then
            coroutine.yield({ 'send', remote.waiting[msg.id], msg })
            remote.waiting[msg.id] = nil
        end
    end
end

local function request(msg)
    remote.asked = remote.asked + 1
    msg.id = remote.asked
    remote.waiting[msg.id] = gauchito.channel()
    put(remote.owner, msg)
    return coroutine.yield({ 'recv', remote.waiting[msg.id] })
end

local function connect(...)
    remote.owner = coroutine.yield({ 'spawn', ... })
    coroutine.yield(coroutine.create(listen))
end
```

What the editor calls sits on `request`:

```lua,check
local function open_remote(path)
    local answer = request({ kind = 'open', path = path })
    if answer.err then return nil, answer.err end
    return remote.links[answer.doc].buf, answer.doc
end

local function sync()
    for doc, l in pairs(remote.links) do
        push(l, remote.owner, doc)
    end
end

local function save_remote(doc)
    sync()
    local v = remote.links[doc].buf.version
    local answer = request({ kind = 'save', doc = doc })
    if answer.err then return nil, answer.err end
    return v
end

local function reload_remote(doc)
    sync()
    return request({ kind = 'reload', doc = doc }).err
end

local function ask(args, options)
    local answer = request({ kind = 'ask', args = args, options = options or {} })
    return answer.result, answer.err
end
```

The main loop calls `sync` after each key. `save_remote` sends the ops first and then asks: the
owner has every op sent before the request, because a stream keeps its order. It answers the
version that was saved, to compare with `buf.version` later, or `nil` and the reason. On
`'changed on disk'` the config decides, as with a local file; `reload_remote` brings the file's
text in as ops, like any other edit.

`ask` takes a request split in two, since JSON has no table that is both a list and a set of
names:

```lua
local paths = ask({ 'walk', '.' }, { ignore = true })        -- the owner's folder, for a picker
local ok, err = ask({ 'rename', 'old.txt', 'new.txt' })
```

## Putting it together

```lua
return function()
    if gauchito.argv[1] == '--owner' then return owner() end

    connect('gau', '--owner')
    local doc
    buf, doc = open_remote(gauchito.argv[1])
    sel = gauchito.selection(buf)

    show()
    while true do
        local event = coroutine.yield({ 'input' })
        if event.kind == 'key' and event.ctrl and event.ch == 's' then
            local saved, err = save_remote(doc)
            file.saved, message = saved or file.saved, err or 'saved'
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
