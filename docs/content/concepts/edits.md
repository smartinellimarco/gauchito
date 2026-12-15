+++
title = "Edits"
weight = 4
+++

## Splices

A **splice** describes one change: replace the bytes from position `from` to position `to` with
some text.

```lua
gauchito.splice(3, 3, 'x')      -- insert: nothing between 3 and 3 is replaced by 'x'
gauchito.splice(1, 3, '')       -- delete: the bytes from 1 to 3 are replaced by nothing
gauchito.splice(0, 4, 'chau')   -- replace the first 4 bytes
```

`from` must not be greater than `to`, and both must be valid positions (see
[Text](@/concepts/text.md#positions)).

## Batches

`buf:apply` is the only way to change the text. It takes a list of splices, a **batch**, and every
position in it refers to the text as it was before the batch. You never adjust one splice for
another, and the order of the list doesn't matter:

```lua,check
local buf = gauchito.buffer('abcdef')
buf:apply({ gauchito.splice(4, 4, 'Y'), gauchito.splice(1, 1, 'X') })
-- Y went where 'e' was in the old text, even though X came first
assert(buf:slice(0, buf:len()) == 'aXbcdYef')
```

If two splices in a batch overlap, or a position falls inside a character, `apply` raises an error
and changes nothing.

## Versions

Every buffer has a `buf.version`, which changes each time a batch changes the text and at no other
time. Keep one, compare it later, and you know whether the text changed in between:

```lua,check
local buf = gauchito.buffer('hola')
local saved = buf.version
buf:apply({ gauchito.splice(0, 0, 'x') })
assert(buf.version ~= saved)   -- the text changed since
```

That is how a config knows whether there are unsaved changes, or whether the text changed while it
was waiting for something. `buf:apply` returns the new version too, or `nil` when nothing changed:
the list was empty, or no splice in it took anything out or put anything in.

A version is opaque: you can compare it with `==` and hand it back to its buffer, nothing else. It
knows its buffer, so passing it to another one is an error.

## What changed

`buf:apply`, `buf:undo`, `buf:replace` and `buf:merge` answer a list of **edits**, what the batch
changed. For a language server or anything else that keeps its own copy of the text, they say how
to bring that copy up to date, even when `gau` computed the change, as in an undo or a reload:

```lua,check
local buf = gauchito.buffer('abcdef')
local v, edits = buf:apply({ gauchito.splice(4, 5, 'XY'), gauchito.splice(1, 1, 'Z') })
assert(buf:slice(0, buf:len()) == 'aZbcdXYf')

-- 'abcdef' -> 'aZbcdef'
assert(edits[1].from == 1 and edits[1].removed == '' and edits[1].new_to == 2)
-- 'aZbcdef' -> 'aZbcdXYf'
assert(edits[2].from == 5 and edits[2].removed == 'e' and edits[2].new_to == 7)
```

The splices speak about the text before the batch, in any order. The edits go left to right, and
each speaks about the text the one before it left, as a log does. In that order nothing after an
edit moves it, so `from` and the text it put in, `buf:slice(e.from, e.new_to)`, are where they are
now. Where the removed text ended in the copy is `from` plus the length of `removed`.

An edit is a stretch of the text that changed, as long as it goes. Splices that touch come back as
one edit, with all they took out and all they put in:

```lua,check
local buf = gauchito.buffer('abcdef')
local v, edits = buf:apply({ gauchito.splice(3, 3, 'X'), gauchito.splice(3, 5, 'Y') })
assert(buf:slice(0, buf:len()) == 'abcXYf')
assert(#edits == 1)
assert(edits[1].from == 3 and edits[1].removed == 'de' and edits[1].new_to == 5)
```

So the edits are the same list wherever the batch is seen: where it was applied, where it is
undone, and in another buffer that merges it.

When nothing changed, the version is `nil` and the list is empty.

## Replacing the whole text

`buf:replace(text)` makes the buffer hold a new text. It compares the new text with the old one and
applies only the parts that differ:

```lua,check
local buf = gauchito.buffer('uno\ndos\ntres\n')
local sel = gauchito.selection(buf)
sel:set({ { anchor = 10, head = 10 } })     -- inside 'tres'

local v, edits = buf:replace('uno\nDOS\ntres\n')
assert(edits[1].removed == 'dos')
assert(sel.ranges[1].head == 10)          -- still inside 'tres'
```

Cursors and marks on text that didn't change stay where they were, which is what a reload from disk
needs. With bytes that aren't UTF-8 it answers `nil`, `nil` and `'not utf-8'`, and nothing changes.

## How positions move

Every position that lives on the buffer, the ends of every selection range and every mark, holds on
to one byte of the text: a `'left'` one to the byte before it, a `'right'` one to the byte after it.
That is its **gravity**, and it is all a position needs to stay on the same text:

- text put in somewhere else moves it with the text around it
- text put in exactly at it goes after a `'left'` position and before a `'right'` one
- deleting the byte it holds on to leaves it where that byte was, at the start of whatever replaced
  it, and an undo that brings the byte back brings the position back with it

Gravity comes from three places:

| What | Where gravity comes from | Default |
|---|---|---|
| selection ranges | `gravity = { anchor, head }` of each range in `sel:set` | `{ 'left', 'left' }`: text typed at a cursor leaves it before the new text |
| marks | `gravity = { start, end }` when the mark is made | `{ 'right', 'left' }`: text typed at either edge stays out |
| a stored number | the third argument of `buf:map(pos, v, gravity)` | none, it is required |

So inserting at a cursor leaves every `'left'` cursor at that spot before the inserted text. The config
moves the one that typed with `sel:set`, to where its text ended, and another window's cursor at
the same spot stays before it. See [Selections](@/concepts/selections.md),
[Marks](@/concepts/marks.md) and [Stale results](@/concepts/background.md#stale-results).
