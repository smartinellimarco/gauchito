# Editing

This step starts from an empty buffer and lets you type. The buffer is now
`gauchito.buf.new()`, and two functions go before the main function:

```lua
local function replace(from, to, text)
    buf:apply({ gauchito.splice.new(from, to, text) }, sel)
end

local function handle(key, head)
    if key.code == 'enter' then
        replace(head, head, '\n')
    elseif key.code == 'tab' then
        replace(head, head, '\t')
    elseif key.code == 'backspace' and head > 0 then
        replace(buf:left(head), head, '')
    elseif key.code == 'del' and head < buf:len() then
        replace(head, buf:right(head), '')
    elseif key.ch and not key.ctrl and not key.alt then
        replace(head, head, key.ch)
    end
end
```

The loop hands every key to `handle`:

```lua
if event.kind == 'key' then
    if event.ctrl and event.ch == 'q' then return end
    handle(event, sel.ranges[sel.primary].head)
    show()
end
```

## Splices

`gauchito.splice.new(from, to, text)` describes one change: replace the bytes from `from` to `to`
with `text`. An insert has `from == to`, a delete has `text == ''`. `buf:apply` takes a list of
splices and changes the text; it is the only way to change it.

## Positions are bytes

A position counts bytes from the start of the text. `ñ` takes 2 bytes and `🙂` takes 4, so
`head - 1` can land inside a character, which is an error. `buf:left(head)` and `buf:right(head)`
answer the neighbouring positions, stepping over whole characters, including emoji with a skin
tone and `\r\n`. Backspace and del use them to find what to delete. `buf:len()` is the length of
the text, the last position.

## The cursor moves on its own

`handle` never moves the cursor after an insert. The second argument of `buf:apply` says which
selection makes the edit, and that selection's cursors go after the inserted text. A selection
that didn't make the edit, like a second window on the same buffer, stays before it.

## Keys

A key event has a `code`, like `'enter'` or `'backspace'`, and the character it typed in `ch`, with
shift already applied: shift-a arrives as `ch = 'A'`. `ctrl`, `alt` and `shift` are booleans. The
last branch inserts any character typed without ctrl or alt.

See [Edits](../concepts/edits.md), [Text](../concepts/text.md) and [Input](../concepts/input.md).
