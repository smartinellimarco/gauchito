# Text

## Buffers

A **buffer** holds the text you edit. It lives in memory, and it knows nothing about files: no path,
no name, no settings. Your config keeps that information next to it.

```lua
local buf = gauchito.buf.new()           -- an empty buffer
local buf = gauchito.buf.new('hola\n')   -- a buffer with that text
```

## Bytes

Text is stored as UTF-8. In UTF-8 each character takes between 1 and 4 bytes:

| Text | Bytes |
|---|---|
| `a` | 1 |
| `ñ` | 2 |
| `日` | 3 |
| `🙂` | 4 |

`gauchito.buf.new` accepts only valid UTF-8. For anything else it answers `nil` and `'not utf-8'`.

## Positions

A **position** is a number of bytes from the start of the text. It points between two bytes, the
way a text cursor sits between two letters. Position 0 is before everything; the last position is
the length of the text.

```text
text        a   ñ       o   \n
bytes       61  c3  b1  6f  0a
positions  0   1       3   4    5
```

In `año\n`, `ñ` starts at 1 and ends at 3. Position 2 falls inside `ñ`, and every call that takes a
position raises an error if you give it 2.

So never compute a position with arithmetic like `head - 1`: from 3, that lands inside `ñ`. Ask the
buffer for the neighbouring position instead:

```lua
buf:left(3)    -- 1, the start of ñ
buf:right(1)   -- 3, the end of ñ
```

## Graphemes

What a reader sees as one letter can be several characters. `é` can be `e` followed by an accent
mark; `👍🏽` is a thumb followed by a skin tone; a flag is two letters. Each of those is one
**grapheme**. A cursor should step over a whole grapheme and never stop inside one.

`buf:left` and `buf:right` move by graphemes. A line break written as `\r\n` is one grapheme too.

| Call | Answers |
|---|---|
| `buf:left(pos)` | the start of the grapheme before `pos`; 0 stays 0 |
| `buf:right(pos)` | the end of the grapheme after `pos`; the end stays the end |
| `buf:left_inline(pos)`, `buf:right_inline(pos)` | the same, but they stop at the start of the line and before its line break |
| `buf:len()` | the length of the text in bytes, which is also the last position |
| `buf:char(pos)` | the character right after `pos`, or `''` at the end |
| `buf:slice(from, to)` | the text between two positions, as a string |

Positions always go in the order the bytes are stored. In text that mixes left-to-right and
right-to-left, the terminal decides how a line looks on screen, and `buf:left` and `buf:right` move
in storage order, which can differ from the order on screen.

## Lines

Lines are numbered from 0. A line ends with a line break: `\n`, or `\r\n` in files written on
Windows. The break belongs to the line it ends, and line calls never include it: in `a\r\nb`,
`buf:line(0)` is `'a'`, `buf:eol(0)` is 1, and `buf:bol(1)` is 3. `\r\n` is one grapheme, so
`buf:left` and `buf:right` step over it whole.

A text that ends with a line break has one more line after it, empty, where a cursor can stand:
`hola\n` has 2 lines, `hola` and the empty one.

| Call | Answers |
|---|---|
| `buf:line_count()` | how many lines |
| `buf:line(n)` | the text of line `n`, without its line break |
| `buf:bol(n)` | the position where line `n` begins |
| `buf:eol(n)` | the position where line `n` ends, before its line break |
| `buf:line_at(pos)` | the number of the line `pos` is on |
| `buf:line_start_of(pos)` | where the line `pos` is on begins |
| `buf:line_end_of(pos)` | where the line `pos` is on ends, before its line break |
| `buf:first_non_ws(pos)` | the first char of that line that isn't a space or a tab |

For `año\nsí`:

```lua
buf:line_count()   -- 2
buf:line(1)        -- 'sí'
buf:bol(1)         -- 5
buf:eol(0)         -- 4
buf:line_at(6)     -- 1
```

## Words

`buf:char_class(pos, word)` sorts the char at `pos` into one of four classes, which is all you need
to write word motions:

| Class | Chars |
|---|---|
| `'word'` | letters, digits, and every char in the string `word` you pass |
| `'whitespace'` | spaces and tabs |
| `'eol'` | line breaks, and the end of the text |
| `'punct'` | everything else |

What counts as a word is yours to decide. With `word = '_'`, `foo_bar` is one word:

```lua
local function next_word(pos)
    local class = buf:char_class(pos, '_')
    while pos < buf:len() and buf:char_class(pos, '_') == class do pos = buf:right(pos) end
    while pos < buf:len() and buf:char_class(pos, '_') == 'whitespace' do pos = buf:right(pos) end
    return pos
end
```

## Columns

On screen, chars don't all take one cell. A tab takes as many cells as needed to reach the next tab
stop, `日` takes two, and an accent mark takes none. The **column** of a position is the cell where
it shows, counted from the start of its line.

How wide a tab is, the **tab width**, is a setting, and settings are yours, so every call that
deals with columns takes it as an argument, `tw`:

| Call | Answers |
|---|---|
| `buf:col_of(pos, tw)` | the column `pos` shows at |
| `buf:byte_of(n, col, tw)` | the position on line `n` that shows at column `col`; past the end of the line, its end |
| `gauchito.width(text)` | how many cells a string takes |

For `\tab` with a tab width of 4, `buf:col_of(1, 4)` is 4: the tab fills columns 0 to 3.

Moving up and down uses both. You remember the column you started from, the **goal column**, so that
passing through a short line doesn't make you lose it:

```lua
local goal

local function vertical(delta)
    local head = sel.ranges[sel.primary].head
    goal = goal or buf:col_of(head, 8)
    local n = buf:line_at(head) + delta
    if n >= 0 and n < buf:line_count() then
        local pos = buf:byte_of(n, goal, 8)
        sel:set({ { anchor = pos, head = pos } })
    end
end
-- every key other than up and down sets goal = nil
```

`sel` is the cursor, explained in [Cursors and selections](selections.md).

## What the text looks like

Three calls look at the text and guess how it is written:

| Call | Answers |
|---|---|
| `buf:indent()` | `{ style = 'spaces', size = 4 }`, `{ style = 'tabs' }`, or `nil` when it can't tell |
| `buf:line_ending()` | `'lf'` for `\n`, `'crlf'` for `\r\n`, or `nil` when there is no line break |
| `buf:ends_with_newline()` | whether the last char is a line break |

They are computed each time you call them. Your config uses them to decide what a tab inserts, or
which line break enter types. Another source is the project's `.editorconfig` file, if it has one:

```lua
gauchito.editorconfig(path)  -- { indent_style = 'space', indent_size = '2', ... }
```

It answers the properties for that path, every value a lowercase string.

Nothing in the text changes by itself: a file with `\r\n` stays `\r\n` when you open it and when
you save it. Trimming spaces, adding a final line break or converting line endings are edits your
config makes.

## Choosing the options

What a tab inserts, what enter inserts and how wide a tab is can come from several places: your
own defaults, what you know about the file's language, what the text already does, and the
project's `.editorconfig`. Which one wins is your call. This function goes through them in layers,
each one overriding the one before:

```lua
-- per language, by extension: what your config knows about each one
local languages = {
    lua = { indent = '    ', tab_width = 4 },
    go = { indent = '\t', tab_width = 4 },
}

local function options(path)
    -- your defaults
    local opts = { indent = '\t', tab_width = 8, newline = '\n' }

    -- the file's language
    local lang = path and languages[path:match('%.(%w+)$')]
    if lang then opts.indent, opts.tab_width = lang.indent, lang.tab_width end

    -- what the file already does
    local guess = buf:indent()
    if guess then opts.indent = guess.style == 'tabs' and '\t' or string.rep(' ', guess.size) end
    if buf:line_ending() == 'crlf' then opts.newline = '\r\n' end

    -- the project's .editorconfig, last, so it wins
    local ec = path and gauchito.editorconfig(path) or {}
    if ec.indent_style == 'tab' then opts.indent = '\t' end
    if ec.indent_style == 'space' then
        opts.indent = string.rep(' ', tonumber(ec.indent_size) or 4)
    end
    if ec.tab_width then opts.tab_width = tonumber(ec.tab_width) end
    if ec.end_of_line == 'crlf' then opts.newline = '\r\n' end
    if ec.end_of_line == 'lf' then opts.newline = '\n' end

    return opts
end
```

Tab inserts `opts.indent`, enter inserts `opts.newline`, and `opts.tab_width` is the `tw` you pass
to the column calls and to [`f:line`](drawing.md#drawing-a-line-of-the-buffer).

This is Helix's order. Another editor may let the file win over `.editorconfig`; the order is
yours.
