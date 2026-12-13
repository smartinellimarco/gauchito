+++
title = "Replicas"
weight = 8
+++

## Ops

A buffer keeps every batch it applied as an **op**: the text it put in, the bytes it took out, or
the batches it undid. An op speaks about bytes by name, never by position, so it means the same in
a buffer whose text has moved on.

Two buffers that hold the same ops hold the same text. Each one is a **replica** of the other. They
can live in one `gau` or in two, on one machine or two: ops are bytes, and how they travel is the
config's.

## Making a replica

`buf:ops()` answers every op of a buffer, the text it was made with included. An empty buffer that
merges them is a replica:

```lua,check
local a = gauchito.buffer('hola')
local b = gauchito.buffer()

b:merge(a:ops())
assert(b:slice(0, b:len()) == 'hola')
```

Two buffers made from the same text are two different texts that happen to read alike. Only
merging makes a replica. A buffer made empty has no op until it is edited, so it adds nothing of
its own to what it merges.

## Keeping replicas in step

`buf:ops(since)` answers the ops after a [version](@/concepts/edits.md#versions). Keep the version
you last sent from, and send what came after it:

```lua,check
local a = gauchito.buffer('hola mundo')
local b = gauchito.buffer()
b:merge(a:ops())
local sent_a, sent_b = a.version, b.version

a:apply({ gauchito.splice(0, 4, 'chau') })     -- each edits without waiting for the other
b:apply({ gauchito.splice(10, 10, '!') })

local from_a, from_b = a:ops(sent_a), b:ops(sent_b)
b:merge(from_a)
a:merge(from_b)

assert(a:slice(0, a:len()) == 'chau mundo!')
assert(b:slice(0, b:len()) == 'chau mundo!')
```

`buf:merge` answers the [edits](@/concepts/edits.md#what-changed) it made to the text, as `apply`
does, so whatever follows the text follows a merge the same way. Every cursor and mark moves with
it. Before them it answers a list with the version of each op it took in: each is a batch this
buffer can undo like its own.

The ops after `since` include the ones merged from others. A buffer that gets its own ops back
skips them, and merging the same bytes twice changes nothing, so sending too much is safe.

## Meeting

Two replicas that haven't talked for a while, or never did, don't know what the other has.
`buf:vector()` says what a buffer has, as text: for each buffer whose ops reached it, how many.
`buf:ops(vector)` answers the ops whoever has that vector lacks. So each sends its vector and gets
what it is missing, and nothing else:

```lua,check
local a = gauchito.buffer('hola')
local b = gauchito.buffer()
b:merge(a:ops(b:vector()))                     -- b has nothing: every op

a:apply({ gauchito.splice(4, 4, ' mundo') })   -- they lose each other for a while
b:apply({ gauchito.splice(0, 0, '¡') })

local for_b, for_a = a:ops(b:vector()), b:ops(a:vector())
b:merge(for_b)
a:merge(for_a)

assert(a:slice(0, a:len()) == '¡hola mundo')
assert(a:vector() == b:vector())
assert(a:ops(b:vector()) == '')
```

It is the same exchange the first time, after a lost connection, and between a buffer and the ops
a file kept from an earlier run. Two buffers with the same vector hold the same ops. So the vector
kept from the moment a file was saved says whether a buffer changed since, in whichever replica
asks:

```lua,check
local buf = gauchito.buffer('hola')
local saved = buf:vector()

local typed = buf:apply({ gauchito.splice(4, 4, '!') })
assert(buf:vector() ~= saved)

buf:undo({ typed })
assert(buf:vector() ~= saved)                  -- an undo is an op too
```

## What merging decides

Each replica edits its own text at once and hears of the others later, so two of them can change
the same place before either knows. Merging gives every replica the same answer:

- text put in at one place by two replicas lands in the same order in all of them
- a byte deleted in one is deleted in all, also when two deleted it
- text typed inside a range that another replica deleted stays

```lua,check
local a = gauchito.buffer('ab')
local b = gauchito.buffer()
b:merge(a:ops())
local sent_a, sent_b = a.version, b.version

a:apply({ gauchito.splice(1, 1, 'XX') })
b:apply({ gauchito.splice(1, 1, 'YY') })

local from_a, from_b = a:ops(sent_a), b:ops(sent_b)
b:merge(from_a)
a:merge(from_b)

assert(a:slice(0, a:len()) == b:slice(0, b:len()))
```

## Undo across replicas

An [undo](@/concepts/undo.md) is an op that names the batches it takes out. It takes out the same
batches in every replica and leaves what anyone else did:

```lua,check
local a = gauchito.buffer('hola')
local b = gauchito.buffer()
b:merge(a:ops())
local sent_a, sent_b = a.version, b.version

local mine = a:apply({ gauchito.splice(4, 4, ' mundo') })
b:apply({ gauchito.splice(0, 0, '¡') })
a:merge(b:ops(sent_b))

a:undo({ mine })
b:merge(a:ops(sent_a))

assert(a:slice(0, a:len()) == '¡hola')
assert(b:slice(0, b:len()) == '¡hola')
```

A version belongs to its buffer, so each replica undoes with the versions its own `apply` answered.

## Order

An op names bytes that earlier ops put in, so it can only be merged where those are, and the ops
one buffer made are merged in the order it made them. What `buf:ops(vector)` answers always merges
in the buffer the vector came from. So do the ops after a version, sent in order to a replica that
already has everything before them.

When ops name something the buffer never merged, or skip an op of the buffer that made them,
`merge` changes nothing and answers `nil`, `nil` and `'out of order'`. Ask again with the vector.

## Positions across replicas

A position is a number of bytes from the start, and two replicas that haven't caught up with each
other count differently. So a position travels as a **pin**: text that names the byte it holds on
to. `buf:pin(pos, gravity)` makes one and `buf:place(pin)` answers where it is, in any replica:

```lua,check
local a = gauchito.buffer('hola mundo')
local b = gauchito.buffer()
b:merge(a:ops())

b:apply({ gauchito.splice(0, 0, '>> ') })      -- b is ahead, and a doesn't know yet

local pin = a:pin(5, 'right')                  -- before 'mundo', as a counts
assert(b:place(pin) == 8)                      -- before 'mundo', as b counts
```

That is how one window shows another's cursor, and how the ranges a language server answered in
one replica are marked in another: send the pin, place it, and make a
[mark](@/concepts/marks.md) there, which follows the text from then on.

A pin can name a byte the other side hasn't merged yet. Then `place` answers `nil` and
`'out of order'`. Sending the ops before the pins that speak about them, on the same stream, keeps
that from happening.

## Text from outside

`buf:replace` takes in a new text as a batch of its own, so two replicas that each reload the same
file put its changes in twice. Let one replica read the file and `replace`, and the others get the
change as ops.

## Batches across replicas

A version belongs to one buffer too. What names a batch everywhere is its **op**: `buf:op(version)`
answers that name as text, and `buf:batch(op)` the version it has in any replica that merged it:

```lua,check
local a = gauchito.buffer('hola')
local b = gauchito.buffer()
b:merge(a:ops())

local op = a:op(a:apply({ gauchito.splice(4, 4, ' mundo') }))
b:merge(a:ops(b:vector()))
b:undo({ b:batch(op) })                        -- b takes out what a typed
assert(b:slice(0, b:len()) == 'hola')
```

That is how an undo history is kept in a file: each step as the ops of its batches, which a
buffer made later from the same ops turns back into versions.

## What stays in each replica

Selections, marks, namespaces and versions belong to one buffer and never travel. Only the text
does, and the pins and the ops' names the config sends.
