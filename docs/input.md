# Keys and events

## Events

Everything that happens to the editor from outside, a key press, a click, the terminal changing
size, arrives as an **event**: a table with a `kind` field. `gau` keeps them in a queue, in the
order they happened, and `coroutine.yield({ 'input' })` takes the next one, waiting if the queue is
empty.

```lua
local ev = coroutine.yield({ 'input' })
if ev.kind == 'key' then ... end
```

| `kind` | When | Fields |
|---|---|---|
| `'key'` | a key is pressed | `code`, `ch`, `ctrl`, `alt`, `shift` |
| `'resize'` | the terminal changes size | `w`, `h`, the new size in cells |
| `'signal'` | the terminal closes, or the system asks `gau` to stop | `name`: `'hup'` or `'term'` |
| `'mouse'` | a click, drag or scroll, once you turn the mouse on | see [the mouse](#the-mouse) |
| `'error'` | a coroutine running in the background failed | `message`, see [Background work](background.md) |

On a `signal`, `gau` keeps running until your function returns. Return, or first ask about unsaved
work. On a `resize`, draw again.

## Keys

A key event says which key it was in `code`, and the character it typed, if any, in `ch`:

| `code` | `ch` |
|---|---|
| `'char'` | the character, as typed: `'a'`, `'A'`, `'ñ'`, `'?'` |
| `'space'` | `' '` |
| `'enter'`, `'esc'`, `'backspace'`, `'del'`, `'ins'`, `'tab'` | `nil` |
| `'left'`, `'right'`, `'up'`, `'down'`, `'home'`, `'end'`, `'pageup'`, `'pagedown'` | `nil` |
| `'f1'` to `'f12'` | `nil` |
| `'unknown'` | `nil` |

`ctrl`, `alt` and `shift` are booleans. A character already includes its shift, so shift-a arrives
as `ch = 'A'` and `shift = true`:

| You press | You get |
|---|---|
| `a` | `{ code = 'char', ch = 'a' }` |
| shift-a | `{ code = 'char', ch = 'A', shift = true }` |
| ctrl-s | `{ code = 'char', ch = 's', ctrl = true }` |
| alt-x | `{ code = 'char', ch = 'x', alt = true }` |
| shift-tab | `{ code = 'tab', shift = true }` |

Inserting what was typed is checking that there is a character and no ctrl or alt:

```lua
if ev.ch and not ev.ctrl and not ev.alt then insert(ev.ch) end
```

Terminals send keys the way they did decades ago: ctrl-i and tab are the same byte, so they arrive
as the same key, and the super key (cmd on a Mac) isn't sent at all. Terminals that speak the kitty
keyboard protocol, like kitty, ghostty and wezterm, report every key with its modifiers apart, but
`gau` doesn't turn that protocol on yet.

Input methods for languages like Chinese or Japanese compose text in the terminal, outside `gau`.
Your config receives only the final characters, as keys, and never sees the composition while it
happens.

## Naming keys

A key arrives as five fields, and a table can only be looked up by one value. Turning each key into
a short name gives you that value: a keymap becomes `keys['C-s']`, one lookup, instead of a chain of
`if ev.ctrl and ev.ch == 's'`. The name also settles the odd cases once, like shift-a arriving with
`shift = true` and `ch = 'A'`, and lets you copy bindings from Helix or Vim as they are written.
Which notation is yours; this one is Helix's:

```lua
local function name(key)
    local base = key.code == 'char' and key.ch or ({ enter = 'ret' })[key.code] or key.code
    return (key.shift and key.code ~= 'char' and 'S-' or '')
        .. (key.alt and 'A-' or '')
        .. (key.ctrl and 'C-' or '')
        .. base
end
-- a → 'a', shift-a → 'A', ctrl-s → 'C-s', alt-x → 'A-x', shift-tab → 'S-tab', enter → 'ret'
```

## Keymaps

A **keymap** is then a table from names to functions:

```lua
local keys = {
    ['C-s'] = save,
    ['C-q'] = quit,
    left = left,
    right = right,
    backspace = backspace,
}

local function handle(key)
    local action = keys[name(key)]
    if action then return action() end
    if key.ch and not key.ctrl and not key.alt then insert(key.ch) end
end
```

## Modes

A **mode** changes what keys do, like Vim's normal and insert modes. `gau` knows nothing about
them; the simplest version is a variable and one keymap per mode:

```lua
local mode = 'normal'

local keys = {
    normal = { h = left, l = right, i = function() mode = 'insert' end },
    insert = { esc = function() mode = 'normal' end, backspace = backspace },
}

local function handle(key)
    local action = keys[mode][name(key)]
    if action then return action() end
    if mode == 'insert' and key.ch and not key.ctrl and not key.alt then insert(key.ch) end
end
```

## Reading keys inside a command

A command can read keys itself, in the middle of running. That is how a question like "quit
without saving?" works: the command asks, waits for the answer, and goes on.

```lua
local function confirm(question)
    prompt = question     -- something show() draws
    show()
    local key = coroutine.yield({ 'input', only = 'key' })
    prompt = nil
    return key.ch == 'y'
end

local function quit()
    if not modified() or confirm('quit without saving? y/n') then return 'quit' end
end
```

`only = 'key'` takes the next **key** and leaves every other event in the queue, in order. A resize
that arrives while the question waits is still there for your main loop afterwards.

## Key sequences

`timeout` limits the wait, in milliseconds. If nothing comes in time, the answer is `nil`. A
sequence like `gg` is a second read with a timeout:

```lua
local function after_g()
    local key = coroutine.yield({ 'input', only = 'key', timeout = 1000 })
    if key and key.ch == 'g' then go_to(0) end
end
```

Counts like `3j`, and operators that wait for a motion like `dw`, are built the same way.

## Nested readers and quitting

Commands that read keys can nest: a prompt opens a picker, which reads its own keys. If a signal
arrives while one of them is waiting, every level has to unwind back to the main loop. A simple way:
keep a `quit` flag, have your key-reading function answer `esc` while it is set, and let each level
cancel on `esc` as it already does.

```lua
local quit = false

local function next_key()
    if quit then return { kind = 'key', code = 'esc', ctrl = false, alt = false, shift = false } end
    while true do
        local ev = coroutine.yield({ 'input' })
        if ev.kind == 'key' then return ev end
        if ev.kind == 'signal' then quit = true; return next_key() end
        show()
    end
end
```

## The mouse

The mouse is off when `gau` starts, so the terminal lets you select and copy text with it as usual.
`gauchito.mouse(true)` turns it on: from then on mouse events arrive in the queue, and the terminal
no longer selects. `gauchito.mouse(false)` turns it off again, and `gau` turns it off when it quits.

It is a switch, instead of always on, because a terminal that reports the mouse stops selecting
text on its own, and ignoring the events doesn't give that back. Leave it off to keep the
terminal's own selection and copy, or turn it on to click, drag and scroll in your editor. Many
terminals still select while you hold a modifier key, usually shift.

| Field | What |
|---|---|
| `action` | `'press'`, `'release'`, `'drag'`, `'move'` or `'scroll'` |
| `button` | `'left'`, `'right'` or `'middle'`, with press, release and drag |
| `direction` | `'up'`, `'down'`, `'left'` or `'right'`, with scroll |
| `x`, `y` | the cell, from 0, counted from the top left of the terminal |
| `ctrl`, `alt`, `shift` | the modifiers held |

Some terminals report every release and drag as the left button.

`x` and `y` are cells on screen. Turning them into a position in the text is your job, since only
your config knows where it drew what: subtract the width of whatever you drew left of the text, add
the lines scrolled away above, and ask `buf:byte_of(line, column, tab_width)`.
