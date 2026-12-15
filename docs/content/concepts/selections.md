+++
title = "Selections"
weight = 5
+++

## Ranges

A **range** is a piece of text between two positions, `anchor` and `head`.

- `head` is the end that moves: where the cursor is drawn, the one arrow keys move.
- `anchor` is the end that stays put while you extend a selection.
- When `anchor == head`, the range is empty: a plain cursor with nothing selected.
- `gravity` says where each end goes when text is put in exactly at it: `{ 'left', 'right' }` is
  the anchor's and the head's, `'left'` before the text and `'right'` after it. Left out, both
  are `'left'`.

```text
text       | h | o | l | a |   | m | u | n | d | o |
positions  0   1   2   3   4   5   6   7   8   9   10

{ anchor = 5, head = 5 }     a cursor before 'm'
{ anchor = 5, head = 10 }    'mundo' selected, the cursor at its end
{ anchor = 10, head = 5 }    'mundo' selected, the cursor at its start
```

## Selections

A **selection** is a list of ranges on one buffer. With one range it is the usual single cursor;
with several it is multiple cursors. One of them is the **primary**, the one the config follows
when it scrolls or reports a line number.

```lua,check
local buf = gauchito.buffer('hola mundo')
local sel = gauchito.selection(buf)    -- one empty range at 0
local r = sel.ranges[sel.primary]
assert(r.anchor == 0 and r.head == 0)
```

| Field or call | What |
|---|---|
| `sel.ranges` | the list of ranges, each `{ anchor, head, gravity }` |
| `sel.primary` | the index of the primary range in that list |
| `sel:set(ranges, primary)` | replaces every range; `primary` is an index, 1 if left out |
| `sel.buf` | the buffer the selection is on |

- `sel.ranges` is a copy. Changing that table moves nothing; call `sel:set`.
- `sel:set` needs at least one range, and every position must be a valid one.
- `sel.buf` is a new Lua value each time you read it, so `sel.buf == buf` is false. Compare
  `sel.buf.id == buf.id`.

A buffer can have as many selections as you need: one per window, one per remote user.

## Normalization

Reading `sel.ranges` gives a normalized list:

- It is sorted by position.
- Ranges that overlap are merged into one. Ranges that only touch, like 0 to 3 and 3 to 5, stay
  apart. A merged range points backwards only when both did, and each of its ends keeps the
  gravity it had.
- Every range covers whole graphemes. An end that ended up inside one reads as the edge of that
  grapheme on the outside of the range, and an empty range as its start.
- `sel.primary` still points at the same range, or at the one it was merged into.

```lua,check
local sel = gauchito.selection(gauchito.buffer('hola mundo'))
sel:set({ { anchor = 5, head = 6 }, { anchor = 0, head = 3 }, { anchor = 2, head = 5 } }, 3)

local r = sel.ranges
assert(#r == 2)
assert(r[1].anchor == 0 and r[1].head == 5 and r[2].anchor == 5 and r[2].head == 6)
assert(sel.primary == 1)
```

If deleting the text between two cursors leaves them on the same spot, they become one the next
time you read `sel.ranges`.

## Edits

Every range follows the text through each edit, by the rule in
[How positions move](@/concepts/edits.md#how-positions-move). Unless its gravity says otherwise,
text typed exactly at a cursor goes after it, so every cursor there stays before the new text.
Where the cursor that typed it goes is the config's choice: it reads where the text went in from
the edits and sets its selection.

```lua,check
local buf = gauchito.buffer('hola mundo')
local mine = gauchito.selection(buf)
local theirs = gauchito.selection(buf)
mine:set({ { anchor = 5, head = 5 } })
theirs:set({ { anchor = 5, head = 5 } })

local _, edits = buf:apply({ gauchito.splice(5, 5, 'XY') })
assert(mine.ranges[1].head == 5)     -- nobody moved
mine:set({ { anchor = edits[1].new_to, head = edits[1].new_to } })
assert(mine.ranges[1].head == 7)     -- my cursor is past what I typed
assert(theirs.ranges[1].head == 5)   -- their cursor didn't move
```

A cursor set with `'right'` gravity goes after what is typed at it, with nothing to set:

```lua,check
local buf = gauchito.buffer('hola mundo')
local sel = gauchito.selection(buf)
sel:set({ { anchor = 5, head = 5, gravity = { 'right', 'right' } } })

buf:apply({ gauchito.splice(5, 5, 'XY') })
assert(sel.ranges[1].head == 7)
```

Then every cursor at that spot moves, whoever typed.

## Storing positions

A number in a variable doesn't follow the text: after an edit before it, it points at the wrong
place. Keep places in a selection or a [mark](@/concepts/marks.md). For positions a request answered, see
[Stale results](@/concepts/background.md#stale-results).
