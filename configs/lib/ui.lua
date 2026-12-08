-- Pieces of a screen. Each draws into the frame or region it is given, from its corner, and knows
-- nothing about modes, documents or keys; what they show and where is the config's.
local ui = {}

local width = gauchito.width

-- `text` and spaces after it, `w` cells in all.
function ui.pad(text, w) return text .. string.rep(' ', math.max(w - width(text), 0)) end

-- Row `y` across `f` in `style`, with `left` from its left edge and `right` against the right
-- one. Where they meet, `left` shows.
function ui.bar(f, y, left, right, style)
    f:region(0, y, f.w, 1):clear()
    f:text(0, y, string.rep(' ', f.w), style)
    if right then f:text(math.max(f.w - width(right), 0), y, right, style) end
    f:text(0, y, left, style)
end

-- The corners `ui.box` draws, clockwise from the top left. A config sets them to change the border.
ui.corners = { '┌', '┐', '┘', '└' }

-- A line border around `f` with `title` on its top edge. Answers the region inside it.
function ui.box(f, title)
    title = title or ''
    local inner = math.max(f.w - 2, 0)
    f:clear()
    f:text(0, 0, ui.corners[1] .. title .. string.rep('─', inner - width(title)) .. ui.corners[2])
    for y = 1, f.h - 2 do
        f:text(0, y, '│' .. string.rep(' ', inner) .. '│')
    end
    if f.h > 1 then f:text(0, f.h - 1, ui.corners[4] .. string.rep('─', inner) .. ui.corners[3]) end
    return f:region(1, 1, inner, math.max(f.h - 2, 0))
end

-- `count` items one per row from `offset`, scrolled so `cursor` shows. `row(r, i, chosen)`
-- draws item `i` into its one-row region `r`. Answers the offset, for the next draw to keep.
function ui.list(f, count, cursor, offset, row)
    offset = math.max(math.min(offset or 0, cursor - 1), cursor - f.h, 0)
    for y = 0, f.h - 1 do
        local i = offset + y + 1
        if i > count then break end
        row(f:region(0, y, f.w, 1), i, i == cursor)
    end
    return offset
end

-- A `w` by `h` region of `f` next to cell `x`, `y`: under it when it fits, over it otherwise,
-- and moved left as far as it takes to stay inside.
function ui.popup(f, x, y, w, h)
    w, h = math.min(w, f.w), math.min(h, f.h)
    local top = y + 1 + h <= f.h and y + 1 or math.max(y - h, 0)
    return f:region(math.max(math.min(x, f.w - w), 0), top, w, h)
end

-- The rows of `view` from its top, into `f` past a gutter `opts.gutter` cells wide. Answers the
-- cell where byte `opts.at` landed, when it shows.
--
-- `opts.spans(n)` styles line `n`, `opts.left` is how many columns are scrolled off a view that
-- doesn't wrap, `opts.number(g, n, k)` draws row `k` of line `n` into its gutter region `g`,
-- and `opts.decorate(text, n, k, row, y)` draws over the text region after each row.
function ui.pane(f, view, opts)
    local buf, gw, left = view.buf, opts.gutter or 0, opts.left or 0
    local text = f:region(gw, 0, math.max(f.w - gw, 0), f.h)
    local line = opts.at and buf:line_at(opts.at)
    local n, k = view:top()
    local cx, cy
    for y = 0, f.h - 1 do
        if n >= buf:line_count() then break end
        local rows = view:rows(n)
        local row = rows[k]
        if opts.number then opts.number(f:region(0, y, gw, 1), n, k) end
        local w = math.max(k == #rows and text.w - row.x or row.to - row.from, 0)
        local spans = opts.spans and opts.spans(n)
        local cells = text:region(row.x, y, w, 1)
        local x = cells:line(0, 0, buf, n, row.from + left, view.tab_width, spans, n == line and opts.at or nil)
        if x then
            cx, cy = gw + row.x + x, y
        end
        if opts.decorate then opts.decorate(text, n, k, row, y) end
        k = k + 1
        if k > #rows then
            n, k = n + 1, 1
        end
    end
    return cx, cy
end

return ui
