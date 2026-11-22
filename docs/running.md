# How a config runs

## The file and its function

A config is one Lua file. `gau` runs it once, top to bottom, and it must return a function. Then
`gau` takes over the terminal and calls that function. When the function returns, `gau` gives the
terminal back and quits.

```lua
local count = 0          -- top level: runs once, before the terminal is taken

return function()        -- runs once the terminal is ready; returning quits
    ...
end
```

Define your tables and functions at the top level and do things inside the function. Drawing and
the mouse need the terminal, so `gauchito.frame()` and `gauchito.mouse()` fail at the top level.

If the file has a syntax error, `gau` prints it and never touches the terminal. If the function
raises an error, `gau` restores the terminal, prints the error, and quits.

## Coroutines in one minute

An editor spends its life waiting: for a key, for a file to load, for a program to finish. A Lua
**coroutine** is a function that can pause in the middle and continue later, and that is how a
config waits.

`coroutine.yield(value)` pauses the running coroutine and hands `value` to whoever started it. When
that one continues the coroutine, it passes a value back, and that value is what `coroutine.yield`
returns.

`gau` runs your function as a coroutine. When you yield a table that describes what you want,
`gau` does it, and continues your function with the answer:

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

Every request is a yield. The pages ahead introduce each one when it is needed, and the
[reference](reference.md) lists them all.

When a request can't do what you asked, it answers `nil` and a short message, and your code goes
on. Reading a file that doesn't exist:

```lua
local bytes, err = coroutine.yield({ 'read', 'nope.txt' })
-- bytes == nil, err == 'missing'
```

[Errors](errors.md) lists every message.

## Plain calls

Everything else is a plain function call that finishes before it returns: reading or changing a
buffer, moving a cursor, drawing. `buf:apply(...)`, `buf:line(3)` and `f:draw()` never pause your
function.

The rule of thumb: what involves the outside world (the keyboard, the disk, a timer, another
program) is a request. What only touches the editor's memory or the screen is a plain call.

## One thread

All of your Lua runs on one thread. Your function only stops at a yield, so between two yields
nothing else can change your variables. You never need locks.

The flip side: a long loop in Lua freezes the editor until it ends. Slow work, like searching a
whole project, runs inside `gau` behind a request (see [Tools](tools.md)).

## What Lua you get

A config sees Lua 5.4 with everything that only computes, and nothing that reaches outside the
editor. The rule: a function stays if its result depends only on the values you pass it. Anything
that touches files, programs, the environment or the screen is left out, and `gau` offers it as a
request or a call under `gauchito` instead.

What you get, and what each part is for:

| Names | What for |
|---|---|
| `string`, `table`, `utf8`, `math` | the standard libraries, whole |
| `coroutine` | waiting for requests, and [background work](background.md) |
| `pairs`, `ipairs`, `next` | going through tables; `next(t) == nil` tells whether a table is empty |
| `type`, `tostring`, `tonumber`, `select` | checking and converting values; `select('#', ...)` counts arguments |
| `assert`, `error`, `pcall`, `xpcall` | raising and catching errors; `xpcall` also runs a handler of yours on the error, before the stack unwinds |
| `setmetatable`, `getmetatable` | classes and objects: `setmetatable(obj, Class)` is how a table gets methods |
| `rawget`, `rawset`, `rawequal`, `rawlen` | reading and writing a table without going through its metatable, inside `__index` or `__newindex` |
| `collectgarbage` | freeing memory now; see below |
| `_VERSION` | the string `'Lua 5.4'` |
| `os.time`, `os.clock`, `os.date` | the time: seconds since 1970, CPU time used, and a formatted date |
| `gauchito` | the editor's API, the rest of these pages |

What is missing, and why:

| Names | Why |
|---|---|
| `io`, the rest of `os` | they reach files, programs and the environment, and `os.exit` would quit without restoring the terminal. Use requests |
| `print`, `warn` | they write to the terminal, which belongs to your config. Draw your messages |
| `require`, `package`, `load`, `loadfile`, `dofile` | they read code from disk or from strings. A config is one file |
| `debug` | it can reach into anything, the sandbox included |

Calling a missing name fails with "attempt to call a nil value" when that line runs.

**`collectgarbage`.** A buffer's text lives inside `gau`, outside Lua's memory. To Lua, a buffer
holding a 500 MB file looks like a few bytes, so Lua sees no reason to collect it after you drop
it, and the 500 MB stay until a collection happens for other reasons. After closing a big file,
`collectgarbage('collect')` frees it at once.

There is no `require`, so a config is exactly one file. To reuse code from another config, copy it
in.

## Information about the run

| Name | What |
|---|---|
| `gauchito.argv` | the arguments for the config, as a list of strings |
| `gauchito.cwd` | the absolute path of the folder `gau` was started in |
| `gauchito.version` | `gau`'s version |

## The terminal

While your function runs, `gau` owns the terminal: it switches to a separate screen, reads keys one
by one, and hides the cursor until you place it. When your function returns or fails, everything
goes back as it was.

In this mode ctrl-c, ctrl-z and ctrl-q are ordinary keys. Nothing quits or suspends unless your
config does it:

- **Quitting** is returning from your function.
- **Suspending**, what ctrl-z does in a shell, is `coroutine.yield({ 'suspend' })`. It answers once
  you type `fg` in the shell, with the screen blank, so draw again.
- **Signals**: when the terminal window closes or the system asks `gau` to stop, an event arrives
  (see [Keys and events](input.md)). `gau` keeps running until your function returns.

When `gau` runs with its output going to a file or a pipe instead of a terminal, there is no screen
and no keyboard, and `gauchito.frame()` fails. When its input comes from a pipe, keys are still read
from the terminal.
