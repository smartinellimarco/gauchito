+++
title = "Text"
weight = 3
+++

## Buffers

A **buffer** holds the text you edit. It lives in memory, and it knows nothing about files: no path,
no name, no settings. The config keeps that information next to it.

```lua
local buf = gauchito.buffer()           -- an empty buffer
local buf = gauchito.buffer('hola\n')   -- a buffer with that text
```

## Bytes

Text is stored as UTF-8, where each character takes between 1 and 4 bytes:

| Text | Bytes |
|---|---|
| `a` | 1 |
| `ñ` | 2 |
| `日` | 3 |
| `🙂` | 4 |

`gauchito.buffer` accepts only valid UTF-8. For anything else it answers `nil` and `'not utf-8'`.

## Positions

A **position** is a number of bytes from the start of the text. It points between two bytes, the
way a text cursor sits between two letters. Position 0 is before everything; the last position is
the length of the text.

```text
text         a      ñ       o    \n
bytes      | 61 | c3   b1 | 6f | 0a |
positions  0    1         3    4    5
```

In `año\n`, `ñ` starts at 1 and ends at 3. Position 2 falls inside `ñ`, and every call that takes a
position raises an error if you give it 2.

So never compute a position with arithmetic like `head - 1`: from 3, that lands inside `ñ`. Ask the
buffer for the neighbouring position instead:

```lua,check
local buf = gauchito.buffer('año\n')
assert(buf:left(3) == 1)    -- the start of ñ
assert(buf:right(1) == 3)   -- the end of ñ
```

## Graphemes

What a reader sees as one letter can be several characters. `é` can be `e` followed by an accent
mark; `👍🏽` is a thumb followed by a skin tone; a flag is two letters. Each of those is one
**grapheme**. A cursor should step over a whole grapheme and never stop inside one.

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
| `buf:first_non_ws(pos)` | the first char of that line that isn't whitespace |

## Words

`buf:char_class(pos, word)` sorts the char at `pos` into one of four classes:

| Class | Chars |
|---|---|
| `'word'` | letters, digits, and every char in the string `word` you pass |
| `'whitespace'` | spaces, tabs and the rest of Unicode's blank chars |
| `'eol'` | `\n` and `\r`, and the end of the text |
| `'punct'` | everything else |

The config defines what a word is. With `word = '_'`, `foo_bar` is one word. Word motions are
loops over these classes (see [Words and lines](@/recipes/text.md)).

## Columns

On screen, chars don't all take one cell. A tab takes as many cells as needed to reach the next tab
stop, `日` takes two, and an accent mark adds none to the letter it sits on. The **column** of a position is the cell where
it shows, counted from the start of its line.

The **tab width** is a config setting, so every call that deals with columns takes it as an
argument, `tw`:

| Call | Answers |
|---|---|
| `buf:col_of(pos, tw)` | the column `pos` shows at |
| `buf:byte_of(n, col, tw)` | the position on line `n` that shows at column `col`; past the end of the line, its end |
| `buf:cells(n, tw, word)` | line `n` measured at once: the byte, column and class of each grapheme, and its end |
| `gauchito.width(text)` | how many cells a string takes |

For `\tab` with a tab width of 4, `buf:col_of(1, 4)` is 4: the tab fills columns 0 to 3.

`col_of` and `byte_of` count the cells [`f:line`](@/concepts/drawing.md#drawing-a-line-of-the-buffer) draws,
where a control char takes two (`^A`) and an invisible one its code number (`<200b>`).
`gauchito.width` counts the cells `f:text` draws, which leaves control chars out and gives
invisible ones no room. For a line with neither, both agree.

## Indentation and line endings

Three calls look at the text and guess how it is written. They are computed on each call:

| Call | Answers |
|---|---|
| `buf:indent()` | `{ style = 'spaces', size = 4 }`, `{ style = 'tabs' }`, or `nil` when it can't tell |
| `buf:line_ending()` | the first line break's: `'lf'`, `'crlf'`, `'cr'` for a `\r` alone, or `nil` when there is none |
| `buf:ends_with_newline()` | whether the last char is a line break |

The `editorconfig` request answers the project's `.editorconfig` properties for a path, every
value a lowercase string. It reads every `.editorconfig` from the file's folder up to the root, so
it is a request like any other read of the disk:

```lua
coroutine.yield({ 'editorconfig', path })  -- { indent_style = 'space', indent_size = '2', ... }
```

Nothing in the text changes by itself: a file with `\r\n` stays `\r\n` when you open it and when
you save it. Trimming spaces, adding a final line break or converting line endings are edits the
config makes. [Indentation options](@/recipes/indentation.md) combines these sources.
