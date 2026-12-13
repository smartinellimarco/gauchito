+++
title = "A language server"
weight = 32
+++

`gau` knows nothing about language servers. A server is a program that talks JSON over its stdin
and stdout, so a client is `spawn`, `send`, `recv` and `gauchito.json`. This is the smallest one
that asks a question and gets the answer: starting the server, the handshake, and a hover.

## Messages

Each message is a header with the length of its body, a blank line, and the body:

```lua,check
local function write(server, message)
    message.jsonrpc = '2.0'
    local body = gauchito.json.encode(message)
    coroutine.yield({ 'send', server, 'Content-Length: ' .. #body .. '\r\n\r\n' .. body })
end

local function read(server)
    local header = coroutine.yield({ 'recv', server, upto = '\r\n\r\n' })
    if not header then return nil end
    local body = coroutine.yield({ 'recv', server, n = tonumber(header:match('Content%-Length: (%d+)')) })
    return body and gauchito.json.decode(body)
end
```

`recv` reads up to the blank line, then exactly the bytes the header promised, so a message is
never cut and two are never glued.

## Requests and answers

Only one coroutine can read a program, and answers come in any order. So one coroutine reads
everything and hands each answer to the channel of whoever asked, by the `id` the request carried.
What the server says on its own, like diagnostics, has no `id` and goes to the main loop as an
event:

```lua,check
local waiting, next_id = {}, 0

local function listen(server)
    while true do
        local message = read(server)
        if not message then return end
        local asker = message.id and not message.method and waiting[message.id]
        if asker then
            waiting[message.id] = nil
            coroutine.yield({ 'send', asker, message })
        elseif message.method then
            coroutine.yield({ 'post', { kind = 'lsp', method = message.method, params = message.params } })
        end
    end
end

local function request(server, method, params)
    next_id = next_id + 1
    local answer = gauchito.channel()
    waiting[next_id] = answer
    write(server, { id = next_id, method = method, params = params })
    return coroutine.yield({ 'recv', answer })
end

local function notify(server, method, params)
    write(server, { method = method, params = params })
end
```

## Starting it

The handshake is one request and one notification. After it the server wants to know which file
is open:

```lua,check
local function start(command, root, path)
    local server = coroutine.yield({ 'spawn', table.unpack(command) })
    if not server then return nil end
    coroutine.yield(coroutine.create(function() listen(server) end))

    request(server, 'initialize', { processId = gauchito.json.null, rootUri = 'file://' .. root, capabilities = {} })
    notify(server, 'initialized', {})
    notify(server, 'textDocument/didOpen', {
        textDocument = { uri = 'file://' .. path, languageId = 'lua', version = 1, text = buf:slice(0, buf:len()) },
    })
    return server
end
```

## Asking

A position in the protocol is a line and a column counted in UTF-16 units. For text in ASCII the
column is the bytes from the start of the line:

```lua,check
local function hover(server, path, head)
    local n = buf:line_at(head)
    local answer = request(server, 'textDocument/hover', {
        textDocument = { uri = 'file://' .. path },
        position = { line = n, character = head - buf:bol(n) },
    })
    local contents = answer.result and answer.result ~= gauchito.json.null and answer.result.contents
    return contents and (contents.value or contents)
end
```

## At an owner

With [an owner and its windows](@/recipes/owner.md) the server runs once, next to the files, for
every window. The owner is the client: it has the text, so it tells the server about each change
without anything crossing the line, and what the server finds goes to the windows as notes.

`servers` says which command serves which kind of file. A document that comes to the owner's
memory is opened in its server, started the first time, and each merge sends the text again:

```lua,check
local servers, running, by_uri = {}, {}, {}

local function serve(kind)
    if running[kind] or not servers[kind] then return running[kind] end

    local server = coroutine.yield({ 'spawn', table.unpack(servers[kind]) })
    if not server then return nil end
    running[kind] = server
    coroutine.yield(coroutine.create(function() listen(server) end))
    request(server, 'initialize', { processId = gauchito.json.null, rootUri = 'file://' .. gauchito.cwd, capabilities = {} })
    notify(server, 'initialized', {})
    return server
end

local function opened(d)
    local kind = d.path:match('%.(%w+)$')
    d.server, d.uri, d.sent = serve(kind), 'file://' .. d.path, 1
    if not d.server then return end

    by_uri[d.uri] = d
    notify(d.server, 'textDocument/didOpen', {
        textDocument = { uri = d.uri, languageId = kind, version = 1, text = d.buf:slice(0, d.buf:len()) },
    })
end

local function changed(d)
    if not d.server then return end

    d.sent = d.sent + 1
    notify(d.server, 'textDocument/didChange', {
        textDocument = { uri = d.uri, version = d.sent },
        contentChanges = { { text = d.buf:slice(0, d.buf:len()) } },
    })
end

local function closed(d)
    if not d.server then return end

    by_uri[d.uri] = nil
    notify(d.server, 'textDocument/didClose', { textDocument = { uri = d.uri } })
end
```

The server publishes diagnostics for a version of the text. The owner takes the ones for the text
it has now, since the server sends them again after each change, and turns each range into two
pins. A window places them in its own replica, which may be ahead: the pins land on the same text.
`diagnose` runs in a coroutine of the owner, which has no keys to read:

```lua,check
local function at(shared, position)
    local n = math.min(position.line, shared:line_count() - 1)
    return math.min(shared:bol(n) + position.character, shared:eol(n))
end

local function diagnose()
    while true do
        local event = coroutine.yield({ 'input', only = 'lsp' })
        local found = event.method == 'textDocument/publishDiagnostics' and event.params
        local d = found and by_uri[found.uri]

        if d and (type(found.version) ~= 'number' or found.version == d.sent) then
            local list = {}
            for i, diagnostic in ipairs(found.diagnostics) do
                local range = diagnostic.range
                list[i] = {
                    from = d.buf:pin(at(d.buf, range.start), 'right'),
                    to = d.buf:pin(at(d.buf, range['end']), 'left'),
                    message = diagnostic.message,
                    severity = diagnostic.severity,
                }
            end
            tell(d, { of = 'diagnostics', notes = list })
        end
    end
end
```

A window asks about a place with a pin too, so the owner looks where the window meant even when
the two texts differ for a moment:

```lua,check
local function hover_at(path, pin)
    local d = by_uri['file://' .. path]
    local pos = d and d.buf:place(pin)
    if not pos then return nil, 'no server' end

    local n = d.buf:line_at(pos)
    local answer = request(d.server, 'textDocument/hover', {
        textDocument = { uri = d.uri },
        position = { line = n, character = pos - d.buf:bol(n) },
    })
    local contents = answer.result and answer.result ~= gauchito.json.null and answer.result.contents
    return contents and (contents.value or contents)
end
```

The owner hooks them before it listens. With `allowed.hover` a function, a window that asks for
`hover` calls it at the owner:

```lua
if gauchito.argv[1] == '--owner' then
    servers.lua = { 'lua-language-server' }
    follow.opened, follow.changed, follow.closed = opened, changed, closed
    allowed.hover = hover_at
    coroutine.yield(coroutine.create(diagnose))
    return owner()
end
```

And a window draws `notes(path, 'diagnostics')`, and asks with a pin:

```lua
local text = ask({ 'hover', path, buf:pin(head, 'left') })
```

## What is left out

A real client also tells the server about every edit (`textDocument/didChange`, from the edits
[`buf:apply`](../../reference/buffers/#buf-apply) answers), counts columns in UTF-16 for text beyond ASCII, keeps the diagnostics the
server publishes as [marks](@/concepts/marks.md), and shuts the server down before it quits.
[`gauchito.languages()`](../../reference/data/#gauchito-languages) says which server runs for which file
(see [Languages](@/concepts/tools.md#languages)).
