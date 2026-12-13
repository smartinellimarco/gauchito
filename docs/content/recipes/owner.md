+++
title = "An owner and its windows"
weight = 33
+++

One `gau` can hold the files of a folder while others show them: the **owner** reads and writes
the disk and has no screen, and each **window** draws and takes the keys. Every window has its own
copy of the text, a [replica](@/concepts/replicas.md), so typing never waits for anyone.

All of them are the same config, started three ways:

| Started with | It is |
|---|---|
| nothing | a window |
| `--owner` | the owner, which listens on a [socket](@/concepts/tools.md#sockets) |
| `--bridge` | what `ssh` runs on another machine: it passes messages between its stdin and stdout and the owner there |

A window never asks you to start the other two. It starts the owner when nobody listens, here or
on the other machine.

Two things carry the whole page. A text is a **document**: a name and its ops. A window has it, the
owner has it while some window does, and a file in the state folder keeps it between runs. Whenever
two of them meet they do the same thing: say the name and the
[vector](@/concepts/replicas.md#meeting) they have and get the ops they lack. And everything else a
window wants from the owner's machine is a **request** with an id, which the owner answers once,
or in parts.

## Messages

A message is a line of JSON that says what it is and how many bytes follow it, then those bytes.
Ops and the bytes of a file are not text, so they travel outside the JSON:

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

Each side keeps, for a document it shares with someone, the version it last sent from. `push` sends
what came after it. `pull` merges what arrived, and when nothing of its own was waiting to go it
moves that version past the merge, so the ops it just got aren't sent back:

```lua,check
local function link(shared, name)
    return { buf = shared, name = name, sent = shared.version, notes = {} }
end

local function push(l, stream, path)
    if l.sent == l.buf.version then return end
    local ops = l.buf:ops(l.sent)
    l.sent = l.buf.version
    put(stream, { kind = 'ops', path = path }, ops)
end

local function pull(l, ops)
    local nothing_waiting = l.sent == l.buf.version
    local _, edits, err = l.buf:merge(ops)
    if nothing_waiting then l.sent = l.buf.version end
    return edits, err
end
```

## What the owner says about a document

The owner can know things about a text that every window wants to show, as what a language
server found in it. Those are **notes**: a list under a name, each with the
[pins](@/concepts/replicas.md#positions-across-replicas) of where it is. `tell` sends a list to
every window of a document and keeps it for the ones that come later. A pin means the same in
every replica and follows the text, so a note stays on its text in each window, whatever was typed
since.

`follow` is where a config hooks what it runs at the owner: `opened` when a document comes to
memory, `changed` after each merge, with the edits it made, and `closed` when it is let go of:

```lua,check
local follow = { opened = function() end, changed = function() end, closed = function() end }

local function tell(d, msg)
    msg.kind, msg.path = 'notes', d.path
    d.notes[msg.of] = msg
    for window in pairs(d.links) do
        put(window, msg)
    end
end
```

## Reaching the owner

The owner listens on a socket in the state folder. Its name carries `gau`'s version and a checksum
of this config's text, so a window only ever talks to an owner that runs the same `gau` and the
same config; after an update, the old owner serves its old windows and leaves with them. It
carries a checksum of the folder `gau` started in too: each folder has its owner, so a path that
doesn't start at the root means the same file to a window and to its owner. `reach`
connects to it. When nobody listens it starts one, this very `gau`, detached through a shell so it
stays when the window quits, and connects once it is up. Several windows that start at once each
start an owner, and only one of those gets to listen. An owner that can't listen says why on its
output, which goes to a file next to the socket, and `reach` answers that when no owner came up:

```lua,check
local LINGER = 60000
local socket

local function checksum(text)
    local a, b = 1, 0
    for i = 1, #text do
        a = (a + text:byte(i)) % 65521
        b = (b + a) % 65521
    end
    return string.format('%04x%04x', b, a)
end

local function socket_path()
    if socket then return socket end

    local config = coroutine.yield({ 'read', gauchito.config })
    local mark = checksum(config) .. checksum(gauchito.cwd)
    socket = string.format('%s/owner-%s-%s.sock', gauchito.dirs.state, gauchito.version, mark)
    return socket
end

local function reach()
    local owner = coroutine.yield({ 'connect', socket_path() })
    if owner then return owner end

    local start = '"$0" -c "$1" --owner </dev/null >"$2" 2>&1 &'
    local said = gauchito.dirs.state .. '/owner.log'
    coroutine.yield({ 'mkdir', gauchito.dirs.state, parents = true })
    coroutine.yield({ 'run', 'sh', '-c', start, gauchito.exe, gauchito.config, said })

    for _ = 1, 200 do
        coroutine.yield({ 'sleep', 20 })
        owner = coroutine.yield({ 'connect', socket_path() })
        if owner then return owner end
    end
    return nil, coroutine.yield({ 'read', said })
end
```

## A document between runs

The owner keeps a document in two files of the state folder: its ops, and a head with its name,
the stamp of its file and the vector it had when the file was last written. `kept` makes the
document again from them:

```lua,check
local HISTORY = 8

local function history_file(path)
    if path:sub(1, 1) ~= '/' then path = gauchito.cwd .. '/' .. path end
    return string.format('%s/history/%s-%s', gauchito.dirs.state, checksum(path), path:match('[^/]*$'))
end

local function keep_ops(d)
    coroutine.yield({ 'write', history_file(d.path) .. '.ops', d.buf:ops(), force = true, parents = true })
end

local function keep_head(d)
    local head = { path = d.path, name = d.name, stamp = d.stamp and tostring(d.stamp), saved = d.saved }
    coroutine.yield({ 'write', history_file(d.path) .. '.json', gauchito.json.encode(head), force = true })
end

local function kept(path)
    local head = coroutine.yield({ 'read', history_file(path) .. '.json' })
    local ops = head and coroutine.yield({ 'read', history_file(path) .. '.ops' })
    head = ops and gauchito.json.decode(head)
    if not head or head.path ~= path then return nil end

    local shared = gauchito.buffer()
    if not shared:merge(ops) then return nil end

    local stamp = head.stamp and gauchito.stamp(head.stamp) or false
    return { path = path, name = head.name, buf = shared, stamp = stamp, saved = head.saved, size = #ops }
end
```

The ops are always written before the head. So whenever the owner stops, what the head says was
saved is in the ops next to it, and ops that came after it only make the document read as changed.

## The owner

The owner has a document in memory while a window has it open, and a link for each of those
windows. Ops from one window are merged and pushed to the others.

A document is **clean** when its vector is the one it had at the last write of its file. `load`
makes the document a window asks for: the kept one, or the file's text under a new name. When
there is no file and nothing was kept, it is the document the window brings to the meeting: an
empty buffer under that window's name, which the window's ops then fill. A clean
document whose file changed since takes the file's text in with `buf:replace`, as
[text from outside](@/concepts/replicas.md#text-from-outside). A clean document whose history
outgrew its text `HISTORY` times over starts again under a new name, which is how the past is let
go.

Only the owner touches the disk. A save writes the ops, then the file, then the head, and tells
every window the vector that was saved. Each document has a `turn`, a
[channel that holds one value](@/concepts/background.md#channels): a save, a reload and a merge take
it through `hold`, which gives it back also when the work fails, so the text holds still while it
is written. A window lets go of a document with `close`, or by leaving. When the last one does,
the document is written to the state folder and let go of.

`ask` runs a request on the owner's machine, which is how a window reads, lists, greps, renames or
runs what is there. Which requests it runs is this config's choice, in `allowed`. A name can also
hold a function there, and then asking for it calls that function at the owner:

```lua,check
local allowed = { read = true, write = true, stat = true, walk = true, grep = true, run = true, watch = true }
allowed.mkdir, allowed.rename, allowed.copy, allowed.remove = true, true, true, true

local function owner()
    local docs, asks, windows, left, named = {}, {}, 0, 0, 0
    local session = os.time() .. '-' .. math.random(1 << 30)
    local door, why = coroutine.yield({ 'listen', socket_path() })
    if not door then return coroutine.yield({ 'send', gauchito.stdio, why .. ': ' .. socket_path() }) end

    local function reply(window, msg, answer, body)
        answer.id = msg.id
        if not pcall(put, window, answer, body) then put(window, { id = msg.id, err = 'not text' }) end
    end

    local function share(d)
        local links = {}
        for window, l in pairs(d.links) do
            links[#links + 1] = { window, l }
        end
        for _, each in ipairs(links) do
            push(each[2], each[1], d.path)
        end
    end

    local function turn()
        local free = gauchito.channel()
        coroutine.yield({ 'send', free, true })
        return free
    end

    local function hold(d, work)
        coroutine.yield({ 'recv', d.turn })
        local ok, err = pcall(work)
        coroutine.yield({ 'send', d.turn, true })
        if not ok then error(err, 0) end
    end

    local function load(path, brought)
        local fresh, stamp = coroutine.yield({ 'read', path, buffer = true })
        if not fresh and stamp ~= 'missing' then return nil, stamp end
        local missing = not fresh
        fresh, stamp = fresh or gauchito.buffer(), fresh and stamp or false

        local d = kept(path)
        local clean = d and d.buf:vector() == d.saved
        if clean and d.size > HISTORY * math.max(fresh:len(), 4096) then d = nil end

        if not d and missing and brought.name then
            d = { path = path, name = brought.name, buf = fresh, stamp = stamp }
            d.saved, d.born = brought.saved, brought.saved
        elseif not d then
            named = named + 1
            d = { path = path, name = session .. '/' .. named, buf = fresh, stamp = stamp }
            d.saved, d.born = fresh:vector(), fresh:vector()
        elseif clean and d.stamp ~= stamp then
            d.buf:replace(fresh)
            d.stamp, d.saved = stamp, d.buf:vector()
        end

        d.links, d.turn, d.notes = {}, turn(), {}
        return d
    end

    local function open(window, msg)
        if not docs[msg.path] then
            local d, err = load(msg.path, msg)
            if not d then return reply(window, msg, { err = err }) end
            docs[msg.path] = docs[msg.path] or d
            if docs[msg.path] == d then follow.opened(d) end
        end

        local d = docs[msg.path]
        local missing = msg.name == d.name and d.buf:ops(msg.vector) or d.buf:ops()
        local opened = { kind = 'opened', path = d.path, name = d.name, saved = d.saved, vector = d.buf:vector() }
        d.links[window] = link(d.buf, d.name)
        reply(window, msg, opened, missing)
        for _, note in pairs(d.notes) do
            put(window, note)
        end
    end

    local function settle(d, stamp, vector)
        d.stamp, d.saved = stamp, vector
        keep_head(d)
        for window in pairs(d.links) do
            put(window, { kind = 'saved', path = d.path, saved = vector })
        end
    end

    local function save(window, msg, d)
        local stamp, err
        hold(d, function()
            keep_ops(d)
            local vector = d.buf:vector()
            stamp, err = coroutine.yield({ 'write', d.path, d.buf, expected = d.stamp, force = msg.force })
            if stamp then settle(d, stamp, vector) end
        end)
        reply(window, msg, { err = err })
    end

    local function reload(window, msg, d)
        local fresh, stamp
        hold(d, function()
            fresh, stamp = coroutine.yield({ 'read', d.path, buffer = true })
            if not fresh then return end
            local _, edits = d.buf:replace(fresh)
            share(d)
            keep_ops(d)
            settle(d, stamp, d.buf:vector())
            follow.changed(d, edits)
        end)
        reply(window, msg, { err = not fresh and stamp or nil })
    end

    local function merge(d, mine, ops)
        hold(d, function()
            local edits = pull(mine, ops)
            share(d)
            follow.changed(d, edits)
        end)
    end

    local function drop(d)
        hold(d, function()
            if d.buf:vector() ~= d.born then
                keep_ops(d)
                keep_head(d)
            end
            if next(d.links) ~= nil then return end
            docs[d.path] = nil
            follow.closed(d)
        end)
    end

    local function close(window, d)
        d.links[window] = nil
        if next(d.links) == nil then drop(d) end
    end

    local function parts(window, id, port)
        while true do
            local part = coroutine.yield({ 'recv', port })
            if part == nil or not put(window, { id = id, more = true, value = part }) then return end
        end
    end

    local function plain(value)
        if type(value) == 'userdata' then return tostring(value) end
        return value
    end

    local function ask(window, msg, body)
        local request, found, results = msg.options, gauchito.channel(), nil
        local service = allowed[msg.args[1]]
        for i, value in ipairs(msg.args) do
            request[i] = value
        end
        for _, name in ipairs({ 'expected', 'since' }) do
            if type(request[name]) == 'string' then request[name] = gauchito.stamp(request[name]) end
        end
        if body ~= '' then request[#request + 1] = body end
        if msg.parts then request.into = found end

        local work = coroutine.create(function()
            if type(service) == 'function' then
                results = table.pack(service(table.unpack(request, 2)))
            else
                results = table.pack(coroutine.yield(request))
            end
            coroutine.yield({ 'close', found })
        end)
        asks[window][msg.id] = { coroutine.running(), work }
        coroutine.yield(work)
        parts(window, msg.id, found)
        if msg.args[1] == 'watch' and results[1] then parts(window, msg.id, results[1]) end
        asks[window][msg.id] = nil

        local answer = { rest = {} }
        for i = 2, results.n do
            answer.rest[i - 1] = plain(results[i])
        end
        if type(results[1]) == 'string' then
            answer.bytes = true
            return reply(window, msg, answer, results[1])
        end
        answer.first = plain(results[1])
        reply(window, msg, answer)
    end

    local function cancel(window, id)
        local running = asks[window][id] or {}
        asks[window][id] = nil
        for _, co in ipairs(running) do
            coroutine.yield({ 'cancel', co })
        end
    end

    local function quit()
        for _, d in pairs(docs) do
            keep_ops(d)
            keep_head(d)
        end
        coroutine.yield({ 'close', door })
    end

    local function alone()
        left = left + 1
        local last = left
        coroutine.yield({ 'sleep', LINGER })
        if windows == 0 and left == last then quit() end
    end

    local function leave(window)
        local ids, mine = {}, {}
        for id in pairs(asks[window]) do
            ids[#ids + 1] = id
        end
        for _, d in pairs(docs) do
            if d.links[window] then mine[#mine + 1] = d end
        end

        for _, id in ipairs(ids) do
            cancel(window, id)
        end
        for _, d in ipairs(mine) do
            close(window, d)
        end

        windows = windows - 1
        alone()
    end

    local function serve(window)
        windows, asks[window] = windows + 1, {}

        while true do
            local msg, body = get(window)
            if not msg then break end

            local d = docs[msg.path]
            local mine = d and d.links[window]
            if msg.kind == 'open' then
                open(window, msg)
            elseif msg.kind == 'ask' and allowed[msg.args[1]] then
                coroutine.yield(coroutine.create(function() ask(window, msg, body) end))
            elseif msg.kind == 'cancel' then
                cancel(window, msg.id)
            elseif msg.kind == 'ops' and mine then
                merge(d, mine, body)
            elseif msg.kind == 'save' and mine then
                save(window, msg, d)
            elseif msg.kind == 'reload' and mine then
                reload(window, msg, d)
            elseif msg.kind == 'close' and mine then
                close(window, d)
            elseif msg.id then
                reply(window, msg, { err = 'not allowed' })
            end
        end

        coroutine.yield({ 'close', window })
        leave(window)
    end

    coroutine.yield(coroutine.create(alone))
    coroutine.yield(coroutine.create(function()
        coroutine.yield({ 'input', only = 'signal' })
        quit()
    end))
    while true do
        local window = coroutine.yield({ 'recv', door })
        if not window then return end
        coroutine.yield(coroutine.create(function() serve(window) end))
    end
end
```

Each window is served by a coroutine of its own, and each `ask` by another, so a long listing
holds back nobody's ops. Each message goes out in one `send`, so coroutines that answer at once
never mix their bytes.

`open` is the meeting. The window says the name and the vector of the document it has, if it has
one. When the name is the owner's, the answer carries only the ops the window lacks. When it
isn't, or the window has none, it carries them all. Either way it carries the owner's vector, so
the window can send what the owner lacks.

An `ask` answers once, when the request is done. With `parts`, a `walk` or a `grep` sends what it
finds as it finds it, and a `watch` sends changes until it is cancelled. Bytes, like a file's,
travel as the body, and a stamp as its text, both ways: the text of one in `expected` or `since`
is a stamp again at the owner. Everything else goes as JSON, which holds text: an
answer with bytes inside a table, as what a program printed can be, is answered `'not text'`.

The owner ends when its door closes: `quit` writes what is in memory to the state folder and
closes it. Whenever the owner finds itself with no window, when it starts and when one leaves, it
waits `LINGER` milliseconds for one to come, then quits. A signal to quit can find it with
windows: each of them then reaches an owner again and meets the same documents.

## The bridge

On another machine the window can't reach the socket, so `ssh` runs a bridge there: it reaches the
owner, starting it if nobody listens, and passes every message both ways until either side ends:

```lua,check
local function bridge()
    local main, owner = coroutine.running(), reach()

    coroutine.yield(coroutine.create(function()
        while true do
            local msg, body = get(owner)
            if not msg then return coroutine.yield({ 'cancel', main }) end
            put(gauchito.stdio, msg, body)
        end
    end))

    while true do
        local msg, body = get(gauchito.stdio)
        if not msg then return end
        put(owner, msg, body)
    end
end
```

## The window

`remote.via` is the command that reaches the other machine, as `{ 'ssh', 'devbox' }`, with
`remote.gau` and `remote.init` the paths of `gau` and of this config there. Without it the owner is
on this machine:

```lua,check
local remote = { links = {}, waiting = {}, dropped = {}, asked = 0 }
local listen

local function connect()
    local why
    if remote.via then
        local argv = { 'spawn', table.unpack(remote.via) }
        for _, arg in ipairs({ remote.gau, '-c', remote.init, '--bridge' }) do
            argv[#argv + 1] = arg
        end
        remote.owner = coroutine.yield(argv)
    else
        remote.owner, why = reach()
    end
    if not remote.owner then return nil, why or 'no owner' end

    coroutine.yield(coroutine.create(function() listen(remote.owner) end))
    return true
end
```

One coroutine reads the owner. Ops are merged as they come. An `opened` is the owner's half of the
meeting. With the name the window has, its ops are merged. With another name, or when the window
has nothing, an empty buffer that merges them is the replica, and what the window had and never saw
saved goes in as text from outside. Then the window sends what the owner's vector lacks.

A message with an `id` goes to the channel of whoever asked. The others reach the main loop as an
`owner` event, to draw again. When the owner is gone, whoever was waiting gets `'gone'`:

```lua,check
local function meet(owner, msg, ops)
    local had = remote.links[msg.path]
    local l = had

    if had and had.name == msg.name then
        pull(had, ops)
    else
        local replica = gauchito.buffer()
        replica:merge(ops)
        l = link(replica, msg.name)
        if had and had.buf:vector() ~= had.saved then replica:replace(had.buf) end
        remote.links[msg.path] = l
    end

    local missing = l.buf:ops(msg.vector)
    l.sent, l.saved = l.buf.version, msg.saved
    if missing ~= '' then put(owner, { kind = 'ops', path = msg.path }, missing) end
end

function listen(owner)
    while true do
        local msg, body = get(owner)
        if not msg then break end

        local l = remote.links[msg.path]
        if msg.kind == 'opened' then
            meet(owner, msg, body)
        elseif msg.kind == 'ops' and l then
            pull(l, body)
        elseif msg.kind == 'saved' and l then
            l.saved = msg.saved
        elseif msg.kind == 'notes' and l then
            l.notes[msg.of] = msg.notes
        end

        if msg.id and remote.waiting[msg.id] then
            msg.body = body
            coroutine.yield({ 'send', remote.waiting[msg.id], msg })
        elseif not msg.id then
            coroutine.yield({ 'post', { kind = 'owner', what = msg.kind, path = msg.path } })
        end
    end

    if owner ~= remote.owner then return end
    for id, asker in pairs(remote.waiting) do
        coroutine.yield({ 'send', asker, { err = 'gone' } })
    end
    coroutine.yield({ 'post', { kind = 'owner', what = 'gone' } })
end
```

A request is three steps: `start` sends it, `part` waits for the next thing the owner says about
it, and `stop` gives it up, here and there. `request` is the common case, one answer:

```lua,check
local function start(msg, body)
    remote.asked = remote.asked + 1
    msg.id = remote.asked
    remote.waiting[msg.id] = gauchito.channel()
    put(remote.owner, msg, body)
    return msg.id
end

local function part(id)
    local answer = coroutine.yield({ 'recv', remote.waiting[id] })
    if not answer.more then remote.waiting[id] = nil end
    return answer
end

local function stop(id)
    remote.waiting[id] = nil
    put(remote.owner, { kind = 'cancel', id = id })
end

local function request(msg, body)
    return part(start(msg, body))
end
```

What the editor calls sits on those:

```lua,check
local function open_remote(path)
    local l = remote.links[path]
    local has = l and { name = l.name, vector = l.buf:vector(), saved = l.saved } or {}
    local answer = request({ kind = 'open', path = path, name = has.name, vector = has.vector, saved = has.saved })
    if answer.err then return nil, answer.err end
    return remote.links[path].buf
end

local function new_remote(path, text)
    local l = link(gauchito.buffer(text), 'window/' .. os.time() .. '-' .. math.random(1 << 30))
    l.saved = l.buf:vector()
    remote.links[path] = l
    return open_remote(path)
end

local function close_remote(path)
    remote.links[path] = nil
    put(remote.owner, { kind = 'close', path = path })
end

local function sync()
    for path, l in pairs(remote.links) do
        push(l, remote.owner, path)
    end

    local dropped = remote.dropped
    remote.dropped = {}
    for _, id in ipairs(dropped) do
        put(remote.owner, { kind = 'cancel', id = id })
    end
end

local function save_remote(path, force)
    sync()
    local err = request({ kind = 'save', path = path, force = force }).err
    return not err, err
end

local function reload_remote(path)
    sync()
    return request({ kind = 'reload', path = path }).err
end

local function modified(path)
    local l = remote.links[path]
    return l.buf:vector() ~= l.saved
end

local function notes(path, of)
    local l, placed = remote.links[path], {}
    for _, note in ipairs(l.notes[of] or {}) do
        local from, to = l.buf:place(note.from), l.buf:place(note.to)
        if from and to then placed[#placed + 1] = { from = from, to = to, note = note } end
    end
    return placed
end

local function held(id)
    local function drop()
        if not remote.waiting[id] then return end
        remote.waiting[id] = nil
        remote.dropped[#remote.dropped + 1] = id
    end
    return setmetatable({}, { __close = drop })
end

local function ask(args, options, body, each)
    local id = start({ kind = 'ask', args = args, options = options or {}, parts = each ~= nil }, body)
    local asked <close> = held(id)

    while true do
        local answer = part(id)
        if answer.err then return nil, answer.err end
        if not answer.more then
            local first = answer.bytes and answer.body or answer.first
            return first, table.unpack(answer.rest)
        end
        each(answer.value)
    end
end
```

A coroutine that asks can be [cancelled](@/concepts/background.md#cancelling) before the answer
comes, as a search is when its query changes. `held` is what `ask` holds while it waits: closed
with an answer still owed, it notes the id, and the next `sync` tells the owner to give that
request up. So whoever cancels the coroutine knows nothing of the owner.

The main loop calls `sync` after each key. `save_remote` sends the ops first and then asks: the
owner has every op sent before the request, because a stream keeps its order. On
`'changed on disk'` the config decides, as with a local file: `reload_remote` brings the file's
text in as ops, like any other edit, and `save_remote(path, true)` writes over it. `modified` is
true in every window of a file from the first op any of them makes to the next save.

`new_remote` opens a file that may not be there yet. It brings a document to the meeting, `text`
as if it had just been saved, and that is the document when the owner finds no file and kept
nothing: the buffer of the link stays the window's own. When there is a file, the owner's document
wins as with any other name, and nothing of `text` goes in, since nothing in it was unsaved. A
buffer the window already edits can be brought the same way, as a text with no file that is saved
for the first time: put its link in `remote.links[path]` and open.

`close_remote` lets go of a document, as closing a tab does.

`notes` answers where the owner's notes of one name are in this window's text now. When a list
arrives the main loop gets an `owner` event with `what = 'notes'`; between two of them the pins
keep each note on its text, so drawing places them again and nothing else.

`ask` takes a request split in two, since JSON has no table that is both a list and a set of
names. Text to hand over, as what `write` writes, goes third, and comes out the other side as the
request's last value:

```lua
local text, stamp = ask({ 'read', 'notes.txt' })
local ok, err = ask({ 'rename', 'old.txt', 'new.txt' })
local stamp = ask({ 'write', 'new.txt' }, { expected = false }, 'hola\n')
local paths = ask({ 'walk', '.' }, { ignore = true }, nil, function(some) show_more(some) end)
```

## The owner's files

A picker or a file tree shows the listing of a folder on the owner's machine. `mirror` asks for it
and asks the owner to watch the folder. When something changes there the main loop gets an
`owner` event with `what = 'changes'`, and lists again. It answers the listing and the id of the
watch, to `stop` it:

```lua,check
local function mirror(dir, options)
    local id = start({ kind = 'ask', args = { 'watch', dir }, options = { exclude = options and options.exclude } })
    coroutine.yield(coroutine.create(function()
        while part(id).more do
            coroutine.yield({ 'post', { kind = 'owner', what = 'changes', path = dir } })
        end
    end))
    return ask({ 'walk', dir }, options), id
end
```

## A lost connection

When the owner is gone the main loop gets an `owner` event with `what = 'gone'`. The window still
has its text and keeps editing. `resume` reaches the owner again and opens every file it had,
which is the same meeting as the first time:

```lua,check
local function resume()
    local ok, err = connect()
    if not ok then return nil, err end

    for path in pairs(remote.links) do
        local _, why = open_remote(path)
        if why then return nil, why end
    end
    return true
end
```

What the meeting finds depends on what happened meanwhile, and the window does nothing different:

| The owner | What the window gets |
|---|---|
| is the same and still has the document | the ops it missed |
| let go of the document, or started again, and kept it | the same, from the kept document |
| read the file again, because nothing was kept or the history was let go | a new document; what the window never saw saved goes in as one edit |

In the last case the buffer of the link is another one, so the editor takes it from
`remote.links[path].buf` again.

## Another machine

Like an editor that installs its server on the machine it connects to, `install` puts this
version of `gau` and this config in the cache folder of the other machine, through `ssh`, unless
they are there already. It downloads the release, which needs `curl`, `tar` and `xz` there. When
that fails and the other machine is the same kind as this one, it sends over the `gau` that is
running:

```lua,check
local FETCH = [[
dir=$HOME/.cache/gauchito/$1
uname -sm
[ -x "$dir/gau" ] && exit 0
mkdir -p "$dir"
case "$(uname -sm)" in
    "Linux x86_64") target=x86_64-unknown-linux-gnu ;;
    "Linux aarch64") target=aarch64-unknown-linux-gnu ;;
    "Darwin arm64") target=aarch64-apple-darwin ;;
    "Darwin x86_64") target=x86_64-apple-darwin ;;
    *) echo "no gau for $(uname -sm)" >&2; exit 1 ;;
esac
curl -fsSL "https://github.com/smartinellimarco/gauchito/releases/download/v$1/gauchito-cli-$target.tar.xz" |
    tar -xJ -C "$dir" --strip-components 1
[ -x "$dir/gau" ]
]]

local function install(host)
    local dir = '.cache/gauchito/' .. gauchito.version
    local fetched = coroutine.yield({ 'run', 'ssh', host, 'sh', '-s', gauchito.version, input = FETCH })
    if not fetched then return nil, 'no ssh' end

    if fetched.code ~= 0 then
        local here = coroutine.yield({ 'run', 'uname', '-sm' })
        if fetched.stdout ~= here.stdout then return nil, fetched.stderr end
        local gau = coroutine.yield({ 'read', gauchito.exe })
        local put_gau = 'cat > ' .. dir .. '/gau && chmod +x ' .. dir .. '/gau'
        local sent = coroutine.yield({ 'run', 'ssh', host, put_gau, input = gau })
        if sent.code ~= 0 then return nil, sent.stderr end
    end

    local config = coroutine.yield({ 'read', gauchito.config })
    coroutine.yield({ 'run', 'ssh', host, 'cat > ' .. dir .. '/init.lua', input = config })
    remote.via, remote.gau, remote.init = { 'ssh', host }, dir .. '/gau', dir .. '/init.lua'
    return true
end
```

The window keeps its replica, so a key shows at once however slow the line is: only the ops wait
for it. `remote.via` can be `{ 'docker', 'exec', '-i', name }` or `{ 'kubectl', 'exec', '-i', pod,
'--' }` the same way.

## Putting it together

`gau notes.txt` edits a file here and `gau devbox:project/notes.txt` one on `devbox`:

```lua
return function()
    if gauchito.argv[1] == '--owner' then return owner() end
    if gauchito.argv[1] == '--bridge' then return bridge() end

    local host, path = gauchito.argv[1]:match('^([^/:]+):(.+)$')
    if host then assert(install(host)) end
    path = path or gauchito.argv[1]

    assert(connect())
    buf = assert(open_remote(path))
    sel = gauchito.selection(buf)

    show()
    while true do
        local event = coroutine.yield({ 'input' })
        if event.kind == 'owner' and event.what == 'gone' then
            message = resume() and 'back' or 'no owner'
            if remote.links[path].buf ~= buf then
                buf = remote.links[path].buf
                sel = gauchito.selection(buf)
            end
        elseif event.kind == 'key' and event.ctrl and event.ch == 's' then
            local saved, err = save_remote(path)
            message = saved and 'saved' or err
        elseif event.kind == 'key' then
            handle(event, sel.ranges[sel.primary].head)
            sync()
        end
        show()
    end
end
```
