-- A linear undo history over one buffer and one selection. Edits go through `edit`, which remembers
-- how to undo them, and pile up in an open step until `commit`. A step restores the selection it
-- started from on undo, and the one it ended with on redo.
--
-- `index` is how many steps are applied, and `open` the step still collecting edits, if any.
--
-- Each step keeps a mark over the change Helix would call its last edit (History::last_edit_pos):
-- the one that touches the primary range the step started from, or the first. It grows at both
-- edges, so typing at its end stays inside, as Helix composes a step into one change.

local M = {}
M.__index = M

function M.new(buf, sel)
    return setmetatable({ buf = buf, sel = sel, steps = {}, index = 0, saved = 0, ns = gauchito.ns() }, M)
end

-- Remembers this point as the one on disk. Undoing back to it, or redoing to it, isn't a change.
function M:mark_saved()
    self:commit()
    self.saved = self.index
end

function M:modified() return self.open ~= nil or self.index ~= self.saved end

local function apply(buf, list, by)
    local splices = {}
    for i, c in ipairs(list) do splices[i] = gauchito.splice.new(c[1], c[2], c[3]) end
    buf:apply(splices, by)
end

-- `changes` are { from, to, text } over the text before any of them, in any order, by `by` (a
-- selection, or nobody). Answers where each text went in, in the order given, and the inverses,
-- in the order of the text.
function M:edit(changes, by)
    if #changes == 0 then return {}, {} end
    local order = {}
    for i = 1, #changes do order[i] = i end
    table.sort(order, function(a, b) return changes[a][1] < changes[b][1] end)
    local inverse, spans, delta = {}, {}, 0
    for k, i in ipairs(order) do
        local c = changes[i]
        local p = c[1] + delta
        inverse[k] = { p, p + #c[3], self.buf:slice(c[1], c[2]) }
        spans[i] = { p, p + #c[3] }
        delta = delta + #c[3] - (c[2] - c[1])
    end
    local first = not self.open
    if first then
        self.open = { before = self.sel.ranges, primary = self.sel.primary, steps = {} }
    end
    table.insert(self.open.steps, { changes, inverse })
    apply(self.buf, changes, by)
    if first then
        local r = self.open.before[self.open.primary]
        local lo, hi = math.min(r.anchor, r.head), math.max(r.anchor, r.head)
        local chosen = order[1]
        for i, c in ipairs(changes) do
            -- Range::overlaps: both start at one place, or each starts before the other ends.
            if c[1] == lo or (c[2] > lo and hi > c[1]) then chosen = i break end
        end
        local span = spans[chosen]
        self.open.at = self.buf:mark(self.ns, { { from = span[1], to = span[2], gravity = { 'left', 'right' } } })[1]
    end
    return spans, inverse
end

-- Where the last edit of the step you stand on ended, or nil before any.
function M:last_edit()
    local step = self.steps[self.index]
    if not step then return nil end
    return self.buf:marks(self.ns, { step.at })[1].to
end

function M:commit()
    local open = self.open
    if not open then return end
    self.open = nil
    for i = #self.steps, self.index + 1, -1 do
        self.buf:unmark(self.ns, { self.steps[i].at })
        self.steps[i] = nil
    end
    open.after, open.after_primary = self.sel.ranges, self.sel.primary
    table.insert(self.steps, open)
    self.index = #self.steps
end

-- Both answer the ranges and primary to restore, or nil at the end of the history.
function M:undo()
    self:commit()
    local step = self.steps[self.index]
    if not step then return nil end
    for i = #step.steps, 1, -1 do apply(self.buf, step.steps[i][2]) end
    self.index = self.index - 1
    return step.before, step.primary
end

function M:redo()
    self:commit()
    local step = self.steps[self.index + 1]
    if not step then return nil end
    for _, s in ipairs(step.steps) do apply(self.buf, s[1]) end
    self.index = self.index + 1
    return step.after, step.after_primary
end

return M
