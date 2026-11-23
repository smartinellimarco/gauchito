# Drawing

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
`f:draw()` sends only the cells that differ from what is already on screen, so drawing everything
every time costs little.

## One function draws everything

Since a frame starts blank, each one draws the whole screen. Keep one function that draws everything
from your config's state, and call it after every change:

```lua
local function show()
    local f = gauchito.frame()
    -- the text, the status line, a prompt if one is open
    f:draw()
end
```

## Writing strings

`f:text(x, y, str, style)` writes a string starting at cell `x`, `y`. What doesn't fit is cut at the
right edge. `style` is optional, explained [below](#styles).

`gauchito.width(str)` tells how many cells a string takes, for lining things up: `日` takes 2.

## Drawing a line of the buffer

Drawing text from a buffer has a hard part: tabs, wide chars and invisible chars each take a
different number of cells (see [Columns](text.md#columns)). `f:line` does it for you:

```lua
f:line(x, y, w, buf, n, col, tw, spans, at)
```

| Argument | What |
|---|---|
| `x`, `y` | the cell where the line starts on screen |
| `w` | how many cells it can take |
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
local x = f:line(0, row, f.w, buf, n, 0, 8, nil, head)
if x then f:cursor(x, row, 'bar') end
```

Tabs are drawn as spaces, control chars as `^A`, and invisible chars as their code number, so every
char takes visible room and columns stay honest.

Scrolling and wrapping are yours. To scroll, choose which line goes on row 0. To wrap a long line,
draw it on several rows, each with a different `col` and `w`.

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
  what each one looks like is up to the terminal's theme: `'red'` is whatever red the user picked.
  Case, spaces, `-` and `_` don't matter, `bright` means `light` and `grey` means `gray`.
- a number from 0 to 255, from the terminal's 256-color palette. 0 to 15 are the same 16 colors as
  the names.
- `'#rrggbb'`, an exact color that looks the same in every terminal that supports it.
- `'reset'`, the terminal's own default foreground or background.

Anything else raises an error.

`gau` has no themes and no palette of its own. A theme is a table of styles in your config.
Names and numbers follow the user's terminal theme, and `#rrggbb` fixes the color.

A style changes only the fields it sets. Drawing a style over a cell that already has one keeps what
the new style leaves out:

| Drawn first | Then | The cell ends up |
|---|---|---|
| `{ reverse = true }` | `{ underline = true }` | reversed and underlined |
| `{ bg = 'gray' }` | `{ bg = 'yellow' }` | yellow background |
| `{ reverse = true }` | `{ reverse = false }` | plain |

So what you draw later goes on top.

## Spans

A **span** colors part of a line: `{ from, to, style }`, where `from` and `to` are positions in the
buffer. You pass a list of them to `f:line`. Selections, search matches and errors are all drawn as
spans:

```lua
local spans = {}
for _, r in ipairs(sel.ranges) do
    local from, to = math.min(r.anchor, r.head), math.max(r.anchor, r.head)
    if from == to then to = buf:right(from) end    -- show an empty range as a one-char block
    spans[#spans + 1] = { from = from, to = to, style = { reverse = true } }
end
f:line(0, row, f.w, buf, n, 0, 8, spans)
```

Spans that cover the same cell combine in list order, as in the table above. A span over the line
break colors the cell just after the end of the line, so a selected line break shows.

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

## When you can draw

- Only inside your function: at the top level of the file there is no terminal yet, and
  `gauchito.frame()` fails.
- After a `resize` event, make a new frame. One made before keeps the old size.
- After `{ 'suspend' }` answers, the screen is blank: draw again.
