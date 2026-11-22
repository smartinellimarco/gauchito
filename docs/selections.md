# Cursors and selections

## Ranges

A **range** is a piece of text between two positions, `anchor` and `head`. Both are byte positions,
as [Text](text.md#positions) defines them.

- `head` is the end that moves: where the cursor is drawn, the one arrow keys move.
- `anchor` is the end that stays put while you extend a selection.
- When `anchor == head`, the range is empty: a plain cursor with nothing selected.

```text
text        h  o  l  a     m  u  n  d  o
positions  0  1  2  3  4  5  6  7  8  9  10

{ anchor = 5, head = 5 }     a cursor before 'm'
{ anchor = 5, head = 10 }    'mundo' selected, the cursor at its end
{ anchor = 10, head = 5 }    'mundo' selected, the cursor at its start
```

## Selections

A **selection** is a list of ranges on one buffer. With one range it is the usual single cursor;
with several it is multiple cursors. One of them is the **primary**, the one your config follows
when it scrolls or reports a line number.

```lua
local sel = gauchito.selection.new(buf)    -- one empty range at 0
local r = sel.ranges[sel.primary]          -- { anchor = 0, head = 0 }
```

| Field or call | What |
|---|---|
| `sel.ranges` | the list of ranges, each `{ anchor, head }` |
| `sel.primary` | the index of the primary range in that list |
| `sel:set(ranges, primary)` | replaces every range; `primary` is an index, 1 if left out |
| `sel.buf` | the buffer the selection is on |

Moving the cursor is setting a new range:

```lua
local head = sel.ranges[sel.primary].head
sel:set({ { anchor = buf:right(head), head = buf:right(head) } })   -- one grapheme right
```

Selecting the word around the cursor:

```lua
local head = sel.ranges[sel.primary].head
local from, to = head, head
while from > 0 and buf:char_class(buf:left(from), '_') == 'word' do from = buf:left(from) end
while to < buf:len() and buf:char_class(to, '_') == 'word' do to = buf:right(to) end
sel:set({ { anchor = from, head = to } })
```

A few things to know about these values:

- `sel.ranges` is a copy. Changing that table moves nothing; call `sel:set`.
- `sel:set` needs at least one range, and every position must be a valid one.
- `sel.buf` is a new Lua value each time you read it, so `sel.buf == buf` is false. Compare
  `sel.buf.id == buf.id`.

## Ranges are always tidy

When you read `sel.ranges`, the list is cleaned up for you:

- It is sorted by position.
- Ranges that overlap are merged into one. Ranges that only touch, like 0 to 3 and 3 to 5, stay
  apart.
- Every range covers whole graphemes. A position that ended up inside one reads as the start of
  that grapheme.
- `sel.primary` still points at the same range, or at the one it was merged into.

```lua
sel:set({ { anchor = 5, head = 6 }, { anchor = 0, head = 3 }, { anchor = 2, head = 5 } }, 3)
-- sel.ranges: { anchor = 0, head = 5 }, { anchor = 5, head = 6 }; sel.primary == 1
```

## Ranges follow the text

When the text changes, every range of every selection moves to stay on the same text. You don't
update them yourself. For a splice that replaces `p` to `q` with `n` bytes, a position:

- before `p` stays where it is
- after `q` moves by however much the text grew or shrank
- between `p` and `q` moves to the start or the end of the new text, explained next

```lua
local buf = gauchito.buf.new('hola mundo')
local sel = gauchito.selection.new(buf)
sel:set({ { anchor = 10, head = 10 } })     -- the cursor at the end
buf:apply({ gauchito.splice.new(0, 0, '¡') })
sel.ranges[1].head                          -- 12: '¡' takes 2 bytes, the cursor moved with its text
```

## Whose edit it is

The second argument of `buf:apply` says which selection is making the edit. That decides where a
cursor sitting exactly at the edit ends up:

- the cursors of the selection making the edit go **after** the new text
- every other cursor stays **before** it

```lua
local buf = gauchito.buf.new('hola mundo')
local mine = gauchito.selection.new(buf)
local theirs = gauchito.selection.new(buf)
mine:set({ { anchor = 5, head = 5 } })
theirs:set({ { anchor = 5, head = 5 } })

buf:apply({ gauchito.splice.new(5, 5, 'XY') }, mine)
mine.ranges[1].head     -- 7: I typed, my cursor is past what I typed
theirs.ranges[1].head   -- 5: their cursor didn't move
```

That is why typing needs no cursor code: you insert at the cursor, by the cursor's selection, and
the cursor ends up after the letter. And it is why a second window on the same buffer, with its own
selection, isn't dragged along when you type in the first one.

An edit with no selection, like a reload from disk, belongs to nobody, and every cursor stays before
what it inserts.

You can make as many selections on a buffer as you need: one per window, one per remote user.

## Editing at every cursor

With several ranges, an edit is one splice per range, all in one batch:

```lua
local function insert(text)
    local splices = {}
    for _, r in ipairs(sel.ranges) do
        splices[#splices + 1] = gauchito.splice.new(r.head, r.head, text)
    end
    buf:apply(splices, sel)
end

local function backspace()
    local splices = {}
    for _, r in ipairs(sel.ranges) do
        local from, to = math.min(r.anchor, r.head), math.max(r.anchor, r.head)
        if from == to then from = buf:left(to) end   -- nothing selected: delete the char before
        splices[#splices + 1] = gauchito.splice.new(from, to, '')
    end
    buf:apply(splices, sel)
end
```

If deleting the text between two cursors leaves them on the same spot, they become one the next
time you read `sel.ranges`.

## Never store a position as a number

A number you keep in a variable doesn't follow the text: after an edit before it, it points at the
wrong place. To remember a place, keep it in a selection, or in a [mark](marks.md), which is made
for exactly that.
