+++
title = "Drawing"
weight = 9
+++

## Frames

`gau` never draws on its own. To change the screen you make a **frame**, a blank grid of cells the
size of the terminal, write into it, and put it on screen:

```lua
local f = gauchito.frame()
f:text(0, 0, 'hola')        -- column 0, row 0
f:cursor(4, 0, 'bar')       -- the terminal's cursor, after 'hola'
f:draw()                    -- now it shows
```

`f.w` and `f.h` are its width and height in cells. Columns and rows count from 0, from the top left.
`f:draw()` sends only the cells that differ from what is already on screen.

Since a frame starts blank, each one draws the whole screen. A config keeps one function that draws
everything from its state and calls it after every change. A frame keeps the size the terminal had
when it was made, so after a `resize` event make a new one.

## Writing strings

`f:text(x, y, str, style)` writes a string starting at cell `x`, `y`. What doesn't fit is cut at the
right edge. `style` is optional, explained [below](#styles). Control chars, tabs and line breaks
among them, are left out; to show them, draw the text with `f:line`.

`gauchito.width(str)` tells how many cells a string takes, for lining things up: `日` takes 2.

## Drawing a line of the buffer

Tabs, wide chars and invisible chars each take a different number of cells (see
[Columns](@/concepts/text.md#columns)). `f:line` draws a line of a buffer with that accounted for, from `x` to the right edge of the frame:

```lua
f:line(x, y, buf, n, col, tw, spans, at)
```

| Argument | What |
|---|---|
| `x`, `y` | the cell where the line starts on screen |
| `buf`, `n` | the buffer, and the number of the line |
| `col` | the first column of the line to show, for scrolling sideways; 0 shows it from its start |
| `tw` | the tab width |
| `spans` | optional: parts to color, see [spans](#spans) |
| `at` | optional: a position in the buffer |

When you pass `at`, `f:line` answers the screen `x` where that position landed, or `nil` if it isn't
visible. That is how the cursor goes where the text really is:

```lua
local head = sel.ranges[sel.primary].head
local n = buf:line_at(head)
local x = f:line(0, row, buf, n, 0, 8, nil, head)
if x then f:cursor(x, row, 'bar') end
```

Tabs are drawn as spaces, control chars as `^A`, and invisible chars as their code number, so every
char takes visible room.

## The cursor

`f:cursor(x, y, shape)` places the terminal's cursor. `shape` is `'block'`, `'bar'` or
`'underline'`. A frame that never calls it leaves the cursor hidden.

A terminal has one cursor. With several cursors, place the primary one with `f:cursor` and draw the
others as colored cells with spans.

## Styles

A **style** is a table of how cells look:

```lua
{ fg = 'black', bg = '#ffcc00', bold = true }
```

| Field | Value |
|---|---|
| `fg`, `bg` | the text color and the background color |
| `bold`, `dim`, `italic`, `underline`, `reverse` | `true` to turn on, `false` to turn off |

A color is one of:

- a name: `'black'`, `'red'`, `'green'`, `'yellow'`, `'blue'`, `'magenta'`, `'cyan'`, `'gray'`,
  `'dark-gray'`, `'light-red'`, `'light-green'`, `'light-yellow'`, `'light-blue'`,
  `'light-magenta'`, `'light-cyan'`, `'white'`. These are the 16 colors every terminal has, and
  what each one looks like is up to the terminal's theme. Case, spaces, `-` and `_` don't matter,
  `bright` means `light` and `grey` means `gray`.
- a number from 0 to 255, from the terminal's 256-color palette. 0 to 15 are the same 16 colors as
  the names.
- `'#rrggbb'`, an exact color that looks the same in every terminal that supports it.
- `'reset'`, the terminal's own default foreground or background.

Anything else raises an error. `gau` has no themes and no palette of its own: a theme is a table of
styles in the config.

A style changes only the fields it sets. Drawing a style over a cell that already has one keeps what
the new style leaves out, so what you draw later goes on top:

| Drawn first | Then | The cell ends up |
|---|---|---|
| `{ reverse = true }` | `{ underline = true }` | reversed and underlined |
| `{ bg = 'gray' }` | `{ bg = 'yellow' }` | yellow background |
| `{ reverse = true }` | `{ reverse = false }` | plain |

## Spans

A **span** colors part of a line: `{ from, to, style }`, where `from` and `to` are positions in the
buffer. You pass a list of them to `f:line`. Selections, search matches and errors are all drawn as
spans:

```lua
local spans = {}
for _, r in ipairs(sel.ranges) do
    local from, to = math.min(r.anchor, r.head), math.max(r.anchor, r.head)
    spans[#spans + 1] = { from = from, to = to, style = { reverse = true } }
end
f:line(0, row, buf, n, 0, 8, spans)
```

Spans that cover the same cell combine in list order, as in the table above. A span over the line
break colors the cell just after the end of the line, so a selected line break shows.

A span can name a position instead of bytes: `{ at = pos, style = ... }` colors the cell where a
cursor at that position goes, the char after it or the cell after the line at the end of one. The
end of the text is a position with no byte after it, so only `at` reaches its cell.

## Regions

`f:region(x, y, w, h)` gives a frame for a rectangle of the screen. Inside it, cells count from its
own top left corner, and nothing drawn into it spills outside. Use one per part of the screen:

```lua
local f = gauchito.frame()
local text = f:region(0, 0, f.w, f.h - 1)       -- all rows but the last
local status = f:region(0, f.h - 1, f.w, 1)     -- the last row
status:style({ reverse = true })
status:text(1, 0, 'notes.txt')
-- draw the buffer into text
f:draw()                                         -- draws the regions too
```

| Call | Does |
|---|---|
| `r:clear()` | blanks every cell of the region, text and style |
| `r:style(style)` | applies a style to every cell of the region, keeping their text |

A popup over the text calls `clear()` first, so the text under it doesn't show through:

```lua
local popup = f:region(10, 5, 30, 8)
popup:clear()
popup:text(0, 0, 'completions')
```

Regions share the frame's cursor: the last `f:cursor` on any of them wins, and a cursor placed
outside its region stays hidden.
