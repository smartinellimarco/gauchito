-- An undo tree over one buffer and one selection, as Helix keeps one (helix-core/src/history.rs).
-- Edits go through `edit` and pile up in an open step until `commit`, which makes the step a node:
-- the versions of its batches, its parent, and when it was made. A node's `last` child is where redo
-- goes. Undoing a node undoes its batches and keeps the version of that undo, so redoing it is
-- the undo of the undo. A node restores the selection its step started from on
-- undo, and the one it ended with on redo; going back to a node gives back its exact text, so plain
-- numbers hold.
--
-- `nodes[1]` is the root, the text the buffer started with, and `at` the node the text is at.
--
-- Each node keeps a mark over the change Helix would call its last edit (History::last_edit_pos):
-- the one that touches the primary range the step started from, or the first. It grows at both
-- edges, so typing at its end stays inside, as Helix composes a step into one change.
local History = {}

History.__index = History

function History.new(buf, sel)
    return setmetatable({ buf = buf, sel = sel, nodes = { {} }, at = 1, saved = 1, ns = gauchito.ns() }, History)
end

-- Remembers this point as the one on disk. Going back to it isn't a change.
function History:mark_saved()
    self:commit()
    self.saved = self.at
end

function History:modified() return self.open ~= nil or self.at ~= self.saved end

-- `changed(edits)`, when set, hears every change, an undo's too.
function History:changed_by(edits)
    if self.changed then self.changed(edits) end
end

-- The version of the batch that undoes `versions`, in a list that is empty when nothing changes.
local function revert(history, versions)
    if #versions == 0 then return {} end
    local v, edits = history.buf:undo(versions)
    history:changed_by(edits)
    return { v }
end

-- The host leaves a cursor before text typed at it. Every end of `by` that a change with text
-- landed on goes after that text, and the others go where the host moved them.
local function carry(buf, by, before, primary, v0, changes, order, spans)
    local function moved(pos)
        local lo, hi = 1, #order
        while lo <= hi do
            local mid = (lo + hi) // 2
            if changes[order[mid]][1] <= pos then
                lo = mid + 1
            else
                hi = mid - 1
            end
        end
        for j = hi, 1, -1 do
            local i = order[j]
            if changes[i][2] < pos then break end
            if #changes[i][3] > 0 then return spans[i][2] end
        end
        return buf:map(pos, v0, 'left')
    end
    for i, r in ipairs(before) do
        before[i] = { anchor = moved(r.anchor), head = moved(r.head) }
    end
    by:set(before, primary)
end

-- `changes` are { from, to, text } over the text before any of them, in any order, by `by` (a
-- selection, or nobody). Answers where each text went in, in the order given.
function History:edit(changes, by)
    if #changes == 0 then return {} end
    local order = {}
    for i = 1, #changes do
        order[i] = i
    end
    table.sort(order, function(a, b) return changes[a][1] < changes[b][1] end)
    local spans, delta = {}, 0
    for _, i in ipairs(order) do
        local c = changes[i]
        local p = c[1] + delta
        spans[i] = { p, p + #c[3] }
        delta = delta + #c[3] - (c[2] - c[1])
    end
    local first = not self.open
    if first then self.open = { before = self.sel.ranges, primary = self.sel.primary, versions = {} } end
    local splices = {}
    for i, c in ipairs(changes) do
        splices[i] = gauchito.splice.new(c[1], c[2], c[3])
    end
    local before, primary, v0 = by and by.ranges, by and by.primary, self.buf.version
    local v, edits = self.buf:apply(splices)
    table.insert(self.open.versions, v)
    self:changed_by(edits)
    if by then carry(self.buf, by, before, primary, v0, changes, order, spans) end
    if first then
        local r = self.open.before[self.open.primary]
        local lo, hi = math.min(r.anchor, r.head), math.max(r.anchor, r.head)
        local chosen = order[1]
        for i, c in ipairs(changes) do
            -- Range::overlaps: both start at one place, or each starts before the other ends.
            if c[1] == lo or (c[2] > lo and hi > c[1]) then
                chosen = i
                break
            end
        end
        local span = spans[chosen]
        self.open.at =
            self.buf:mark(self.ns, { { from = span[1], to = span[2], gravity = { 'left', 'right' } } })[1]
    end
    return spans
end

-- A batch made outside `edit`, like a reload, as a node of its own; `before` and `primary` are the
-- selection from before it.
function History:take(version, before, primary)
    self:commit()
    local r = self.sel.ranges[self.sel.primary]
    local at = self.buf:mark(self.ns, { { from = r.head, to = r.head, gravity = { 'left', 'right' } } })[1]
    self.open = { before = before, primary = primary, versions = { version }, at = at }
    self:commit()
end

-- Where the last edit of the node you stand on ended, or nil at the root.
function History:last_edit()
    local node = self.nodes[self.at]
    if not node.at then return nil end
    return self.buf:marks(self.ns, { node.at })[1].to
end

function History:commit()
    local node = self.open
    if not node then return end
    self.open = nil
    node.after, node.after_primary = self.sel.ranges, self.sel.primary
    node.parent = self.at
    table.insert(self.nodes, node)
    self.nodes[self.at].last = #self.nodes
    self.at = #self.nodes
end

-- Both answer the ranges and primary to restore, or nil at the end of the history.
function History:undo()
    self:commit()
    if self.at == 1 then return nil end
    local node = self.nodes[self.at]
    node.undone = revert(self, node.versions)
    self.at = node.parent
    return node.before, node.primary
end

function History:redo()
    self:commit()
    local i = self.nodes[self.at].last
    if not i then return nil end
    return self:redo_to(i)
end

-- Node `i`, a child of the one the text is at.
function History:redo_to(i)
    local node = self.nodes[i]
    node.versions = revert(self, node.undone)
    self.at = i
    return node.after, node.after_primary
end

-- To node `to` through the lowest common ancestor, as History::jump_to does: undo up to it, redo
-- down from it, with every `last` as it was. Answers the selection the last step restores, or nil
-- when already there.
function History:jump(to)
    self:commit()
    if to == self.at then return nil end
    local up, seen = {}, {}
    local n = to
    while n ~= 1 do
        seen[n] = true
        n = self.nodes[n].parent
    end
    seen[1] = true
    n = self.at
    while not seen[n] do
        n = self.nodes[n].parent
    end
    local lca = n
    local down = {}
    n = to
    while n ~= lca do
        table.insert(down, 1, n)
        n = self.nodes[n].parent
    end
    local rs, primary
    while self.at ~= lca do
        rs, primary = self:undo()
    end
    for _, d in ipairs(down) do
        rs, primary = self:redo_to(d)
    end
    return rs, primary
end

-- `n` nodes back or forward in the order they were made, as :earlier and :later count steps.
function History:earlier(n) return self:jump(math.max(1, self.at - n)) end

function History:later(n) return self:jump(math.min(#self.nodes, self.at + n)) end

return History
