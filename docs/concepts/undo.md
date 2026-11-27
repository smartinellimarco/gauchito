# Undo

## The edit log

Every batch you apply is recorded in the buffer's **log**, under the [version](edits.md#versions)
`buf:apply` returned for it. Undoing is asking the buffer for the edits that take a batch back,
and applying them:

```lua
local buf = gauchito.buf.new('hola')
local v = buf:apply({ gauchito.splice.new(4, 4, ' mundo') })   -- 'hola mundo'

local undo = buf:inverse({ v })   -- the splices that take that batch back
buf:apply(undo)                   -- 'hola'
```

`buf:inverse(versions)` takes a list of versions, each naming a batch, and answers one list of
splices that removes all of them from the text as it is now.

## Inverse validity

The splices `inverse` answers are computed for the text at that moment. Apply them immediately,
before any other edit: if the text changes in between, `buf:apply` refuses them with an error.

In practice, never keep them across a `coroutine.yield`: while your coroutine is paused, others
run, and any of them can edit the buffer. Ask `inverse` again after the yield instead.

## Redo

Undoing is a batch like any other, with its own version. Redo is undoing the undo:

```lua
local v = buf:apply({ gauchito.splice.new(4, 4, ' mundo') })   -- 'hola mundo'
local undone = buf:apply(buf:inverse({ v }))                   -- 'hola'
buf:apply(buf:inverse({ undone }))                             -- 'hola mundo' again
```

## Later edits

Undo takes back only the batches you name. If the text changed after them, by a later batch of
yours, a reload, or another user, those changes stay:

```lua
local buf = gauchito.buf.new('abc')
local v = buf:apply({ gauchito.splice.new(1, 1, 'XY') })   -- 'aXYbc'
buf:apply({ gauchito.splice.new(0, 0, '!!') })             -- '!!aXYbc', someone else's edit
buf:apply(buf:inverse({ v }))                              -- '!!abc': only XY is gone
```

Text that an undo brings back brings back the [marks](marks.md#marks-and-undo) that were on it.

If there is nothing left to take back, because the batches' text was already deleted or you passed
no versions, `inverse` answers an empty list, and applying an empty list changes nothing and
answers `nil`.

## Steps

What a user calls one undo step is usually several batches: a word, or everything typed since
entering insert mode. Grouping batches into steps, deciding whether history is a line or a tree,
and where the cursor goes after an undo are config choices.
[Undo history](../recipes/undo-history.md) shows a linear one.

## Trimming the log

The log keeps every batch until you drop it. In a long session it grows with everything typed.
`buf:forget(v)` drops the log up to version `v`, included. After that, `map` from `v` still works,
but `inverse` of `v` or of anything older raises an error. A history with a size limit calls it
when it drops its oldest step.

## Mistakes

Applying an inverse after the text changed, mixing versions or inverses of two buffers, using a
version `forget` dropped, or asking for the version a buffer had before any edit are bugs in the
config, and raise an error. `gauchito.lua` lists each message under `buf:inverse`.
