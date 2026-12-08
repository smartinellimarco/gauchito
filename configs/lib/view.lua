-- What part of a buffer is on screen, with soft wrap. A line breaks into rows, a row is
-- { from, to, x }: the columns of the line it shows and the cell where it starts. The first row on
-- screen is (n, k), the line and its row from 1; the line is a mark at its start, so the view stays
-- on its text when lines come or go above it, and text typed right there stays below, like Helix's
-- Assoc::Before.
--
-- `size` is a { width, height } table the config keeps up to date; views of one window share it.
-- `wrap(buf, n, width, tab_width)` breaks a line into rows.
local View = {}

View.__index = View

-- Helix's char_is_word, which `wrap` breaks around: letters, digits and `_`.
local WORD = '_'

-- Helix's soft wrap, ported from helix-core/src/doc_formatter.rs. A word runs up to and
-- including the first grapheme that isn't a word char. A word that would cross the edge moves
-- to the next row, under the line's indent and a 2 cell wrap indicator, unless it is wider than
-- max-wrap; then it breaks where it hits the edge. The line break takes a cell too, so a line
-- that fills the row exactly puts it on a row of its own.
function View.wrap(buf, n, w, tw)
    local bol, eol = buf:bol(n), buf:eol(n)
    local total = buf:col_of(eol, tw)
    if total < w or w <= 10 then return { { from = 0, to = total, x = 0 } } end
    local max_wrap = math.min(20, w // 4)
    local max_indent = math.min(40, w * 2 // 5)
    local list = { { from = 0, x = 0 } }
    local vis, indent = 0, nil
    local pos = bol
    local function new_row(at)
        local carry = indent and indent <= max_indent and indent or 0
        list[#list].to = at
        table.insert(list, { from = at, x = carry + 2 })
        vis = carry + 2
    end
    while pos < eol do
        local start, ww = pos, 0
        while true do
            if vis + ww >= w then
                if ww > max_wrap then break end
                new_row(buf:col_of(start, tw))
            end
            if pos >= eol then break end
            local nxt = buf:right_inline(pos)
            local class = buf:char_class(pos, WORD)
            if not indent and class ~= 'whitespace' then indent = vis + ww end
            ww = ww + buf:col_of(nxt, tw) - buf:col_of(pos, tw)
            pos = nxt
            if class ~= 'word' then break end
        end
        vis = vis + ww
        if ww > max_wrap and vis > w then
            -- A long word breaks at the edge: the grapheme that crossed it starts the next row.
            local back = buf:left_inline(pos)
            vis = vis - (buf:col_of(pos, tw) - buf:col_of(back, tw))
            pos = back
            new_row(buf:col_of(pos, tw))
        end
    end
    if vis >= w then new_row(total) end
    list[#list].to = total
    return list
end

function View.new(buf, opts)
    return setmetatable({
        buf = buf,
        size = opts.size,
        tab_width = opts.tab_width,
        wrap = opts.wrap or View.wrap,
        ns = gauchito.ns(),
        cache = {},
    }, View):set_top(0, 1)
end

function View:top()
    local n = self.buf:line_at(self.buf:marks(self.ns, { self.anchor })[1].from)
    return n, math.min(self.k, #self:rows(n))
end

function View:set_top(n, k)
    if self.anchor then self.buf:unmark(self.ns, { self.anchor }) end
    local at = self.buf:bol(n)
    self.anchor, self.k = self.buf:mark(self.ns, { { from = at, to = at } })[1], k
    return self
end

-- `delta` rows down from the top, or up when negative.
function View:from_top(delta)
    local n, k = self:top()
    return self:step(n, k, delta)
end

-- Cached until the text or the width changes.
function View:rows(n)
    if self.cache_version ~= self.buf.version or self.cache_width ~= self.size.width then
        self.cache, self.cache_version, self.cache_width = {}, self.buf.version, self.size.width
    end
    local cached = self.cache[n]
    if not cached then
        cached = self.wrap(self.buf, n, self.size.width, self.tab_width)
        self.cache[n] = cached
    end
    return cached
end

-- The line and row a position is on, and its column inside that row.
function View:visual(pos)
    local n = self.buf:line_at(pos)
    local col = self.buf:col_of(pos, self.tab_width)
    local list = self:rows(n)
    for k = #list, 1, -1 do
        if col >= list[k].from then return n, k, col - list[k].from end
    end
end

-- `delta` rows down from (n, k), or up when negative, stopping at the ends of the text.
function View:step(n, k, delta)
    while delta > 0 do
        if k < #self:rows(n) then
            k = k + 1
        elseif n < self.buf:line_count() - 1 then
            n, k = n + 1, 1
        else
            break
        end
        delta = delta - 1
    end
    while delta < 0 do
        if k > 1 then
            k = k - 1
        elseif n > 0 then
            n = n - 1
            k = #self:rows(n)
        else
            break
        end
        delta = delta + 1
    end
    return n, k
end

-- The byte at column `col` of row (n, k); a column past a row that wraps stays on that row.
function View:byte_at(n, k, col)
    local list = self:rows(n)
    local row = list[k]
    local tw = self.tab_width
    local pos = self.buf:byte_of(n, row.from + col, tw)
    if k < #list and self.buf:col_of(pos, tw) >= row.to then pos = self.buf:byte_of(n, row.to - 1, tw) end
    return pos
end

-- `delta` rows down from `pos`, or up when negative, at the column `goal`, which is where `pos`
-- is when nil. Answers the new position and the goal, for the next move to keep.
function View:move(pos, delta, goal)
    local n, k, col = self:visual(pos)
    goal = goal or col
    local m, j = self:step(n, k, delta)
    return self:byte_at(m, j, goal), goal
end

-- Rows from the top of the view to (n, k), or nil when that is far off.
function View:rows_from_top(n, k)
    local height = self.size.height
    local tn, tk = self:top()
    if n < tn - height or n > tn + 2 * height then return nil end
    local count = 0
    if n > tn or (n == tn and k >= tk) then
        while tn ~= n or tk ~= k do
            tn, tk = self:step(tn, tk, 1)
            count = count + 1
        end
    else
        while tn ~= n or tk ~= k do
            tn, tk = self:step(tn, tk, -1)
            count = count - 1
        end
    end
    return count
end

-- Scrolls so `pos` is `margin` rows from the top or the bottom, or in the middle.
function View:align(pos, where, margin)
    local height = self.size.height
    local n, k = self:visual(pos)
    local back = ({ top = margin, center = (height - 1) // 2, bottom = height - 1 - margin })[where]
    self:set_top(self:step(n, k, -back))
end

-- Scrolls as little as keeps `pos` at least `margin` rows inside the view.
function View:follow(pos, margin)
    local height = self.size.height
    local n, k = self:visual(pos)
    local dist = self:rows_from_top(n, k)
    if not dist then return self:align(pos, n < (self:top()) and 'top' or 'bottom', margin) end
    if dist < margin then
        self:set_top(self:from_top(dist - margin))
    elseif dist > height - 1 - margin then
        self:set_top(self:from_top(dist - (height - 1 - margin)))
    end
end

return View
