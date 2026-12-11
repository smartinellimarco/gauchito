+++
title = "Input"
weight = 8
+++

## Events

Everything that happens to the editor from outside, a key press, a click, the terminal changing
size, arrives as an **event**: a table with a `kind` field. `gau` keeps them in a queue, in the
order they happened, and `coroutine.yield({ 'input' })` takes the next one, waiting if the queue is
empty.

| `kind` | When | Fields |
|---|---|---|
| `'key'` | a key is pressed | `code`, `ch`, `ctrl`, `alt`, `shift` |
| `'resize'` | the terminal changes size | `w`, `h`, the new size in cells |
| `'paste'` | text is pasted into the terminal | `text`, all of it, as the terminal sent it |
| `'signal'` | the terminal closes, or the system asks `gau` to stop | `name`: `'hup'` or `'term'` |
| `'mouse'` | a click, drag or scroll, once the mouse is on | see [The mouse](#the-mouse) |
| `'error'` | a coroutine running in the background failed | `message`, see [Background work](@/concepts/background.md) |
| any other | a coroutine [posted](@/concepts/background.md#posting-events) it | whatever it holds |

On a `signal`, `gau` keeps running until the function returns. Return, or first ask about unsaved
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

Terminals send keys the way they did decades ago: ctrl-i and tab are the same byte, so they arrive
as the same key, and the super key (cmd on a Mac) isn't sent at all. Terminals that speak the kitty
keyboard protocol, like kitty, ghostty and wezterm, report every key with its modifiers apart, but
`gau` doesn't turn that protocol on yet.

Pasting into the terminal arrives as one `paste` event with the whole text, so a mode where letters
are commands never runs them. Terminals often send each line break of a paste as `\r`; the text
comes as they sent it, and turning those into the buffer's line breaks is the config's job.

Input methods for languages like Chinese or Japanese compose text in the terminal, outside `gau`.
The config receives only the final characters, as keys, and never sees the composition while it
happens.

## Waiting for input

Two options narrow what `{ 'input' }` waits for:

- `only = 'key'` takes the next event of that kind and leaves every other event in the queue, in
  order. A resize that arrives while a prompt waits for a key is still there for the main loop
  afterwards.
- `timeout = ms` limits the wait. If nothing comes in time, the answer is `nil`.

```lua
local key = coroutine.yield({ 'input', only = 'key', timeout = 1000 })
```

Only one coroutine at a time can wait on `{ 'input' }`. Keymaps, modes, prompts and key sequences
are built on these (see [Keymaps and modes](@/recipes/keymaps.md) and
[Prompts](@/recipes/prompts.md)).

## The mouse

The mouse is off when `gau` starts, so the terminal lets you select and copy text with it as usual.
`gauchito.mouse(true)` turns it on: from then on mouse events arrive in the queue, and the terminal
no longer selects. `gauchito.mouse(false)` turns it off again, and `gau` turns it off when it quits.
Many terminals still select while you hold a modifier key, usually shift.

| Field | What |
|---|---|
| `action` | `'press'`, `'release'`, `'drag'`, `'move'` or `'scroll'` |
| `button` | `'left'`, `'right'` or `'middle'`, with press, release and drag |
| `direction` | `'up'`, `'down'`, `'left'` or `'right'`, with scroll |
| `x`, `y` | the cell, from 0, counted from the top left of the terminal |
| `ctrl`, `alt`, `shift` | the modifiers held |

Some terminals report every release and drag as the left button. Turning `x` and `y` into a
position in the text is the config's job, since only it knows where it drew what (see
[Mouse](@/recipes/mouse.md)).
