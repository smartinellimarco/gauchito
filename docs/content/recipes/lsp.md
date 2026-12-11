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

## What is left out

A real client also tells the server about every edit (`textDocument/didChange`, from the edits
[`buf:apply`](../../reference/buffers/#buf-apply) answers), counts columns in UTF-16 for text beyond ASCII, keeps the diagnostics the
server publishes as [marks](@/concepts/marks.md), and shuts the server down before it quits.
[`gauchito.languages()`](../../reference/data/#gauchito-languages) says which server runs for which file
(see [Languages](@/concepts/tools.md#languages)).
