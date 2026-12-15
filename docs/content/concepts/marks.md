+++
title = "Marks"
weight = 6
+++

## Overview

A config remembers places in the text: search matches, compiler errors, bookmarks, a jump list. A
**mark** is a range of the text, `from` to `to`, that follows its text through every edit the way
a cursor does, with any data you want attached. `gau` never draws or reads that data.

## Namespaces

Marks belong to a **namespace**, a handle you create once. Each part of the config uses its own,
so clearing the search matches can't remove the bookmarks:

```lua
local matches = gauchito.namespace()
local bookmarks = gauchito.namespace()
```

When nothing in the config refers to a namespace any more, its marks are removed from every buffer.

## Making and reading marks

```lua,check
local buf = gauchito.buffer(string.rep('x', 50))
local matches = gauchito.namespace()
local ids = buf:mark(matches, {
    { from = 10, to = 15 },
    { from = 40, to = 44, data = { text = 'TODO' } },
})
assert(#ids == 2)   -- a number for each mark, in the same order
```

| Call | What |
|---|---|
| `buf:mark(ns, list)` | makes the marks and answers their ids |
| `buf:marks_in(ns, from, to)` | every mark of `ns` in the window from `from` to `to`, `to` included: a mark that shares a byte with it, and an empty mark that sits in it, sorted by position |
| `buf:marks(ns, ids)` | the marks with those ids, in that order |
| `buf:unmark(ns, ids)` | removes those marks |
| `buf:clear(ns)` | removes every mark of `ns` from the buffer |

A mark read back is `{ id, from, to, data }`, with `from` and `to` where its text is now:

```lua,check
local buf = gauchito.buffer(string.rep('x', 50))
local matches = gauchito.namespace()
local ids = buf:mark(matches, { { from = 10, to = 15 } })

buf:apply({ gauchito.splice(0, 0, '>>') })
local m = buf:marks(matches, { ids[1] })[1]
assert(m.id == ids[1] and m.from == 12 and m.to == 17)
```

The marks of line `n` are the ones from `buf:bol(n)` to `buf:eol(n)`, and all of them are the ones
from 0 to `buf:len()`:

```lua,check
local buf = gauchito.buffer('uno\ndos')
local ns = gauchito.namespace()
buf:mark(ns, { { from = 0, to = 3 }, { from = 3, to = 3 }, { from = 7, to = 7 } })

assert(#buf:marks_in(ns, buf:bol(0), buf:eol(0)) == 2)
assert(#buf:marks_in(ns, buf:bol(1), buf:eol(1)) == 1)   -- the empty one at the end of the text
assert(#buf:marks_in(ns, 0, buf:len()) == 3)
```

`marks_in` is fast enough to call on every draw. A mark is drawn by turning it into a
[span](@/concepts/drawing.md#spans).

## Gravity

By default, text typed exactly at the start or the end of a mark stays out of it, so a search match
doesn't grow when you type next to it. `gravity` sets this per end, with `'left'` meaning "stay
before text inserted here" and `'right'` "go after it" (see
[How positions move](@/concepts/edits.md#how-positions-move)):

| `gravity` | text typed at the start | text typed at the end |
|---|---|---|
| `{ 'right', 'left' }`, the default | stays out | stays out |
| `{ 'left', 'right' }` | goes in | goes in |
| `{ 'left', 'left' }` | goes in | stays out |
| `{ 'right', 'right' }` | stays out | goes in |

```lua,check
local buf = gauchito.buffer('abcd')
local ns = gauchito.namespace()
local id = buf:mark(ns, { { from = 1, to = 3, gravity = { 'left', 'right' } } })[1]

buf:apply({ gauchito.splice(1, 1, 'Y'), gauchito.splice(3, 3, 'X') })
local m = buf:marks(ns, { id })[1]
assert(m.from == 1 and m.to == 5)   -- it grew at both ends
```

A snippet's placeholder grows. A mark with no width, `from == to`, and `{ 'right', 'right' }`
moves after typed text, like a cursor; that is how another user's cursor is shown.

## Lifetime

A mark goes away only when you remove it, with `unmark` or `clear`, or when its namespace is
dropped. Edits never remove a mark: if everything it covered is deleted, it stays with
`from == to`, where the text was. Using an id of a mark that is gone is an error.

`mark` and `unmark` are all or nothing: if one entry of the list is wrong, none is made or removed.

## Marks and undo

Deleting the text under a mark leaves the mark empty, and undoing that delete puts the text back
with the mark on it, as it was:

```lua,check
local buf = gauchito.buffer('x = nil + 1')
local ns = gauchito.namespace()
local id = buf:mark(ns, { { from = 4, to = 7, data = { message = 'nil value' } } })[1]

local v = buf:apply({ gauchito.splice(0, 11, '') })   -- delete everything
local m = buf:marks(ns, { id })[1]
assert(m.from == 0 and m.to == 0)

buf:undo({ v })
m = buf:marks(ns, { id })[1]
assert(m.from == 4 and m.to == 7)                         -- where it was
```

A mark you removed with `unmark` in between stays removed.

## Data

`data` can hold booleans, numbers, strings and tables of those. It is copied when the mark is made,
and every read gives you a new copy, so changing the table you read changes nothing; to change a
mark's data, unmark it and mark it again. Functions, buffers, and tables that contain themselves
can't be stored, and raise an error.
