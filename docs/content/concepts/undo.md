+++
title = "Undo"
weight = 7
+++

## Undoing a batch

Every batch you apply keeps its [version](@/concepts/edits.md#versions), the one `buf:apply` returned for it.
Undoing is naming batches and asking the buffer to take them out:

```lua,check
local buf = gauchito.buf.new('hola')
local v = buf:apply({ gauchito.splice.new(4, 4, ' mundo') })
assert(buf:slice(0, buf:len()) == 'hola mundo')

buf:undo({ v })
assert(buf:slice(0, buf:len()) == 'hola')
```

`buf:undo(versions)` takes a list of versions, each naming a batch, and takes all of them out of the
text as it is now, in one batch.

## Redo

Undoing is a batch like any other, with its own version. Redo is undoing the undo:

```lua,check
local buf = gauchito.buf.new('hola')
local v = buf:apply({ gauchito.splice.new(4, 4, ' mundo') })
local undone = buf:undo({ v })
assert(buf:slice(0, buf:len()) == 'hola')

buf:undo({ undone })
assert(buf:slice(0, buf:len()) == 'hola mundo')
```

## Later edits

Undo takes out only the batches you name. If the text changed after them, by a later batch of
yours, a reload, or another user, those changes stay:

```lua,check
local buf = gauchito.buf.new('abc')
local v = buf:apply({ gauchito.splice.new(1, 1, 'XY') })   -- 'aXYbc'
buf:apply({ gauchito.splice.new(0, 0, '!!') })             -- someone else's edit
buf:undo({ v })
assert(buf:slice(0, buf:len()) == '!!abc')                 -- only XY is gone
```

Text that an undo brings back brings back every position that was on it: the
[marks](@/concepts/marks.md#marks-and-undo) and the cursors of every selection, each exactly where it was.

`buf:undo` answers the version of the undo, also when there was nothing left to take out because
the batches' text was already deleted. With no versions it changes nothing and answers `nil`.

## Steps

What a user calls one undo step is usually several batches: a word, or everything typed since
entering insert mode. Grouping batches into steps, deciding whether history is a line or a tree,
and where the cursor goes after an undo are config choices.
[Undo history](@/recipes/undo-history.md) shows a linear one.

## Forgetting

`buf:forget(v)` says the batches up to version `v`, included, will never be undone. After that,
`map` from `v` still works, but `undo` of `v` or of anything older raises an error. A history with
a size limit calls it when it drops its oldest step.

## Mistakes

Mixing versions of two buffers, using a version `forget` dropped, or asking for the version a buffer
had before any edit are bugs in the config, and raise an error. The reference lists each
message under [`buf:undo`](../../reference/buffers/#buf-undo).
