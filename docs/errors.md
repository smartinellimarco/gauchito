# Errors

Things go wrong in three different ways, and each one is handled differently.

## A request that couldn't do it

The file isn't there, the disk is read only, the regex doesn't parse. These are normal situations
an editor has to handle, so the request answers `nil` and a message, and your code goes on:

```lua
local bytes, err = coroutine.yield({ 'read', path })
if not bytes then
    if err == 'missing' then ... else message = err end
end
```

Some messages are fixed words, meant for your code to compare with `==`. They never include the
path, since you already have it:

| Message | From | Means | What a config usually does |
|---|---|---|---|
| `'missing'` | `read`, `walk` | nothing exists at that path | treat it as a new file, or an empty list |
| `'is not a file'` | `read` | the path is a folder or something else | show it |
| `'is not a folder'` | `walk` | the path is a file | show it |
| `'not utf-8'` | `read` with `buffer = true`, `gauchito.buf.new`, `buf:replace`, `gauchito.clipboard.set` | the bytes aren't UTF-8 text | show it; the buffer is unchanged |
| `'changed on disk'` | `write` | the file isn't what `expected` said | reload, ask the user, or write with `force = true` |
| `'read only'` | `write` | no permission to write it | show it |
| `'no folder'` | `write` | the folder doesn't exist | write again with `parents = true` |

Any other message comes from the system, a program, or the regex parser, and is meant to be shown
to the user as it is.

## A mistake in your config

Passing a position inside a character, two overlapping splices, an unknown color: those are bugs
in the config, and the call raises a Lua error. If nothing catches it, it stops your function, and
with it `gau`, printing the error. You can catch them with `pcall`, like any Lua error:

```lua
local ok, err = pcall(buf.apply, buf, splices)
```

Two of them can come from almost any call: `position N is not a char boundary`, for a position
that falls inside a character, and `bad argument #N to ...`, for a value of the wrong type or a
negative number where a position or a size goes. The rest belong to one call each, and the
[reference](reference.md) lists them under it.

## A request asked wrong

A request that makes no sense, like a write that says neither `expected` nor `force`, is also a bug,
but `gau` finds it after your coroutine has already paused. `pcall` can't catch it: the coroutine
that yielded it stops. In your main function that quits `gau`; in a background coroutine, the main
loop gets an `error` event. The most common one is `unknown request: ...`, for a misspelled request
name, a table with no name, or a function from `coroutine.wrap`; the rest are under each request in
the [reference](reference.md#requests).

## An error in a background coroutine

Any error in a background coroutine, of either kind above, stops only that coroutine. The main loop
receives `{ kind = 'error', message = ... }`, with the error and where it happened. See
[Background work](background.md#when-a-background-coroutine-fails).
