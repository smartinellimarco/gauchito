# Undo

## What the buffer remembers

Every batch you apply is recorded in the buffer's **log**, under the [version](edits.md#versions)
`buf:apply` returned for it. Undoing is asking the buffer for the edits that take a batch back,
and applying them.

```lua
local buf = gauchito.buf.new('hola')
local v = buf:apply({ gauchito.splice.new(4, 4, ' mundo') })   -- 'hola mundo'

local undo = buf:inverse({ v })   -- the splices that take that batch back
buf:apply(undo)                   -- 'hola'
```

`buf:inverse(versions)` takes a list of versions, each naming a batch, and answers one list of
splices that removes all of them from the text as it is now.

## Apply the inverse right away

The splices `inverse` answers are computed for the text at that moment. Apply them immediately,
before any other edit: if the text changes in between, `buf:apply` refuses them with an error. In
practice, never keep them across a `coroutine.yield`: while your coroutine is paused, others run,
and any of them can edit the buffer, like your main loop handling a key or a watcher reloading the
file. When your coroutine continues, the splices describe a text that is gone. Ask `inverse` again
after the yield instead.

## Redo

Undoing is a batch like any other, with its own version. Redo is undoing the undo:

```lua
local v = buf:apply({ gauchito.splice.new(4, 4, ' mundo') })   -- 'hola mundo'
local undone = buf:apply(buf:inverse({ v }))                   -- 'hola'
buf:apply(buf:inverse({ undone }))                             -- 'hola mundo' again
```

## Edits made since are kept

Undo takes back only the batches you name. If the text changed after them, by a later batch of
yours, a reload, or another user, those changes stay:

```lua
local buf = gauchito.buf.new('abc')
local v = buf:apply({ gauchito.splice.new(1, 1, 'XY') })   -- 'aXYbc'
buf:apply({ gauchito.splice.new(0, 0, '!!') })             -- '!!aXYbc', someone else's edit
buf:apply(buf:inverse({ v }))                              -- '!!abc': only XY is gone
```

Text that an undo brings back brings back the [marks](marks.md#undo-brings-marks-back) that were
on it.

If there is nothing left to take back, because the batches' text was already deleted or you passed
no versions, `inverse` answers an empty list, and applying an empty list changes nothing and
answers `nil`.

## A history

Everything above is single batches. What a user calls "one undo step" is usually several: a word,
or everything typed since entering insert mode. Grouping batches into steps, deciding whether
history is a line or a tree, and where the cursor goes after an undo are your config's choices.

A linear history, with steps you close by calling `commit()`:

```lua
local history = { steps = {}, redo = {}, open = {} }

-- every edit goes through here instead of buf:apply
local function edit(splices)
    local v = buf:apply(splices, sel)
    if v then table.insert(history.open, v) end
end

-- closes the current step: call it on leaving insert mode, after each command, or on a pause
local function commit()
    if #history.open == 0 then return end
    table.insert(history.steps, { versions = history.open, ranges = sel.ranges })
    history.open, history.redo = {}, {}
end

local function undo()
    commit()
    local step = table.remove(history.steps)
    if not step then return end
    local before = sel.ranges
    local v = buf:apply(buf:inverse(step.versions), sel)
    table.insert(history.redo, { versions = { v }, ranges = before })
end

local function redo()
    local step = table.remove(history.redo)
    if not step then return end
    local v = buf:apply(buf:inverse(step.versions), sel)
    table.insert(history.steps, { versions = { v }, ranges = step.ranges })
end
```

Each step saves `sel.ranges`, so a config that wants the cursor back where it was can call
`sel:set` with them after an undo.

## Answers that arrive late

Only positions that live in a selection or a mark follow the text. A number you got any other way
is just a number, and nothing moves it. That includes every position a request answers: a search,
or a place reported by an external tool, is computed on a copy of the text as it was when you
asked, and comes back as plain numbers. If the text changed while the request ran, those numbers
point at the old text.

`buf:map(pos, v, gravity)` moves such a number from version `v` to where that spot is now:

```lua
local v = buf.version
-- ... the text changes: '¡' inserted at 0 ...
buf:map(10, v, 'right')   -- 12
```

`gravity` decides what happens if text was inserted exactly at that position: `'left'` keeps it
before the new text, `'right'` moves it after.

If you are going to keep those positions around, turn them into [marks](marks.md) instead, and
they will follow the text from then on.

## Forgetting

The log keeps every batch until you drop it. In a long session it grows with everything typed.
`buf:forget(v)` drops the log up to version `v`, included. After that, `map` from `v` still works,
but `inverse` of `v` or of anything older raises an error. A history with a size limit calls it
when it drops its oldest step.

## Mistakes

Applying an inverse after the text changed, mixing versions or inverses of two buffers, using a
version `forget` dropped, or asking for the version a buffer had before any edit are bugs in the
config, and raise an error. The [reference](reference.md#bufinverseversions) lists each message.
