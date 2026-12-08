# The runtime

## The file and its function

A config is a Lua file. `gau` runs it once, top to bottom, and it must return a function. Then
`gau` takes over the terminal and calls that function. When the function returns, `gau` gives the
terminal back and quits.

```lua
local count = 0          -- top level: runs once, before the terminal is taken

return function()        -- runs once the terminal is ready; returning quits
    ...
end
```

Define tables and functions at the top level and do things inside the function. Drawing and the
mouse need the terminal, so `gauchito.frame()` and `gauchito.mouse()` fail at the top level.

If the file has a syntax error, `gau` prints it and never touches the terminal. If the function
raises an error, `gau` restores the terminal, prints the error, and quits.

## Modules

A config can keep code in other files of its own folder. `require('lib.ui')` runs `lib/ui.lua`,
next to the config, and answers what that file returns:

```lua
-- lib/ui.lua
local ui = {}
function ui.pad(text, w) return text .. string.rep(' ', w - #text) end
return ui

-- init.lua
local ui = require('lib.ui')
```

- A name is letters, digits, `_` and `-`, with `.` between folders. It can't leave the config's
  folder.
- A module runs once. Asking for it again answers the same value.
- A module has the same closed environment as the config and its own globals: a global it sets
  is its own, and it sees none of the config's. What a module needs from the config comes in as
  arguments.
- `require` works only at the top level, before the terminal is taken, as that is when `gau` reads
  the config. Inside the function it raises an error.
- Only text is loaded, never compiled Lua.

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

`gauchito.lua` lists every request. When a request can't do what you asked, it answers `nil` and
a short message, and your code goes on:

```lua
local bytes, err = coroutine.yield({ 'read', 'nope.txt' })
-- bytes == nil, err == 'missing'
```

[Errors](errors.md) lists every message.

## Plain calls

Everything else is a plain function call that finishes before it returns: reading or changing a
buffer, moving a cursor, drawing. `buf:apply(...)`, `buf:line(3)` and `f:draw()` never pause the
function.

What involves the outside world (the keyboard, the disk, a timer, another program) is a request.
What only touches the editor's memory or the screen is a plain call.

## Concurrency

All Lua runs on one thread. A function only stops at a yield, so between two yields nothing else
can change your variables, and you never need locks.

A long loop in Lua freezes the editor until it ends. Slow work, like searching a whole project,
runs inside `gau` behind a request (see [Tools](tools.md)).

## Lua environment

A config sees Lua 5.4 without the functions that reach outside the editor: files, programs, the
environment and the screen. `gau` offers those as requests or calls under `gauchito`. From `os`,
only `os.time`, `os.clock` and `os.date` stay.

What is missing, and why:

| Names | Why |
|---|---|
| `io`, the rest of `os` | they reach files, programs and the environment, and `os.exit` would quit without restoring the terminal. Use requests |
| `print`, `warn` | they write to the terminal, which belongs to the config. Draw your messages |
| `package`, `load`, `loadfile`, `dofile` | they read code from anywhere on disk or from strings. `require` reads only the config's folder (see [Modules](#modules)) |
| `debug` | it can reach into anything, the sandbox included |

Calling a missing name fails with "attempt to call a nil value" when that line runs.

A buffer's text lives inside `gau`, outside Lua's memory. To Lua, a buffer holding a 500 MB file
looks like a few bytes, so Lua sees no reason to collect it after you drop it.
`collectgarbage('collect')` after closing a big file frees it at once.

## Run information

| Name | What |
|---|---|
| `gauchito.argv` | the arguments for the config, as a list of strings |
| `gauchito.cwd` | the absolute path of the folder `gau` was started in |
| `gauchito.version` | `gau`'s version |

## The terminal

While the function runs, `gau` owns the terminal: it switches to a separate screen, reads keys one
by one, and hides the cursor until you place it. When the function returns or fails, everything
goes back as it was.

In this mode ctrl-c, ctrl-z and ctrl-q are ordinary keys. Nothing quits or suspends unless the
config does it:

- **Quitting** is returning from the function.
- **Suspending**, what ctrl-z does in a shell, is `coroutine.yield({ 'suspend' })`. It answers once
  you type `fg` in the shell, with the screen blank, so draw again.
- **Signals**: when the terminal window closes or the system asks `gau` to stop, an event arrives
  (see [Input](input.md)). `gau` keeps running until the function returns.

When `gau`'s output goes to a file or a pipe instead of a terminal, there is no screen and no
keyboard, and `gauchito.frame()` fails. When its input comes from a pipe, keys are still read from
the terminal.
