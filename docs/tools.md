# Tools

`gau` has requests for the slow jobs an editor needs: running a program, searching, listing a
project, fuzzy matching. They run inside `gau`, off the thread your Lua runs on. The coroutine that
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

It answers when the program exits. A program that exits with an error still answers, with its
`code`; `code` is `nil` when the program was killed. If the program can't start, for example
because it isn't installed, the request answers `nil` and the system's message.

There is no shell in between, so `|`, `*` and `$HOME` mean nothing. To use a shell, run one:

```lua
coroutine.yield({ 'run', 'sh', '-c', 'git diff | wc -l' })
```

Programs you start are killed when `gau` quits.

Formatting the buffer, keeping the cursors on unchanged lines:

```lua
local function format()
    local out = coroutine.yield({ 'run', 'stylua', '-', input = buf })
    if out and out.code == 0 then buf:replace(out.stdout) end
end
```

## Searching a buffer

```lua
local hits = coroutine.yield({ 'search', buf, 'TODO' })
-- { { from = 12, to = 16 }, { from = 80, to = 84 } }
```

It answers every match of a regular expression, in order, as a list of `{ from, to }` positions.
Two optional numbers after the pattern limit it to a part of the buffer: `{ 'search', buf, 'TODO',
from, to }`. Searching forward from the cursor is searching from `head`, and wrapping around is a
second search from 0.

The syntax is that of Rust's regex library, which understands Unicode: `(?i)` at the start ignores
case, `\b` is a word boundary, `\d` a digit. A pattern that doesn't parse answers `nil` and the
parser's message, which says what is wrong.

The search runs on a copy of the text as it was when you asked; see
[Background work](background.md#answers-about-an-old-text) for what that means when the user types
meanwhile.

## Listing a folder

```lua
local paths = coroutine.yield({ 'walk', gauchito.cwd, ignore = true, exclude = { '.git' } })
-- { 'README.md', 'src/', 'src/main.rs', ... }
```

It answers every path under the folder, relative to it, sorted by name, with folders ending in `/`.
Everything is listed unless an option leaves it out:

| Option | Leaves out |
|---|---|
| `ignore = true` | what the project's `.gitignore` and `.ignore` files, and git's global ignore file, ignore |
| `skip_hidden = true` | names starting with `.` |
| `exclude = { ... }` | entries with those names, and everything inside them |
| `depth = n` | anything more than `n` levels down; `depth = 1` lists only what is directly in the folder |

When it fails, it answers `nil` and `'missing'` if the folder doesn't exist, `'is not a folder'` if
the path is a file, or the system's message.

## Grep

```lua
local hits = coroutine.yield({ 'grep', gauchito.cwd, 'TODO', ignore = true, skip_binary = true })
-- { { path = 'src/main.rs', line = 41, column = 7, text = '    // TODO: ...' }, ... }
```

It searches a regular expression in every file `walk` would list with the same options, and answers
one entry per matching line: the path relative to the folder, the line number and the position of
the first match in it, both from 0, and the line's text. `skip_binary = true` skips files that
contain a zero byte, which is how binary files are told apart. Symlinks are skipped.

Unlike `walk`, `grep` doesn't fail on a bad path: a folder that doesn't exist answers an empty
list, and the path of a file searches that one file.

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
match right after a `/` higher, which is what a file picker wants. `matcher.len` is the number of
items.

A file picker, putting the pieces together. `picker` is a table `show()` draws while it is set, and
`open` is your function to open a file:

```lua
local function pick_file()
    local files = coroutine.yield({ 'walk', gauchito.cwd, ignore = true, exclude = { '.git' } })
    local matcher = gauchito.matcher.new(files, { paths = true })
    picker = { query = '', selected = 1 }
    picker.hits = coroutine.yield({ 'match', matcher, '', 50 })
    while true do
        show()
        local key = coroutine.yield({ 'input', only = 'key' })
        if key.code == 'esc' then break end
        if key.code == 'enter' then
            local hit = picker.hits[picker.selected]
            if hit then open(files[hit.index]) end
            break
        elseif key.code == 'down' then
            picker.selected = math.min(picker.selected + 1, #picker.hits)
        elseif key.code == 'up' then
            picker.selected = math.max(picker.selected - 1, 1)
        elseif key.code == 'backspace' and #picker.query > 0 then
            picker.query = picker.query:sub(1, utf8.offset(picker.query, -1) - 1)
        elseif key.ch then
            picker.query = picker.query .. key.ch
        end
        picker.hits = coroutine.yield({ 'match', matcher, picker.query, 50 })
    end
    picker = nil
end
```

## The clipboard

```lua
gauchito.clipboard.set(text)                -- a string, a buffer, or { buf, from, to }
local text, err = gauchito.clipboard.get()
```

These reach the system clipboard on macOS and on Linux with X11 or Wayland. They are plain calls;
on failure they answer `nil` and the system's message. On Linux, text you copy stays available
while `gau` runs, and after it quits only if a clipboard manager kept it.

Over ssh, these reach the clipboard of the machine `gau` runs on, which usually has none, and never
yours: your clipboard is on the machine where your terminal runs. Terminals can copy to it through
an escape sequence, OSC 52, which travels over the same ssh connection, but `gau` doesn't offer it
yet.
