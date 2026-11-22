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

| Error | Cause |
|---|---|
| `position N is not a char boundary` | a position that falls inside a character |
| `buf:apply: the splices of a batch overlap` | two splices in one batch touch the same bytes |
| `splice.new: p (N) must be <= q (M)` | `p` greater than `q` |
| `tab width must be at least 1` | a tab width of 0 or less |
| `sel:set: at least one range required` | `sel:set({})` |
| `fg: unknown color ...`, `bg: ...` | a color name that doesn't exist |
| `unknown cursor shape: ...` | a shape other than `'block'`, `'bar'`, `'underline'` |
| `buf:mark: data ...` | mark data with a function, a buffer, or a table that contains itself |
| `buf:unmark: N is not a mark ...` | an id of a mark that was removed, also in `buf:marks` |
| the undo errors | see [Undo](undo.md#mistakes) |

## A request asked wrong

A request that makes no sense, like a write that says neither `expected` nor `force`, is also a bug,
but it is found by `gau` after your coroutine has already paused. `pcall` can't catch it: the
coroutine that yielded it stops. In your main function that quits `gau`; in a background coroutine,
the main loop gets an `error` event.

| Error | Cause |
|---|---|
| `unknown request: ...` | a misspelled request name, a table with no name, or a `coroutine.wrap` function |
| `input: another coroutine is reading` | two coroutines waiting on `input` at once |
| `cancel: a coroutine can't cancel itself` | `{ 'cancel', co }` from inside `co` |
| `write: needs expected, or force = true` | a write with neither |
| `run: no program to run` | `{ 'run' }` with no program |

## An error in a background coroutine

Any error in a background coroutine, of either kind above, stops only that coroutine. The main loop
receives `{ kind = 'error', message = ... }`, with the error and where it happened. See
[Background work](background.md#when-a-background-coroutine-fails).
