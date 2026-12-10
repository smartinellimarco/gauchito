# Errors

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
path, since you already have it:

| Message | From | Means | What a config usually does |
|---|---|---|---|
| `'missing'` | `read`, `walk`, `watch`, `rename`, `copy`, `remove` | nothing exists at that path | treat it as a new file, or an empty list |
| `'is not a file'` | `read` | the path is a folder or something else | show it |
| `'is not a folder'` | `walk`, `watch` | the path is a file | show it |
| `'not utf-8'` | `read` with `buffer = true`, `gauchito.buf.new`, `buf:replace`, `gauchito.clipboard.set` | the bytes aren't UTF-8 text | show it; the buffer is unchanged |
| `'changed on disk'` | `write` | the file isn't what `expected` said; with `expected = false`, a file appeared | reload, ask the user, or write with `force = true` |
| `'read only'` | `write` | no permission to write it | show it |
| `'no folder'` | `write`, `mkdir`, `rename`, `copy` | the folder it goes in doesn't exist | ask again with `parents = true` |
| `'exists'` | `mkdir`, `rename`, `copy` | something is already at the new path | ask for another name, or remove it first |
| `'inside itself'` | `rename`, `copy` | a folder would go into itself | show it |
| `'closed'` | `send` | the program's stdin or the channel was closed with `close` | a bug in the config: nothing more goes there |

Any other message comes from the system, a program, or the regex parser, and is meant to be shown
to the user as it is.

## Call errors

Passing a position inside a character, two overlapping splices, an unknown color: those are bugs
in the config, and the call raises a Lua error. If nothing catches it, it stops the function, and
with it `gau`, printing the error. You can catch them with `pcall`, like any Lua error:

```lua
local ok, err = pcall(buf.apply, buf, splices)
```

A few can come from almost any call: `position N is not a char boundary`, for a position that
falls inside a character or past the end; `bad argument #N to ...`, for a value of the wrong type
or a negative number where a position or a size goes; and `error converting Lua X to Y`, for a
field of a request of the wrong type. The rest belong to one call each, and
`gauchito.lua` lists them under it.

## Malformed requests

A request that makes no sense, like a write that says neither `expected` nor `force`, is also a bug,
but `gau` finds it after your coroutine has already paused. `pcall` can't catch it: the coroutine
that yielded it stops. In the main function that quits `gau`; in a background coroutine, the main
loop gets an `error` event. The most common one is `unknown request: ...`, for a misspelled request
name, a table with no name, or a function from `coroutine.wrap`; the rest are under each request in
`gauchito.lua`.

An error of either kind in a background coroutine stops only that coroutine (see
[Background work](background.md#when-a-background-coroutine-fails)).
