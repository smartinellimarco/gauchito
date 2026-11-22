# Reference

Every call in one place. Each section links to the page that explains it.

## Requests

Each is `coroutine.yield(request)`. On failure they answer `nil` and a message ([Errors](errors.md)).

| Request | Answers | Page |
|---|---|---|
| `{ 'input' }` | the next event | [Keys and events](input.md) |
| `{ 'input', only = kind }` | the next event of that kind; the others stay queued | [Keys and events](input.md#reading-keys-inside-a-command) |
| `{ 'input', timeout = ms }` | the next event, or `nil` after `ms` milliseconds | [Keys and events](input.md#key-sequences) |
| `{ 'suspend' }` | nothing, once the shell continues `gau` | [How a config runs](running.md#the-terminal) |
| `{ 'read', path }` | the bytes and the stamp | [Files](files.md#reading) |
| `{ 'read', path, buffer = true }` | a buffer and the stamp | [Files](files.md#reading) |
| `{ 'write', path, text, expected = stamp }` | the new stamp; `expected = false` means "no file" | [Files](files.md#writing) |
| `{ 'write', path, text, force = true }` | the new stamp | [Files](files.md#writing) |
| `{ 'write', ..., parents = true }` | the same, creating missing folders | [Files](files.md#writing) |
| `{ 'changed', path, since = stamp }` | the stamp once it differs from `since`; `false` if the file is gone | [Files](files.md#noticing-changes-on-disk) |
| `{ 'run', program, args..., input = text, cwd = dir }` | `{ code, stdout, stderr }` | [Tools](tools.md#running-a-program) |
| `{ 'search', buf, pattern, from, to }` | the matches, as `{ from, to }` | [Tools](tools.md#searching-a-buffer) |
| `{ 'walk', dir, ignore, skip_hidden, exclude, depth }` | the paths under `dir` | [Tools](tools.md#listing-a-folder) |
| `{ 'grep', dir, pattern, skip_binary, ... }` | `{ path, line, column, text }` per matching line | [Tools](tools.md#grep) |
| `{ 'match', matcher, query, n }` | the best `n` as `{ index, positions }`, and the total | [Tools](tools.md#fuzzy-matching) |
| a coroutine | nothing; starts it in the background | [Background work](background.md) |
| `{ 'post', event }` | nothing; puts `event` in the queue | [Background work](background.md#telling-the-main-loop) |
| `{ 'cancel', co }` | nothing; stops `co` and what it waits on | [Background work](background.md#cancelling) |
| `{ 'sleep', ms }` | nothing, after `ms` milliseconds | [Background work](background.md#timers) |

Where a request takes text, it is a string, a buffer, or `{ buf, from, to }`.

## Events

| `kind` | Fields |
|---|---|
| `'key'` | `code`, `ch`, `ctrl`, `alt`, `shift` |
| `'mouse'` | `action`, `button`, `direction`, `x`, `y`, `ctrl`, `alt`, `shift` |
| `'resize'` | `w`, `h` |
| `'signal'` | `name`: `'hup'` or `'term'` |
| `'error'` | `message` |
| any other | a table a coroutine posted |

`code` is one of `'char'`, `'space'`, `'enter'`, `'esc'`, `'backspace'`, `'del'`, `'ins'`,
`'tab'`, `'left'`, `'right'`, `'up'`, `'down'`, `'home'`, `'end'`, `'pageup'`, `'pagedown'`,
`'f1'` to `'f12'`, `'unknown'`. See [Keys and events](input.md).

## Buffers

[Text](text.md), [Changing text](edits.md), [Undo](undo.md).

| Call | Answers |
|---|---|
| `gauchito.buf.new(bytes)` | a buffer; empty without `bytes` |
| `buf.id` | a number unique to this buffer |
| `buf.version` | the current version |
| `buf:apply(splices, sel)` | the new version, or `nil` for an empty list |
| `buf:replace(text)` | `true`, after taking in the new text |
| `buf:inverse(versions)` | the splices that undo those batches |
| `buf:map(pos, v, gravity)` | where `pos` at version `v` is now |
| `buf:forget(v)` | nothing; drops the log up to `v` |
| `gauchito.splice.new(p, q, text)` | a splice |
| `buf:len()`, `buf:doc_end()` | the length in bytes, the last position |
| `buf:char(pos)` | the char after `pos` |
| `buf:slice(from, to)` | the text between two positions |
| `buf:left(pos)`, `buf:right(pos)` | the previous and next grapheme boundary |
| `buf:left_inline(pos)`, `buf:right_inline(pos)` | the same, without leaving the line |
| `buf:line_count()` | the number of lines |
| `buf:line(n)` | line `n`, without its line break |
| `buf:bol(n)`, `buf:eol(n)` | where line `n` begins and ends |
| `buf:line_at(pos)` | the line `pos` is on |
| `buf:line_start_of(pos)`, `buf:line_end_of(pos)`, `buf:first_non_ws(pos)` | the start, the end, and the first non-blank char of `pos`'s line |
| `buf:char_class(pos, word)` | `'word'`, `'whitespace'`, `'eol'` or `'punct'` |
| `buf:col_of(pos, tw)` | the column of `pos` |
| `buf:byte_of(n, col, tw)` | the position at column `col` of line `n` |
| `buf:indent()` | the guessed indentation, or `nil` |
| `buf:line_ending()` | `'lf'`, `'crlf'`, or `nil` |
| `buf:ends_with_newline()` | `true` or `false` |

## Selections

[Cursors and selections](selections.md).

| Call | Answers |
|---|---|
| `gauchito.selection.new(buf)` | a selection with one cursor at 0 |
| `sel.ranges` | a copy of the ranges, each `{ anchor, head }` |
| `sel.primary` | the index of the primary range |
| `sel:set(ranges, primary)` | nothing; replaces the ranges |
| `sel.buf` | its buffer; compare buffers by `.id` |

## Marks

[Marks](marks.md).

| Call | Answers |
|---|---|
| `gauchito.ns()` | a new namespace |
| `buf:mark(ns, { { from, to, gravity, data }, ... })` | the ids of the new marks |
| `buf:marks_in(ns, from, to)` | `{ id, from, to, data }` for each mark overlapping the range |
| `buf:marks(ns, ids)` | the same, by id |
| `buf:unmark(ns, ids)` | nothing; removes them |
| `buf:clear(ns)` | nothing; removes every mark of `ns` |

## Frames

[Drawing](drawing.md).

| Call | Does |
|---|---|
| `gauchito.frame()` | answers a blank frame the size of the terminal |
| `f.w`, `f.h` | its width and height |
| `f:text(x, y, str, style)` | writes a string |
| `f:line(x, y, w, buf, n, col, tw, spans, at)` | draws line `n`; answers the x of `at`, or `nil` |
| `f:region(x, y, w, h)` | answers a frame for that rectangle |
| `f:clear()` | blanks every cell |
| `f:style(style)` | applies a style to every cell |
| `f:cursor(x, y, shape)` | places the cursor: `'block'`, `'bar'`, `'underline'` |
| `f:draw()` | puts the frame on screen |

A style is `{ fg, bg, bold, dim, italic, underline, reverse }`. A span is `{ from, to, style }`.

## Everything else

| Name | What | Page |
|---|---|---|
| `gauchito.argv` | the config's arguments | [How a config runs](running.md#information-about-the-run) |
| `gauchito.cwd` | the folder `gau` started in | [How a config runs](running.md#information-about-the-run) |
| `gauchito.version` | `gau`'s version | [How a config runs](running.md#information-about-the-run) |
| `gauchito.mouse(on)` | turns mouse events on or off | [Keys and events](input.md#the-mouse) |
| `gauchito.width(text)` | the cells a string takes | [Drawing](drawing.md#writing-strings) |
| `gauchito.editorconfig(path)` | the `.editorconfig` properties for a path, or `nil` and a message if the file is malformed | [Text](text.md#what-the-text-looks-like) |
| `gauchito.matcher.new(items, { paths })` | a matcher for `match` | [Tools](tools.md#fuzzy-matching) |
| `gauchito.clipboard.get()`, `gauchito.clipboard.set(text)` | the system clipboard | [Tools](tools.md#the-clipboard) |

## Limits

- The super (cmd) key doesn't arrive, and ctrl-i arrives as tab.
- No clipboard over ssh.
- Input methods for Chinese or Japanese: only the final text arrives, never the composition.
- Right-to-left text is moved through and selected in the order its bytes are stored.
- `run` has no timeout, and nothing waits for a coroutine to finish.
