-- A list filtered by a query typed as a `Line`, one key at a time. Items are tables with a `label`,
-- ranked by the host's fuzzy matcher, with `paths` for file paths; `search`, when given, replaces
-- the items on every change of the query instead of filtering them. Fed a key, it answers 'accept'
-- with the item under the cursor, 'cancel', or nil. `matches` are the items shown, best first, each
-- match's `positions` the bytes of its label that matched; `total` is how many match.
--
-- `columns`, when given, are { name, text } with `text(item)` the item's cell, ranked by column
-- `primary`, the way Helix's picker columns are: with more than one a header names them, and each
-- is as wide as its name or the widest cell drawn so far, one cell apart.
local keys = require('lib.keys')
local Line = require('lib.line')
local ui = require('lib.ui')

local Picker = {}

-- More than a screen can show, few enough to rank fast.
local LIMIT = 10000

Picker.__index = Picker

-- What a key does: 'cancel', 'accept', 'up', 'down', 'page_up', 'page_down', 'first' or 'last'. Any
-- other key edits the query. A config sets them.
Picker.keys = {
    esc = 'cancel',
    ['C-c'] = 'cancel',
    ret = 'accept',
    up = 'up',
    ['C-p'] = 'up',
    ['S-tab'] = 'up',
    down = 'down',
    ['C-n'] = 'down',
    tab = 'down',
    pageup = 'page_up',
    ['C-u'] = 'page_up',
    pagedown = 'page_down',
    ['C-d'] = 'page_down',
    home = 'first',
    ['end'] = 'last',
}

function Picker.new(opts)
    local p = setmetatable(
        { query = Line.new(), items = opts.items or {}, search = opts.search, columns = opts.columns, page = 1 },
        Picker
    )
    if p.columns then
        local primary = p.columns[opts.primary or 1]
        for _, item in ipairs(p.items) do
            item.label = primary.text(item)
        end
        p.widths = {}
        for i, column in ipairs(p.columns) do
            p.widths[i] = gauchito.width(column.name)
        end
    end
    if not p.search then p.matcher = Picker.matcher(p.items, opts.paths) end
    p:filter()
    return p
end

function Picker.matcher(items, paths)
    local labels = {}
    for i, item in ipairs(items) do
        labels[i] = item.label
    end
    return gauchito.matcher.new(labels, { paths = paths })
end

function Picker:filter()
    self.cursor = 1
    if self.search then
        self.items = self.search(self.query.text)
        self.matches, self.positions, self.total = self.items, {}, #self.items
        return
    end
    local hits, total = coroutine.yield({ 'match', self.matcher, self.query.text, LIMIT })
    self.matches, self.positions, self.total = {}, {}, total
    for i, hit in ipairs(hits) do
        self.matches[i] = self.items[hit.index]
        self.positions[i] = hit.positions
    end
end

function Picker:move(to)
    if #self.matches > 0 then self.cursor = (to - 1) % #self.matches + 1 end
end

function Picker:feed(key)
    local action, n = Picker.keys[keys.name(key)], #self.matches
    if action == 'cancel' then
        return 'cancel'
    elseif action == 'accept' then
        return 'accept', self.matches[self.cursor]
    elseif action == 'up' then
        self:move(self.cursor - 1)
    elseif action == 'down' then
        self:move(self.cursor + 1)
    elseif action == 'page_up' then
        self.cursor = math.max(self.cursor - self.page, 1)
    elseif action == 'page_down' then
        self.cursor = math.max(math.min(self.cursor + self.page, n), 1)
    elseif action == 'first' then
        self.cursor = 1
    elseif action == 'last' then
        self.cursor = math.max(n, 1)
    else
        local before = self.query.text
        self.query:feed(key)
        if self.query.text ~= before then self:filter() end
    end
end

-- One row of cells, each padded to its column.
function Picker:row(cell)
    local cells = {}
    for i, column in ipairs(self.columns) do
        cells[i] = ui.pad(cell(column), self.widths[i])
    end
    return table.concat(cells, ' ')
end

-- Into `f`: the query and how many match over a rule, the header if any, and the matches under
-- it, the one under the cursor in `style`. Answers the cell of the cursor in the query.
function Picker:draw(f, style)
    local counter = self.total .. '/' .. #self.items
    f:text(1, 0, self.query.text)
    f:text(math.max(f.w - 1 - gauchito.width(counter), 0), 0, counter)
    f:text(0, 1, string.rep('─', f.w))
    local top = self.columns and #self.columns > 1 and 3 or 2
    local rows = f:region(0, top, f.w, math.max(f.h - top, 0))
    self.page = math.max(rows.h, 1)
    local function text(item)
        return self.columns and self:row(function(c) return c.text(item) end) or item.label
    end
    if self.columns then
        -- The rows on screen widen the columns first, so every row of this frame lines up.
        ui.list(rows, #self.matches, self.cursor, self.offset, function(_, i)
            for k, column in ipairs(self.columns) do
                self.widths[k] = math.max(self.widths[k], gauchito.width(column.text(self.matches[i])))
            end
        end)
        if top == 3 then f:text(0, 2, '   ' .. self:row(function(c) return c.name end)) end
    end
    self.offset = ui.list(
        rows,
        #self.matches,
        self.cursor,
        self.offset,
        function(r, i, chosen)
            r:text(
                0,
                0,
                ui.pad(' ' .. (chosen and '> ' or '  ') .. text(self.matches[i]), r.w),
                chosen and style or nil
            )
        end
    )
    return 1 + self.query:x(), 0
end

return Picker
