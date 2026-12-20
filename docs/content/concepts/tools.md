+++
title = "Tools"
weight = 13
+++

`gau` has requests for the slow jobs an editor needs: running a program, searching, listing a
project, fuzzy matching. They run inside `gau`, off the thread Lua runs on. The coroutine that
asked waits for the answer like for any request.

## Running a program

```lua
local out = coroutine.yield({ 'run', 'stylua', '-', input = buf })
-- out.code: the exit code; out.stdout and out.stderr: what it printed
```

After `'run'` come the program and each of its arguments as a string of its own. `input` is what the
program reads on stdin, and it can be a buffer, so the text never passes through Lua. The
[reference](../../reference/programs/#run-request) has every option.

It answers when the program exits. A program that exits with an error still answers, with its
`code`; `code` is `nil` when the program was killed. If the program can't start, for example
because it isn't installed, the request answers `nil` and the system's message.

There is no shell in between, so `|`, `*` and `$HOME` mean nothing. To use a shell, run one:

```lua
coroutine.yield({ 'run', 'sh', '-c', 'git diff | wc -l' })
```

Programs you start are killed when `gau` quits.

## Talking to a program

`run` waits for the program to exit. A language server, a REPL or anything that answers while it
keeps running is started with `spawn`, which answers a **port** at once, the end of a
pipe you read and write:

```lua
local cat = coroutine.yield({ 'spawn', 'cat', stderr = '/tmp/cat.log' })
coroutine.yield({ 'send', cat, 'hola\n' })
local line = coroutine.yield({ 'recv', cat, upto = '\n' })   -- 'hola\n'
coroutine.yield({ 'close', cat })
```

`send` writes to its stdin, `recv` reads its stdout, `close` closes its stdin, and `kill` ends it at
once. The
[reference](../../reference/ports/) has each of them.

`recv` alone answers what has arrived, waiting for the first bytes. `upto` and `n` say where to cut,
and `all = true` waits until the output ends and answers the whole of it.

`gau` knows nothing about what the bytes mean. A protocol that sends a header with the length of
the body is read in two steps:

```lua
local header = coroutine.yield({ 'recv', server, upto = '\r\n\r\n' })
local body = coroutine.yield({ 'recv', server, n = tonumber(header:match('Content%-Length: (%d+)')) })
```

Only one coroutine at a time can `recv` from a program, so one coroutine reads it and passes on
what it reads. A cancelled `recv` keeps what it already read for the next one, and a cancelled
`send` still writes all of its text, so the program never gets half a message. After `close`, a
`send` answers `nil` and `'closed'`.

A spawned program is also killed when `gau` quits, or once nothing holds its port.

## Sockets

Two `gau` on one machine talk through a unix socket, a file one of them listens on and the others
connect to:

```lua
local door = coroutine.yield({ 'listen', gauchito.dirs.state .. '/owner.sock' })
local guest = coroutine.yield({ 'recv', door })        -- the next one that connects

local owner = coroutine.yield({ 'connect', gauchito.dirs.state .. '/owner.sock' })
```

A connection is read and written like a program, with `send`, `recv` and `close`.
When the other end closes or its `gau` quits, `recv` answers `nil`. `close` says that nothing more
will be sent, and what the other end sends still arrives: a side that reads `nil` closes its own
end, and then both are done.

Only one `gau` at a time listens on a path: `listen` answers `nil` and `'exists'` while another
does, and `'too long'` for a path longer than a socket's can be, which is about a hundred bytes.
`connect` answers `nil` and `'missing'` when nothing is at the path. A `gau` that was killed
leaves its socket's file behind: `connect` then answers `'nobody listens'`, and the next `listen`
takes the path over. So when several `gau` start at once and each tries to listen, exactly one
does. [An owner and its windows](@/recipes/owner.md) starts its owner that way.

## Standard input and output

`gauchito.stdio` is gau's own stdin and stdout, with the same `send`, `recv` and `close` as a
program started with `spawn`:

```lua
local text = coroutine.yield({ 'recv', gauchito.stdio, upto = '\n' })
coroutine.yield({ 'send', gauchito.stdio, text:upper() })
```

The screen draws on the terminal, so a `send` once `gau` has taken it is an error (see
[The terminal](@/concepts/runtime.md#the-terminal)). It never takes it when stdout is a file or a pipe, as in
`gau | less`, or when the config never asks for a frame, the mouse or a key. Keys come from the terminal, so a `recv`
when stdin is the terminal answers `nil` and `'stdin is the terminal'`; `echo hola | gau` reads `hola`,
and `all = true` reads what was piped to its end.

## JSON

`gauchito.json.encode` turns a Lua value into JSON text, and `gauchito.json.decode` turns it back:

```lua,check
local text = gauchito.json.encode({ id = 1, params = { 'a', 'b' } })   -- '{"id":1,"params":["a","b"]}'
local msg = gauchito.json.decode(text)
assert(msg.id == 1 and msg.params[2] == 'b')

local nothing, err = gauchito.json.decode('{')                       -- nil and a message
assert(nothing == nil and err)
```

A table with a list part encodes as an array, with only that list, and any other as an object.
Two things a Lua table can't say have a mark of their own:

| JSON | Lua |
|---|---|
| `null` | `gauchito.json.null`, since nil can't be inside a table |
| `[]` | `gauchito.json.array({})`, since an empty table encodes as `{}` |

`decode` marks every array it makes, so what it gives encodes back to the same JSON.

## TOML

`gauchito.toml.decode` turns TOML text into a table, as `gauchito.json.decode` does with JSON, and
answers `nil` and the parser's message when it doesn't parse. Arrays come marked as with JSON.

## Languages

`gauchito.languages()` answers Helix's `languages.toml` as a table, the way
`gauchito.toml.decode` reads it: `language` is the list of languages, each with its `file-types`,
`roots`, `comment-token`, `indent`, `language-servers` and the rest, and `language-server` holds
each server's `command`, `args` and `config`. It is the table the editors' community keeps; `gau`
carries a copy pinned to one Helix commit, and the header of `gauchito-script/languages.toml` says
which. Each call parses it again, so keep the table.

`gau` applies none of it. Which language a file is, which server runs for it and what overrides
what are the config's. Some file types are globs; `gauchito.glob(pattern, path)` says whether a
path matches one, the way Helix matches them:

```lua,check
assert(gauchito.glob('*SConstruct', 'src/SConstruct'))
```

To layer the user's own Helix file on top, read it and decode it:

```lua
local bytes = coroutine.yield({ 'read', gauchito.dirs.home .. '/.config/helix/languages.toml' })
local mine = bytes and gauchito.toml.decode(bytes)
```

## Searching a buffer

```lua,check
local buf = gauchito.buffer('-- TODO one\n-- TODO two\n')
local hits = coroutine.yield({ 'search', buf, 'TODO' })
assert(#hits == 2)
assert(hits[1].from == 3 and hits[1].to == 7 and hits[2].from == 15 and hits[2].to == 19)
```

It answers every match of a regular expression, in order, as a list of `{ from, to }` positions.
Two optional numbers after the pattern limit it to a part of the buffer:
`{ 'search', buf, 'TODO', from, to }`. `first = 1` answers only the next match and stops there, and
`last = 1` only the one closest to `to`, which is how a search goes backward.

```lua,check
local buf = gauchito.buffer('-- TODO one\n-- TODO two\n')
local before = coroutine.yield({ 'search', buf, 'TODO', 0, 15, last = 1 })
assert(#before == 1 and before[1].from == 3)
```

The syntax is that of Rust's regex library, which understands Unicode: `(?i)` at the start ignores
case, `\b` is a word boundary, `\d` a digit. A pattern that doesn't parse answers `nil` and the
parser's message. `gauchito.escape(text)` makes text into a pattern that matches just that text.

The search runs on a copy of the text as it was when you asked (see
[Stale results](@/concepts/background.md#stale-results)).

## Listing a folder

```lua
local found <close> = coroutine.yield({ 'walk', gauchito.cwd, ignore = true, exclude = { '.git' } })
local paths = coroutine.yield({ 'recv', found, all = true })
-- { 'README.md', 'src/', 'src/main.rs', ... }
```

`walk` answers a port with what it finds, and `recv` with `all = true` waits for all of it: every
path under the folder, relative to it, sorted by name, with folders ending in `/`.
Everything is listed unless an option leaves it out: `gau` applies no ignore file and hides nothing
on its own. The [reference](../../reference/search/#walk-request) has the options.

When it fails, it answers `nil` and a message (see [Errors](@/concepts/errors.md#request-failures)).

A big folder takes a while to list. Without `all`, `recv` answers the paths found since the last
one, waiting for the first, so a picker can show some at once:

```lua
while true do
    local paths = coroutine.yield({ 'recv', found })   -- nil once the walk is over
    if not paths then break end
    show(paths)
end
```

A reader that asks at once gets many short lists; one that sleeps between two gets fewer and
longer ones. The walk stops with `close`, or once nothing holds it. `<close>` lets go of it
when the block ends, also when the coroutine is [cancelled](@/concepts/background.md#cancelling),
so a search that was replaced doesn't keep reading the disk.

## Grep

```lua
local found <close> = coroutine.yield({ 'grep', gauchito.cwd, 'TODO', ignore = true, skip_binary = true })
local hits = coroutine.yield({ 'recv', found, all = true })
-- { { path = 'src/main.rs', line = 41, column = 7, text = '    // TODO: ...' }, ... }
```

It searches a regular expression in every file `walk` would list with the same options, and answers
one entry per matching line: the path relative to the folder, the line number and the position of
the first match in it, both from 0, and the line's text. `skip_binary = true` skips files that
contain a zero byte. Symlinks are skipped.

It fails where `walk` fails, and a pattern that doesn't parse answers `nil` and the parser's
message.

## Fuzzy matching

A fuzzy matcher ranks a list of strings by how well they match what the user is typing, the way a
file picker does. First you hand the list to `gau`, once:

```lua
local found <close> = coroutine.yield({ 'walk', gauchito.cwd, ignore = true })
local files = coroutine.yield({ 'recv', found, all = true })
local matcher = gauchito.matcher(files, { paths = true })
```

Then each query is a request:

```lua
local hits, total = coroutine.yield({ 'match', matcher, 'mainrs', 50 })
-- hits: the best 50, best first; total: how many matched in all
for _, h in ipairs(hits) do
    local path = files[h.index]   -- h.index: where the item is in the list you gave
    -- h.positions: the positions in path of each matched char, to highlight them
end
```

The query works like fzf's: words separated by spaces match in any order, `'word` matches exactly,
`^word` at the start, `word$` at the end, `!word` excludes. It ignores case unless the query has an
uppercase letter. An empty query answers the items in their original order. `paths = true` ranks a
match right after a `/` higher. `matcher.len` is the number of items.

## The clipboard

```lua
gauchito.clipboard.set(text)                -- a string, a buffer, or { buf, from, to }
local text, err = gauchito.clipboard.get()
```

These reach the system clipboard on macOS and on Linux with X11 or Wayland. They are plain calls;
on failure they answer `nil` and the system's message. On Linux, copied text stays available while
`gau` runs, and after it quits only if a clipboard manager kept it.

Over ssh, these reach the clipboard of the machine `gau` runs on, which usually has none, and never
the one where your terminal runs. Terminals can copy to it through an escape sequence, OSC 52, which
travels over the same ssh connection, but `gau` doesn't offer it yet.
