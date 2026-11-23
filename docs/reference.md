# Reference

Every call, what it takes and what it answers. Each entry links to the page that explains it.

Positions are byte offsets from 0 and must fall at the start of a character, or the call raises
`position N is not a char boundary` (see [Text](text.md#positions)). Passing a value of the wrong
type, or a negative number where a position, a count or a size goes, raises
`bad argument #N to ...: error converting Lua ...`. These two errors are not repeated below.

A request is `coroutine.yield(request)`. **Fails with** lists what it answers after `nil` when it
can't do what you asked; **Errors** lists the mistakes that raise. An error raised by a request
stops the coroutine that yielded it (see [Errors](errors.md)).

## Requests

| Request | Answers |
|---|---|
| [`{ 'input' }`](#input) | the next event |
| [`{ 'suspend' }`](#suspend) | nothing, after the shell continues `gau` |
| [`{ 'read', path }`](#read) | the bytes, or a buffer, and the stamp |
| [`{ 'write', path, text }`](#write) | the new stamp |
| [`{ 'changed', path, since }`](#changed) | the stamp once it differs |
| [`{ 'run', program, ... }`](#run) | `{ code, stdout, stderr }` |
| [`{ 'search', buf, pattern }`](#search) | the matches |
| [`{ 'walk', dir }`](#walk) | the paths under a folder |
| [`{ 'grep', dir, pattern }`](#grep) | the matching lines under a folder |
| [`{ 'match', matcher, query, n }`](#match) | the best items for a query |
| [a coroutine](#a-coroutine) | nothing; starts it in the background |
| [`{ 'post', event }`](#post) | nothing; queues an event |
| [`{ 'cancel', co }`](#cancel) | nothing; stops a coroutine |
| [`{ 'sleep', ms }`](#sleep) | nothing, after a while |

### input

`coroutine.yield({ 'input', only = kind, timeout = ms })`

Waits for the next event in the queue.

| Field | Type | Accepts |
|---|---|---|
| `only` | string | optional: a `kind`; other events stay queued, in order |
| `timeout` | integer | optional: milliseconds, 0 or more |

**Answers** the event, see [Events](#events); or `nil` if `timeout` ran out first. With
`timeout = 0` and nothing queued, `nil` at once.

**Errors** `input: another coroutine is reading`, when another coroutine is already waiting on
`input`.

**Example** `coroutine.yield({ 'input', only = 'key', timeout = 1000 })` answers the next key, or
`nil` after a second.

**See** [Keys and events](input.md).

### suspend

`coroutine.yield({ 'suspend' })`

Gives the terminal back and stops `gau`, as ctrl-z does in a shell.

**Answers** nothing, once the shell continues `gau` with `fg`. The screen is blank then: draw.

**Errors** `suspend: no terminal until the config runs`, at the top level of the file.

**See** [The terminal](running.md#the-terminal).

### read

`coroutine.yield({ 'read', path, buffer = true })`

Reads a file.

| Field | Type | Accepts |
|---|---|---|
| `path` | string | any path |
| `buffer` | boolean | optional: `true` to answer a buffer instead of the bytes |

**Answers** the bytes as a string, or a buffer with `buffer = true`, and the file's stamp.

**Fails with** `'missing'`, `'is not a file'`, `'not utf-8'` (only with `buffer = true`), or the
system's message.

**Example** `local buf, stamp = coroutine.yield({ 'read', 'notes.txt', buffer = true })`

**See** [Reading](files.md#reading).

### write

`coroutine.yield({ 'write', path, text, expected = stamp, force = true, parents = true })`

Writes a file, never leaving it half written.

| Field | Type | Accepts |
|---|---|---|
| `path` | string | any path |
| `text` | string, buffer, or `{ buf, from, to }` | what to write |
| `expected` | stamp or `false` | the stamp you last saw, or `false` for "no file there" |
| `force` | boolean | `true` to write whatever is there |
| `parents` | boolean | optional: `true` to create missing folders |

One of `expected` or `force` is required.

**Answers** the new stamp.

**Fails with** `'changed on disk'`, `'read only'`, `'no folder'`, or the system's message.

**Errors** `write: needs expected, or force = true`; `write: expected must be a stamp or false`.

**Example** `local stamp, err = coroutine.yield({ 'write', path, buf, expected = file.stamp })`

**See** [Writing](files.md#writing).

### changed

`coroutine.yield({ 'changed', path, since = stamp })`

Waits until a file's stamp differs from `since`.

| Field | Type | Accepts |
|---|---|---|
| `path` | string | any path |
| `since` | stamp or `false` | the stamp to compare with; `false` for "no file" |

**Answers** the new stamp, or `false` if the file is gone. At once if it already differs. Never in
the middle of a write.

**Errors** `changed: since must be a stamp or false`.

**See** [Noticing changes on disk](files.md#noticing-changes-on-disk).

### run

`coroutine.yield({ 'run', program, args..., input = text, cwd = dir })`

Runs a program, with no shell, and waits for it to exit.

| Field | Type | Accepts |
|---|---|---|
| `program`, `args...` | strings | the program, then each argument |
| `input` | string, buffer, or `{ buf, from, to }` | optional: its stdin; empty without it |
| `cwd` | string | optional: the folder to run it in |

**Answers** `{ code, stdout, stderr }`. `code` is the exit code, or `nil` if a signal killed the
program. A program that exits with an error still answers.

**Fails with** the system's message, when the program can't start or `cwd` doesn't exist.

**Errors** `run: no program to run`.

**Example** `coroutine.yield({ 'run', 'sh', '-c', 'tr x y', input = 'x=1' }).stdout` is `'y=1'`.

**See** [Running a program](tools.md#running-a-program).

### search

`coroutine.yield({ 'search', buf, pattern, from, to })`

Finds every match of a regular expression in a buffer.

| Field | Type | Accepts |
|---|---|---|
| `buf` | buffer | |
| `pattern` | string | Rust regex syntax; `(?i)` ignores case |
| `from`, `to` | integers | optional: positions that limit the search; the whole text without them |

**Answers** a list of `{ from, to }`, in order, for the text as it was when you asked.

**Fails with** the regex parser's message.

**Example** `coroutine.yield({ 'search', gauchito.buf.new('Hola hola'), '(?i)hola' })` answers
`{ { from = 0, to = 4 }, { from = 5, to = 9 } }`.

**See** [Searching a buffer](tools.md#searching-a-buffer).

### walk

`coroutine.yield({ 'walk', dir, ignore = true, skip_hidden = true, exclude = names, depth = n })`

Lists the paths under a folder.

| Field | Type | Accepts |
|---|---|---|
| `dir` | string | a folder |
| `ignore` | boolean | optional: leave out what `.gitignore`, `.ignore` and git's global ignore file ignore |
| `skip_hidden` | boolean | optional: leave out names starting with `.` |
| `exclude` | list of strings | optional: leave out entries with these names, and what is inside them |
| `depth` | integer | optional: how many levels down; 1 is only the folder's own entries, 0 is nothing |

**Answers** the paths relative to `dir`, siblings sorted by name, folders ending in `/`.

**Fails with** `'missing'`, `'is not a folder'`, or the system's message.

**See** [Listing a folder](tools.md#listing-a-folder).

### grep

`coroutine.yield({ 'grep', dir, pattern, skip_binary = true, ... })`

Finds the lines that match a regular expression in the files under a folder.

| Field | Type | Accepts |
|---|---|---|
| `dir` | string | a folder, or a file to search alone |
| `pattern` | string | Rust regex syntax |
| `skip_binary` | boolean | optional: skip files with a zero byte |
| `ignore`, `skip_hidden`, `exclude`, `depth` | | as in `walk` |

**Answers** a list of `{ path, line, column, text }`, one per matching line, in regular files only:
the path relative to `dir`, the line and the position of the first match in it, both from 0, and
the line's text. A folder that doesn't exist answers an empty list.

**Fails with** the regex parser's message.

**See** [Grep](tools.md#grep).

### match

`coroutine.yield({ 'match', matcher, query, n })`

Ranks a matcher's items by a fuzzy query.

| Field | Type | Accepts |
|---|---|---|
| `matcher` | matcher | from `gauchito.matcher.new` |
| `query` | string | fzf syntax: `'exact`, `^prefix`, `suffix$`, `!not` |
| `n` | integer | how many to answer, 0 or more |

**Answers** a list of the best `n` as `{ index, positions }`, best first, and how many matched in
all. `index` is the item's place in the list given to `matcher.new`; `positions` are the positions
of the matched chars. An empty query keeps the original order.

**Example** with `{ 'a', 'b' }`, `coroutine.yield({ 'match', m, '', 0 })` answers `{}` and `2`.

**See** [Fuzzy matching](tools.md#fuzzy-matching).

### a coroutine

Yielding a coroutine made with `coroutine.create` starts it in the background.

**Answers** nothing, at once.

**Errors** `unknown request: ...`, for anything that is neither a request nor a coroutine, like a
function from `coroutine.wrap`.

**See** [Starting a coroutine](background.md#starting-a-coroutine).

### post

`coroutine.yield({ 'post', event })`

Puts a table at the end of the event queue.

| Field | Type | Accepts |
|---|---|---|
| `event` | table | anything; its `kind` is what `only` filters on |

**Answers** nothing, at once. The table arrives as is, the same table.

**See** [Telling the main loop](background.md#telling-the-main-loop).

### cancel

`coroutine.yield({ 'cancel', co })`

Stops a background coroutine and what it waits on.

| Field | Type | Accepts |
|---|---|---|
| `co` | coroutine | any coroutine other than the one cancelling |

**Answers** nothing, at once. A program it ran is killed; a write in progress still finishes.
Cancelling the main function quits `gau`.

**Errors** `cancel: a coroutine can't cancel itself`.

**See** [Cancelling](background.md#cancelling).

### sleep

`coroutine.yield({ 'sleep', ms })`

| Field | Type | Accepts |
|---|---|---|
| `ms` | integer | milliseconds, 0 or more |

**Answers** nothing, after `ms` milliseconds.

**See** [Timers](background.md#timers).

## Events

What `{ 'input' }` answers. Every event is a table with a `kind`.

| `kind` | Fields |
|---|---|
| `'key'` | `code`; `ch`, the character typed or `nil`; `ctrl`, `alt`, `shift`, booleans |
| `'mouse'` | `action`: `'press'`, `'release'`, `'drag'`, `'move'`, `'scroll'`; `button`: `'left'`, `'right'`, `'middle'`, with press, release and drag; `direction`: `'up'`, `'down'`, `'left'`, `'right'`, with scroll; `x`, `y`, the cell from 0; `ctrl`, `alt`, `shift` |
| `'resize'` | `w`, `h`, the new size in cells |
| `'signal'` | `name`: `'hup'` when the terminal closes, `'term'` when the system asks `gau` to stop |
| `'error'` | `message`, from a background coroutine that failed, with where it happened |
| any other | a table a coroutine posted |

`code` is one of `'char'`, `'space'`, `'enter'`, `'esc'`, `'backspace'`, `'del'`, `'ins'`,
`'tab'`, `'left'`, `'right'`, `'up'`, `'down'`, `'home'`, `'end'`, `'pageup'`, `'pagedown'`,
`'f1'` to `'f12'`, `'unknown'`. `ch` is set for `'char'` and `'space'`.

**See** [Keys and events](input.md).

## Buffers

| Call | Answers |
|---|---|
| [`gauchito.buf.new(bytes)`](#gauchitobufnewbytes) | a buffer |
| [`buf.id`, `buf.version`](#bufid-bufversion) | its id and version |
| [`buf:apply(splices, sel)`](#bufapplysplices-sel) | the new version |
| [`gauchito.splice.new(p, q, text)`](#gauchitosplicenewp-q-text) | a splice |
| [`buf:replace(text)`](#bufreplacetext) | `true` |
| [`buf:inverse(versions)`](#bufinverseversions) | splices that undo batches |
| [`buf:map(pos, v, gravity)`](#bufmappos-v-gravity) | where a position is now |
| [`buf:forget(v)`](#bufforgetv) | nothing |
| [`buf:len()`, `buf:doc_end()`](#buflen-bufdoc_end) | the length |
| [`buf:char(pos)`](#bufcharpos) | a character |
| [`buf:slice(from, to)`](#bufslicefrom-to) | a piece of text |
| [`buf:left(pos)`, `buf:right(pos)`](#bufleftpos-bufrightpos) | the next grapheme boundary |
| [`buf:left_inline(pos)`, `buf:right_inline(pos)`](#bufleft_inlinepos-bufright_inlinepos) | the same, within the line |
| [`buf:line_count()`](#bufline_count) | the number of lines |
| [`buf:line(n)`](#buflinen) | a line's text |
| [`buf:bol(n)`, `buf:eol(n)`](#bufboln-bufeoln) | where a line begins and ends |
| [`buf:line_at(pos)`](#bufline_atpos) | the line of a position |
| [`buf:line_start_of(pos)`, `buf:line_end_of(pos)`, `buf:first_non_ws(pos)`](#bufline_start_ofpos-bufline_end_ofpos-buffirst_non_wspos) | positions on a position's line |
| [`buf:char_class(pos, word)`](#bufchar_classpos-word) | the class of a character |
| [`buf:col_of(pos, tw)`](#bufcol_ofpos-tw) | a position's column |
| [`buf:byte_of(n, col, tw)`](#bufbyte_ofn-col-tw) | a column's position |
| [`buf:indent()`, `buf:line_ending()`, `buf:ends_with_newline()`](#bufindent-bufline_ending-bufends_with_newline) | how the text is written |

### gauchito.buf.new(bytes)

| Param | Type | Accepts |
|---|---|---|
| `bytes` | string | optional: UTF-8 text; empty without it |

**Answers** a buffer, or `nil` and `'not utf-8'`. A byte order mark stays, as the first char.

**See** [Buffers](text.md#buffers).

### buf.id, buf.version

`buf.id` is a number unique to the buffer in this run. `buf.version` is the current version, which
changes once per batch that changes the text; compare it with `==` and nothing else.

**See** [Versions](edits.md#versions).

### buf:apply(splices, sel)

Changes the text: the only way to.

| Param | Type | Accepts |
|---|---|---|
| `splices` | list of splices | positions all refer to the text before the batch; order doesn't matter |
| `sel` | selection | optional: whose edit it is; nobody's without it |

**Answers** the new version, or `nil` for an empty list. Every position in every selection and
mark moves with the text.

**Errors** `buf:apply: the splices of a batch overlap`; a splice's end past the end of the text
raises `position N is not a char boundary`; `buf:apply: the inverse is older than the text`;
`buf:apply: an inverse of another buffer`.

**Example** on `'abcdef'`, `buf:apply({ gauchito.splice.new(4, 4, 'Y'), gauchito.splice.new(1, 1, 'X') })`
makes `'aXbcdYef'`.

**See** [Changing text](edits.md), [Whose edit it is](selections.md#whose-edit-it-is).

### gauchito.splice.new(p, q, text)

| Param | Type | Accepts |
|---|---|---|
| `p`, `q` | integers | positions, `p` at most `q` |
| `text` | string | what replaces the bytes from `p` to `q` |

**Answers** a splice. Positions are checked when it is applied.

**Errors** `splice.new: p (N) must be <= q (M)`.

**See** [Splices](edits.md#splices).

### buf:replace(text)

Takes in a whole new text as the edits that differ, by nobody.

| Param | Type | Accepts |
|---|---|---|
| `text` | string, buffer, or `{ buf, from, to }` | UTF-8 text |

**Answers** `true`, or `nil` and `'not utf-8'` with nothing changed.

**See** [Replacing the whole text](edits.md#replacing-the-whole-text).

### buf:inverse(versions)

| Param | Type | Accepts |
|---|---|---|
| `versions` | list of versions | versions of this buffer that `apply` answered |

**Answers** the splices that take those batches back on the text as it is now, for `apply` before
any other edit. An empty list when there is nothing left to take back.

**Errors** `buf:inverse: a version of another buffer`; `buf:inverse: that version was forgotten`;
`buf:inverse: the version a buffer starts at has no batch`.

**See** [Undo](undo.md).

### buf:map(pos, v, gravity)

| Param | Type | Accepts |
|---|---|---|
| `pos` | integer | a position in the text as it was at `v` |
| `v` | version | a version of this buffer |
| `gravity` | string | `'left'` or `'right'`: before or after text inserted exactly at `pos` |

**Answers** where `pos` is now.

**Errors** `buf:map: gravity is 'left' or 'right', not '...'`; `buf:map: a version of another
buffer`; `buf:map: that version was forgotten`, for a version before one `forget` dropped.

**Example** after inserting `'¡'` (2 bytes) at 0, `buf:map(10, v, 'right')` is `12`.

**See** [Answers that arrive late](undo.md#answers-that-arrive-late).

### buf:forget(v)

| Param | Type | Accepts |
|---|---|---|
| `v` | version | a version of this buffer |

Drops the log up to `v`, included. `map` from `v` keeps working; `inverse` of `v` or older raises.

**Errors** `buf:forget: a version of another buffer`.

**See** [Forgetting](undo.md#forgetting).

### buf:len(), buf:doc_end()

**Answers** the length of the text in bytes, which is also its last position. Both answer the same.

### buf:char(pos)

| Param | Type | Accepts |
|---|---|---|
| `pos` | integer | a position, or anything past the end |

**Answers** the character right after `pos`, or `''` at or past the end.

### buf:slice(from, to)

| Param | Type | Accepts |
|---|---|---|
| `from`, `to` | integers | positions; past the end means the end |

**Answers** the text between them, as a string. This copies it into Lua; requests that take text
also take the buffer itself.

### buf:left(pos), buf:right(pos)

| Param | Type | Accepts |
|---|---|---|
| `pos` | integer | a position, 0 to `buf:len()` |

**Answers** the start of the grapheme before `pos`, or the end of the one after it. They stop at 0
and at the end. `\r\n` is one grapheme.

**Example** on `'año'`, `buf:left(3)` is `1` and `buf:right(1)` is `3`.

**See** [Graphemes](text.md#graphemes).

### buf:left_inline(pos), buf:right_inline(pos)

The same as `left` and `right`, but they stop at the start of the line and before its line break.

### buf:line_count()

**Answers** the number of lines, counting the empty line after a final line break.

**Example** `'hola\n'` has 2.

### buf:line(n)

| Param | Type | Accepts |
|---|---|---|
| `n` | integer | 0 or more |

**Answers** line `n` without its line break, or `''` past the last line.

### buf:bol(n), buf:eol(n)

| Param | Type | Accepts |
|---|---|---|
| `n` | integer | 0 or more |

**Answers** where line `n` begins, and where it ends before its line break. Past the last line, the
start and end of the last line.

**Example** on `'a\r\nb'`, `buf:eol(0)` is `1` and `buf:bol(1)` is `3`.

### buf:line_at(pos)

| Param | Type | Accepts |
|---|---|---|
| `pos` | integer | a position, or anything past the end |

**Answers** the number of the line `pos` is on; past the end, the last line.

### buf:line_start_of(pos), buf:line_end_of(pos), buf:first_non_ws(pos)

| Param | Type | Accepts |
|---|---|---|
| `pos` | integer | a position, 0 to `buf:len()` |

**Answers** the start of `pos`'s line, its end before the line break, and its first char that isn't
a space or a tab (the end of the line if there is none).

### buf:char_class(pos, word)

| Param | Type | Accepts |
|---|---|---|
| `pos` | integer | a position, or anything past the end |
| `word` | string | optional: extra chars that count as `'word'` |

**Answers** `'word'` for letters, digits and the chars in `word`; `'whitespace'` for spaces and
tabs; `'eol'` for line breaks and at or past the end; `'punct'` for everything else.

**Example** `gauchito.buf.new('_'):char_class(0)` is `'punct'`, and with `'_'` as `word`, `'word'`.

**See** [Words](text.md#words).

### buf:col_of(pos, tw)

| Param | Type | Accepts |
|---|---|---|
| `pos` | integer | a position, 0 to `buf:len()` |
| `tw` | integer | the tab width, 1 or more |

**Answers** the screen column where `pos` shows, from the start of its line.

**Errors** `tab width must be at least 1`.

**Example** on `'\tab'`, `buf:col_of(1, 4)` is `4`.

**See** [Columns](text.md#columns).

### buf:byte_of(n, col, tw)

| Param | Type | Accepts |
|---|---|---|
| `n` | integer | a line, 0 or more; past the last line means the last |
| `col` | integer | 0 or more; past the end of the line means its end |
| `tw` | integer | the tab width, 1 or more |

**Answers** the position that shows at column `col` of line `n`. A column inside a tab or a wide
char answers that char's position.

**Errors** `tab width must be at least 1`.

**Example** on `'\tab'` with `tw = 4`, `buf:byte_of(0, 2, 4)` is `0` and `buf:byte_of(0, 4, 4)` is
`1`.

**See** [Columns](text.md#columns).

### buf:indent(), buf:line_ending(), buf:ends_with_newline()

**Answers**, computed on each call:

- `buf:indent()`: `{ style = 'spaces', size = n }`, `{ style = 'tabs' }`, or `nil` when the first
  1000 lines don't show a clear winner.
- `buf:line_ending()`: `'lf'` or `'crlf'`, from the first line that has a break; `nil` with none.
- `buf:ends_with_newline()`: whether the text ends with a line break.

**See** [What the text looks like](text.md#what-the-text-looks-like).

## Selections

| Call | Answers |
|---|---|
| [`gauchito.selection.new(buf)`](#gauchitoselectionnewbuf) | a selection |
| [`sel.ranges`, `sel.primary`, `sel.buf`](#selranges-selprimary-selbuf) | its ranges, primary and buffer |
| [`sel:set(ranges, primary)`](#selsetranges-primary) | nothing |

### gauchito.selection.new(buf)

| Param | Type | Accepts |
|---|---|---|
| `buf` | buffer | |

**Answers** a selection on `buf` with one empty range at 0. Each selection is its own author for
[`apply`](#bufapplysplices-sel).

**See** [Selections](selections.md#selections).

### sel.ranges, sel.primary, sel.buf

- `sel.ranges`: a copy of the ranges, each `{ anchor, head }` in positions; sorted, overlapping ones
  merged, every range covering whole graphemes.
- `sel.primary`: the index of the primary range in `sel.ranges`.
- `sel.buf`: the buffer, a new Lua value on each read; compare buffers by `.id`.

**See** [Ranges are always tidy](selections.md#ranges-are-always-tidy).

### sel:set(ranges, primary)

| Param | Type | Accepts |
|---|---|---|
| `ranges` | list of `{ anchor, head }` | at least one; positions, 0 to `buf:len()` |
| `primary` | integer | optional: an index into `ranges`; 1 without it, and clamped to the list |

Replaces every range.

**Errors** `sel:set: at least one range required`.

**See** [Selections](selections.md#selections).

## Marks

| Call | Answers |
|---|---|
| [`gauchito.ns()`](#gauchitons) | a namespace |
| [`buf:mark(ns, marks)`](#bufmarkns-marks) | the new marks' ids |
| [`buf:marks_in(ns, from, to)`](#bufmarks_inns-from-to) | the marks in a range |
| [`buf:marks(ns, ids)`](#bufmarksns-ids) | marks by id |
| [`buf:unmark(ns, ids)`, `buf:clear(ns)`](#bufunmarkns-ids-bufclearns) | nothing |

### gauchito.ns()

**Answers** a new namespace. When nothing refers to it any more, its marks go from every buffer.

**See** [Namespaces](marks.md#namespaces).

### buf:mark(ns, marks)

| Param | Type | Accepts |
|---|---|---|
| `ns` | namespace | |
| `marks` | list of `{ from, to, gravity, data }` | `from` and `to` positions, `from` at most `to` |
| `gravity` | `{ start, end }` | optional: each `'left'` or `'right'`; `{ 'right', 'left' }` without it |
| `data` | boolean, number, string, or a table of those | optional; copied |

All or nothing: if one entry is wrong, no mark is made.

**Answers** the ids of the new marks, in the order given.

**Errors** `buf:mark: from N is past to M`; `buf:mark: unknown gravity ..., 'left' or 'right'`;
`buf:mark: data holds itself`; `buf:mark: data is booleans, numbers, strings and tables of those,
not a ...`.

**See** [Making and reading marks](marks.md#making-and-reading-marks),
[Text typed at the edges](marks.md#text-typed-at-the-edges).

### buf:marks_in(ns, from, to)

| Param | Type | Accepts |
|---|---|---|
| `ns` | namespace | |
| `from`, `to` | integers | 0 or more |

**Answers** a list of `{ id, from, to, data }` for every mark of `ns` that overlaps `from` to `to`,
marks longer than the range included, sorted by `from` and then `to`. `data` is a new copy.

### buf:marks(ns, ids)

| Param | Type | Accepts |
|---|---|---|
| `ns` | namespace | |
| `ids` | list of integers | ids of live marks of `ns` |

**Answers** the marks with those ids, in that order, as `{ id, from, to, data }`.

**Errors** `buf:marks: N is not a mark of this namespace`.

### buf:unmark(ns, ids), buf:clear(ns)

`unmark` removes the marks with those ids, all or nothing. `clear` removes every mark of `ns` from
the buffer.

**Errors** `buf:unmark: N is not a mark of this namespace`.

**See** [When a mark goes away](marks.md#when-a-mark-goes-away).

## Frames

| Call | Answers |
|---|---|
| [`gauchito.frame()`](#gauchitoframe) | a frame |
| [`f.w`, `f.h`](#fw-fh) | its size |
| [`f:text(x, y, str, style)`](#ftextx-y-str-style) | nothing |
| [`f:line(x, y, w, buf, n, col, tw, spans, at)`](#flinex-y-w-buf-n-col-tw-spans-at) | the x of `at` |
| [`f:region(x, y, w, h)`](#fregionx-y-w-h) | a frame for a rectangle |
| [`f:clear()`, `f:style(style)`](#fclear-fstylestyle) | nothing |
| [`f:cursor(x, y, shape)`](#fcursorx-y-shape) | nothing |
| [`f:draw()`](#fdraw) | nothing |

A **style** is `{ fg, bg, bold, dim, italic, underline, reverse }`. `fg` and `bg` are colors, see
[Styles](drawing.md#styles); the rest are booleans, `true` to turn on and `false` to turn off.
Fields it leaves out keep what the cell had, and fields it doesn't know are ignored. A **span** is
`{ from, to, style }`, with `from` and `to` positions in the buffer.

### gauchito.frame()

**Answers** a blank frame the size of the terminal.

**Errors** `frame: no terminal until the config runs`, at the top level of the file or with no
terminal.

### f.w, f.h

The frame's width and height in cells.

### f:text(x, y, str, style)

| Param | Type | Accepts |
|---|---|---|
| `x`, `y` | integers | a cell, 0 or more |
| `str` | string | |
| `style` | style | optional |

Writes `str` from that cell, cut at the right edge. Off the frame, it does nothing.

**Errors** `fg: unknown color ...`, `bg: ...`; `fg: a color index is 0 to 255`.

### f:line(x, y, w, buf, n, col, tw, spans, at)

| Param | Type | Accepts |
|---|---|---|
| `x`, `y` | integers | the cell where the line starts |
| `w` | integer | how many cells it can take |
| `buf`, `n` | buffer, integer | the buffer and the line; past the last line draws nothing |
| `col` | integer | the first column of the line to show; 0 shows it from its start |
| `tw` | integer | the tab width, 1 or more |
| `spans` | list of spans | optional: parts to style |
| `at` | integer | optional: a position on line `n` |

Draws the line: tabs as spaces, control chars as `^A`, invisible chars as their code number. A span
over the line break colors the cell after the end of the line.

**Answers** the screen x where `at` landed, or `nil` without `at` or when that x falls outside the
`w` cells. Pass an `at` on line `n`: for a position on another line it answers the x of the end of
line `n`.

**Errors** `tab width must be at least 1`; the color errors of a span's style.

**See** [Drawing a line of the buffer](drawing.md#drawing-a-line-of-the-buffer).

### f:region(x, y, w, h)

| Param | Type | Accepts |
|---|---|---|
| `x`, `y`, `w`, `h` | integers | a rectangle of this frame, 0 or more |

**Answers** a frame for that rectangle, counted from its own corner, sharing the cells and the
cursor of this one. Nothing drawn into it reaches outside the rectangle or outside this frame. Its
`w` and `h` are what you asked, even where the rectangle goes past the edge.

**See** [Regions](drawing.md#regions).

### f:clear(), f:style(style)

`clear` blanks every cell the frame shows, text and style. `style` applies a style to every cell the
frame shows, keeping their text.

### f:cursor(x, y, shape)

| Param | Type | Accepts |
|---|---|---|
| `x`, `y` | integers | a cell of this frame |
| `shape` | string | `'block'`, `'bar'` or `'underline'` |

Places the terminal's cursor. The last call wins, across a frame and its regions. A frame that
never calls it, or a cursor outside its region, leaves the cursor hidden.

**Errors** `unknown cursor shape: ...`.

### f:draw()

Puts the whole frame on the screen, regions included, sending only the cells that changed. It
doesn't pause.

## Everything else

### gauchito.argv, gauchito.cwd, gauchito.version

`argv` is the list of arguments for the config, `cwd` the absolute path of the folder `gau` started
in, `version` `gau`'s version as a string.

**See** [Information about the run](running.md#information-about-the-run).

### gauchito.mouse(on)

| Param | Type | Accepts |
|---|---|---|
| `on` | boolean | |

Turns mouse events on or off. Off when `gau` starts, and turned off when it quits.

**Errors** `mouse: no terminal until the config runs`.

**See** [The mouse](input.md#the-mouse).

### gauchito.width(text)

| Param | Type | Accepts |
|---|---|---|
| `text` | string | |

**Answers** how many cells `text` takes, as `f:text` draws it: 2 for a wide char, 0 for a combining
mark, control chars left out.

**Example** `gauchito.width('日a')` is `3`.

### gauchito.editorconfig(path)

| Param | Type | Accepts |
|---|---|---|
| `path` | string | a file's path |

**Answers** a table of the `.editorconfig` properties that apply to `path`, every value a lowercase
string; or `nil` and a message if an `.editorconfig` is malformed.

**See** [Choosing the options](text.md#choosing-the-options).

### gauchito.matcher.new(items, opts)

| Param | Type | Accepts |
|---|---|---|
| `items` | list of strings | |
| `opts` | `{ paths }` | optional: `paths = true` ranks a match right after a `/` higher |

**Answers** a matcher for [`match`](#match). `matcher.len` is how many items it
holds.

### gauchito.clipboard.get(), gauchito.clipboard.set(text)

| Param | Type | Accepts |
|---|---|---|
| `text` | string, buffer, or `{ buf, from, to }` | UTF-8 text |

**Answers** `get`: the clipboard's text; `set`: `true`. On failure, `nil` and `'not utf-8'` or the
system's message.

**See** [The clipboard](tools.md#the-clipboard).
