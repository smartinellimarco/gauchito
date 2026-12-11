+++
title = "Tools"
weight = 12
+++

`gau` has requests for the slow jobs an editor needs: running a program, searching, listing a
project, fuzzy matching. They run inside `gau`, off the thread Lua runs on. The coroutine that
asked waits for the answer like for any request.

## Running a program

```lua
local out = coroutine.yield({ 'run', 'stylua', '-', input = buf })
-- out.code: the exit code; out.stdout and out.stderr: what it printed
```

| Part | What |
|---|---|
| after `'run'` | the program, then each argument as its own string |
| `input` | optional: what the program reads on stdin, a string, a buffer, or `{ buf, from, to }`; without it, stdin is empty |
| `cwd` | optional: the folder to run it in |
| `env` | optional: variables to set, as `{ NAME = 'value' }`, on top of the ones gau has |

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
keeps running is started with `spawn`, which answers its handle at once:

```lua
local cat = coroutine.yield({ 'spawn', 'cat', stderr = '/tmp/cat.log' })
coroutine.yield({ 'send', cat, 'hola\n' })
local line = coroutine.yield({ 'recv', cat, upto = '\n' })   -- 'hola\n'
coroutine.yield({ 'close', cat })
```

| Request | What |
|---|---|
| `spawn` | the program and its arguments, as in `run`; `cwd` and `env` as in `run`; `stderr`, optional, a file its stderr goes to the end of, nowhere without it |
| `send` | writes a string, a buffer or `{ buf, from, to }` to its stdin, and answers `true` once it is all written |
| `recv` | reads its stdout up to and with `upto`, or exactly `n` bytes; `nil` once its output ends |
| `close` | closes its stdin, after the sends asked before it |
| `kill` | kills it at once, for a program that doesn't exit when asked to; `recv` answers `nil` from then on |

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

A spawned program is also killed when `gau` quits, or once nothing holds its handle.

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
when stdin is the terminal is an error too; `echo hola | gau` reads `hola`.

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
local buf = gauchito.buf.new('-- TODO one\n-- TODO two\n')
local hits = coroutine.yield({ 'search', buf, 'TODO' })
assert(#hits == 2)
assert(hits[1].from == 3 and hits[1].to == 7 and hits[2].from == 15 and hits[2].to == 19)
```

It answers every match of a regular expression, in order, as a list of `{ from, to }` positions.
Two optional numbers after the pattern limit it to a part of the buffer:
`{ 'search', buf, 'TODO', from, to }`.

The syntax is that of Rust's regex library, which understands Unicode: `(?i)` at the start ignores
case, `\b` is a word boundary, `\d` a digit. A pattern that doesn't parse answers `nil` and the
parser's message.

The search runs on a copy of the text as it was when you asked (see
[Stale results](@/concepts/background.md#stale-results)).

## Listing a folder

```lua
local paths = coroutine.yield({ 'walk', gauchito.cwd, ignore = true, exclude = { '.git' } })
-- { 'README.md', 'src/', 'src/main.rs', ... }
```

It answers every path under the folder, relative to it, sorted by name, with folders ending in `/`.
Everything is listed unless an option leaves it out:

| Option | Leaves out |
|---|---|
| `ignore = true` | what `.ignore` files ignore, and, inside a git repository, what its `.gitignore` files, `.git/info/exclude` and git's global ignore file ignore |
| `skip_hidden = true` | names starting with `.` |
| `exclude = { ... }` | entries with those names, and everything inside them |
| `depth = n` | anything more than `n` levels down; `depth = 1` lists only what is directly in the folder |

When it fails, it answers `nil` and a message (see [Errors](@/concepts/errors.md#request-failures)).

## Grep

```lua
local hits = coroutine.yield({ 'grep', gauchito.cwd, 'TODO', ignore = true, skip_binary = true })
-- { { path = 'src/main.rs', line = 41, column = 7, text = '    // TODO: ...' }, ... }
```

It searches a regular expression in every file `walk` would list with the same options, and answers
one entry per matching line: the path relative to the folder, the line number and the position of
the first match in it, both from 0, and the line's text. `skip_binary = true` skips files that
contain a zero byte. Symlinks are skipped.

`grep` doesn't fail on a bad path: a folder that doesn't exist answers an empty list, and the path
of a file searches that one file, with `path = ''` in its hits. A pattern that doesn't parse
answers `nil` and the parser's message.

## Fuzzy matching

A fuzzy matcher ranks a list of strings by how well they match what the user is typing, the way a
file picker does. First you hand the list to `gau`, once:

```lua
local files = coroutine.yield({ 'walk', gauchito.cwd, ignore = true })
local matcher = gauchito.matcher.new(files, { paths = true })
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
