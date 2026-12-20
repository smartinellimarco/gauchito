+++
title = "The runtime"
weight = 2
+++

## The file and its function

A config is one Lua file. `gau` runs it once, top to bottom, and it must return a function. Then
`gau` calls that function, and quits when it returns.

```lua
local count = 0          -- top level: runs once

return function()        -- returning quits
    ...
end
```

Define tables and functions at the top level and do things inside the function. Both run in the
same coroutine, so the top level can draw and yield requests too.

If the file has a syntax error, `gau` prints it and never touches the terminal. If the file or the
function raises an error, `gau` gives the terminal back if it took it, prints the error, and quits.

## Coroutines

A Lua **coroutine** is a function that can pause and continue later. `coroutine.yield(value)`
pauses the running coroutine and hands `value` to whoever resumed it. When that one resumes it
again, it passes a value back, and that value is what `coroutine.yield` returns.

`gau` runs the config's function as a coroutine. Yielding a table that describes what you want
makes `gau` do it and continue the function with the answer:

```lua
local ev = coroutine.yield({ 'input' })
-- the function was paused here until a key arrived; ev is that key
```

## Requests

A table you yield is a **request**. Its first entry names what you want, the rest are its
arguments:

```lua
local ev = coroutine.yield({ 'input' })                       -- the next key or event
coroutine.yield({ 'sleep', 500 })                             -- wait half a second
local bytes, stamp = coroutine.yield({ 'read', 'notes.txt' }) -- the bytes of a file
```

The [reference](@/reference/runtime.md) lists every request. When a request can't do what you asked, it answers `nil` and
a short message, and your code goes on:

```lua
local bytes, err = coroutine.yield({ 'read', 'nope.txt' })
-- bytes == nil, err == 'missing'
```

[Errors](@/concepts/errors.md) lists every message.

## Plain calls

Everything else is a plain function call that finishes before it returns: reading or changing a
buffer, moving a cursor, drawing. `buf:apply(...)`, `buf:line(3)` and `f:draw()` never pause the
function.

What reaches outside your own code (the keyboard, the disk, a timer, another program, another
coroutine) is a request. What only touches the editor's memory or the screen is a plain call. The
clipboard is the one exception: `gauchito.clipboard` reaches the system's with plain calls.

## Concurrency

All Lua runs on one thread. A function only stops at a yield, so between two yields nothing else
can change your variables, and you never need locks.

A long loop in Lua freezes the editor until it ends. Slow work, like searching a whole project,
runs inside `gau` behind a request (see [Tools](@/concepts/tools.md)).

## Lua environment

A config sees Lua 5.4 without the functions that reach outside the editor: files, programs, the
environment and the screen. `gau` offers those as requests or calls under `gauchito`. From `os`,
only `os.time`, `os.clock` and `os.date` stay.

What is missing, and why:

| Names | Why |
|---|---|
| `io`, the rest of `os` | they reach files, programs and the environment, and `os.exit` would quit without restoring the terminal. Use requests |
| `print`, `warn` | they write to the terminal, which belongs to the config. Draw your messages |
| `require`, `package`, `load`, `loadfile`, `dofile` | they read code from disk or from strings. A config is one file; to reuse code, copy it in |
| `debug` | it can reach into anything, the sandbox included |

Calling a missing name fails with "attempt to call a nil value" when that line runs.

A buffer's text lives inside `gau`, outside Lua's memory. To Lua, a buffer holding a 500 MB file
looks like a few bytes, so Lua sees no reason to collect it after you drop it.
`collectgarbage('collect')` after closing a big file frees it at once.

## Run information

| Name | What |
|---|---|
| `gauchito.argv` | the arguments for the config, as a list of strings |
| `gauchito.config` | the absolute path of the config that is running |
| `gauchito.exe` | the absolute path of the `gau` that is running |
| `gauchito.cwd` | the absolute path of the folder `gau` was started in |
| `gauchito.version` | `gau`'s version |
| `gauchito.dirs` | the folders a config keeps its own files in (see [Files](@/concepts/files.md#where-gau-keeps-its-files)) |

## Time

`gauchito.now()` answers the milliseconds since `gau` started. It only goes forward, so two calls
measure the time between them, as a double click or a timeout of your own needs:

```lua,check
local before = gauchito.now()
coroutine.yield({ 'sleep', 5 })
assert(gauchito.now() - before >= 5)
```

`os.time` and `os.date` say what time of day it is, in seconds, and the user can move that clock.

## The terminal

`gau` takes the terminal the first time the config asks for something only the terminal gives:

- `gauchito.frame()`, `gauchito.mouse()` or `{ 'suspend' }`
- `{ 'input' }`, unless its `only` names a kind that doesn't come from the terminal, like one of
  your own posted events or `'signal'`

From then on `gau` owns it: it switches to a separate screen, reads keys one by one, and hides the
cursor until you place it. When the function returns or fails, everything goes back as it was.

A function that never asks for any of those never takes the terminal: it runs as a plain program,
and what it sends to [`gauchito.stdio`](@/concepts/tools.md#standard-input-and-output) lands on the screen
you started it from. [`gauchito.size()`](../../reference/input/#gauchito-size) says how wide that screen is, or
answers nil when it is a file or a pipe, without taking it. That is how a config answers a flag like
`--health` and quits:

```lua
return function()
    if gauchito.argv[1] == '--health' then
        coroutine.yield({ 'send', gauchito.stdio, 'all good\n' })
        return
    end
    ...
end
```

Until the terminal is taken, ctrl-c ends `gau` as it ends any program. Once it is taken, ctrl-c,
ctrl-z and ctrl-q are ordinary keys. Nothing quits or suspends unless the
config does it:

- **Quitting** is returning from the function.
- **Suspending**, what ctrl-z does in a shell, is `coroutine.yield({ 'suspend' })`. It answers once
  you type `fg` in the shell, with the screen blank, so draw again.
- **Signals**: when the terminal window closes or the system asks `gau` to stop, an event arrives
  (see [Input](@/concepts/input.md)). `gau` keeps running until the function returns.

`gau` asks the terminal how it draws wide characters once, when it starts, so
[`gauchito.width`](@/concepts/drawing.md) answers the same before and after the terminal is taken.

When `gau`'s output goes to a file or a pipe instead of a terminal, there is no screen and no
keyboard, and `gauchito.frame()` fails. When its input comes from a pipe, keys are still read from
the terminal.
