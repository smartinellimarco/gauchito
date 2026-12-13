+++
title = "An owner and its windows"
weight = 33
+++

One `gau` can hold the files of a machine while others show them: the **owner** reads and writes
the disk and has no screen, and each **window** draws and takes the keys. Every window has its own
copy of the text, a [replica](@/concepts/replicas.md), so typing never waits for anyone. The owner
outlives its windows for a while, so a window that lost it finds it again with its text.

All of them are the same config, started three ways:

| Started with | It is |
|---|---|
| nothing | a window |
| `--owner` | the owner, which listens on a [socket](@/concepts/tools.md#sockets) |
| `--bridge` | what `ssh` runs on another machine: it passes messages between its stdin and stdout and the owner there |

A window never asks you to start the other two. It starts the owner when nobody listens, here or
on the other machine.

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

Each side keeps, for a buffer it shares with someone, the version it last sent from. `push` sends
what came after it. `pull` merges what arrived, and when nothing of its own was waiting to go it
moves that version past the merge, so the ops it just got aren't sent back. `base` is the version
the link started at, to send everything again after a lost connection:

```lua,check
local function link(shared)
    return { buf = shared, sent = shared.version, base = shared.version }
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

## Reaching the owner

The owner listens on a socket in the state folder. Its name carries `gau`'s version and a checksum
of this config's text, so a window only ever talks to an owner that runs the same `gau` and the
same config; after an update, the old owner serves its old windows and leaves with them. `reach`
connects to it. When nobody listens it starts one, detached through a shell so it stays when this
`gau` quits, and connects once it is up:

```lua,check
local LINGER = 60000
local socket

local function socket_path()
    if socket then return socket end

    local config, a, b = coroutine.yield({ 'read', gauchito.config }), 1, 0
    for i = 1, #config do
        a = (a + config:byte(i)) % 65521
        b = (b + a) % 65521
    end
    socket = string.format('%s/owner-%s-%04x%04x.sock', gauchito.dirs.state, gauchito.version, b, a)
    return socket
end

local function reach(gau)
    local owner, why = coroutine.yield({ 'connect', socket_path() })
    if owner then return owner end

    if why == 'nobody listens' then coroutine.yield({ 'remove', socket_path() }) end
    coroutine.yield({ 'mkdir', gauchito.dirs.state, parents = true })
    coroutine.yield({ 'run', 'sh', '-c', '"$0" -c "$1" --owner </dev/null >/dev/null 2>&1 &', gau, gauchito.config })

    for _ = 1, 200 do
        coroutine.yield({ 'sleep', 20 })
        owner = coroutine.yield({ 'connect', socket_path() })
        if owner then return owner end
    end
end
```

## The owner

The owner keeps one buffer per file and, for each window that has it open, a link. Ops from one
window are merged and pushed to the others. Every request of a window carries an `id`, and the
answer carries it back.

Each buffer has a `name` the owner makes up, and the stamp of its file. Both go to the windows,
the stamp as text, again whenever it changes: with them a window can hand its replica to an owner
that started again (see [A lost connection](#a-lost-connection)).

Only the owner touches the disk, so only the owner reloads: it takes the new text in with
`buf:replace` and every window gets it as ops (see
[Text from outside](@/concepts/replicas.md#text-from-outside)). `ask` runs any other request on the
owner's machine, which is how a window lists, greps, renames or removes what is there. Which
requests it runs is this config's choice, in `allowed`:

```lua,check
local allowed = { walk = true, grep = true, mkdir = true, rename = true, copy = true, remove = true }

local function owner()
    local docs, windows, left, named = {}, 0, 0, 0
    local session = os.time() .. '-' .. math.random(1 << 30)
    local main = coroutine.running()
    local door = coroutine.yield({ 'listen', socket_path() })
    if not door then return end

    local function reply(window, msg, answer, body)
        answer.id = msg.id
        put(window, answer, body)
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

    local function opened(d)
        return { kind = 'opened', path = d.path, name = d.name, stamp = d.stamp and tostring(d.stamp) }
    end

    local function stamped(d, stamp, saved)
        d.stamp, d.saved = stamp, saved
        for window in pairs(d.links) do
            put(window, { kind = 'stamp', path = d.path, stamp = tostring(stamp) })
        end
    end

    local function reload(d)
        coroutine.yield({ 'recv', d.turn })
        local text, stamp = coroutine.yield({ 'read', d.path })
        if text then
            d.buf:replace(text)
            share(d)
            stamped(d, stamp, d.buf.version)
        end
        coroutine.yield({ 'send', d.turn, true })
        return not text and stamp or nil
    end

    local function open(window, msg)
        local d = docs[msg.path]
        if d and next(d.links) == nil and d.buf.version == d.saved then reload(d) end

        if not d then
            local text, stamp = coroutine.yield({ 'read', msg.path, buffer = true })
            if not text and stamp ~= 'missing' then return reply(window, msg, { err = stamp }) end
            text, stamp, named = text or gauchito.buffer(), stamp ~= 'missing' and stamp, named + 1
            d = { path = msg.path, name = session .. '/' .. named, buf = text, stamp = stamp, saved = text.version }
            d.links, d.turn = {}, turn()
            docs[msg.path] = docs[msg.path] or d
            d = docs[msg.path]
        end

        d.links[window] = link(d.buf)
        reply(window, msg, opened(d), d.buf:ops())
    end

    local function adopt(window, msg, body)
        local free = turn()
        local stamp = msg.stamp and gauchito.stamp(msg.stamp) or false
        local known = docs[msg.path]
        local d = known or { path = msg.path, name = msg.name, buf = gauchito.buffer(), stamp = stamp, links = {}, turn = free }
        if d.name ~= msg.name then return reply(window, msg, { err = 'another document' }) end

        local news = known and d.buf:ops() or ''
        local merged, _, err = d.buf:merge(body)
        if not merged then return reply(window, msg, { err = err }) end

        docs[msg.path] = d
        share(d)
        d.links[window] = link(d.buf)
        reply(window, msg, opened(d), news)
    end

    local function save(window, msg, d)
        coroutine.yield({ 'recv', d.turn })
        local v = d.buf.version
        local stamp, err = coroutine.yield({ 'write', d.path, d.buf, expected = d.stamp, force = msg.force })
        if stamp then stamped(d, stamp, v) end
        coroutine.yield({ 'send', d.turn, true })
        reply(window, msg, { err = err })
    end

    local function ask(window, msg)
        local request = msg.options
        for i, value in ipairs(msg.args) do
            request[i] = value
        end
        local result, err = coroutine.yield(request)
        reply(window, msg, { result = result, err = err })
    end

    local function watch(window, msg)
        local watching = coroutine.yield({ 'watch', msg.path, exclude = msg.exclude })
        while watching do
            local changes = coroutine.yield({ 'recv', watching })
            if not changes or not put(window, { kind = 'changes', path = msg.path }) then return end
        end
    end

    local function leave(window)
        for _, d in pairs(docs) do
            d.links[window] = nil
        end
        windows, left = windows - 1, left + 1

        local mine = left
        coroutine.yield({ 'sleep', LINGER })
        if windows == 0 and left == mine then
            coroutine.yield({ 'close', door })
            coroutine.yield({ 'cancel', main })
        end
    end

    local function serve(window)
        windows = windows + 1
        put(window, { kind = 'hello', session = session })

        while true do
            local msg, body = get(window)
            if not msg then break end

            local d = docs[msg.path]
            local mine = d and d.links[window]
            if msg.kind == 'open' then
                open(window, msg)
            elseif msg.kind == 'adopt' then
                adopt(window, msg, body)
            elseif msg.kind == 'watch' then
                coroutine.yield(coroutine.create(function() watch(window, msg) end))
            elseif msg.kind == 'ask' and allowed[msg.args[1]] then
                coroutine.yield(coroutine.create(function() ask(window, msg) end))
            elseif msg.kind == 'ops' and mine then
                pull(mine, body)
                share(d)
            elseif msg.kind == 'save' and mine then
                save(window, msg, d)
            elseif msg.kind == 'reload' and mine then
                reply(window, msg, { err = reload(d) })
            elseif msg.id then
                reply(window, msg, { err = 'not allowed' })
            end
        end

        coroutine.yield({ 'close', window })
        leave(window)
    end

    while true do
        local window = coroutine.yield({ 'recv', door })
        coroutine.yield(coroutine.create(function() serve(window) end))
    end
end
```

Each window is served by a coroutine of its own, and an `ask` or a `watch` by another, so a long
listing holds back nobody's ops. Two windows can ask to save one file at the same moment, and the
second write must expect the stamp the first one left. So each file has a `turn`, a channel that
holds one value: a save or a reload takes it, and the next one waits until it is sent back (see
[Channels](@/concepts/background.md#channels)). Each message goes out in one `send`, so coroutines
that answer at once never mix their bytes.

When its last window leaves, the owner waits `LINGER` milliseconds for one to come back, then
quits. Meanwhile it keeps every buffer, with what was never saved. A file that no window has open
and that has nothing unsaved is read again when someone opens it, so it shows what the disk has
now; it comes in through `replace`, so it stays the same text for a window that comes back to it.

`adopt` takes a buffer from a window instead of from the disk: every op of the window's replica,
with the name and the stamp the window was given. An owner that doesn't have the file makes its
buffer from those ops, so it is the same text, with its history. One that has it under the same
name, from another window that got there first, merges them. One that has it under another name
read it from the disk, which makes it another text: it answers `'another document'`.

## The bridge

On another machine the window can't reach the socket, so `ssh` runs a bridge there: it reaches the
owner, starting it if nobody listens, and passes every message both ways until either side ends:

```lua,check
local function bridge(gau)
    local main, owner = coroutine.running(), reach(gau)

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
on this machine. The owner says hello with a `session`, a name it makes up when it starts:

```lua,check
local remote = { links = {}, waiting = {}, asked = 0, gau = 'gau' }
local listen

local function connect()
    if remote.via then
        local argv = { 'spawn', table.unpack(remote.via) }
        for _, arg in ipairs({ remote.gau, '-c', remote.init, '--bridge', remote.gau }) do
            argv[#argv + 1] = arg
        end
        remote.owner = coroutine.yield(argv)
    else
        remote.owner = reach(remote.gau)
    end

    local hello = remote.owner and get(remote.owner)
    if not hello then return nil, 'no owner' end

    remote.session = hello.session
    coroutine.yield(coroutine.create(function() listen(remote.owner) end))
    return true
end
```

One coroutine reads the owner. An answer goes to the channel of whoever asked, by its `id`. Ops
are merged as they come, and the main loop hears of them with an event, to draw again. The answer
to `open` carries every op of the owner's buffer, and an empty buffer that merges them is its
replica; the reader makes it, so ops for that file that come right behind find it there. The link
keeps the buffer's name, the session of the owner that has it, and the file's stamp as the owner
last told it. When the owner is gone, whoever was waiting for an answer gets `'gone'`:

```lua,check
function listen(owner)
    while true do
        local msg, body = get(owner)
        if not msg then break end

        if msg.kind == 'opened' and not remote.links[msg.path] then
            local replica = gauchito.buffer()
            replica:merge(body)
            remote.links[msg.path] = link(replica)
        elseif msg.kind == 'opened' or msg.kind == 'ops' then
            pull(remote.links[msg.path], body)
        end

        local l = remote.links[msg.path]
        if l and msg.kind == 'opened' then l.name, l.session = msg.name, remote.session end
        if l and msg.stamp ~= nil then l.stamp = msg.stamp end

        if msg.id then
            coroutine.yield({ 'send', remote.waiting[msg.id], msg })
            remote.waiting[msg.id] = nil
        else
            coroutine.yield({ 'post', { kind = 'owner', what = msg.kind, path = msg.path } })
        end
    end

    if owner ~= remote.owner then return end
    for id, asker in pairs(remote.waiting) do
        coroutine.yield({ 'send', asker, { err = 'gone' } })
        remote.waiting[id] = nil
    end
    coroutine.yield({ 'post', { kind = 'owner', what = 'gone' } })
end

local function request(msg, body)
    remote.asked = remote.asked + 1
    msg.id = remote.asked
    remote.waiting[msg.id] = gauchito.channel()
    put(remote.owner, msg, body)
    return coroutine.yield({ 'recv', remote.waiting[msg.id] })
end
```

What the editor calls sits on `request`:

```lua,check
local function open_remote(path)
    local answer = request({ kind = 'open', path = path })
    if answer.err then return nil, answer.err end
    return remote.links[path].buf
end

local function sync()
    for path, l in pairs(remote.links) do
        push(l, remote.owner, path)
    end
end

local function save_remote(path, force)
    sync()
    local v = remote.links[path].buf.version
    local answer = request({ kind = 'save', path = path, force = force })
    if answer.err then return nil, answer.err end
    return v
end

local function reload_remote(path)
    sync()
    return request({ kind = 'reload', path = path }).err
end

local function ask(args, options)
    local answer = request({ kind = 'ask', args = args, options = options or {} })
    return answer.result, answer.err
end
```

The main loop calls `sync` after each key. `save_remote` sends the ops first and then asks: the
owner has every op sent before the request, because a stream keeps its order. It answers the
version that was saved, to compare with `buf.version` later, or `nil` and the reason. On
`'changed on disk'` the config decides, as with a local file: `reload_remote` brings the file's
text in as ops, like any other edit, and `save_remote(path, true)` writes over it.

`ask` takes a request split in two, since JSON has no table that is both a list and a set of
names:

```lua
local ok, err = ask({ 'rename', 'old.txt', 'new.txt' })
```

## The owner's files

A picker or a file tree shows the listing of a folder on the owner's machine. `mirror` asks for it
and asks the owner to watch the folder. When something changes there the main loop gets an
`owner` event with `what = 'changes'`, and lists again:

```lua,check
local function mirror(dir, options)
    put(remote.owner, { kind = 'watch', path = dir, exclude = options and options.exclude })
    return ask({ 'walk', dir }, options)
end
```

## A lost connection

When the owner is gone the main loop gets an `owner` event with `what = 'gone'`. The window still
has its text and keeps editing. `resume` reaches the owner again and goes through its links.

A link whose session is this owner's is a buffer the owner still has: opening the file again
merges what the owner got meanwhile, and the window sends every op since its link began, since it
can't know which ones arrived. Merging an op twice changes nothing, so sending too many is safe.

Any other link is of an owner that is no more. The window gives this one the buffer with `adopt`,
and from there it is as if nothing had happened: the same text, with its history, and the stamp
of the file as the window last heard it. So if another program wrote the file in between, the next
save answers `'changed on disk'`, as it would have.

`'another document'` is the one case left: this owner already read the file from the disk for
someone else. `resume` answers those links and forgets them, and `reapply` opens the file again and
puts a replica's text in as [text from outside](@/concepts/replicas.md#text-from-outside): one edit
that changes what differs, on top of what the owner has.

```lua,check
local function resume()
    local ok, err = connect()
    if not ok then return nil, err end

    local orphans = {}
    for path, l in pairs(remote.links) do
        local v = l.buf.version

        if l.session == remote.session then
            request({ kind = 'open', path = path })
            l.sent = l.base
        else
            local answer = request({ kind = 'adopt', path = path, name = l.name, stamp = l.stamp }, l.buf:ops())
            if answer.err == 'another document' then
                orphans[path], remote.links[path] = l, nil
            elseif answer.err then
                return nil, answer.err
            else
                l.sent, l.base = v, v
            end
        end
    end

    sync()
    return orphans
end

local function reapply(path, orphan)
    local fresh = open_remote(path)
    fresh:replace(orphan.buf)
    sync()
    return fresh
end
```

## Another machine

Like an editor that installs its server on the machine it connects to, `install` puts this
version of `gau` and this config in the cache folder of the other machine, through `ssh`, unless
they are there already. The other machine needs `curl`, `tar` and `xz`:

```lua,check
local FETCH = [[
dir=$HOME/.cache/gauchito/$1
[ -x "$dir/gau" ] && exit 0
case "$(uname -sm)" in
    "Linux x86_64") target=x86_64-unknown-linux-gnu ;;
    "Linux aarch64") target=aarch64-unknown-linux-gnu ;;
    "Darwin arm64") target=aarch64-apple-darwin ;;
    "Darwin x86_64") target=x86_64-apple-darwin ;;
    *) echo "no gau for $(uname -sm)" >&2; exit 1 ;;
esac
mkdir -p "$dir"
curl -fsSL "https://github.com/smartinellimarco/gauchito/releases/download/v$1/gauchito-cli-$target.tar.xz" |
    tar -xJ -C "$dir" --strip-components 1
]]

local function install(host)
    local dir = '.cache/gauchito/' .. gauchito.version
    local fetched = coroutine.yield({ 'run', 'ssh', host, 'sh', '-s', gauchito.version, input = FETCH })
    if not fetched or fetched.code ~= 0 then return nil, fetched and fetched.stderr or 'no ssh' end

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
    if gauchito.argv[1] == '--bridge' then return bridge(gauchito.argv[2]) end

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
            local orphans = resume()
            if orphans and orphans[path] then
                buf = reapply(path, orphans[path])
                sel = gauchito.selection(buf)
            end
            message = orphans and 'back' or 'no owner'
        elseif event.kind == 'key' and event.ctrl and event.ch == 's' then
            local saved, err = save_remote(path)
            file.saved, message = saved or file.saved, err or 'saved'
        elseif event.kind == 'key' then
            handle(event, sel.ranges[sel.primary].head)
            sync()
        end
        show()
    end
end
```
