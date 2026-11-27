# Keymaps and modes

The recipes build on the editor from the [tutorial](../tutorial/setup.md), and use its names:
`buf`, `sel`, `show`, `place`, `replace`, `message`, `TAB`, `top` and `file`.

## Naming keys

A key arrives as five fields, and a table is looked up by one value. Turning each key into a short
name gives that value, so a keymap is one lookup, `keys['C-s']`, instead of a chain of `if`s. This
notation is Helix's:

```lua
local function name(key)
    local base = key.code == 'char' and key.ch or ({ enter = 'ret' })[key.code] or key.code
    return (key.shift and key.code ~= 'char' and 'S-' or '')
        .. (key.alt and 'A-' or '')
        .. (key.ctrl and 'C-' or '')
        .. base
end
-- a → 'a', shift-a → 'A', ctrl-s → 'C-s', alt-x → 'A-x'
-- shift-tab → 'S-tab', enter → 'ret'
```

## Keymaps

A **keymap** is a table from names to functions. Keys without a binding insert what they typed:

```lua
local keys = {
    ['C-s'] = save,
    left = function(head) place(buf:left(head)) end,
    right = function(head) place(buf:right(head)) end,
    backspace = function(head) if head > 0 then replace(buf:left(head), head, '') end end,
}

local function handle(key, head)
    local action = keys[name(key)]
    if action then return action(head) end
    if key.ch and not key.ctrl and not key.alt then replace(head, head, key.ch) end
end
```

## Modes

A **mode** changes what keys do, like Vim's normal and insert modes. `gau` knows nothing about
them: a mode is a variable and one keymap per mode.

```lua
local mode = 'normal'

local keys = {
    normal = {
        h = function(head) place(buf:left(head)) end,
        l = function(head) place(buf:right(head)) end,
        i = function() mode = 'insert' end,
    },
    insert = {
        esc = function() mode = 'normal' end,
    },
}

local function handle(key, head)
    local action = keys[mode][name(key)]
    if action then return action(head) end
    if mode == 'insert' and key.ch and not key.ctrl and not key.alt then
        replace(head, head, key.ch)
    end
end
```

## Key sequences

A sequence like `gg` is a second read with a timeout. If no key comes in time, the answer is `nil`:

```lua
keys.normal.g = function()
    local key = coroutine.yield({ 'input', only = 'key', timeout = 1000 })
    if key and key.ch == 'g' then place(0) end
end
```

`only = 'key'` leaves every other event in the queue for the main loop. Counts like `3j`, and
operators that wait for a motion like `dw`, are built the same way: read the next keys inside the
action.
