# Marks

## What a mark is

Your config will want to remember places in the text: where a search matched, where a compiler
reported an error, a bookmark, the previous cursor positions for a jump list. A number in a variable
goes wrong after the next edit before it (see [Cursors and selections](selections.md)).

A **mark** is a range of the text, `from` to `to`, that follows its text through every edit the way
a cursor does, with any data you want attached. `gau` never draws or reads that data.

## Namespaces

Marks belong to a **namespace**, a handle you create once. Each part of your config uses its own,
so clearing the search matches can't remove the bookmarks:

```lua
local matches = gauchito.ns()
local bookmarks = gauchito.ns()
```

When nothing in your config refers to a namespace any more, its marks are removed from every
buffer.

## Making and reading marks

```lua
local ids = buf:mark(matches, {
    { from = 10, to = 15 },
    { from = 40, to = 44, data = { text = 'TODO' } },
})
-- ids: a number for each mark, in the same order
```

| Call | What |
|---|---|
| `buf:mark(ns, list)` | makes the marks and answers their ids |
| `buf:marks_in(ns, from, to)` | every mark of `ns` that overlaps `from` to `to`, sorted by position |
| `buf:marks(ns, ids)` | the marks with those ids, in that order |
| `buf:unmark(ns, ids)` | removes those marks |
| `buf:clear(ns)` | removes every mark of `ns` from the buffer |

A mark read back is `{ id, from, to, data }`, with `from` and `to` where its text is now:

```lua
buf:apply({ gauchito.splice.new(0, 0, '>>') })
local m = buf:marks(matches, { ids[1] })[1]   -- { id = ..., from = 12, to = 17 }
```

`marks_in` finds marks longer than the window too, so reading what is on screen is asking for the
positions of the first and last visible lines. It is fast enough to do on every draw.

## Drawing marks

A mark is drawn by turning it into a [span](drawing.md#spans):

```lua
local spans = {}
for _, m in ipairs(buf:marks_in(matches, buf:bol(n), buf:eol(n) + 1)) do
    spans[#spans + 1] = { from = m.from, to = m.to, style = { underline = true } }
end
f:line(0, row, f.w, buf, n, 0, 8, spans)
```

## Text typed at the edges

When text is typed exactly at the start or the end of a mark, does the mark take it in? By default
no: a search match shouldn't grow because you typed next to it. `gravity` sets it per end, with
`'left'` meaning "stay before text inserted here" and `'right'` "go after it":

| `gravity` | text typed at the start | text typed at the end |
|---|---|---|
| `{ 'right', 'left' }`, the default | stays out | stays out |
| `{ 'left', 'right' }` | goes in | goes in |
| `{ 'left', 'left' }` | goes in | stays out |
| `{ 'right', 'right' }` | stays out | goes in |

```lua
buf:mark(ns, { { from = 1, to = 3, gravity = { 'left', 'right' } } })   -- grows as you type
```

A snippet's placeholder wants to grow. A mark with no width, `from == to`, and
`{ 'right', 'right' }` moves after typed text, like a cursor; that is how you show another user's
cursor.

## When a mark goes away

Only when you remove it, with `unmark` or `clear`, or when its namespace is dropped. Edits never
remove a mark: if everything it covered is deleted, it stays with `from == to`, where the text was.
Using an id of a mark that is gone is an error.

`mark` and `unmark` are all or nothing: if one entry of the list is wrong, none is made or removed.

## Undo brings marks back

Deleting the text under a mark leaves the mark empty, and undoing that delete puts the text back
with the mark on it, as it was:

```lua
local buf = gauchito.buf.new('x = nil + 1')
local ns = gauchito.ns()
local id = buf:mark(ns, { { from = 4, to = 7, data = { message = 'nil value' } } })[1]

local v = buf:apply({ gauchito.splice.new(0, 11, '') })   -- delete everything
buf:marks(ns, { id })[1]                                  -- from = 0, to = 0

buf:apply(buf:inverse({ v }))                             -- undo
buf:marks(ns, { id })[1]                                  -- from = 4, to = 7 again
```

A diagnostic, a bookmark or a search match survives deleting its text and undoing it. A mark you
removed with `unmark` in between stays removed.

## Data

`data` can hold booleans, numbers, strings and tables of those. It is copied when the mark is made,
and every read gives you a new copy, so changing the table you read changes nothing; to change a
mark's data, unmark it and mark it again. Functions, buffers, and tables that contain themselves
can't be stored, and raise an error.
