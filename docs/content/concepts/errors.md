+++
title = "Errors"
weight = 14
+++

Errors come in three kinds.

## Request failures

The file isn't there, the disk is read only, the regex doesn't parse. These are normal situations,
so the request answers `nil` and a message, and your code goes on:

```lua
local bytes, err = coroutine.yield({ 'read', path })
if not bytes then
    if err == 'missing' then ... else message = err end
end
```

Some messages are fixed words, meant for your code to compare with `==`. They never include the
path, since you already have it. The reference says which request answers which:

| Message | Means | What a config usually does |
|---|---|---|
| `'missing'` | nothing exists at that path | treat it as a new file, or an empty list |
| `'is not a file'` | the path is a folder or something else | show it |
| `'is not a folder'` | the path is a file | show it |
| `'not utf-8'` | the bytes aren't UTF-8 text | show it; the buffer is unchanged |
| `'changed on disk'` | the file isn't what `expected` said; with `expected = false`, a file appeared | reload, ask the user, or write with `force = true` |
| `'read only'` | no permission to write it | show it |
| `'no folder'` | the folder it goes in doesn't exist | ask again with `parents = true` |
| `'exists'` | something is already at the new path | ask for another name, or remove it first |
| `'inside itself'` | a folder would go into itself | show it |
| `'not ops'` | the bytes given to `buf:merge` aren't ops | a bug in the config or in the peer: show it |
| `'out of order'` | the ops, the pin or the batch's name speak of bytes this buffer never merged, or the ops skip one of the buffer that made them | merge the ops they depend on first: `other:ops(buf:vector())` |
| `'not a pin'` | the text given to `buf:place` isn't a pin | a bug in the config or in the peer: show it |
| `'not a name'` | the text given to `buf:version_of` didn't come from `buf:name_of` | a bug in the config or in the peer: show it |
| `'not a vector'` | the text given to `buf:ops` didn't come from `buf:vector` | a bug in the config or in the peer: show it |
| `'not a stamp'` | the text given to `gauchito.stamp` didn't come from `tostring` of a stamp | a bug in the config or in the peer: show it |
| `'too long'` | the path given to `listen` is longer than a socket's can be | listen at a shorter path, and say where it was |
| `'nobody listens'` | the socket's file is there but its listener is gone | listen there, or start whoever listens |
| `'stdin is the terminal'` | nothing was piped to `gau`, so `gauchito.stdio` has nothing to read | start without it |
| `'closed'` | the program's stdin or the channel was closed with `close` | a bug in the config: nothing more goes there |

Any other message comes from the system, a program, or the regex parser, and is meant to be shown
to the user as it is.

## Call errors

Passing a position inside a character, two overlapping splices, an unknown color: those are bugs
in the config, and the call raises a Lua error. If nothing catches it, it stops the function, and
with it `gau`, printing the error. You can catch them with `pcall`, like any Lua error:

```lua
local ok, err = pcall(buf.apply, buf, splices)
```

A few can come from almost any call. Every call that reads or changes a buffer checks what it is
given the same way: `position N is not a char boundary`, for a position that falls inside a
character or past the end; `line N is past the last line`; and `from N is past to M`, for a range
given backwards. Then `bad argument #N to ...`, for a value of the wrong type
or a negative number where a position or a size goes; and `error converting Lua X to Y`, for a
field of a request of the wrong type. The rest belong to one call each, and the
reference lists them under it.

## Malformed requests

A request that makes no sense, like a write that says neither `expected` nor `force`, is also a bug,
but `gau` finds it after your coroutine has already paused. `pcall` can't catch it: the coroutine
that yielded it stops. The same mistake behaves differently in a call and in a request:

```lua
local ok = pcall(buf.slice, buf, 5, 2)                      -- ok is false, and the code goes on
local ok = pcall(coroutine.yield, { 'search', buf, 'x', 5, 2 })   -- never returns: the coroutine stops
```

So check what goes into a request before yielding it. In the main function that quits `gau`; in a background coroutine, the main
loop gets an `error` event. The most common ones are `<request>: unknown field ...`, for a misspelled option, and
`unknown request: ...`, for a misspelled request
name, a table with no name, or a coroutine; the rest are under each request in the
reference.

An error of either kind in a background coroutine stops only that coroutine (see
[Background work](@/concepts/background.md#when-a-background-coroutine-fails)).
