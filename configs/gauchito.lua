-- gau -c ~/.config/gauchito/gauchito.lua [files...]
--
-- My own editor, grown from helix.lua: Helix 25.07 in one config, set up like
-- ~/.config/helix/config.toml, with what it does differently on top.

-- Pieces of a screen. Each draws into the frame or region it is given, from its corner, and knows
-- nothing about modes, documents or keys; what they show and where is the config's.
local ui = {}
do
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

    -- A line border around `f` with `title` on its top edge. Answers the region inside it.
    function ui.box(f, title)
        title = title or ''
        local inner = math.max(f.w - 2, 0)
        f:clear()
        f:text(0, 0, '┌' .. title .. string.rep('─', inner - width(title)) .. '┐')
        for y = 1, f.h - 2 do
            f:text(0, y, '│' .. string.rep(' ', inner) .. '│')
        end
        if f.h > 1 then f:text(0, f.h - 1, '└' .. string.rep('─', inner) .. '┘') end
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
end

-- Keys to commands. A menu is a list of { keys, target } entries, where keys are the names of the
-- keys that reach it, separated by spaces, and the target is a command, which the keymap never
-- looks into, or another menu. A reader is fed one key at a time and says when a command is ready.
local keymap = {}
do
    local BASES = { space = 'space', enter = 'ret' }

    -- Helix's notation, which its keymaps and vim's read alike: modifiers in the order S-, A-, C-,
    -- and a char carries its own shift, so shift-a is `A` and shift-tab is `S-tab`.
    function keymap.name(key)
        local base = key.code == 'char' and (key.ch == '-' and 'minus' or key.ch)
            or BASES[key.code]
            or key.code:gsub('^f(%d)', 'F%1')
        return (key.shift and key.code ~= 'char' and 'S-' or '')
            .. (key.alt and 'A-' or '')
            .. (key.ctrl and 'C-' or '')
            .. base
    end

    local function is_menu(target) return type(target) == 'table' and target.map ~= nil end

    -- A sticky menu stays open after a command, until esc or a key it doesn't have.
    function keymap.menu(title, entries, sticky)
        local node = { title = title, entries = entries, map = {}, sticky = sticky }
        for _, entry in ipairs(entries) do
            for name in entry[1]:gmatch('%S+') do
                node.map[name] = entry
            end
        end
        return node
    end

    -- `over` wins key by key; where both have a menu on the same key, the two menus merge.
    function keymap.merge(base, over)
        local entries = {}
        local replaced = {}
        for _, entry in ipairs(over.entries) do
            for name in entry[1]:gmatch('%S+') do
                replaced[name] = entry
            end
        end
        for _, entry in ipairs(base.entries) do
            local first = entry[1]:match('%S+')
            local o = replaced[first]
            if o and is_menu(o[2]) and is_menu(entry[2]) then
                table.insert(entries, { entry[1], keymap.merge(entry[2], o[2]) })
            elseif not o then
                local kept = {}
                for name in entry[1]:gmatch('%S+') do
                    if not replaced[name] then table.insert(kept, name) end
                end
                if #kept > 0 then table.insert(entries, { table.concat(kept, ' '), entry[2] }) end
            end
        end
        for _, entry in ipairs(over.entries) do
            local first = entry[1]:match('%S+')
            local exists = false
            for _, e in ipairs(entries) do
                if e[1]:match('%S+') == first then exists = true end
            end
            if not exists then table.insert(entries, entry) end
        end
        return keymap.menu(base.title, entries, base.sticky)
    end

    -- What an infobox lists for a menu: `label(names)` spells the keys of an entry, and
    -- `describe(command)` what a command does. A menu is described by its title.
    function keymap.info(node, describe, label)
        label = label or function(names) return table.concat(names, ', ') end
        local items = {}
        for _, entry in ipairs(node.entries) do
            local names = {}
            for name in entry[1]:gmatch('%S+') do
                table.insert(names, name)
            end
            local text = is_menu(entry[2]) and entry[2].title or describe(entry[2])
            table.insert(items, { label(names), text })
        end
        return { title = node.title, items = items }
    end

    -- A reader walks menus as keys arrive. With `count`, digits before the first key say how many
    -- times, as in Helix and Vim.
    --
    -- `feed(root, key)` answers nil while it waits for more keys, false for a key nothing is bound
    -- to, and otherwise { command, count, has_count, keys }, with every key it took. While it
    -- waits, `typed` has the names so far and `node` the menu it is in.
    local Reader = {}
    Reader.__index = Reader

    function keymap.reader(opts) return setmetatable({ count_keys = opts and opts.count }, Reader) end

    function Reader:reset()
        self.typed, self.keys, self.node, self.count, self.counting = nil, nil, nil, nil, nil
    end

    function Reader:feed(root, key)
        local name = keymap.name(key)
        if not self.typed then
            self.typed, self.keys, self.node, self.counting = {}, {}, root, self.count_keys
        end
        table.insert(self.keys, key)
        if self.counting and name:match(self.count and '^%d$' or '^[1-9]$') then
            self.count = (self.count or 0) * 10 + tonumber(name)
            self.typed = { tostring(self.count) }
            return nil
        end
        self.counting = false
        local node = self.node
        local entry = node.map[name]
        if not entry then
            self:reset()
            -- Out of a sticky menu a key starts over from the root, and esc only closes it.
            if node.sticky and name ~= 'esc' then return self:feed(root, key) end
            return false
        end
        if is_menu(entry[2]) then
            self.node = entry[2]
            table.insert(self.typed, name)
            return nil
        end
        local hit = { command = entry[2], count = self.count or 1, has_count = self.count ~= nil, keys = self.keys }
        if node.sticky then
            self.keys = {}
        else
            self:reset()
        end
        return hit
    end
end

-- A line of text edited with readline's keys, after a `label`. It is fed one key at a time and says
-- when the line is accepted or cancelled.
--
-- `history` is a list the prompt reads with up and down and adds an accepted line to.
-- `complete(text)` gives what tab cycles through, put in place of the last word, and
-- `change(text)` runs on every edit.
local Prompt = {}
do
    Prompt.__index = Prompt

    function Prompt.new(opts)
        local text = opts.text or ''
        local p = setmetatable({
            label = opts.label or '',
            text = text,
            pos = #text,
            history = opts.history or {},
            complete = opts.complete,
            change = opts.change,
        }, Prompt)
        p.hist = #p.history + 1
        p.completions = p.complete and p.complete(p.text) or nil
        return p
    end

    local function back(text, pos) return utf8.offset(text, -1, pos + 1) - 1 end
    local function forward(text, pos) return utf8.offset(text, 2, pos + 1) - 1 end

    function Prompt:edit(text, pos)
        self.text, self.pos, self.choice = text, pos, nil
        if self.change then self.change(text) end
    end

    function Prompt:browse(dir)
        local at = self.hist + dir
        if self.history[at] or at == #self.history + 1 then
            self.hist = at
            local text = self.history[at] or ''
            self:edit(text, #text)
        end
    end

    function Prompt:cycle(dir)
        local list = self.completions or {}
        if #list == 0 then return end
        local choice = ((self.choice or 0) + dir - 1) % #list + 1
        local text = (self.text:match('^(.*%s)') or '') .. list[choice]
        self.text, self.pos, self.choice = text, #text, choice
        if self.change then self.change(text) end
    end

    local KEYS = {
        esc = 'cancel',
        ['C-c'] = 'cancel',
        ret = 'accept',
        backspace = 'delete_back',
        ['C-h'] = 'delete_back',
        ['C-w'] = 'delete_word',
        ['A-backspace'] = 'delete_word',
        ['C-u'] = 'delete_start',
        ['C-k'] = 'delete_end',
        left = 'left',
        ['C-b'] = 'left',
        right = 'right',
        ['C-f'] = 'right',
        home = 'start',
        ['C-a'] = 'start',
        ['end'] = 'end',
        ['C-e'] = 'end',
        up = 'older',
        ['C-p'] = 'older',
        down = 'newer',
        ['C-n'] = 'newer',
        tab = 'next',
        ['S-tab'] = 'previous',
    }

    local ACTIONS = {
        delete_back = function(p)
            if p.pos > 0 then
                local start = back(p.text, p.pos)
                p:edit(p.text:sub(1, start) .. p.text:sub(p.pos + 1), start)
            end
        end,
        delete_word = function(p)
            local start = p.text:sub(1, p.pos):find('[^%s]*%s*$') - 1
            p:edit(p.text:sub(1, start) .. p.text:sub(p.pos + 1), start)
        end,
        delete_start = function(p) p:edit(p.text:sub(p.pos + 1), 0) end,
        delete_end = function(p) p:edit(p.text:sub(1, p.pos), p.pos) end,
        left = function(p)
            if p.pos > 0 then p.pos = back(p.text, p.pos) end
        end,
        right = function(p)
            if p.pos < #p.text then p.pos = forward(p.text, p.pos) end
        end,
        start = function(p) p.pos = 0 end,
        ['end'] = function(p) p.pos = #p.text end,
        older = function(p) p:browse(-1) end,
        newer = function(p) p:browse(1) end,
        next = function(p) p:cycle(1) end,
        previous = function(p) p:cycle(-1) end,
    }

    function Prompt:feed(key)
        local action = KEYS[keymap.name(key)]
        if action == 'cancel' then return 'cancel' end
        if action == 'accept' then
            if self.text ~= '' then table.insert(self.history, self.text) end
            return 'accept'
        end
        if action then
            ACTIONS[action](self)
        elseif key.ch and not key.ctrl and not key.alt then
            self:edit(self.text:sub(1, self.pos) .. key.ch .. self.text:sub(self.pos + 1), self.pos + #key.ch)
        end
        self.completions = self.complete and self.complete(self.text) or nil
    end

    -- Into row 0 of `f`, across it, in `style`. Answers the cell of the cursor.
    function Prompt:draw(f, style)
        ui.bar(f, 0, self.label .. self.text, nil, style)
        return gauchito.width(self.label) + gauchito.width(self.text:sub(1, self.pos)), 0
    end
end

-- A list filtered by what is typed, one key at a time. Items are tables with a `label`, ranked by
-- the host's fuzzy matcher, with `paths` for file paths; `search`, when given, replaces the items on
-- every change of the query instead of filtering them. Fed a key, it answers 'accept' with the item
-- under the cursor, 'cancel', or nil. `matches` are the items shown, best first, each match's
-- `positions` the bytes of its label that matched; `total` is how many match. `page` is how many
-- rows a page up or down moves, which `draw` sets to the rows it shows.
--
-- `columns`, when given, are { name, text } with `text(item)` the item's cell, ranked by column
-- `primary`, the way Helix's picker columns are: with more than one a header names them, and each
-- is as wide as its name or the widest cell drawn so far, one cell apart.
local Picker = {}
do
    -- More than a screen can show, few enough to rank fast.
    local LIMIT = 10000

    Picker.__index = Picker

    function Picker.new(opts)
        local p = setmetatable(
            { query = '', items = opts.items or {}, search = opts.search, columns = opts.columns, page = 1 },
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
            self.items = self.search(self.query)
            self.matches, self.positions, self.total = self.items, {}, #self.items
            return
        end
        local hits, total = coroutine.yield({ 'match', self.matcher, self.query, LIMIT })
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
        local name, n = keymap.name(key), #self.matches
        if name == 'esc' or name == 'C-c' then
            return 'cancel'
        elseif name == 'ret' then
            return 'accept', self.matches[self.cursor]
        elseif name == 'up' or name == 'C-p' or name == 'S-tab' then
            self:move(self.cursor - 1)
        elseif name == 'down' or name == 'C-n' or name == 'tab' then
            self:move(self.cursor + 1)
        elseif name == 'pageup' or name == 'C-u' then
            self.cursor = math.max(self.cursor - self.page, 1)
        elseif name == 'pagedown' or name == 'C-d' then
            self.cursor = math.max(math.min(self.cursor + self.page, n), 1)
        elseif name == 'home' then
            self.cursor = 1
        elseif name == 'end' then
            self.cursor = math.max(n, 1)
        elseif name == 'backspace' then
            if self.query ~= '' then
                self.query = self.query:sub(1, utf8.offset(self.query, -1) - 1)
                self:filter()
            end
        elseif name == 'C-w' then
            self.query = self.query:gsub('[^%s]*%s*$', '')
            self:filter()
        elseif key.ch and not key.ctrl and not key.alt then
            self.query = self.query .. key.ch
            self:filter()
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
        f:text(1, 0, self.query)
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
        return 1 + gauchito.width(self.query), 0
    end
end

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
do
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

    -- The version of the batch that undoes `versions`, in a list that is empty when nothing changes.
    local function revert(buf, versions)
        if #versions == 0 then return {} end
        return { buf:undo(versions) }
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
        table.insert(self.open.versions, self.buf:apply(splices, by))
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
        node.undone = revert(self.buf, node.versions)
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
        node.versions = revert(self.buf, node.undone)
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
end

-- Per-language defaults, from Helix's languages.toml, keyed by file name or extension: the tab
-- width, the indent unit and the line comment token.
local languages = {}
do
    languages.defaults = {
        lua = { tab_width = 2, indent = '  ', comment = '--' },
        rockspec = { tab_width = 2, indent = '  ', comment = '--' },
        rs = { tab_width = 4, indent = '    ', comment = '//' },
        zig = { tab_width = 4, indent = '    ', comment = '//' },
        go = { tab_width = 4, indent = '\t', comment = '//' },
        c = { tab_width = 2, indent = '  ', comment = '//' },
        h = { tab_width = 2, indent = '  ', comment = '//' },
        cc = { tab_width = 2, indent = '  ', comment = '//' },
        cpp = { tab_width = 2, indent = '  ', comment = '//' },
        hpp = { tab_width = 2, indent = '  ', comment = '//' },
        java = { tab_width = 2, indent = '  ', comment = '//' },
        js = { tab_width = 2, indent = '  ', comment = '//' },
        mjs = { tab_width = 2, indent = '  ', comment = '//' },
        cjs = { tab_width = 2, indent = '  ', comment = '//' },
        jsx = { tab_width = 2, indent = '  ', comment = '//' },
        ts = { tab_width = 2, indent = '  ', comment = '//' },
        mts = { tab_width = 2, indent = '  ', comment = '//' },
        tsx = { tab_width = 2, indent = '  ', comment = '//' },
        py = { tab_width = 4, indent = '    ', comment = '#' },
        rb = { tab_width = 2, indent = '  ', comment = '#' },
        sh = { tab_width = 2, indent = '  ', comment = '#' },
        bash = { tab_width = 2, indent = '  ', comment = '#' },
        zsh = { tab_width = 2, indent = '  ', comment = '#' },
        fish = { tab_width = 4, indent = '    ', comment = '#' },
        nix = { tab_width = 2, indent = '  ', comment = '#' },
        toml = { tab_width = 2, indent = '  ', comment = '#' },
        yml = { tab_width = 2, indent = '  ', comment = '#' },
        yaml = { tab_width = 2, indent = '  ', comment = '#' },
        json = { tab_width = 2, indent = '  ' },
        md = { tab_width = 2, indent = '  ' },
        html = { tab_width = 2, indent = '  ' },
        css = { tab_width = 2, indent = '  ' },
        sql = { tab_width = 4, indent = '    ', comment = '--' },
        mk = { tab_width = 4, indent = '\t', comment = '#' },
        just = { tab_width = 4, indent = '    ', comment = '#' },
        Makefile = { tab_width = 4, indent = '\t', comment = '#' },
        makefile = { tab_width = 4, indent = '\t', comment = '#' },
        justfile = { tab_width = 4, indent = '    ', comment = '#' },
        Justfile = { tab_width = 4, indent = '    ', comment = '#' },
        Dockerfile = { tab_width = 2, indent = '  ', comment = '#' },
        ['Cargo.lock'] = { tab_width = 2, indent = '  ', comment = '#' },
    }

    -- The defaults for `path`, by its name first and then its extension, or nil.
    function languages.of(path)
        local base = path and path:match('[^/]+$') or ''
        return languages.defaults[base] or languages.defaults[base:match('%.([^.]+)$') or '']
    end
end

-- What part of a buffer is on screen, with soft wrap. A line breaks into rows, a row is
-- { from, to, x }: the columns of the line it shows and the cell where it starts. The first row on
-- screen is (n, k), the line and its row from 1; the line is a mark at its start, so the view stays
-- on its text when lines come or go above it, and text typed right there stays below, like Helix's
-- Assoc::Before.
--
-- `size` is a { width, height } table the config keeps up to date; views of one window share it.
-- `wrap(buf, n, width, tab_width)` breaks a line into rows.
local View = {}
do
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
end

-- Pairs and text objects, by position. They walk the buffer from the cursor and stop at what they
-- find, so they cost the distance to it and never the size of the file. Each answers bytes, or nil
-- when there is nothing there.
local TextObject = {}
do
    -- Brackets that nest, Helix's BRACKETS (helix-core/src/match_brackets.rs); `matching` and
    -- `surrounding` read them, and a config may change them.
    TextObject.pairs = {
        ['('] = ')',
        ['['] = ']',
        ['{'] = '}',
        ['<'] = '>',
        ['‘'] = '’',
        ['“'] = '”',
        ['«'] = '»',
        ['「'] = '」',
        ['（'] = '）',
    }
    -- The chars besides letters and digits that `word` takes as part of a word.
    TextObject.word_chars = '_'
    -- Helix's PAIRS: the brackets and the quotes, which don't nest.
    TextObject.closest_pairs = { ['"'] = '"', ["'"] = "'", ['`'] = '`' }
    for opener, closer in pairs(TextObject.pairs) do
        TextObject.closest_pairs[opener] = closer
    end

    function TextObject.matching(buf, pos)
        local ch = buf:char(pos)
        local closer = TextObject.pairs[ch]
        local opener
        for o, c in pairs(TextObject.pairs) do
            if c == ch then opener = o end
        end
        if not closer and not opener then return nil end
        local depth, at = 0, pos
        if closer then
            while at < buf:len() do
                local c = buf:char(at)
                if c == ch then
                    depth = depth + 1
                elseif c == closer then
                    depth = depth - 1
                end
                if depth == 0 then return at end
                at = buf:right(at)
            end
        else
            while true do
                local c = buf:char(at)
                if c == ch then
                    depth = depth + 1
                elseif c == opener then
                    depth = depth - 1
                end
                if depth == 0 then return at end
                if at == 0 then return nil end
                at = buf:left(at)
            end
        end
    end

    -- The first `ch` from `at` up to `stop`, or nil.
    local function find_ahead(buf, ch, at, stop)
        while at < stop do
            if buf:char(at) == ch then return at end
            at = buf:right(at)
        end
    end

    -- The pair of `opener` and `closer` around `pos`, as the byte of each. A quote pairs with
    -- another on the same line.
    function TextObject.surrounding(buf, pos, opener, closer, skip)
        skip = skip or 0
        if opener == closer then
            local bol, eol = buf:line_start_of(pos), buf:line_end_of(pos)
            if eol == bol then return nil end
            local left
            local at = math.min(pos, buf:left(eol))
            while true do
                if buf:char(at) == opener then
                    left = at
                    break
                end
                if at <= bol then break end
                at = buf:left(at)
            end
            if not left then return nil end
            local right = find_ahead(buf, opener, math.max(buf:right(left), pos), eol)
            if right then return left, right end
            if buf:char(pos) == opener then
                right = find_ahead(buf, opener, buf:right(pos), eol)
                if right then return pos, right end
            end
            return nil
        end
        local depth, left, at = 0, nil, pos
        while true do
            local c = buf:char(at)
            if c == closer and at ~= pos then
                depth = depth + 1
            elseif c == opener then
                if depth == 0 then
                    if skip == 0 then
                        left = at
                        break
                    end
                    skip = skip - 1
                else
                    depth = depth - 1
                end
            end
            if at == 0 then break end
            at = buf:left(at)
        end
        if not left then return nil end
        local right = TextObject.matching(buf, left)
        if right then return left, right end
    end

    -- The nearest pair around `pos`, of brackets or quotes.
    function TextObject.closest(buf, pos)
        local best
        for opener, closer in pairs(TextObject.closest_pairs) do
            local l, r = TextObject.surrounding(buf, pos, opener, closer)
            if l and (not best or l > best[1]) then best = { l, r } end
        end
        if best then return best[1], best[2] end
    end

    -- The pair a char belongs to; any other char pairs with itself, like a quote.
    function TextObject.pair_of(ch)
        if TextObject.pairs[ch] then return ch, TextObject.pairs[ch] end
        for opener, closer in pairs(TextObject.pairs) do
            if closer == ch then return opener, closer end
        end
        return ch, ch
    end

    local function is_space(class) return class == 'whitespace' or class == 'eol' end

    local function line_start(buf, n)
        if n >= buf:line_count() then return buf:len() end
        return buf:bol(n)
    end

    -- The last line, skipping the empty one after a final line break.
    local function last_line(buf)
        local n = buf:line_count() - 1
        if n > 0 and buf:line(n) == '' then return n - 1 end
        return n
    end

    -- A run of one class of chars around `pos`; `big` joins word and punctuation, as Helix's `W`
    -- does. Around it, the blanks after it, or the ones before when there are none after.
    function TextObject.word(buf, pos, big, inside)
        local class = buf:char_class(pos, TextObject.word_chars)
        if class == 'eol' then return nil end
        local function same(at)
            local k = buf:char_class(at, TextObject.word_chars)
            if big then return is_space(k) == is_space(class) end
            return k == class
        end
        local s, e = pos, buf:right(pos)
        while s > 0 and same(buf:left(s)) do
            s = buf:left(s)
        end
        while e < buf:len() and same(e) do
            e = buf:right(e)
        end
        if not inside then
            local e2 = e
            while e2 < buf:len() and buf:char_class(e2) == 'whitespace' do
                e2 = buf:right(e2)
            end
            if e2 > e then
                e = e2
            else
                while s > 0 and buf:char_class(buf:left(s)) == 'whitespace' do
                    s = buf:left(s)
                end
            end
        end
        return s, e
    end

    -- The lines around `pos` that are all blank or all not; around it, the blank lines after.
    function TextObject.paragraph(buf, pos, inside)
        local n = buf:line_at(pos)
        local blank = buf:line(n):match('^%s*$') ~= nil
        local first, last = n, n
        local function same(m) return (buf:line(m):match('^%s*$') ~= nil) == blank end
        while first > 0 and same(first - 1) do
            first = first - 1
        end
        while last < last_line(buf) and same(last + 1) do
            last = last + 1
        end
        if not inside then
            while last < last_line(buf) and buf:line(last + 1):match('^%s*$') do
                last = last + 1
            end
        end
        return buf:bol(first), line_start(buf, last + 1)
    end

    -- The object `kind` names around `pos`: `w` and `W` words, `p` a paragraph, `m` the closest
    -- pair, or the pair of that char. Inside a pair leaves its two chars out.
    function TextObject.select(buf, pos, kind, inside)
        if kind == 'w' or kind == 'W' then return TextObject.word(buf, pos, kind == 'W', inside) end
        if kind == 'p' then return TextObject.paragraph(buf, pos, inside) end
        local l, r
        if kind == 'm' then
            l, r = TextObject.closest(buf, pos)
        else
            local opener, closer = TextObject.pair_of(kind)
            l, r = TextObject.surrounding(buf, pos, opener, closer)
        end
        if not l then return nil end
        -- A step of a char, not a byte: « and 「 take more than one.
        if inside then return buf:right(l), r end
        return l, buf:right(r)
    end
end

-- The file a buffer came from: its path, its stamp when it was last read or written (false for a
-- file that isn't there yet), and the buffer's version then. With these the four states of the
-- book's Files chapter fall out: modified is the version moving, and a change on disk is the stamp.
-- Opening, saving and reloading never copy the text into Lua.
local File = {}
do
    File.__index = File

    -- A file that isn't there opens empty, or with `opts.empty`, and saving it expects it still
    -- isn't.
    function File.open(path, opts)
        local buf, stamp = coroutine.yield({ 'read', path, buffer = true })
        if not buf then
            if stamp ~= 'missing' then return nil, stamp end
            buf, stamp = gauchito.buf.new(opts and opts.empty), false
        end
        return setmetatable({ path = path, buf = buf, stamp = stamp, saved = buf.version }, File)
    end

    -- A buffer with no file yet; it gets one on its first save with a path.
    function File.new(buf) return setmetatable({ buf = buf, stamp = false, saved = buf.version }, File) end

    function File:modified() return self.buf.version ~= self.saved end

    -- Writes the buffer to its path, or to `opts.path`, which becomes its path. It is refused with
    -- `changed on disk` when someone else wrote the file since, unless `opts.force`, which also
    -- makes the missing folders.
    function File:save(opts)
        opts = opts or {}
        local path = opts.path or self.path
        if not path then return nil, 'no path' end
        local version = self.buf.version
        local request = { 'write', path, self.buf, force = opts.force, parents = opts.force }
        if not opts.force then request.expected = path == self.path and self.stamp or false end
        local stamp, err = coroutine.yield(request)
        if not stamp then return nil, err end
        self.path, self.stamp, self.saved = path, stamp, version
        return true
    end

    -- Takes in what is on disk through the edits that differ, so positions on text that didn't
    -- change stay on it.
    function File:reload()
        local new, stamp = coroutine.yield({ 'read', self.path, buffer = true })
        if not new then return nil, stamp end
        self.buf:replace(new)
        self.stamp, self.saved = stamp, self.buf.version
        return true
    end
end

-- Helix's char_is_word: letters, digits and `_`.
local WORD = '_'

local splice = gauchito.splice.new

local SCROLLOFF = 5
local SCROLL_LINES = 3
local WRAP = '↪ '
local INDENT_GUIDE_SKIP = 1
local INSERT_CURSOR = 'bar'

local AUTO_PAIRS = { ['('] = ')', ['['] = ']', ['{'] = '}', ["'"] = "'", ['"'] = '"', ['`'] = '`' }
local MODES = { normal = 'NOR', insert = 'INS', select = 'SEL' }

-- `made` numbers documents as Helix's DocumentId does, and `focused` orders them by last focus.
local docs, made, focused = {}, 0, 0
local doc
local mode = 'normal'
local registers = {}
-- `replaying` holds the registers being replayed, as Helix's macro_replaying does, so a macro that
-- replays itself is refused instead of queueing its keys forever.
local macros, replaying = {}, {}
local status
local queue = {}
local recording
local last_insert, capture
local cwd, cwd_name = '.', '.'
-- Helix's JumpList (helix-view/src/view.rs): `current` counts the jumps before where you stand, so
-- it equals #list at the head. 30 is JUMP_LIST_CAPACITY.
local jumplist = { list = {}, current = 0, capacity = 30 }
-- Jumps are marks, so they stay on their text through any edit.
local JUMPS = gauchito.ns()
local histories = {}
local screen = { width = 80, height = 22 }
-- Where the text starts on screen, past the gutter, for the mouse.
local text_left = 0
local quit = false
local pending, prompting, picking, labels
local goals, previous_goals
local last_motion, last_picker
local modifications = 0

local function notify(text) status = { text = text } end
local function fail(text) status = { text = text, error = true } end

---------------------------------------------------------------------------------------------------
-- Ranges, the Helix way: at least one grapheme wide, and the cursor is the grapheme before `head`
-- when the range faces forward.

local function range(anchor, head) return { anchor = anchor, head = head } end
local function from(r) return math.min(r.anchor, r.head) end
local function to(r) return math.max(r.anchor, r.head) end

local function cursor(buf, r)
    if r.head > r.anchor then return buf:left(r.head) end
    return r.head
end

local function put_cursor(buf, r, pos, extend)
    if not extend then return range(pos, pos) end
    local anchor = r.anchor
    if r.head >= r.anchor and pos < r.anchor then
        anchor = buf:right(r.anchor)
    elseif r.head < r.anchor and pos >= r.anchor then
        anchor = buf:left(r.anchor)
    end
    if anchor <= pos then return range(anchor, buf:right(pos)) end
    return range(anchor, pos)
end

local function ranges() return doc.sel.ranges, doc.sel.primary end

local function set(rs, primary)
    local buf = doc.buf
    for i, r in ipairs(rs) do
        if r.anchor == r.head and r.head < buf:len() then rs[i] = range(r.head, buf:right(r.head)) end
    end
    doc.sel:set(rs, primary)
end

local function settle() set(ranges()) end

local function each(f)
    local rs, primary = ranges()
    for i, r in ipairs(rs) do
        rs[i] = f(r, i) or r
    end
    set(rs, primary)
end

local function fragment(r) return doc.buf:slice(from(r), to(r)) end

local function fragments()
    local values = {}
    for i, r in ipairs(doc.sel.ranges) do
        values[i] = fragment(r)
    end
    return values
end

local function line_start(buf, n)
    if n >= buf:line_count() then return buf:len() end
    return buf:bol(n)
end

-- The lines a range touches, Helix's `line_range`.
local function lines_of(buf, r)
    local last = r.anchor == r.head and to(r) or math.max(buf:left(to(r)), from(r))
    return buf:line_at(from(r)), buf:line_at(last)
end

-- The last line, skipping the empty one after a final line break.
local function last_line(buf)
    local n = buf:line_count() - 1
    if n > 0 and buf:line(n) == '' then return n - 1 end
    return n
end

local function graphemes(buf, p, q)
    local n = 0
    while p < q do
        p = buf:right(p)
        n = n + 1
    end
    return n
end

---------------------------------------------------------------------------------------------------
-- Edits and their history. Every change goes through `edit`, which remembers how to undo it; an
-- undo step is everything one command did, or one stay in insert mode.

local function edit(changes, nobody)
    if #changes == 0 then return {} end
    local spans = doc.history:edit(changes, not nobody and doc.sel or nil)
    modifications = modifications + 1
    doc.modification = modifications
    return spans
end

local function commit() doc.history:commit() end

local function walk_history(steps, step, edge)
    for _ = 1, steps do
        local rs, primary = step(doc.history)
        if not rs then return notify(edge) end
        set(rs, primary)
    end
end

local function undo(steps) walk_history(steps, History.undo, 'Already at oldest change') end
local function redo(steps) walk_history(steps, History.redo, 'Already at newest change') end
-- One jump of `n` nodes, as :earlier and :later make; `count` of them, one node each, as A-u does.
local function jump_history(step, n, edge, count)
    walk_history(count or 1, function(h) return step(h, n) end, edge)
end

-- Replaces every range with what `f` returns for it, and selects what went in.
local function replace_each(f)
    local rs, primary = ranges()
    local changes = {}
    for i, r in ipairs(rs) do
        local text = f(r, i)
        changes[i] = { from(r), to(r), text or fragment(r) }
    end
    local spans = edit(changes)
    for i, s in ipairs(spans) do
        if rs[i].head >= rs[i].anchor then
            rs[i] = range(s[1], s[2])
        else
            rs[i] = range(s[2], s[1])
        end
    end
    set(rs, primary)
end

---------------------------------------------------------------------------------------------------
-- Documents

-- The indentation for a new line under `line`, Helix's indent_level_for_line in the unit.
local function indent_like(d, line)
    local lead = line:match('^[ \t]*')
    local cols = 0
    for i = 1, #lead do
        if lead:sub(i, i) == ' ' then
            cols = cols + 1
        else
            cols = cols + d.tw - cols % d.tw
        end
    end
    local unit = d.unit == '\t' and d.tw or #d.unit
    return d.unit:rep(cols // unit)
end

local function settings(path, buf)
    local language = languages.of(path)
    local tw = language and language.tab_width or 4
    local unit = language and language.indent or '\t'
    local ec = path and coroutine.yield({ 'editorconfig', path }) or {}
    tw = tonumber(ec.tab_width) or tw
    local guess = buf:indent()
    if ec.indent_style == 'tab' then
        unit = '\t'
    elseif ec.indent_style == 'space' then
        unit = string.rep(' ', tonumber(ec.indent_size) or tw)
    elseif guess then
        unit = guess.style == 'tabs' and '\t' or string.rep(' ', guess.size)
    end
    return tw, unit, language and language.comment
end

local function relative(path)
    if path:sub(1, #cwd + 1) == cwd .. '/' then return path:sub(#cwd + 2) end
    return path
end

local function branch(path)
    local dir = path and path:match('^(.*)/[^/]*$') or '.'
    local out = coroutine.yield({ 'run', 'git', 'rev-parse', '--abbrev-ref', 'HEAD', cwd = dir })
    if out and out.code == 0 then return (out.stdout:gsub('%s+$', '')) end
end

local function new_doc(file)
    local buf, path = file.buf, file.path
    local d = {
        file = file,
        buf = buf,
        sel = gauchito.selection.new(buf),
        name = path and relative(path) or '[scratch]',
    }
    d.history = History.new(d.buf, d.sel)
    d.tw, d.unit, d.comment = settings(path, buf)
    d.view = View.new(buf, { size = screen, tab_width = d.tw })
    d.newline = buf:line_ending() == 'crlf' and '\r\n' or '\n'
    d.branch = branch(path)
    made, focused = made + 1, focused + 1
    d.id, d.focused = made, focused
    table.insert(docs, d)
    return d
end

local function focus(d)
    if doc and doc ~= d then
        commit()
        doc.accessed = true
        for _, other in ipairs(docs) do
            other.previous = nil
        end
        doc.previous = true
    end
    doc = d
    focused = focused + 1
    d.focused = focused
    set(ranges())
end

local function open(path)
    path = relative(path)
    for _, d in ipairs(docs) do
        if d.file.path == path then return d end
    end
    local file, err = File.open(path, { empty = '\n' })
    if not file then
        if err == 'not utf-8' then err = path .. ': ' .. err end
        return nil, err
    end
    return new_doc(file)
end

local function modified(d) return d.history:modified() end

local function unsaved()
    local names = {}
    for _, d in ipairs(docs) do
        if modified(d) then table.insert(names, '"' .. d.name .. '"') end
    end
    return names
end

local function close(d)
    for i, other in ipairs(docs) do
        if other == d then table.remove(docs, i) end
    end
    jumplist.forget(d)
    if #docs == 0 then new_doc(File.new(gauchito.buf.new('\n'))) end
    if doc == d then
        doc = nil
        focus(docs[#docs])
    end
end

-- Helix trims on write when trim-trailing-whitespace and trim-final-newlines are on.
local function trim(d)
    local buf, changes = d.buf, {}
    for _, span in ipairs(coroutine.yield({ 'search', buf, '(?mR)[ \t]+$' })) do
        table.insert(changes, { span.from, span.to, '' })
    end
    local len, start = buf:len(), buf:len()
    while start > 0 and buf:char(buf:left(start)):match('[\r\n]') do
        start = buf:left(start)
    end
    if len - start > #d.newline then
        local cut = start + #d.newline
        local last = changes[#changes]
        if not (last and last[2] > cut) then table.insert(changes, { cut, len, '' }) end
    end
    edit(changes)
end

local function write(d, path, force)
    path = path and relative(path) or d.file.path
    if not path then return nil, 'cannot write a buffer without a filename' end
    local was = doc
    doc = d
    trim(d)
    commit()
    doc = was
    local buf = d.buf
    local renamed = path ~= d.file.path
    local ok, err = d.file:save({ path = path, force = force })
    if not ok then
        if err == 'changed on disk' then err = 'file modified by an external process, use :w! to overwrite' end
        return nil, err
    end
    if renamed then
        d.name = path
        d.tw, d.unit, d.comment = settings(path, buf)
        d.view.tab_width = d.tw
    end
    d.history:mark_saved()
    local size, unit = buf:len(), 1
    local units = { 'B', 'KiB', 'MiB', 'GiB' }
    while unit < #units and size >= 1024 do
        size, unit = size / 1024, unit + 1
    end
    local shown = unit == 1 and tostring(size) or string.format('%.1f', size)
    return string.format("'%s' written, %dL %s%s", d.name, buf:line_count(), shown, units[unit])
end

-- A reload that changes the text is a step of its own, as Document::reload appends it to the
-- history, and what it reads is what is on disk.
local function reload(d)
    if not d.file.path then return nil, 'cannot reload scratch buffer' end
    d.history:commit()
    local version, ranges, primary = d.buf.version, d.sel.ranges, d.sel.primary
    local ok, err = d.file:reload()
    if not ok then return nil, err end
    if d.buf.version ~= version then d.history:take(d.buf.version, ranges, primary) end
    d.history:mark_saved()
    return true
end

---------------------------------------------------------------------------------------------------
-- Registers

local function read_register(name)
    if name == '+' or name == '*' then
        return { gauchito.clipboard.get() }
    elseif name == '%' then
        return { doc.name }
    elseif name == '.' then
        return fragments()
    elseif name == '#' then
        local values = {}
        for i in ipairs(doc.sel.ranges) do
            values[i] = tostring(i)
        end
        return values
    elseif name == '_' then
        return {}
    end
    return registers[name] or {}
end

local function write_register(name, values)
    if name == '_' then return end
    if name == '+' or name == '*' then
        gauchito.clipboard.set(table.concat(values, doc.newline))
        return
    end
    registers[name] = values
end

---------------------------------------------------------------------------------------------------
-- Searching

local function escape(text) return (text:gsub('[%^%$%(%)%.%[%]%*%+%-%?\\|{}]', '\\%0')) end

-- Matches of `regex` from `from` to `to`, the whole text by default, with Helix's smart case and
-- `^` and `$` at every line, and the regex's error when it doesn't parse.
local function matches(regex, from_pos, to_pos)
    if regex == '' then return {} end
    regex = (regex:find('%u') and '(?m)' or '(?mi)') .. regex
    local spans, err = coroutine.yield({ 'search', doc.buf, regex, from_pos, to_pos })
    return spans or {}, err
end

local function search_from(regex, start, backward)
    local all = matches(regex)
    if #all == 0 then return nil end
    if backward then
        for i = #all, 1, -1 do
            if all[i].from < start then return all[i] end
        end
        notify('Wrapped around document')
        return all[#all]
    end
    for _, m in ipairs(all) do
        if m.from >= start then return m end
    end
    notify('Wrapped around document')
    return all[1]
end

-- A mark keeps from and to; `data` says the range faced backward.
function jumplist.ranges(j)
    local rs = {}
    for i, m in ipairs(j.doc.buf:marks(JUMPS, j.ids)) do
        rs[i] = m.data and range(m.to, m.from) or range(m.from, m.to)
    end
    return rs
end

function jumplist.here(j)
    if j.doc ~= doc or j.primary ~= doc.sel.primary then return false end
    local rs, now = jumplist.ranges(j), doc.sel.ranges
    if #rs ~= #now then return false end
    for i, r in ipairs(rs) do
        if r.anchor ~= now[i].anchor or r.head ~= now[i].head then return false end
    end
    return true
end

-- Where you stand goes on the list, after cutting what was ahead, unless it is the last jump
-- already. Answers how many old jumps fell off the front.
function jumplist.push()
    local list = jumplist.list
    for i = #list, jumplist.current + 1, -1 do
        list[i].doc.buf:unmark(JUMPS, list[i].ids)
        list[i] = nil
    end
    if list[#list] and jumplist.here(list[#list]) then return 0 end
    local fell = 0
    while #list >= jumplist.capacity do
        local old = table.remove(list, 1)
        old.doc.buf:unmark(JUMPS, old.ids)
        fell = fell + 1
    end
    local marks = {}
    for i, r in ipairs(doc.sel.ranges) do
        marks[i] = { from = from(r), to = to(r), data = r.anchor > r.head }
    end
    table.insert(list, { doc = doc, ids = doc.buf:mark(JUMPS, marks), primary = doc.sel.primary })
    jumplist.current = #list
    return fell
end

function jumplist.forget(d)
    for i = #jumplist.list, 1, -1 do
        if jumplist.list[i].doc == d then
            table.remove(jumplist.list, i)
            if i <= jumplist.current then jumplist.current = jumplist.current - 1 end
        end
    end
end

-- JumpList::backward and ::forward. Going back from the head saves where you are first, and a jump to
-- where you already stand skips one more.
function jumplist.step(dir, count)
    local list = jumplist.list
    if dir > 0 then
        if jumplist.current + count >= #list then return end
        jumplist.current = jumplist.current + count
        return list[jumplist.current + 1]
    end
    if jumplist.current < count then return end
    local target = jumplist.current - count
    if jumplist.current == #list then target = math.max(target - jumplist.push(), 0) end
    jumplist.current = target
    if not list[target + 1] then return end
    if jumplist.here(list[target + 1]) then
        if target == 0 then return end
        jumplist.current = target - 1
    end
    return list[jumplist.current + 1]
end

local function select_search(regex, backward, extend)
    local buf = doc.buf
    local rs, primary = ranges()
    local r = rs[primary]
    local start = backward and from(r) or buf:right(cursor(buf, r))
    local m = search_from(regex, start, backward)
    if not m then return end
    local found = range(m.from, m.to)
    if extend then
        table.insert(rs, found)
        set(rs, #rs)
    else
        rs[primary] = found
        set(rs, primary)
    end
end

---------------------------------------------------------------------------------------------------
local function margin() return math.min(SCROLLOFF, math.floor((screen.height - 1) / 2)) end

local function primary_cursor() return cursor(doc.buf, doc.sel.ranges[doc.sel.primary]) end
local function align(where) doc.view:align(primary_cursor(), where, margin()) end
local function follow_cursor() doc.view:follow(primary_cursor(), margin()) end

---------------------------------------------------------------------------------------------------
-- Drawing

local width = gauchito.width
local pad = ui.pad

local SELECTED = { reverse = true }

-- What a small terminal pushes off the top or the left isn't drawn.
local function put(f, x, y, text, marked)
    if x < 0 or y < 0 then return end
    f:text(x, y, text, marked and SELECTED or nil)
end

-- Bottom right, above the statusline when it fits, like helix-term/src/ui/info.rs.
local function infobox(f, title, items, text_width)
    local kw, tw = 0, 0
    for _, item in ipairs(items) do
        kw = math.max(kw, width(item[1]))
        tw = math.max(tw, width(item[2]))
    end
    local w = math.min((text_width or kw + 2 + tw) + 4, f.w)
    local y = math.max(f.h - #items - 4, 0)
    local inner = ui.box(f:region(f.w - w, y, w, math.min(#items + 2, f.h - y)), title)
    for i = 1, inner.h do
        inner:text(1, i - 1, pad(items[i][1], kw) .. '  ' .. items[i][2])
    end
end

local function cursor_shape() return mode == 'insert' and INSERT_CURSOR or 'block' end

-- Completion as blink.cmp was set up in the old ~/.config/nvim: the words of every open buffer and
-- the paths of a folder, in a rounded menu under the cursor with each item's kind.
local completion = { open = false, items = {}, hits = {}, choice = 1, offset = 0 }

do
    -- blink.cmp's default kind_icons.
    local ICONS = { Text = '󰉿', File = '󰈔', Folder = '󰉋' }
    -- blink.cmp's menu.max_height.
    local MAX_HEIGHT = 10

    local function draw_item(r, item, hit, chosen, label_width)
        local style = chosen and SELECTED or nil
        r:text(0, 0, string.rep(' ', r.w), style)
        r:text(1, 0, item.label, style)
        for _, p in ipairs(hit.positions) do
            local x = 1 + width(item.label:sub(1, p))
            r:text(x, 0, item.label:match(utf8.charpattern, p + 1), { bold = true })
        end
        r:text(2 + label_width, 0, ICONS[item.kind] .. ' ' .. item.kind, style)
    end

    -- The menu with its left edge on the cursor, as blink's align_to = 'cursor'.
    function completion.draw(f, cx, cy)
        local hits = completion.hits
        if not completion.open then return end

        local label_width, kind_width = 0, 0
        for _, hit in ipairs(hits) do
            local item = completion.items[hit.index]
            label_width = math.max(label_width, width(item.label))
            kind_width = math.max(kind_width, width(ICONS[item.kind] .. ' ' .. item.kind))
        end

        local inner = 1 + label_width + 1 + kind_width + 1
        local h = math.min(#hits, MAX_HEIGHT)
        local menu = ui.box(ui.popup(f, cx - 1, cy, inner + 2, h + 2))

        completion.offset = ui.list(menu, #hits, completion.choice, completion.offset, function(r, i, chosen)
            draw_item(r, completion.items[hits[i].index], hits[i], chosen, label_width)
        end)
    end
end

-- What a range paints: a cursor on a line break covers it, so `f:line` paints the cell after the
-- line. Any shape but a block is the terminal's cursor, so Helix leaves the primary's cell out, like
-- `render_selection` in helix-term/src/ui/editor.rs.
local function painted(buf, r, primary, eol)
    if primary and cursor_shape() ~= 'block' then
        if r.head > r.anchor then return r.anchor, buf:left(r.head) end
        if buf:right(r.head) == r.anchor then return r.head, r.head end
        return r.head, r.anchor
    end
    if r.anchor == eol and r.head == eol then return eol, eol + 1 end
    return from(r), to(r)
end

local function spans_on(buf, rs, primary, bol, eol)
    local spans = {}
    for i, r in ipairs(rs) do
        local s, e = painted(buf, r, i == primary, eol)
        if e > bol and s <= eol and s < e then
            table.insert(spans, { from = math.max(s, bol), to = e, style = SELECTED })
        end
    end
    return spans
end

-- Helix doesn't count the empty line after a final line break.
local function digits(buf)
    local count = buf:line_count()
    if buf:bol(count - 1) == buf:len() then count = count - 1 end
    return math.max(#tostring(count), 1)
end

local function draw_text(f, d, gutter, primary_cursor)
    local buf = d.buf
    local numbers = digits(buf)
    local rs = d.sel.ranges
    local current = buf:line_at(primary_cursor)
    local unit = d.unit == '\t' and d.tw or #d.unit
    local function number(g, n, k)
        if k > 1 then return end
        local label
        if buf:bol(n) == buf:len() then
            label = '~'
        elseif mode ~= 'insert' and n ~= current then
            label = tostring(math.abs(n - current))
        else
            label = tostring(n + 1)
        end
        g:text(2 + numbers - #label, 0, label)
    end
    local function decorate(text, n, k, row, y)
        local rows = d.view:rows(n)
        if k > 1 then text:text(row.x - 2, y, WRAP) end
        if k == 1 then
            local bol = buf:bol(n)
            if buf:first_non_ws(bol) < buf:eol(n) then
                for col = unit * INDENT_GUIDE_SKIP, buf:col_of(buf:first_non_ws(bol), d.tw) - 1, unit do
                    text:text(col, y, '│')
                end
            end
        end
        local w = k == #rows and text.w - row.x or row.to - row.from
        for _, label in ipairs(labels or {}) do
            if buf:line_at(label.pos) == n then
                local col = buf:col_of(label.pos, d.tw)
                if col >= row.from and col < row.from + w then
                    text:text(row.x + col - row.from, y, label.text:sub(#label.typed + 1))
                end
            end
        end
    end
    return ui.pane(f, d.view, {
        gutter = gutter,
        at = primary_cursor,
        spans = function(n) return spans_on(buf, rs, d.sel.primary, buf:bol(n), buf:eol(n)) end,
        number = number,
        decorate = decorate,
    })
end

local function statusline(f, d, primary_cursor)
    local buf = d.buf
    local line = buf:line_at(primary_cursor)
    local col = graphemes(buf, buf:bol(line), primary_cursor) + 1
    local left = ' '
        .. MODES[mode]
        .. '  '
        .. cwd_name
        .. ' '
        .. d.name
        .. ' '
        .. (d.branch or '')
        .. ' '
        .. (modified(d) and '[+]' or '   ')
    local right = string.format(' %d%% %d:%d ', (line + 1) * 100 // buf:line_count(), line + 1, col)
    ui.bar(f, f.h - 2, left, right)
end

local function draw_preview(f, shown)
    if shown.buf then
        local pb = shown.buf
        local view = View.new(pb, { size = { width = f.w - 2, height = f.h }, tab_width = shown.tw or 4 })
        -- Helix's render_preview: the line in the middle of the panel, highlighted across it.
        if shown.line then view:set_top(view:step(shown.line, 1, -(f.h // 2))) end
        ui.pane(f:region(1, 0, f.w - 2, f.h), view, {
            decorate = function(text, n, k, row, y)
                if k > 1 then text:text(row.x - 2, y, WRAP) end
                if n == shown.line then text:region(0, y, text.w, 1):style(SELECTED) end
            end,
        })
    elseif shown.text then
        f:text(1, 0, shown.text)
    end
end

local function draw_picker(f)
    local p = picking
    local h = f.h - 2
    local preview = f.w >= 72 and p.preview
    local lw = preview and f.w // 2 or f.w
    local cx, cy = p:draw(ui.box(f:region(0, 0, lw, h)), SELECTED)
    if preview then
        local item = p.matches[p.cursor]
        local shown = item and preview(item)
        local pinner = ui.box(f:region(lw, 0, f.w - lw, h))
        if shown then draw_preview(pinner, shown) end
    end
    return cx + 1, cy + 1
end

local function draw_prompt(f)
    local p = prompting
    local list = p.completions or {}
    local y = f.h - 1
    -- Columns at least 30 wide and a doc box 90 wide, like helix-term/src/ui/prompt.rs.
    if #list > 0 then
        local widest = 30
        for _, item in ipairs(list) do
            widest = math.max(widest, width(item))
        end
        local cols = math.max(f.w // widest, 1)
        local cw = (f.w - cols) // cols
        local lines = math.min(math.ceil(#list / cols), 10, f.h - 1)
        f:region(0, y - lines, f.w, lines):clear()
        for i, item in ipairs(list) do
            local col, row = (i - 1) // lines, (i - 1) % lines
            if col >= cols then break end
            put(f, col * (cw + 1), y - lines + row, item, i == p.choice)
        end
        y = y - lines
    end
    if p.doc and #p.doc > 0 and y - #p.doc - 2 >= 0 then
        local inner = ui.box(f:region(0, y - #p.doc - 2, math.min(90, f.w), #p.doc + 2))
        for i, line in ipairs(p.doc) do
            inner:text(1, i - 1, line)
        end
    end
    local cx = p:draw(f:region(0, f.h - 1, f.w, 1))
    return cx, f.h - 1
end

local function render()
    local f = gauchito.frame()
    local d = doc
    local gutter = 3 + digits(d.buf)
    text_left = gutter
    screen.width, screen.height = math.max(f.w - gutter, 1), math.max(f.h - 2, 1)
    follow_cursor()
    local primary = cursor(d.buf, d.sel.ranges[d.sel.primary])
    local cx, cy
    if not picking then
        cx, cy = draw_text(f:region(0, 0, f.w, screen.height), d, gutter, primary)
    end
    statusline(f, d, primary)
    if mode == 'insert' and cx then completion.draw(f, cx, cy) end
    if status then put(f, 0, f.h - 1, status.text) end
    if recording then put(f, f.w - 3, f.h - 1, '[' .. recording.register .. ']') end
    if pending then
        if pending.info then infobox(f, pending.info.title, pending.info.items, pending.info.width) end
        put(f, f.w - 15, f.h - 1, pending.keys)
    end
    local shape = cursor_shape()
    if picking then
        cx, cy = draw_picker(f)
        shape = 'bar'
    end
    if prompting then
        cx, cy = draw_prompt(f)
        shape = 'bar'
    end
    if cx then f:cursor(cx, cy, shape) end
    f:draw()
end

---------------------------------------------------------------------------------------------------
-- Input

local function shown(name)
    if #name > 1 then return '<' .. name .. '>' end
    return name
end

-- The mouse acts only while the main loop waits, never in the middle of a command that reads keys.
local on_mouse, idle

local function next_key()
    while #queue > 0 do
        local key = table.remove(queue, 1)
        if key.kind ~= 'replayed' then return key end
        replaying[key.register] = nil
    end
    if quit then return { kind = 'key', code = 'esc', ctrl = false, alt = false, shift = false } end
    render()
    while true do
        local event = coroutine.yield({ 'input' })
        if event.kind == 'key' then
            if recording then table.insert(recording.keys, event) end
            return event
        elseif event.kind == 'signal' then
            quit = true
            return { kind = 'key', code = 'esc', ctrl = false, alt = false, shift = false }
        elseif event.kind == 'error' then
            fail(event.message)
            render()
        elseif event.kind == 'resize' then
            render()
        elseif event.kind == 'mouse' and idle and event.action ~= 'move' then
            completion.close()
            on_mouse(event)
            if mode ~= 'insert' then commit() end
            render()
        end
    end
end

-- A char from the next key, as `f`, `t` and `r` take it.
local function next_char()
    local key = next_key()
    if key.code == 'enter' then return doc.newline end
    if key.code == 'tab' then return '\t' end
    if key.code == 'esc' then return nil end
    return key.ch
end

local function prompt(label, opts)
    opts = opts or {}
    histories[label] = histories[label] or {}
    local p = Prompt.new({
        label = label,
        text = opts.text,
        history = histories[label],
        complete = opts.complete,
        change = opts.change,
    })
    prompting = p
    while true do
        p.doc = opts.doc and opts.doc(p.text) or nil
        local done = p:feed(next_key())
        if done == 'cancel' or quit then
            prompting = nil
            if opts.cancel then opts.cancel() end
            return nil
        elseif done == 'accept' then
            prompting = nil
            return p.text
        end
    end
end

local function picker(opts)
    local p = Picker.new(opts)
    p.preview = opts.preview
    picking = p
    last_picker = opts
    while true do
        local key = next_key()
        local done, item = p:feed(key)
        if done == 'cancel' or quit then
            picking = nil
            return
        elseif done == 'accept' then
            picking = nil
            if item then opts.accept(item) end
            return
        end
    end
end

local previews = {}

local function file_preview(path, line)
    local cached = previews[path]
    if not cached then
        local buf, err = coroutine.yield({ 'read', path, buffer = true })
        if buf then
            cached = { buf = buf, tw = (settings(path, buf)) }
        else
            cached = { text = err == 'not utf-8' and '<Binary file>' or '<' .. err .. '>' }
        end
        previews[path] = cached
    end
    return { buf = cached.buf, tw = cached.tw, text = cached.text, line = line }
end

---------------------------------------------------------------------------------------------------
-- Word motions, ported from helix-core/src/movement.rs. Positions step by grapheme and the class
-- of a grapheme is the class of its first char.

local function is_space(class) return class == 'whitespace' or class == 'eol' end

local function reached(rule, long, a, b)
    if a == b then return false end
    if long and ((a == 'word' and b == 'punct') or (a == 'punct' and b == 'word')) then return false end
    if rule == 'start' then return b == 'eol' or not is_space(b) end
    return not is_space(a) or b == 'eol'
end

local function to_target(buf, forward, rule, long, anchor, head)
    local size = buf:len()
    local function ahead(pos)
        if forward then
            if pos >= size then return nil end
            return buf:char_class(pos, WORD)
        end
        if pos <= 0 then return nil end
        return buf:char_class(buf:left(pos), WORD)
    end
    local function advance(pos) return forward and buf:right(pos) or buf:left(pos) end
    local prev
    if forward then
        prev = head > 0 and buf:char_class(buf:left(head), WORD) or nil
    else
        prev = head < size and buf:char_class(head, WORD) or nil
    end
    while ahead(head) == 'eol' do
        prev = 'eol'
        head = advance(head)
    end
    if prev == 'eol' then anchor = head end
    local start = head
    while true do
        local nxt = ahead(head)
        if not nxt then break end
        if prev == nil or reached(rule, long, prev, nxt) then
            if head == start then
                anchor = head
            else
                break
            end
        end
        prev = nxt
        head = advance(head)
    end
    return anchor, head
end

local function word_move(buf, r, count, forward, rule, long)
    if (not forward and r.head == 0) or (forward and r.head == buf:len()) then return r end
    local a, h
    if forward then
        if r.anchor < r.head then
            a, h = buf:left(r.head), r.head
        else
            a, h = r.head, buf:right(r.head)
        end
    else
        if r.anchor < r.head then
            a, h = r.head, buf:left(r.head)
        else
            a, h = buf:right(r.head), r.head
        end
    end
    for _ = 1, count do
        local na, nh = to_target(buf, forward, rule, long, a, h)
        if na == a and nh == h then break end
        a, h = na, nh
    end
    return range(a, h)
end

---------------------------------------------------------------------------------------------------
-- Text objects

local function textobject(buf, r, kind, inside)
    local s, e = TextObject.select(buf, cursor(buf, r), kind, inside)
    if not s then return r end
    return range(s, e)
end

---------------------------------------------------------------------------------------------------
-- Commands. Each gets a context with the count and the register typed before it.

local commands = {}

local function command(name, doc_text, fn, opts)
    commands[name] = { name = name, doc = doc_text, fn = fn, vertical = opts and opts.vertical }
end

local function motion(name, doc_text, target)
    command(name, doc_text, function(cx)
        last_motion = name
        local buf = doc.buf
        each(function(r) return target(buf, r, cx) end)
    end)
end

local function both(name, extend_name, doc_text, extend_doc, pos)
    motion(name, doc_text, function(buf, r, cx) return put_cursor(buf, r, pos(buf, r, cx), false) end)
    motion(extend_name, extend_doc, function(buf, r, cx) return put_cursor(buf, r, pos(buf, r, cx), true) end)
end

both('move_char_left', 'extend_char_left', 'Move left', 'Extend left', function(buf, r, cx)
    local pos = cursor(buf, r)
    for _ = 1, cx.count do
        pos = buf:left(pos)
    end
    return pos
end)
both('move_char_right', 'extend_char_right', 'Move right', 'Extend right', function(buf, r, cx)
    local pos = cursor(buf, r)
    for _ = 1, cx.count do
        pos = buf:right(pos)
    end
    return pos
end)

local function vertical(name, doc_text, dir, extend, logical)
    command(name, doc_text, function(cx)
        local d, buf = doc, doc.buf
        local rs, primary = ranges()
        local kept = {}
        for i, r in ipairs(rs) do
            local c = cursor(buf, r)
            local pos
            if logical then
                local col = previous_goals and previous_goals[i] or buf:col_of(c, d.tw)
                kept[i] = col
                local n = math.max(math.min(buf:line_at(c) + dir * cx.count, buf:line_count() - 1), 0)
                pos = buf:byte_of(n, col, d.tw)
            else
                pos, kept[i] = d.view:move(c, dir * cx.count, previous_goals and previous_goals[i])
            end
            rs[i] = put_cursor(buf, r, pos, extend)
        end
        set(rs, primary)
        goals = kept
    end, { vertical = true })
end

vertical('move_visual_line_down', 'Move down', 1, false)
vertical('move_visual_line_up', 'Move up', -1, false)
vertical('extend_visual_line_down', 'Extend down', 1, true)
vertical('extend_visual_line_up', 'Extend up', -1, true)
vertical('move_line_down', 'Move down', 1, false, true)
vertical('move_line_up', 'Move up', -1, false, true)
vertical('extend_line_down', 'Extend down', 1, true, true)
vertical('extend_line_up', 'Extend up', -1, true, true)

local words = {
    { 'next_word_start', 'start of next word', true, 'start', false },
    { 'prev_word_start', 'start of previous word', false, 'end', false },
    { 'next_word_end', 'end of next word', true, 'end', false },
    { 'next_long_word_start', 'start of next long word', true, 'start', true },
    { 'prev_long_word_start', 'start of previous long word', false, 'end', true },
    { 'next_long_word_end', 'end of next long word', true, 'end', true },
}
for _, w in ipairs(words) do
    motion(
        'move_' .. w[1],
        'Move to ' .. w[2],
        function(buf, r, cx) return word_move(buf, r, cx.count, w[3], w[4], w[5]) end
    )
    motion('extend_' .. w[1], 'Extend to ' .. w[2], function(buf, r, cx)
        local moved = word_move(buf, r, cx.count, w[3], w[4], w[5])
        return put_cursor(buf, r, cursor(buf, moved), true)
    end)
end

local function find_char(name, doc_text, forward, till, extend)
    command(name, doc_text, function(cx)
        local ch = next_char()
        if not ch then return end
        local buf = doc.buf
        -- A char matches the grapheme it starts, like Helix; `\r\n` is a grapheme of its own.
        local function hit(at) return buf:char(at) == ch or buf:slice(at, buf:right(at)) == ch end
        local function run_find(c)
            last_motion = function() c(1) end
            each(function(r)
                local pos = cursor(buf, r)
                local found
                if forward then
                    local at = buf:right(pos)
                    if till then at = buf:right(at) end
                    for _ = 1, cx.count do
                        found = nil
                        while at < buf:len() do
                            if hit(at) then
                                found = at
                                break
                            end
                            at = buf:right(at)
                        end
                        if not found then break end
                        at = buf:right(found)
                    end
                    if not found then return r end
                    if till then found = buf:left(found) end
                else
                    local at = pos
                    if till then at = buf:left(at) end
                    for _ = 1, cx.count do
                        found = nil
                        while at > 0 do
                            at = buf:left(at)
                            if hit(at) then
                                found = at
                                break
                            end
                        end
                        if not found then break end
                    end
                    if not found then return r end
                    if till then found = buf:right(found) end
                end
                if extend then return put_cursor(buf, r, found, true) end
                return put_cursor(buf, range(pos, pos), found, true)
            end)
        end
        run_find(function() run_find() end)
    end)
end

find_char('find_till_char', 'Move till next occurrence of char', true, true, false)
find_char('find_next_char', 'Move to next occurrence of char', true, false, false)
find_char('till_prev_char', 'Move till previous occurrence of char', false, true, false)
find_char('find_prev_char', 'Move to previous occurrence of char', false, false, false)
find_char('extend_till_char', 'Extend till next occurrence of char', true, true, true)
find_char('extend_next_char', 'Extend to next occurrence of char', true, false, true)
find_char('extend_till_prev_char', 'Extend till previous occurrence of char', false, true, true)
find_char('extend_prev_char', 'Extend to previous occurrence of char', false, false, true)

command('repeat_last_motion', 'Repeat last motion', function(cx)
    if type(last_motion) == 'function' then
        last_motion()
    elseif last_motion then
        commands[last_motion].fn(cx)
    end
end)

both(
    'goto_line_start',
    'extend_to_line_start',
    'Goto line start',
    'Extend to line start',
    function(buf, r) return buf:line_start_of(cursor(buf, r)) end
)
both('goto_line_end', 'extend_to_line_end', 'Goto line end', 'Extend to line end', function(buf, r)
    local c = cursor(buf, r)
    return math.max(buf:left(buf:line_end_of(c)), buf:line_start_of(c))
end)
both(
    'goto_first_nonwhitespace',
    'extend_to_first_nonwhitespace',
    'Goto first non-blank in line',
    'Extend to first non-blank in line',
    function(buf, r)
        local c = cursor(buf, r)
        local first = buf:first_non_ws(c)
        if first == buf:line_end_of(c) then return c end
        return first
    end
)
both(
    'goto_line_end_newline',
    'extend_to_line_end_newline',
    'Goto newline at line end',
    'Extend to line end',
    function(buf, r) return buf:line_end_of(cursor(buf, r)) end
)

local function goto_line(cx, extend)
    local buf = doc.buf
    local n = math.min(cx.count, last_line(buf) + 1) - 1
    jumplist.push()
    each(function(r) return put_cursor(buf, r, buf:bol(n), extend) end)
end

command('goto_line', 'Goto line', function(cx)
    if cx.has_count then goto_line(cx, mode == 'select') end
end)
command('goto_file_start', 'Goto line number `<n>` else file start', function(cx)
    if cx.has_count then return goto_line(cx, false) end
    jumplist.push()
    each(function(r) return put_cursor(doc.buf, r, 0, false) end)
end)
command('extend_to_file_start', 'Extend to line number<n> else file start', function(cx)
    if cx.has_count then return goto_line(cx, true) end
    jumplist.push()
    each(function(r) return put_cursor(doc.buf, r, 0, true) end)
end)
command('goto_last_line', 'Goto last line', function()
    local buf = doc.buf
    jumplist.push()
    each(function(r) return put_cursor(buf, r, buf:bol(last_line(buf)), false) end)
end)
command('extend_to_last_line', 'Extend to last line', function()
    local buf = doc.buf
    jumplist.push()
    each(function(r) return put_cursor(buf, r, buf:bol(last_line(buf)), true) end)
end)
local function goto_column(extend)
    return function(cx)
        local buf = doc.buf
        each(function(r)
            local c = cursor(buf, r)
            local bol = buf:line_start_of(c)
            local pos = bol
            for _ = 2, cx.count do
                if pos >= buf:line_end_of(c) then break end
                pos = buf:right(pos)
            end
            return put_cursor(buf, r, pos, extend)
        end)
    end
end
command('goto_column', 'Goto column', goto_column(false))
command('extend_to_column', 'Extend to column', goto_column(true))

local function goto_window(where)
    return function(cx)
        local d = doc
        local row = ({
            top = margin() + cx.count - 1,
            center = screen.height // 2,
            bottom = screen.height - 1 - margin(),
        })[where]
        local n, k = d.view:from_top(row)
        each(function(r) return put_cursor(d.buf, r, d.view:byte_at(n, k, 0), mode == 'select') end)
    end
end
command('goto_window_top', 'Goto window top', goto_window('top'))
command('goto_window_center', 'Goto window center', goto_window('center'))
command('goto_window_bottom', 'Goto window bottom', goto_window('bottom'))

command('goto_next_buffer', 'Goto next buffer', function(cx)
    for i, d in ipairs(docs) do
        if d == doc then return focus(docs[(i - 1 + cx.count) % #docs + 1]) end
    end
end)
command('goto_previous_buffer', 'Goto previous buffer', function(cx)
    for i, d in ipairs(docs) do
        if d == doc then return focus(docs[(i - 1 - cx.count) % #docs + 1]) end
    end
end)
command('goto_last_accessed_file', 'Goto last accessed file', function()
    for _, d in ipairs(docs) do
        if d.previous then return focus(d) end
    end
    fail('no last accessed buffer')
end)
command('goto_last_modified_file', 'Goto last modified file', function()
    local best
    for _, d in ipairs(docs) do
        if d ~= doc and d.modification and (not best or d.modification > best.modification) then best = d end
    end
    if not best then return fail('no last modified buffer') end
    focus(best)
end)
command('goto_last_modification', 'Goto last modification', function()
    local pos = doc.history:last_edit()
    if not pos then return end
    jumplist.push()
    each(function(r) return put_cursor(doc.buf, r, pos, mode == 'select') end)
end)

-- Labels alternate between the next word after the cursor and the next one before it, like
-- jump_to_word in helix-term/src/commands.rs; words shorter than two chars get none.
local function label_words(d)
    local buf = d.buf
    local len_ = buf:len()
    local start = buf:bol((d.view:top()))
    local last = d.view:from_top(screen.height - 1)
    local stop = line_start(buf, last + 1)
    local c = cursor(buf, d.sel.ranges[d.sel.primary])
    local fwd, rev = range(c, c), range(c, c)
    local function word(pos) return pos < len_ and buf:char_class(pos, WORD) == 'word' end
    if c < len_ and not is_space(buf:char_class(c, WORD)) then
        local e = word_move(buf, fwd, 1, true, 'end', false)
        if e.anchor == c then fwd = e end
        local b = word_move(buf, rev, 1, false, 'end', false)
        if b.anchor == buf:right(c) then rev = b end
    end
    local found = {}
    while #found < 26 * 26 do
        local changed = false
        while fwd.head < stop do
            fwd = word_move(buf, fwd, 1, true, 'end', false)
            local p1 = buf:left(fwd.head)
            if fwd.head > 0 and p1 > 0 and word(p1) and word(buf:left(p1)) then
                local a = fwd.anchor
                while a < fwd.head and not word(a) do
                    a = buf:right(a)
                end
                fwd = range(a, fwd.head)
                table.insert(found, fwd)
                changed = true
                break
            end
        end
        while #found < 26 * 26 and rev.head > start do
            rev = word_move(buf, rev, 1, false, 'end', false)
            if word(rev.head) and word(buf:right(rev.head)) then
                local a = rev.anchor
                while a > rev.head and not word(buf:left(a)) do
                    a = buf:left(a)
                end
                rev = range(a, rev.head)
                table.insert(found, rev)
                changed = true
                break
            end
        end
        if not changed then break end
    end
    return found
end

local function goto_word(extend)
    return function()
        local d, buf = doc, doc.buf
        local alphabet = 'abcdefghijklmnopqrstuvwxyz'
        labels = {}
        for i, r in ipairs(label_words(d)) do
            local a, b = (i - 1) // 26 + 1, (i - 1) % 26 + 1
            table.insert(
                labels,
                { pos = from(r), range = r, text = alphabet:sub(a, a) .. alphabet:sub(b, b), typed = '' }
            )
        end
        pending = { keys = extend and 'gw' or 'gw' }
        local typed = ''
        for _ = 1, 2 do
            local ch = next_char()
            if not ch then
                labels, pending = nil, nil
                return
            end
            typed = typed .. ch
            local kept = {}
            for _, l in ipairs(labels) do
                if l.text:sub(1, #typed) == typed then
                    l.typed = typed
                    table.insert(kept, l)
                end
            end
            labels = kept
            if #labels == 0 then
                labels, pending = nil, nil
                return
            end
        end
        local target = labels[1].range
        labels, pending = nil, nil
        jumplist.push()
        local rs, primary = ranges()
        if extend then
            rs[primary] = put_cursor(buf, rs[primary], cursor(buf, target), true)
        else
            rs = { target }
            primary = 1
        end
        set(rs, primary)
    end
end
command('goto_word', 'Jump to a two-character label', goto_word(false))
command('extend_to_word', 'Extend to a two-character label', goto_word(true))

local function paragraph(forward, extend)
    return function(cx)
        local buf = doc.buf
        local function blank(n) return buf:line(n):match('^%s*$') ~= nil end
        each(function(r)
            local n = buf:line_at(cursor(buf, r))
            for _ = 1, cx.count do
                if forward then
                    while n < last_line(buf) and not blank(n) do
                        n = n + 1
                    end
                    while n < last_line(buf) and blank(n) do
                        n = n + 1
                    end
                else
                    if n > 0 then n = n - 1 end
                    while n > 0 and blank(n) do
                        n = n - 1
                    end
                    while n > 0 and not blank(n - 1) do
                        n = n - 1
                    end
                end
            end
            local pos = buf:bol(n)
            if extend then return put_cursor(buf, r, pos, true) end
            local start = cursor(buf, r)
            if forward then return range(start, pos) end
            return range(buf:right(start), pos)
        end)
    end
end
command('goto_next_paragraph', 'Goto next paragraph', paragraph(true, false))
command('goto_prev_paragraph', 'Goto previous paragraph', paragraph(false, false))

local function add_newline(below)
    return function(cx)
        local buf = doc.buf
        local changes, seen = {}, {}
        for _, r in ipairs(doc.sel.ranges) do
            local first, last = lines_of(buf, r)
            local pos = below and line_start(buf, last + 1) or buf:bol(first)
            if below and pos == buf:len() and not buf:ends_with_newline() then
                table.insert(changes, { pos, pos, string.rep(doc.newline, cx.count) })
            elseif not seen[pos] then
                seen[pos] = true
                table.insert(changes, { pos, pos, string.rep(doc.newline, cx.count) })
            end
        end
        edit(changes, below)
    end
end
command('add_newline_above', 'Add newline above', add_newline(false))
command('add_newline_below', 'Add newline below', add_newline(true))

---------------------------------------------------------------------------------------------------
-- Modes

local function enter_insert() mode = 'insert' end

command('normal_mode', 'Enter normal mode', function()
    if mode == 'insert' then
        local buf = doc.buf
        if doc.indented then
            local changes = {}
            for _, r in ipairs(doc.sel.ranges) do
                local c = cursor(buf, r)
                local n = buf:line_at(c)
                if buf:line(n):match('^[ \t]+$') then table.insert(changes, { buf:bol(n), buf:eol(n), '' }) end
            end
            edit(changes)
        end
        if doc.restore_cursor then
            each(function(r)
                local head = to(r)
                if r.head > r.anchor then head = buf:left(head) end
                return range(from(r), head)
            end)
        end
        doc.indented, doc.restore_cursor = false, false
        commit()
        if capture then
            last_insert, capture = capture, nil
        end
    end
    mode = 'normal'
end)
command('select_mode', 'Enter selection extend mode', function() mode = mode == 'select' and 'normal' or 'select' end)
command('exit_select_mode', 'Exit selection mode', function() mode = 'normal' end)

command('insert_mode', 'Insert before selection', function()
    enter_insert()
    each(function(r) return range(to(r), from(r)) end)
end)
command('append_mode', 'Append after selection', function()
    enter_insert()
    local buf = doc.buf
    doc.restore_cursor = true
    local rs = doc.sel.ranges
    local last = rs[#rs]
    if last.anchor ~= last.head and to(last) == buf:len() then
        local primary = doc.sel.primary
        edit({ { buf:len(), buf:len(), doc.newline } })
        set(rs, primary)
    end
    each(function(r) return range(from(r), buf:right(to(r))) end)
end)

local function insert_with_indent(at_end)
    return function()
        local extend = mode == 'select'
        enter_insert()
        local buf = doc.buf
        each(function(r)
            local n = buf:line_at(cursor(buf, r))
            local pos = at_end and buf:eol(n) or buf:first_non_ws(buf:bol(n))
            return put_cursor(buf, r, pos, extend)
        end)
    end
end
command('insert_at_line_start', 'Insert at start of line', insert_with_indent(false))
command('insert_at_line_end', 'Insert at end of line', insert_with_indent(true))

-- Helix's comment::get_comment_token: the line comment token when line `n` starts with it, which the
-- next line continues, as continue-comments does by default.
local function comment_token(buf, n)
    local token = doc.comment
    local first = buf:first_non_ws(buf:bol(n))
    if token and buf:slice(first, first + #token) == token then return token end
end

local function open_line(below)
    return function(cx)
        enter_insert()
        local buf = doc.buf
        local rs, primary = ranges()
        local changes, spots = {}, {}
        for i, r in ipairs(rs) do
            local n = below and buf:line_at(buf:left(to(r))) or buf:line_at(from(r))
            if below and to(r) == from(r) then n = buf:line_at(to(r)) end
            local token = comment_token(buf, n)
            local indent = token and buf:line(n):match('^[ \t]*') or indent_like(doc, buf:line(n))
            local lead = indent .. (token and token .. ' ' or '')
            local text, pos
            if below then
                pos = buf:eol(n)
                text = string.rep(doc.newline .. lead, cx.count)
            else
                pos = buf:bol(n)
                text = string.rep(lead .. doc.newline, cx.count)
            end
            changes[i] = { pos, pos, text }
            spots[i] = { below = below, indent = #lead }
        end
        local spans = edit(changes)
        local out = {}
        for i, s in ipairs(spans) do
            local step_len = #doc.newline + spots[i].indent
            for j = 1, cx.count do
                local p
                if below then
                    p = s[1] + j * step_len
                else
                    p = s[1] + (j - 1) * step_len + spots[i].indent
                end
                table.insert(out, range(p, p))
            end
        end
        doc.indented = true
        set(out, math.min(primary, #out))
    end
end
command('open_below', 'Open new line below selection', open_line(true))
command('open_above', 'Open new line above selection', open_line(false))

---------------------------------------------------------------------------------------------------
-- Changing text

local function yank_to(name)
    local values = fragments()
    write_register(name, values)
    notify(string.format('yanked %d selection%s to register %s', #values, #values == 1 and '' or 's', name))
end

local function linewise()
    local buf = doc.buf
    for _, r in ipairs(doc.sel.ranges) do
        local first, last = lines_of(buf, r)
        if from(r) ~= buf:bol(first) or to(r) ~= line_start(buf, last + 1) then return false end
    end
    return true
end

local function delete(cx, change, yank)
    if yank and cx.register ~= '_' then write_register(cx.register or '"', fragments()) end
    local whole = linewise()
    local changes = {}
    for i, r in ipairs(doc.sel.ranges) do
        changes[i] = { from(r), to(r), '' }
    end
    edit(changes)
    if change then
        if whole then
            commands.open_above.fn({ count = 1 })
        else
            enter_insert()
        end
    else
        mode = 'normal'
    end
end

command('delete_selection', 'Delete selection', function(cx) delete(cx, false, true) end)
command('delete_selection_noyank', 'Delete selection without yanking', function(cx) delete(cx, false, false) end)
command('change_selection', 'Change selection', function(cx) delete(cx, true, true) end)
command('change_selection_noyank', 'Change selection without yanking', function(cx) delete(cx, true, false) end)

command('yank', 'Yank selection', function(cx) yank_to(cx.register or '"') end)
command('yank_to_clipboard', 'Yank selections to clipboard', function() yank_to('+') end)
command('yank_main_selection_to_clipboard', 'Yank main selection to clipboard', function()
    write_register('+', { fragment(doc.sel.ranges[doc.sel.primary]) })
    notify('yanked primary selection to register +')
end)

local function paste(cx, before, values)
    if #values == 0 then return end
    local buf = doc.buf
    local lines = false
    for _, v in ipairs(values) do
        if v:sub(-1) == '\n' then lines = true end
    end
    local rs, primary = ranges()
    local changes = {}
    for i, r in ipairs(rs) do
        local value = (values[i] or values[#values]):rep(cx.count)
        local pos
        if before then
            pos = lines and buf:line_start_of(from(r)) or from(r)
        elseif lines then
            local _, last = lines_of(buf, r)
            pos = line_start(buf, last + 1)
        else
            pos = to(r)
        end
        changes[i] = { pos, pos, value }
    end
    local spans = edit(changes)
    for i, s in ipairs(spans) do
        rs[i] = range(s[1], s[2])
    end
    set(rs, primary)
end

command('paste_after', 'Paste after selection', function(cx) paste(cx, false, read_register(cx.register or '"')) end)
command('paste_before', 'Paste before selection', function(cx) paste(cx, true, read_register(cx.register or '"')) end)
command(
    'paste_clipboard_after',
    'Paste clipboard after selections',
    function(cx) paste(cx, false, read_register('+')) end
)
command(
    'paste_clipboard_before',
    'Paste clipboard before selections',
    function(cx) paste(cx, true, read_register('+')) end
)

local function replace_with(values, count)
    if #values == 0 then return end
    replace_each(function(_, i) return (values[i] or values[#values]):rep(count) end)
end
command(
    'replace_with_yanked',
    'Replace with yanked text',
    function(cx) replace_with(read_register(cx.register or '"'), cx.count) end
)
command(
    'replace_selections_with_clipboard',
    'Replace selections by clipboard content',
    function(cx) replace_with(read_register('+'), cx.count) end
)

command('replace', 'Replace with new char', function()
    local ch = next_char()
    if not ch then return end
    local buf = doc.buf
    replace_each(function(r)
        local out, pos = {}, from(r)
        while pos < to(r) do
            local nxt = buf:right(pos)
            local g = buf:slice(pos, nxt)
            table.insert(out, (g == '\n' or g == '\r\n') and g or ch)
            pos = nxt
        end
        return table.concat(out)
    end)
end)

command('switch_case', 'Switch (toggle) case', function()
    replace_each(function(r)
        return (
            fragment(r):gsub('%a', function(c)
                local up = c:upper()
                return up == c and c:lower() or up
            end)
        )
    end)
end)
command('switch_to_uppercase', 'Switch to uppercase', function()
    replace_each(function(r) return fragment(r):upper() end)
end)
command('switch_to_lowercase', 'Switch to lowercase', function()
    replace_each(function(r) return fragment(r):lower() end)
end)

local function touched_lines()
    local buf, seen, list = doc.buf, {}, {}
    for _, r in ipairs(doc.sel.ranges) do
        local first, last = lines_of(buf, r)
        for n = first, last do
            if not seen[n] then
                seen[n] = true
                table.insert(list, n)
            end
        end
    end
    table.sort(list)
    return list
end

command('indent', 'Indent selection', function(cx)
    local buf, changes = doc.buf, {}
    for _, n in ipairs(touched_lines()) do
        if buf:line(n) ~= '' then
            local bol = buf:bol(n)
            table.insert(changes, { bol, bol, doc.unit:rep(cx.count) })
        end
    end
    edit(changes)
end)
command('unindent', 'Unindent selection', function(cx)
    local buf, changes = doc.buf, {}
    local w = doc.unit == '\t' and doc.tw or #doc.unit
    for _, n in ipairs(touched_lines()) do
        local line, bol = buf:line(n), buf:bol(n)
        local cut, cols = 0, 0
        while cut < #line and cols < w * cx.count do
            local c = line:sub(cut + 1, cut + 1)
            if c == '\t' then
                cols = cols + w
            elseif c == ' ' then
                cols = cols + 1
            else
                break
            end
            cut = cut + 1
        end
        if cut > 0 then table.insert(changes, { bol, bol + cut, '' }) end
    end
    edit(changes)
end)

local function join(select_space)
    return function()
        local buf = doc.buf
        local changes, seen = {}, {}
        for _, r in ipairs(doc.sel.ranges) do
            local first, last = lines_of(buf, r)
            if first == last then last = last + 1 end
            for n = first, math.min(last, buf:line_count() - 1) - 1 do
                if not seen[n] then
                    seen[n] = true
                    local eol = buf:eol(n)
                    local next_start = line_start(buf, n + 1)
                    local next_text = buf:first_non_ws(next_start)
                    local sep = (next_text == buf:eol(n + 1) or buf:line(n) == '') and '' or ' '
                    local trimmed = eol - #(buf:line(n):match('[ \t]*$'))
                    table.insert(changes, { trimmed, next_text, sep })
                end
            end
        end
        local spans = edit(changes)
        if not select_space then return end
        local out = {}
        for _, s in ipairs(spans) do
            if s[2] > s[1] then table.insert(out, range(s[1], s[2])) end
        end
        if #out > 0 then set(out, 1) end
    end
end
command('join_selections', 'Join lines inside selection', join(false))
command('join_selections_space', 'Join lines inside selection and select spaces', join(true))

command('toggle_comments', 'Comment/uncomment selections', function()
    local token = doc.comment
    if not token then return fail('no line comment token for this file') end
    local buf, lines = doc.buf, touched_lines()
    local commented, indent = true, math.huge
    for _, n in ipairs(lines) do
        local ws, rest = buf:line(n):match('^([ \t]*)(.*)$')
        if rest ~= '' then
            indent = math.min(indent, #ws)
            if rest:sub(1, #token) ~= token then commented = false end
        end
    end
    if indent == math.huge then return end
    local changes = {}
    for _, n in ipairs(lines) do
        local line, bol = buf:line(n), buf:bol(n)
        local ws, rest = line:match('^([ \t]*)(.*)$')
        if rest ~= '' then
            if commented then
                local cut = #token
                if rest:sub(cut + 1, cut + 1) == ' ' then cut = cut + 1 end
                table.insert(changes, { bol + #ws, bol + #ws + cut, '' })
            else
                table.insert(changes, { bol + indent, bol + indent, token .. ' ' })
            end
        end
    end
    edit(changes)
end)

local function increment(sign)
    return function(cx)
        local buf = doc.buf
        local rs, primary = ranges()
        local changes, which = {}, {}
        for i, r in ipairs(rs) do
            local c = cursor(buf, r)
            local n = buf:line_at(c)
            local bol = buf:bol(n)
            for s, num, e in buf:line(n):gmatch('()(%-?%d+)()') do
                if bol + s - 1 <= c and c < bol + e - 1 then
                    table.insert(
                        changes,
                        { bol + s - 1, bol + e - 1, tostring(math.tointeger(tonumber(num)) + sign * cx.count) }
                    )
                    which[#changes] = i
                    break
                end
            end
        end
        local spans = edit(changes)
        for j, s in ipairs(spans) do
            rs[which[j]] = range(s[1], s[2])
        end
        set(rs, primary)
    end
end
command('increment', 'Increment item under cursor', increment(1))
command('decrement', 'Decrement item under cursor', increment(-1))

---------------------------------------------------------------------------------------------------
-- Selections

command('select_all', 'Select whole document', function() set({ range(0, doc.buf:len()) }, 1) end)

local function extend_line(cx)
    local buf = doc.buf
    each(function(r)
        local first, last = lines_of(buf, r)
        local s, e = buf:bol(first), line_start(buf, last + 1)
        if from(r) == s and to(r) == e then return range(s, line_start(buf, last + cx.count + 1)) end
        return range(s, line_start(buf, last + cx.count))
    end)
end
command('extend_line_below', 'Select current line, if already selected, extend to next line', extend_line)
command('extend_to_line_bounds', 'Extend selection to line bounds', function()
    local buf = doc.buf
    each(function(r)
        local first, last = lines_of(buf, r)
        local s, e = buf:bol(first), line_start(buf, last + 1)
        if r.head < r.anchor then return range(e, s) end
        return range(s, e)
    end)
end)
command('shrink_to_line_bounds', 'Shrink selection to line bounds', function()
    local buf = doc.buf
    each(function(r)
        local first, last = lines_of(buf, r)
        if from(r) ~= buf:bol(first) then first = first + 1 end
        if to(r) ~= line_start(buf, last + 1) then last = last - 1 end
        if first > last then return r end
        local s, e = buf:bol(first), line_start(buf, last + 1)
        if r.head < r.anchor then return range(e, s) end
        return range(s, e)
    end)
end)

command('collapse_selection', 'Collapse selection into single cursor', function()
    local buf = doc.buf
    each(function(r)
        local c = cursor(buf, r)
        return range(c, c)
    end)
end)
command('flip_selections', 'Flip selection cursor and anchor', function()
    each(function(r) return range(r.head, r.anchor) end)
end)
command('ensure_selections_forward', 'Ensure all selections face forward', function()
    each(function(r) return range(from(r), to(r)) end)
end)
command('keep_primary_selection', 'Keep primary selection', function()
    local rs, primary = ranges()
    set({ rs[primary] }, 1)
end)
command('remove_primary_selection', 'Remove primary selection', function()
    local rs, primary = ranges()
    if #rs == 1 then return fail('no selections remaining') end
    table.remove(rs, primary)
    set(rs, math.min(primary, #rs))
end)
command('rotate_selections_forward', 'Rotate selections forward', function(cx)
    local rs, primary = ranges()
    set(rs, (primary - 1 + cx.count) % #rs + 1)
end)
command('rotate_selections_backward', 'Rotate selections backward', function(cx)
    local rs, primary = ranges()
    set(rs, (primary - 1 - cx.count) % #rs + 1)
end)
local function rotate_contents(dir)
    return function()
        local values = fragments()
        local n = #values
        replace_each(function(_, i) return values[(i - 1 - dir) % n + 1] end)
    end
end
command('rotate_selection_contents_forward', 'Rotate selection contents forward', rotate_contents(1))
command('rotate_selection_contents_backward', 'Rotate selections contents backward', rotate_contents(-1))

-- Copies each range to the next line where both of its ends fit at the same columns, measured
-- at the block cursor like copy_selection_on_line in helix-term/src/commands.rs.
local function copy_on_line(dir)
    return function(cx)
        local d, buf = doc, doc.buf
        local rs = ranges()
        local out = {}
        for _, r in ipairs(rs) do
            table.insert(out, r)
        end
        for _, r in ipairs(rs) do
            local forward = r.anchor < r.head
            local head = cursor(buf, r)
            local anchor = forward and r.anchor or buf:left(r.anchor)
            if r.anchor == r.head then anchor = head end
            local hc, ac = buf:col_of(head, d.tw), buf:col_of(anchor, d.tw)
            local hl, al = buf:line_at(head), buf:line_at(anchor)
            local span = math.abs(hl - al)
            local copies, offset = 0, 0
            while copies < cx.count do
                offset = offset + span + 1
                local nh, na = hl + dir * offset, al + dir * offset
                if math.min(nh, na) < 0 or math.max(nh, na) >= buf:line_count() then break end
                local h = buf:byte_of(nh, hc, d.tw)
                local a = buf:byte_of(na, ac, d.tw)
                if
                    buf:col_of(h, d.tw) == hc
                    and buf:col_of(a, d.tw) == ac
                    and h < buf:eol(nh) + (hc == 0 and 1 or 0)
                then
                    if forward then
                        table.insert(out, range(a, buf:right(h)))
                    elseif r.anchor == r.head then
                        table.insert(out, range(h, h))
                    else
                        table.insert(out, range(buf:right(a), h))
                    end
                    copies = copies + 1
                end
            end
        end
        set(out, #out)
    end
end
command('copy_selection_on_next_line', 'Copy selection on next line', copy_on_line(1))
command('copy_selection_on_prev_line', 'Copy selection on previous line', copy_on_line(-1))

command('trim_selections', 'Trim whitespace from selections', function()
    local rs, primary = ranges()
    local out = {}
    for _, r in ipairs(rs) do
        local text = fragment(r)
        local lead = #text:match('^%s*')
        local tail = #text:match('%s*$')
        if lead < #text then
            local s, e = from(r) + lead, to(r) - tail
            table.insert(out, r.head < r.anchor and range(e, s) or range(s, e))
        end
    end
    if #out == 0 then return end
    set(out, math.min(primary, #out))
end)

-- The n-th range of every line lines up with the n-th of the others, by padding before it.
command('align_selections', 'Align selections in column', function()
    local d, buf = doc, doc.buf
    local columns, line, n = {}, nil, 0
    for _, r in ipairs(doc.sel.ranges) do
        local first, last = lines_of(buf, r)
        if first ~= last then return fail('align cannot work with multi line selections') end
        if first ~= line then
            line, n = first, 0
        end
        n = n + 1
        columns[n] = columns[n] or {}
        table.insert(columns[n], r)
    end
    local changes = {}
    local shift = {}
    for _, column in ipairs(columns) do
        local widest = 0
        for _, r in ipairs(column) do
            local l = buf:line_at(from(r))
            widest = math.max(widest, buf:col_of(from(r), d.tw) + (shift[l] or 0))
        end
        for _, r in ipairs(column) do
            local l = buf:line_at(from(r))
            local col = buf:col_of(from(r), d.tw) + (shift[l] or 0)
            if col < widest then
                table.insert(changes, { from(r), from(r), string.rep(' ', widest - col) })
                shift[l] = (shift[l] or 0) + widest - col
            end
        end
    end
    edit(changes)
end)
command('merge_selections', 'Merge selections', function()
    local rs = ranges()
    local s, e = from(rs[1]), to(rs[#rs])
    set({ range(s, e) }, 1)
end)
command('merge_consecutive_selections', 'Merge consecutive selections', function() end)

command('split_selection_on_newline', 'Split selection on newlines', function()
    local buf = doc.buf
    local out = {}
    for _, r in ipairs(doc.sel.ranges) do
        local first, last = lines_of(buf, r)
        for n = first, last do
            local s = math.max(buf:bol(n), from(r))
            local e = math.min(buf:eol(n), to(r))
            if e > s or first == last then table.insert(out, range(s, e)) end
        end
    end
    set(out, 1)
end)

local function regex_selection(label, keep_matches)
    return function()
        local before, primary = ranges()
        local function apply(regex)
            local out = {}
            for _, r in ipairs(before) do
                local found = matches(regex, from(r), to(r))
                if keep_matches then
                    for _, m in ipairs(found) do
                        table.insert(out, range(m.from, m.to))
                    end
                else
                    local at = from(r)
                    for _, m in ipairs(found) do
                        if m.from > at then table.insert(out, range(at, m.from)) end
                        at = m.to
                    end
                    if at < to(r) then table.insert(out, range(at, to(r))) end
                end
            end
            return out
        end
        local regex = prompt(label, {
            change = function(text)
                local out = apply(text)
                if #out > 0 then
                    set(out, 1)
                else
                    set(before, primary)
                end
            end,
            cancel = function() set(before, primary) end,
        })
        if not regex then return end
        set(before, primary)
        jumplist.push()
        local out = apply(regex)
        if #out == 0 then
            set(before, primary)
            return fail('nothing selected')
        end
        set(out, 1)
    end
end
command('select_regex', 'Select all regex matches inside selections', regex_selection('select:', true))
command('split_selection', 'Split selections on regex matches', regex_selection('split:', false))

local function filter_selections(label, keep)
    return function()
        local before = ranges()
        local regex = prompt(label)
        if not regex then return end
        jumplist.push()
        local out = {}
        for _, r in ipairs(before) do
            if (#matches(regex, from(r), to(r)) > 0) == keep then table.insert(out, r) end
        end
        if #out == 0 then return fail('no selections remaining') end
        set(out, 1)
    end
end
command('keep_selections', 'Keep selections matching regex', filter_selections('keep:', true))
command('remove_selections', 'Remove selections matching regex', filter_selections('remove:', false))

---------------------------------------------------------------------------------------------------
-- Search

local function search_prompt(backward)
    return function(cx)
        local before, primary = ranges()
        local regex = prompt(backward and 'rsearch:' or 'search:', {
            change = function(text)
                set(before, primary)
                if text ~= '' then
                    local saved = status
                    select_search(text, backward, mode == 'select')
                    status = saved
                end
            end,
            cancel = function() set(before, primary) end,
        })
        if not regex or regex == '' then return end
        registers['/'] = { regex }
        set(before, primary)
        -- Helix's regex_prompt saves the selection from before the prompt on the jumplist.
        jumplist.push()
        for _ = 1, cx.count do
            select_search(regex, backward, mode == 'select')
        end
    end
end
command('search', 'Search for regex pattern', search_prompt(false))
command('rsearch', 'Reverse search for regex pattern', search_prompt(true))

local function search_next(backward, extend)
    return function(cx)
        local regex = (registers['/'] or {})[1]
        if not regex then return fail('no search pattern') end
        for _ = 1, cx.count do
            select_search(regex, backward, extend)
        end
    end
end
command('search_next', 'Select next search match', search_next(false, false))
command('search_prev', 'Select previous search match', search_next(true, false))
command('extend_search_next', 'Add next search match to selection', search_next(false, true))
command('extend_search_prev', 'Add previous search match to selection', search_next(true, true))

local function search_selection(bounds)
    return function()
        local buf = doc.buf
        local list, seen = {}, {}
        for _, r in ipairs(doc.sel.ranges) do
            local text = escape(fragment(r))
            if bounds then
                if
                    buf:char_class(from(r), WORD) == 'word'
                    and (from(r) == 0 or buf:char_class(buf:left(from(r)), WORD) ~= 'word')
                then
                    text = '\\b' .. text
                end
                local last = buf:left(to(r))
                if buf:char_class(last, WORD) == 'word' and buf:char_class(to(r), WORD) ~= 'word' then
                    text = text .. '\\b'
                end
            end
            if not seen[text] then
                seen[text] = true
                table.insert(list, text)
            end
        end
        registers['/'] = { list[1] }
        notify("register '/' set to '" .. list[1] .. "'")
    end
end
command('search_selection', 'Use current selection as search pattern', search_selection(false))
command(
    'search_selection_detect_word_boundaries',
    'Use current selection as the search pattern, automatically wrapping with `\\b` on word boundaries',
    search_selection(true)
)

---------------------------------------------------------------------------------------------------
-- History, registers, macros, jumps

command('undo', 'Undo change', function(cx) undo(cx.count) end)
command('redo', 'Redo change', function(cx) redo(cx.count) end)
command(
    'earlier',
    'Move backward in history',
    function(cx) jump_history(History.earlier, 1, 'Already at oldest change', cx.count) end
)
command(
    'later',
    'Move forward in history',
    function(cx) jump_history(History.later, 1, 'Already at newest change', cx.count) end
)
command('commit_undo_checkpoint', 'Commit changes to new checkpoint', function() commit() end)

local REGISTER_HINTS = {
    { '_', '<empty>' },
    { '#', '<selection indices>' },
    { '.', '<selection contents>' },
    { '%', '<document path>' },
    { '+', '<system clipboard>' },
    { '*', '<primary clipboard>' },
}

local register_next

command('select_register', 'Select register', function()
    local items = {}
    local names = {}
    for name in pairs(registers) do
        table.insert(names, name)
    end
    table.sort(names)
    for _, name in ipairs(names) do
        local first = (registers[name][1] or ''):gsub('\n.*', '')
        table.insert(items, { name, first })
    end
    for _, hint in ipairs(REGISTER_HINTS) do
        table.insert(items, hint)
    end
    pending = { keys = '"', info = { title = 'Select register', items = items, width = 30 } }
    local key = next_key()
    pending = nil
    if key.ch then register_next = key.ch end
end)

command('insert_register', 'Insert register', function()
    local key = next_key()
    if not key.ch then return end
    local values = read_register(key.ch)
    if #values == 0 then return end
    local buf = doc.buf
    local changes = {}
    for i, r in ipairs(doc.sel.ranges) do
        local c = cursor(buf, r)
        changes[i] = { c, c, values[i] or values[#values] }
    end
    edit(changes)
end)

command('record_macro', 'Record macro', function(cx)
    if recording then
        local keys = recording.keys
        table.remove(keys)
        macros[recording.register] = keys
        notify('Recorded to register [' .. recording.register .. ']')
        recording = nil
    else
        local reg = cx.register or '@'
        recording = { register = reg, keys = {} }
        notify('Recording to register [' .. reg .. ']')
    end
end)
command('replay_macro', 'Replay macro', function(cx)
    local reg = cx.register or '@'
    if replaying[reg] then
        return fail('Cannot replay from register [' .. reg .. '] because already replaying from same register')
    end
    local keys = macros[reg]
    if not keys then return fail('Register [' .. reg .. '] empty') end
    local list = {}
    for _ = 1, cx.count do
        for _, k in ipairs(keys) do
            table.insert(list, k)
        end
    end
    -- Its end frees the register, once the keys before it have run.
    table.insert(list, { kind = 'replayed', register = reg })
    replaying[reg] = true
    for i = #list, 1, -1 do
        table.insert(queue, 1, list[i])
    end
end)

command('save_selection', 'Save current selection to jumplist', function()
    jumplist.push()
    notify('Selection saved to jumplist')
end)
local function jump(dir)
    return function(cx)
        local j = jumplist.step(dir, cx.count)
        if not j then return end
        if j.doc ~= doc then focus(j.doc) end
        set(jumplist.ranges(j), j.primary)
        -- ensure_cursor_in_view_center: a jump off the screen lands in its middle.
        local dist = doc.view:rows_from_top(doc.view:visual(primary_cursor()))
        if not dist or dist < 0 or dist >= screen.height then align('center') end
    end
end
command('jump_backward', 'Jump backward on jumplist', jump(-1))
command('jump_forward', 'Jump forward on jumplist', jump(1))

---------------------------------------------------------------------------------------------------
-- View

local function scroll(rows_by, sync)
    local d = doc
    d.view:set_top(d.view:from_top(rows_by))
    local buf = d.buf
    local rs, primary = ranges()
    local r = rs[primary]
    local n, k, col = d.view:visual(cursor(buf, r))
    local off = margin()
    local target
    if sync then
        n, k = d.view:step(n, k, rows_by)
        target = d.view:byte_at(n, k, col)
    else
        local dist = d.view:rows_from_top(n, k)
        if not dist or dist < off then
            local tn, tk = d.view:from_top(off)
            target = d.view:byte_at(tn, tk, col)
        elseif dist > screen.height - 1 - off then
            local tn, tk = d.view:from_top(screen.height - 1 - off)
            target = d.view:byte_at(tn, tk, col)
        end
    end
    if target then
        rs[primary] = put_cursor(buf, r, target, mode == 'select')
        set(rs, primary)
    end
end

command('page_up', 'Move page up', function(cx) scroll(-screen.height * cx.count, false) end)
command('page_down', 'Move page down', function(cx) scroll(screen.height * cx.count, false) end)
command(
    'page_cursor_half_up',
    'Move page and cursor half up',
    function(cx) scroll(-(screen.height // 2) * cx.count, true) end
)
command(
    'page_cursor_half_down',
    'Move page and cursor half down',
    function(cx) scroll((screen.height // 2) * cx.count, true) end
)
command('scroll_up', 'Scroll view up', function(cx) scroll(-cx.count, false) end)
command('scroll_down', 'Scroll view down', function(cx) scroll(cx.count, false) end)
command('align_view_center', 'Align view center', function() align('center') end)
command('align_view_top', 'Align view top', function() align('top') end)
command('align_view_bottom', 'Align view bottom', function() align('bottom') end)
command('align_view_middle', 'Align view middle', function() end)

---------------------------------------------------------------------------------------------------
-- Match mode

command('match_brackets', 'Goto matching bracket', function()
    local buf = doc.buf
    each(function(r)
        local pos = TextObject.matching(buf, cursor(buf, r))
        if pos then return put_cursor(buf, r, pos, mode == 'select') end
    end)
end)

local function select_textobject(inside)
    return function()
        local key = next_key()
        local kind = key.ch
        if not kind then return end
        local buf = doc.buf
        each(function(r) return textobject(buf, r, kind, inside) end)
    end
end
command('select_textobject_around', 'Select around object', select_textobject(false))
command('select_textobject_inner', 'Select inside object', select_textobject(true))

command('surround_add', 'Surround add', function()
    local ch = next_char()
    if not ch then return end
    local opener, closer = TextObject.pair_of(ch)
    replace_each(function(r) return opener .. fragment(r) .. closer end)
end)
command('surround_replace', 'Surround replace', function()
    local old = next_char()
    if not old then return end
    local new = next_char()
    if not new then return end
    local buf = doc.buf
    local opener, closer = TextObject.pair_of(old)
    local new_opener, new_closer = TextObject.pair_of(new)
    local changes = {}
    for _, r in ipairs(doc.sel.ranges) do
        local l, rr = TextObject.surrounding(buf, cursor(buf, r), opener, closer)
        if not l then return fail('Surround pair not found around all cursors') end
        table.insert(changes, { l, l + 1, new_opener })
        table.insert(changes, { rr, rr + 1, new_closer })
    end
    edit(changes)
end)
command('surround_delete', 'Surround delete', function()
    local ch = next_char()
    if not ch then return end
    local buf = doc.buf
    local opener, closer = TextObject.pair_of(ch)
    local changes = {}
    for _, r in ipairs(doc.sel.ranges) do
        local l, rr = TextObject.surrounding(buf, cursor(buf, r), opener, closer)
        if not l then return fail('Surround pair not found around all cursors') end
        table.insert(changes, { l, l + 1, '' })
        table.insert(changes, { rr, rr + 1, '' })
    end
    edit(changes)
end)

---------------------------------------------------------------------------------------------------
-- Shell

local function shell(cmd, input)
    local out, err = coroutine.yield({ 'run', 'sh', '-c', cmd, input = input, cwd = cwd })
    if not out then return nil, err end
    if out.code ~= 0 then
        local message = out.stderr ~= '' and out.stderr or ('exit code ' .. tostring(out.code))
        return nil, (message:gsub('\n$', ''))
    end
    return out.stdout
end

local function shell_command(label, how)
    return function()
        local cmd = prompt(label)
        if not cmd or cmd == '' then return end
        if how == 'keep' then
            local rs, primary = ranges()
            local out = {}
            for _, r in ipairs(rs) do
                if shell(cmd, fragment(r)) then table.insert(out, r) end
            end
            if #out == 0 then return fail('no selections remaining') end
            return set(out, math.min(primary, #out))
        end
        if how == 'ignore' then
            for _, r in ipairs(doc.sel.ranges) do
                local _, err = shell(cmd, fragment(r))
                if err then return fail(err) end
            end
            return
        end
        if how == 'replace' then
            local outputs = {}
            for i, r in ipairs(doc.sel.ranges) do
                local text = fragment(r)
                local output, err = shell(cmd, text)
                if not output then return fail(err) end
                if text:sub(-1) ~= '\n' then output = output:gsub('\n$', '') end
                outputs[i] = output
            end
            return replace_each(function(_, i) return outputs[i] end)
        end
        local output, err = shell(cmd)
        if not output then return fail(err) end
        local changes = {}
        for i, r in ipairs(doc.sel.ranges) do
            local pos = how == 'before' and from(r) or to(r)
            changes[i] = { pos, pos, output }
        end
        local rs, primary = ranges()
        local spans = edit(changes)
        for i, s in ipairs(spans) do
            rs[i] = range(s[1], s[2])
        end
        set(rs, primary)
    end
end
command('shell_pipe', 'Pipe selections through shell command', shell_command('pipe:', 'replace'))
command('shell_pipe_to', 'Pipe selections into shell command ignoring output', shell_command('pipe-to:', 'ignore'))
command(
    'shell_insert_output',
    'Insert shell command output before selections',
    shell_command('insert-output:', 'before')
)
command('shell_append_output', 'Append shell command output after selections', shell_command('append-output:', 'after'))
command('shell_keep_pipe', 'Filter selections with shell predicate', shell_command('keep-pipe:', 'keep'))

---------------------------------------------------------------------------------------------------
-- Insert mode

-- `make(cursor)` gives the text to insert there and how many of its bytes go before the cursor.
local function insert_text(make)
    local buf = doc.buf
    local rs = ranges()
    local changes, back = {}, {}
    for i, r in ipairs(rs) do
        local c = cursor(buf, r)
        local text, before = make(c)
        changes[i] = { c, c, text }
        back[i] = #text - (before or #text)
    end
    local width_one = {}
    for i, r in ipairs(rs) do
        width_one[i] = buf:right(from(r)) >= to(r)
    end
    edit(changes)
    local out, p = ranges()
    for i, r in ipairs(out) do
        if back[i] and back[i] > 0 then
            local c = cursor(buf, r) - back[i]
            if width_one[i] then
                out[i] = r.head >= r.anchor and range(c, buf:right(c)) or range(buf:right(c), c)
            else
                out[i] = range(r.anchor, r.head - back[i])
            end
        end
    end
    set(out, p)
end

local function insert_char(ch)
    local buf = doc.buf
    local close_of_open = AUTO_PAIRS[ch]
    local is_close = false
    for opener, closer in pairs(AUTO_PAIRS) do
        if closer == ch and opener ~= closer then is_close = true end
    end
    local rs = doc.sel.ranges
    local c = cursor(buf, rs[doc.sel.primary])
    local after = buf:char(c)
    if (is_close or close_of_open == ch) and after == ch then
        return each(function(r)
            local pos = buf:right(cursor(buf, r))
            if buf:right(from(r)) >= to(r) then return range(pos, pos) end
            return range(r.anchor, buf:right(r.head))
        end)
    end
    if close_of_open then
        local function alnum(s) return s ~= '' and s:match('^[%w_]') ~= nil end
        local before = c > 0 and buf:char(buf:left(c)) or ''
        local closer = not alnum(after)
        if close_of_open == ch then closer = closer and not alnum(before) end
        if closer then
            return insert_text(function() return ch .. close_of_open, #ch end)
        end
    end
    insert_text(function() return ch end)
end

do
    -- What blink's buffer source keeps: words of 3 chars or more.
    local WORDS = '[\\p{L}\\p{N}_]{3,}'
    local WORD_CHARS = '_'
    local NAME_CHARS = '_.-'
    -- blink's list.max_items is 200; 50 is more than a menu of 10 rows can scroll through.
    local MAX_ITEMS = 50

    local function word_start(buf, pos)
        while pos > 0 and buf:char_class(buf:left(pos), WORD_CHARS) == 'word' do
            pos = buf:left(pos)
        end
        return pos
    end

    local function word_end(buf, pos, chars)
        while buf:char_class(pos, chars) == 'word' do
            pos = buf:right(pos)
        end
        return pos
    end

    -- The folder named before `c` on its line, up to its last `/`, and where the name after it starts.
    local function typed_path(buf, c)
        local before = buf:slice(buf:line_start_of(c), c)
        local token = before:match('[^%s\'"`()%[%]{}<>,;=]*$')
        local dir = token:match('^(.*/)')
        if not dir then return nil end
        return dir, c - (#token - #dir)
    end

    local function folder_of(d)
        local path = d.file.path
        if not path then return cwd end
        return path:match('^(.*)/') or '.'
    end

    -- keyword.range = 'full': the whole word around the cursor goes, the part after it too.
    local function context()
        local buf = doc.buf
        local c = cursor(buf, doc.sel.ranges[doc.sel.primary])
        local dir, name_at = typed_path(buf, c)

        if dir then
            return {
                key = 'path ' .. doc.id .. ' ' .. name_at .. ' ' .. dir,
                dir = dir,
                from = name_at,
                cursor = c,
                to = word_end(buf, c, NAME_CHARS),
            }
        end

        local s = word_start(buf, c)
        return {
            key = 'word ' .. doc.id .. ' ' .. s,
            from = s,
            cursor = c,
            to = word_end(buf, c, WORD_CHARS),
        }
    end

    -- Every distinct word of every open buffer, but the one being typed.
    local function words(typing_at)
        local items, seen = {}, {}

        for _, d in ipairs(docs) do
            local buf = d.buf
            local v = buf.version
            local spans = coroutine.yield({ 'search', buf, WORDS })

            if buf.version == v then
                for _, span in ipairs(spans) do
                    local word = buf:slice(span.from, span.to)
                    local typing = d == doc and span.from == typing_at
                    if not seen[word] and not typing then
                        seen[word] = true
                        table.insert(items, { label = word, kind = 'Text' })
                    end
                end
            end
        end

        return items
    end

    -- What is in `dir`, from the doc's folder when it is relative. Hidden ones stay out, as blink's
    -- show_hidden_files_by_default = false.
    local function paths(dir)
        local full = dir
        if dir:sub(1, 1) ~= '/' then full = folder_of(doc) .. '/' .. dir end

        local found = coroutine.yield({ 'walk', full, depth = 1, skip_hidden = true })

        local items = {}
        for _, path in ipairs(found or {}) do
            local kind = 'File'
            if path:sub(-1) == '/' then kind = 'Folder' end
            table.insert(items, { label = path, kind = kind })
        end

        return items
    end

    function completion.close()
        completion.open = false
        completion.ctx = nil
    end

    -- After every key in insert mode, as blink's trigger: a typed char opens the menu, a move that
    -- stays in the word filters it again, anything else closes it. `forced` is C-x, which opens it
    -- on nothing typed too.
    function completion.update(typed, forced)
        if mode ~= 'insert' then return completion.close() end

        local ctx = context()
        local same = completion.ctx ~= nil and completion.ctx.key == ctx.key

        if not same and not typed and not forced then return completion.close() end
        if ctx.cursor == ctx.from and not ctx.dir and not forced then return completion.close() end

        if not same then
            local items
            if ctx.dir then
                items = paths(ctx.dir)
            else
                items = words(ctx.from)
            end

            local labels = {}
            for i, item in ipairs(items) do
                labels[i] = item.label
            end

            completion.items = items
            completion.matcher = gauchito.matcher.new(labels)
        end

        completion.ctx = ctx

        local query = doc.buf:slice(ctx.from, ctx.cursor)
        local hits = coroutine.yield({ 'match', completion.matcher, query, MAX_ITEMS })

        local shown = {}
        for _, hit in ipairs(hits) do
            if completion.items[hit.index].label ~= query then table.insert(shown, hit) end
        end

        completion.hits = shown
        completion.choice, completion.offset = 1, 0
        completion.open = #shown > 0
    end

    -- Only at the primary cursor, as blink in Neovim, which has one.
    local function accept()
        local ctx = completion.ctx
        local item = completion.items[completion.hits[completion.choice].index]

        edit({ { ctx.from, ctx.to, item.label } })

        local rs, primary = ranges()
        local pos = ctx.from + #item.label
        rs[primary] = range(pos, pos)
        set(rs, primary)

        completion.close()
    end

    -- The keymap of the old blink setup. Answers whether the menu took the key.
    function completion.key(key)
        local name = keymap.name(key)

        if name == 'C-x' then
            completion.update(false, true)
            return true
        end

        if not completion.open then return false end

        local count = #completion.hits

        if name == 'C-n' then
            completion.choice = completion.choice % count + 1
        elseif name == 'C-p' then
            completion.choice = (completion.choice - 2) % count + 1
        elseif name == 'C-f' then
            accept()
        elseif name == 'C-e' then
            completion.close()
        else
            return false
        end

        return true
    end
end

command('insert_newline', 'Insert newline char', function()
    local buf = doc.buf
    local rs, primary = ranges()
    local changes, offsets, appending = {}, {}, {}
    for i, r in ipairs(rs) do
        local c = cursor(buf, r)
        appending[i] = c > r.anchor
        local n = buf:line_at(c)
        local bol = buf:bol(n)
        local line_before = buf:slice(bol, c)
        local token = comment_token(buf, n)
        local indent = token and buf:line(n):match('^[ \t]*') or indent_like(doc, line_before)
        local keep = line_before:match('^(.-)[ \t]*$')
        local cut = bol + #keep
        local prev, nxt = keep:sub(-1), buf:char(c)
        local text, off
        if token and keep ~= '' then
            text = doc.newline .. indent .. token .. ' '
            off = #text
        elseif AUTO_PAIRS[prev] and AUTO_PAIRS[prev] == nxt and prev ~= nxt then
            text = doc.newline .. indent .. doc.unit .. doc.newline .. indent
            off = #doc.newline + #indent + #doc.unit
        else
            text = doc.newline .. indent
            off = #text
        end
        changes[i] = { cut, c, text }
        offsets[i] = off
    end
    edit(changes)
    -- Helix's insert_newline: a range that appends grows by the new text, one that inserts slides
    -- past it; `g` is how far the ranges before moved the text.
    local out, g = {}, 0
    for i, r in ipairs(rs) do
        local cut, c, text = changes[i][1], changes[i][2], changes[i][3]
        local shift = offsets[i] - (c - cut)
        if appending[i] then
            out[i] = range(r.anchor + g, r.head + shift + g)
        else
            out[i] = range(r.anchor + shift + g, r.head + shift + g)
        end
        g = g + #text - (c - cut)
    end
    doc.indented = true
    set(out, primary)
end)

command('insert_tab', 'Insert tab char', function()
    insert_text(function() return doc.unit end)
end)

command('delete_char_backward', 'Delete previous char', function()
    local buf = doc.buf
    local changes = {}
    for i, r in ipairs(doc.sel.ranges) do
        local c = cursor(buf, r)
        local p = buf:left(c)
        local bol = buf:line_start_of(c)
        local lead = buf:slice(bol, c)
        if doc.unit ~= '\t' and c > bol and lead:match('^ +$') then
            local w = #doc.unit
            local cut = (#lead - 1) % w + 1
            p = c - cut
        end
        local q = c
        local prev, nxt = buf:char(p), buf:char(c)
        if AUTO_PAIRS[prev] and AUTO_PAIRS[prev] == nxt and c - p == #prev then q = buf:right(c) end
        changes[i] = { p, q, '' }
    end
    edit(changes)
end)
command('delete_char_forward', 'Delete next char', function()
    local buf = doc.buf
    local changes = {}
    for i, r in ipairs(doc.sel.ranges) do
        local c = cursor(buf, r)
        changes[i] = { c, buf:right(c), '' }
    end
    edit(changes)
end)
command('delete_word_backward', 'Delete previous word', function()
    local buf = doc.buf
    local changes = {}
    for i, r in ipairs(doc.sel.ranges) do
        local c = cursor(buf, r)
        local moved = word_move(buf, range(c, c), 1, false, 'end', false)
        changes[i] = { math.min(from(moved), c), c, '' }
    end
    edit(changes)
end)
command('delete_word_forward', 'Delete next word', function()
    local buf = doc.buf
    local changes = {}
    for i, r in ipairs(doc.sel.ranges) do
        local c = cursor(buf, r)
        local moved = word_move(buf, range(c, c), 1, true, 'start', false)
        changes[i] = { c, math.max(to(moved), c), '' }
    end
    edit(changes)
end)
command('kill_to_line_start', 'Delete till start of line', function()
    local buf = doc.buf
    local changes = {}
    for i, r in ipairs(doc.sel.ranges) do
        local c = cursor(buf, r)
        local first = buf:first_non_ws(c)
        local start = (c > first) and first or buf:line_start_of(c)
        if c == buf:line_start_of(c) then start = buf:left(c) end
        changes[i] = { start, c, '' }
    end
    edit(changes)
end)
command('kill_to_line_end', 'Delete till end of line', function()
    local buf = doc.buf
    local changes = {}
    for i, r in ipairs(doc.sel.ranges) do
        local c = cursor(buf, r)
        local e = buf:line_end_of(c)
        if e == c then e = buf:right(c) end
        changes[i] = { c, e, '' }
    end
    edit(changes)
end)
command('completion', 'Invoke completion popup', function() end)

---------------------------------------------------------------------------------------------------
-- Pickers

local function open_at(path, line)
    local d, err = open(path)
    if not d then return fail(err) end
    jumplist.push()
    focus(d)
    if line then
        local pos = d.buf:bol(math.min(line, d.buf:line_count() - 1))
        set({ range(pos, pos) }, 1)
        align('center')
    end
end

local function list_files(dir)
    local files = {}
    for _, path in ipairs(coroutine.yield({ 'walk', dir, ignore = true, exclude = { '.git' } }) or {}) do
        if path:sub(-1) ~= '/' then table.insert(files, path) end
    end
    return files
end

local function file_picker(dir)
    local items = {}
    for _, path in ipairs(list_files(dir)) do
        local full = dir == '.' and path or dir .. '/' .. path
        table.insert(items, { label = path, path = full })
    end
    picker({
        items = items,
        paths = true,
        preview = function(item) return file_preview(item.path) end,
        accept = function(item) open_at(item.path) end,
    })
end

command('file_picker', 'Open file picker', function() file_picker('.') end)
command(
    'file_picker_in_current_directory',
    'Open file picker at current working directory',
    function() file_picker('.') end
)

local function explorer(dir)
    local items = { { label = '../', path = dir .. '/..', dir = true } }
    for _, line in ipairs(coroutine.yield({ 'walk', dir, depth = 1, ignore = true, exclude = { '.git' } }) or {}) do
        table.insert(items, { label = line, path = dir .. '/' .. line:gsub('/$', ''), dir = line:sub(-1) == '/' })
    end
    picker({
        items = items,
        preview = function(item)
            if item.dir then return { text = '<directory>' } end
            return file_preview(item.path)
        end,
        accept = function(item)
            if item.dir then return explorer(item.path) end
            open_at(item.path)
        end,
    })
end
command('file_explorer', 'Open file explorer in workspace root', function() explorer('.') end)
command(
    'file_explorer_in_current_buffer_directory',
    "Open file explorer at current buffer's directory",
    function() explorer(doc.file.path and doc.file.path:match('^(.*)/[^/]*$') or '.') end
)

-- Helix's buffer_picker: last focused first, filtered by path.
command('buffer_picker', 'Open buffer picker', function()
    local items = {}
    for _, d in ipairs(docs) do
        table.insert(items, { doc = d })
    end
    table.sort(items, function(a, b) return a.doc.focused > b.doc.focused end)
    picker({
        columns = {
            { name = 'id', text = function(item) return tostring(item.doc.id) end },
            {
                name = 'flags',
                text = function(item) return (modified(item.doc) and '+' or '') .. (item.doc == doc and '*' or '') end,
            },
            { name = 'path', text = function(item) return item.doc.name end },
        },
        primary = 3,
        items = items,
        preview = function(item)
            return {
                buf = item.doc.buf,
                tw = item.doc.tw,
                line = item.doc.buf:line_at(cursor(item.doc.buf, item.doc.sel.ranges[item.doc.sel.primary])),
            }
        end,
        accept = function(item) focus(item.doc) end,
    })
end)

-- Helix's jumplist_picker: newest first, filtered by path; contents are the jump's selected text.
command('jumplist_picker', 'Open jumplist picker', function()
    local items = {}
    for i = #jumplist.list, 1, -1 do
        local j = jumplist.list[i]
        local rs = jumplist.ranges(j)
        local fragments = {}
        for k, r in ipairs(rs) do
            fragments[k] = j.doc.buf:slice(from(r), to(r))
        end
        local line = j.doc.buf:line_at(cursor(j.doc.buf, rs[j.primary]))
        -- A cell shows its first line, as Helix's table does.
        table.insert(items, { jump = j, line = line, contents = table.concat(fragments, ' '):match('^[^\n]*') })
    end
    picker({
        columns = {
            { name = 'id', text = function(item) return tostring(item.jump.doc.id) end },
            { name = 'path', text = function(item) return item.jump.doc.name .. ':' .. (item.line + 1) end },
            { name = 'flags', text = function(item) return item.jump.doc == doc and ' (*)' or '' end },
            { name = 'contents', text = function(item) return item.contents end },
        },
        primary = 2,
        items = items,
        preview = function(item)
            local j = item.jump
            return { buf = j.doc.buf, tw = j.doc.tw, line = item.line }
        end,
        accept = function(item)
            focus(item.jump.doc)
            set(jumplist.ranges(item.jump), item.jump.primary)
        end,
    })
end)

command('changed_file_picker', 'Open changed file picker', function()
    local out = coroutine.yield({ 'run', 'git', 'status', '--porcelain', cwd = cwd })
    if not out or out.code ~= 0 then return fail('No changed files: not a git repository') end
    local items = {}
    for line in out.stdout:gmatch('[^\n]+') do
        local flag, path = line:sub(1, 2), line:sub(4)
        local kind = flag:find('%?') and '+' or flag:find('D') and '-' or '~'
        table.insert(items, { label = kind .. ' ' .. path, path = path })
    end
    picker({
        items = items,
        preview = function(item) return file_preview(item.path) end,
        accept = function(item) open_at(item.path) end,
    })
end)

command('global_search', 'Global search in workspace folder', function()
    picker({
        -- The query is the regex, searched again on every change, like Helix.
        search = function(regex)
            if regex == '' then return {} end
            local lines = coroutine.yield({
                'grep',
                cwd,
                regex:find('%u') and regex or '(?i)' .. regex,
                ignore = true,
                exclude = { '.git' },
                skip_binary = true,
            })
            local items = {}
            for _, l in ipairs(lines or {}) do
                local label = l.path .. ':' .. (l.line + 1) .. ': ' .. l.text:gsub('^%s+', '')
                table.insert(items, { label = label, path = l.path, line = l.line })
            end
            return items
        end,
        preview = function(item) return file_preview(item.path, item.line) end,
        accept = function(item) open_at(item.path, item.line) end,
    })
end)

command('last_picker', 'Open last picker', function()
    if not last_picker then return fail('no last picker') end
    picker(last_picker)
end)

---------------------------------------------------------------------------------------------------
-- Keymaps, from helix-term/src/keymap/default.rs. A list of { keys, command or menu }.

local menu, merge = keymap.menu, keymap.merge

local view = {
    { 'z c', 'align_view_center' },
    { 't', 'align_view_top' },
    { 'b', 'align_view_bottom' },
    { 'm', 'align_view_middle' },
    { 'k up', 'scroll_up' },
    { 'j down', 'scroll_down' },
    { 'C-b pageup', 'page_up' },
    { 'C-f pagedown', 'page_down' },
    { 'C-u backspace', 'page_cursor_half_up' },
    { 'C-d space', 'page_cursor_half_down' },
    { '/', 'search' },
    { '?', 'rsearch' },
    { 'n', 'search_next' },
    { 'N', 'search_prev' },
}

local normal = menu('Normal mode', {
    { 'h left', 'move_char_left' },
    { 'j down', 'move_visual_line_down' },
    { 'k up', 'move_visual_line_up' },
    { 'l right', 'move_char_right' },
    { 't', 'find_till_char' },
    { 'f', 'find_next_char' },
    { 'T', 'till_prev_char' },
    { 'F', 'find_prev_char' },
    { 'r', 'replace' },
    { 'R', 'replace_with_yanked' },
    { 'A-.', 'repeat_last_motion' },
    { '~', 'switch_case' },
    { '`', 'switch_to_lowercase' },
    { 'A-`', 'switch_to_uppercase' },
    { 'home', 'goto_line_start' },
    { 'end', 'goto_line_end' },
    { 'w', 'move_next_word_start' },
    { 'b', 'move_prev_word_start' },
    { 'e', 'move_next_word_end' },
    { 'W', 'move_next_long_word_start' },
    { 'B', 'move_prev_long_word_start' },
    { 'E', 'move_next_long_word_end' },
    { 'v', 'select_mode' },
    { 'G', 'goto_line' },
    {
        'g',
        menu('Goto', {
            { 'g', 'goto_file_start' },
            { '|', 'goto_column' },
            { 'e', 'goto_last_line' },
            { 'f', 'goto_file' },
            { 'h', 'goto_line_start' },
            { 'l', 'goto_line_end' },
            { 's', 'goto_first_nonwhitespace' },
            { 't', 'goto_window_top' },
            { 'c', 'goto_window_center' },
            { 'b', 'goto_window_bottom' },
            { 'a', 'goto_last_accessed_file' },
            { 'm', 'goto_last_modified_file' },
            { 'n', 'goto_next_buffer' },
            { 'p', 'goto_previous_buffer' },
            { 'k', 'move_line_up' },
            { 'j', 'move_line_down' },
            { '.', 'goto_last_modification' },
            { 'w', 'goto_word' },
        }),
    },
    { ':', 'command_mode' },
    { 'i', 'insert_mode' },
    { 'I', 'insert_at_line_start' },
    { 'a', 'append_mode' },
    { 'A', 'insert_at_line_end' },
    { 'o', 'open_below' },
    { 'O', 'open_above' },
    { 'd', 'delete_selection' },
    { 'A-d', 'delete_selection_noyank' },
    { 'c', 'change_selection' },
    { 'A-c', 'change_selection_noyank' },
    { 'C', 'copy_selection_on_next_line' },
    { 'A-C', 'copy_selection_on_prev_line' },
    { 's', 'select_regex' },
    { 'A-s', 'split_selection_on_newline' },
    { 'A-minus', 'merge_selections' },
    { 'A-_', 'merge_consecutive_selections' },
    { 'S', 'split_selection' },
    { ';', 'collapse_selection' },
    { 'A-;', 'flip_selections' },
    { '%', 'select_all' },
    { 'x', 'extend_line_below' },
    { 'X', 'extend_to_line_bounds' },
    { 'A-x', 'shrink_to_line_bounds' },
    {
        'm',
        menu('Match', {
            { 'm', 'match_brackets' },
            { 's', 'surround_add' },
            { 'r', 'surround_replace' },
            { 'd', 'surround_delete' },
            { 'a', 'select_textobject_around' },
            { 'i', 'select_textobject_inner' },
        }),
    },
    {
        '[',
        menu('Left bracket', {
            { 'p', 'goto_prev_paragraph' },
            { 'space', 'add_newline_above' },
        }),
    },
    {
        ']',
        menu('Right bracket', {
            { 'p', 'goto_next_paragraph' },
            { 'space', 'add_newline_below' },
        }),
    },
    { '/', 'search' },
    { '?', 'rsearch' },
    { 'n', 'search_next' },
    { 'N', 'search_prev' },
    { '*', 'search_selection_detect_word_boundaries' },
    { 'A-*', 'search_selection' },
    { 'u', 'undo' },
    { 'U', 'redo' },
    { 'A-u', 'earlier' },
    { 'A-U', 'later' },
    { 'y', 'yank' },
    { 'p', 'paste_after' },
    { 'P', 'paste_before' },
    { 'Q', 'record_macro' },
    { 'q', 'replay_macro' },
    { '>', 'indent' },
    { '<', 'unindent' },
    { 'J', 'join_selections' },
    { 'A-J', 'join_selections_space' },
    { 'K', 'keep_selections' },
    { 'A-K', 'remove_selections' },
    { ',', 'keep_primary_selection' },
    { 'A-,', 'remove_primary_selection' },
    { '&', 'align_selections' },
    { '_', 'trim_selections' },
    { '(', 'rotate_selections_backward' },
    { ')', 'rotate_selections_forward' },
    { 'A-(', 'rotate_selection_contents_backward' },
    { 'A-)', 'rotate_selection_contents_forward' },
    { 'A-:', 'ensure_selections_forward' },
    { 'esc', 'normal_mode' },
    { 'C-b pageup', 'page_up' },
    { 'C-f pagedown', 'page_down' },
    { 'C-u', 'page_cursor_half_up' },
    { 'C-d', 'page_cursor_half_down' },
    { 'C-c', 'toggle_comments' },
    { 'C-i tab', 'jump_forward' },
    { 'C-o', 'jump_backward' },
    { 'C-s', 'save_selection' },
    {
        'space',
        menu('Space', {
            { 'f', 'file_picker' },
            { 'F', 'file_picker_in_current_directory' },
            { 'e', 'file_explorer' },
            { '.', 'file_explorer_in_current_buffer_directory' },
            { 'b', 'buffer_picker' },
            { 'j', 'jumplist_picker' },
            { 'g', 'changed_file_picker' },
            { "'", 'last_picker' },
            { 'y', 'yank_to_clipboard' },
            { 'Y', 'yank_main_selection_to_clipboard' },
            { 'p', 'paste_clipboard_after' },
            { 'P', 'paste_clipboard_before' },
            { 'R', 'replace_selections_with_clipboard' },
            { '/', 'global_search' },
            { 'c', 'toggle_comments' },
            { '?', 'command_palette' },
        }),
    },
    { 'z', menu('View', view) },
    { 'Z', menu('View', view, true) },
    { '"', 'select_register' },
    { '|', 'shell_pipe' },
    { 'A-|', 'shell_pipe_to' },
    { '!', 'shell_insert_output' },
    { 'A-!', 'shell_append_output' },
    { '$', 'shell_keep_pipe' },
    { 'C-a', 'increment' },
    { 'C-z', 'suspend' },
    { 'C-x', 'decrement' },
    { '.', 'repeat_insert' },
})

local select = merge(
    normal,
    menu('Select mode', {
        { 'h left', 'extend_char_left' },
        { 'j down', 'extend_visual_line_down' },
        { 'k up', 'extend_visual_line_up' },
        { 'l right', 'extend_char_right' },
        { 'w', 'extend_next_word_start' },
        { 'b', 'extend_prev_word_start' },
        { 'e', 'extend_next_word_end' },
        { 'W', 'extend_next_long_word_start' },
        { 'B', 'extend_prev_long_word_start' },
        { 'E', 'extend_next_long_word_end' },
        { 'n', 'extend_search_next' },
        { 'N', 'extend_search_prev' },
        { 't', 'extend_till_char' },
        { 'f', 'extend_next_char' },
        { 'T', 'extend_till_prev_char' },
        { 'F', 'extend_prev_char' },
        { 'home', 'extend_to_line_start' },
        { 'end', 'extend_to_line_end' },
        { 'esc', 'exit_select_mode' },
        { 'v', 'normal_mode' },
        {
            'g',
            menu('Goto', {
                { 'g', 'extend_to_file_start' },
                { '|', 'extend_to_column' },
                { 'e', 'extend_to_last_line' },
                { 'k', 'extend_line_up' },
                { 'j', 'extend_line_down' },
                { 'w', 'extend_to_word' },
            }),
        },
    })
)

local insert = menu('Insert mode', {
    { 'esc', 'normal_mode' },
    { 'C-s', 'commit_undo_checkpoint' },
    { 'C-r', 'insert_register' },
    { 'C-w A-backspace', 'delete_word_backward' },
    { 'A-d A-del', 'delete_word_forward' },
    { 'C-u', 'kill_to_line_start' },
    { 'C-k', 'kill_to_line_end' },
    { 'C-h backspace S-backspace', 'delete_char_backward' },
    { 'C-d del', 'delete_char_forward' },
    { 'C-j ret', 'insert_newline' },
    { 'tab S-tab', 'insert_tab' },
    { 'up', 'move_visual_line_up' },
    { 'down', 'move_visual_line_down' },
    { 'left', 'move_char_left' },
    { 'right', 'move_char_right' },
    { 'pageup', 'page_up' },
    { 'pagedown', 'page_down' },
    { 'home', 'goto_line_start' },
    { 'end', 'goto_line_end_newline' },
})

local keymaps = { normal = normal, select = select, insert = insert }

-- Helix lists the keys of an entry in the order of its KeyCode enum: named keys, then chars.
local KEY_ORDER = {
    backspace = 1,
    ret = 2,
    left = 3,
    right = 4,
    up = 5,
    down = 6,
    home = 7,
    ['end'] = 8,
    pageup = 9,
    pagedown = 10,
    tab = 11,
    del = 12,
    insert = 13,
    esc = 1000,
}

local function key_rank(name)
    local base = name:gsub('^[CAS]%-', ''):gsub('^[CAS]%-', '')
    if KEY_ORDER[base] then return KEY_ORDER[base], '' end
    if base == 'space' then
        base = ' '
    elseif base == 'minus' then
        base = '-'
    end
    return 100, base
end

local function info(node)
    return keymap.info(node, function(name) return (commands[name] or {}).doc or name end, function(names)
        table.sort(names, function(a, b)
            local ra, ca = key_rank(a)
            local rb, cb = key_rank(b)
            if ra ~= rb then return ra < rb end
            return ca < cb
        end)
        return table.concat(names, ', ')
    end)
end

---------------------------------------------------------------------------------------------------
-- The command line

local typed = {}

local function typable(name, aliases, doc_text, fn)
    local t = { name = name, aliases = aliases, doc = doc_text, fn = fn }
    table.insert(typed, t)
    typed[name] = t
    for _, alias in ipairs(aliases) do
        typed[alias] = t
    end
end

local function quit_all(force)
    if not force then
        local names = unsaved()
        if #names > 0 then
            return fail(
                string.format(
                    "'quit': %d unsaved buffer%s remaining: [%s]",
                    #names,
                    #names == 1 and '' or 's',
                    table.concat(names, ', ')
                )
            )
        end
    end
    quit = true
end

local function write_cmd(args, force, then_close)
    local message, err = write(doc, args[1], force)
    if not message then return fail(err) end
    notify(message)
    if then_close then close(doc) end
    return true
end

local function write_all(force)
    for _, d in ipairs(docs) do
        if d.file.path and modified(d) then
            local message, err = write(d, nil, force)
            if not message then
                fail(err)
                return false
            end
        end
    end
    return true
end

typable('exit', {}, 'Close the current view.', function() quit_all(false) end)
typable('exit!', {}, 'Force close the current view, ignoring unsaved changes.', function() quit_all(true) end)
typable('quit', { 'q' }, 'Close the current view.', function() quit_all(false) end)
typable('quit!', { 'q!' }, 'Force close the current view, ignoring unsaved changes.', function() quit_all(true) end)
typable('open', { 'o', 'edit', 'e' }, 'Open a file from disk into the current view.', function(args)
    if #args == 0 then return file_picker('.') end
    for _, path in ipairs(args) do
        open_at(path)
    end
end)
typable('buffer-close', { 'bc', 'bclose' }, 'Close the current buffer.', function()
    if modified(doc) then return fail('cannot close buffer: unsaved changes') end
    close(doc)
end)
typable(
    'buffer-close!',
    { 'bc!', 'bclose!' },
    'Close the current buffer forcefully, ignoring unsaved changes.',
    function() close(doc) end
)
typable('buffer-close-others', { 'bco', 'bcloseother' }, 'Close all buffers but the currently focused one.', function()
    for i = #docs, 1, -1 do
        if docs[i] ~= doc and not modified(docs[i]) then jumplist.forget(table.remove(docs, i)) end
    end
end)
typable('buffer-close-all', { 'bca', 'bcloseall' }, 'Close all buffers without quitting.', function()
    if #unsaved() > 0 then return fail('cannot close buffers: unsaved changes') end
    local all = {}
    for _, d in ipairs(docs) do
        table.insert(all, d)
    end
    for _, d in ipairs(all) do
        close(d)
    end
end)
typable(
    'buffer-next',
    { 'bn', 'bnext' },
    'Goto next buffer.',
    function() commands.goto_next_buffer.fn({ count = 1 }) end
)
typable(
    'buffer-previous',
    { 'bp', 'bprev' },
    'Goto previous buffer.',
    function() commands.goto_previous_buffer.fn({ count = 1 }) end
)
typable(
    'write',
    { 'w' },
    'Write changes to disk. Accepts an optional path (:write some/path.txt)',
    function(args) write_cmd(args, false) end
)
typable(
    'write!',
    { 'w!' },
    'Force write changes to disk creating necessary subdirectories. Accepts an optional path (:write! some/path.txt)',
    function(args) write_cmd(args, true) end
)
typable(
    'write-buffer-close',
    { 'wbc' },
    'Write changes to disk and closes the buffer. Accepts an optional path (:write-buffer-close some/path.txt)',
    function(args) write_cmd(args, false, true) end
)
typable('new', { 'n' }, 'Create a new scratch buffer.', function() focus(new_doc(File.new(gauchito.buf.new('\n')))) end)
typable(
    'indent-style',
    {},
    "Set the indentation style for editing. ('t' for tabs or 1-16 for number of spaces.)",
    function(args)
        local arg = args[1]
        if not arg then return notify(doc.unit == '\t' and 'tabs' or (#doc.unit .. ' spaces')) end
        local spaces = math.tointeger(tonumber(arg))
        if arg == 't' or arg == 'tabs' then
            doc.unit = '\t'
        elseif spaces then
            doc.unit = string.rep(' ', spaces)
        else
            fail('invalid indent style')
        end
    end
)
typable(
    'earlier',
    { 'ear' },
    'Jump back to an earlier point in edit history. Accepts a number of steps or a time span.',
    function(args) jump_history(History.earlier, tonumber(args[1]) or 1, 'Already at oldest change') end
)
typable(
    'later',
    { 'lat' },
    'Jump to a later point in edit history. Accepts a number of steps or a time span.',
    function(args) jump_history(History.later, tonumber(args[1]) or 1, 'Already at newest change') end
)
typable(
    'write-quit',
    { 'wq', 'x' },
    'Write changes to disk and close the current view. Accepts an optional path (:wq some/path.txt)',
    function(args)
        if write_cmd(args, false) then quit_all(false) end
    end
)
typable(
    'write-quit!',
    { 'wq!', 'x!' },
    'Write changes to disk and close the current view forcefully. Accepts an optional path (:wq! some/path.txt)',
    function(args)
        if write_cmd(args, true) then quit_all(true) end
    end
)
typable('write-all', { 'wa' }, 'Write changes from all buffers to disk.', function() write_all(false) end)
typable(
    'write-all!',
    { 'wa!' },
    'Forcefully write changes from all buffers to disk creating necessary subdirectories.',
    function() write_all(true) end
)
typable('write-quit-all', { 'wqa', 'xa' }, 'Write changes from all buffers to disk and close all views.', function()
    if write_all(false) then quit_all(false) end
end)
typable(
    'write-quit-all!',
    { 'wqa!', 'xa!' },
    'Write changes from all buffers to disk and close all views forcefully (ignoring unsaved changes).',
    function()
        write_all(true)
        quit_all(true)
    end
)
typable('quit-all', { 'qa' }, 'Close all views.', function() quit_all(false) end)
typable('quit-all!', { 'qa!' }, 'Force close all views ignoring unsaved changes.', function() quit_all(true) end)
typable(
    'yank-join',
    {},
    'Yank joined selections. A separator can be provided as first argument. Default value is newline.',
    function(args) write_register('"', { table.concat(fragments(), args[1] or doc.newline) }) end
)
typable(
    'clipboard-yank',
    {},
    'Yank main selection into system clipboard.',
    function() write_register('+', { fragment(doc.sel.ranges[doc.sel.primary]) }) end
)
typable(
    'clipboard-yank-join',
    {},
    'Yank joined selections into system clipboard. A separator can be provided as first argument. Default value is newline.',
    function(args) write_register('+', { table.concat(fragments(), args[1] or doc.newline) }) end
)
typable(
    'clipboard-paste-after',
    {},
    'Paste system clipboard after selections.',
    function() paste({ count = 1 }, false, read_register('+')) end
)
typable(
    'clipboard-paste-before',
    {},
    'Paste system clipboard before selections.',
    function() paste({ count = 1 }, true, read_register('+')) end
)
typable(
    'clipboard-paste-replace',
    {},
    'Replace selections with content of system clipboard.',
    function() replace_with(read_register('+'), 1) end
)
typable('change-current-directory', { 'cd' }, 'Change the current working directory.', function(args)
    local dir = args[1] or '~'
    local out = coroutine.yield({ 'run', 'sh', '-c', 'cd ' .. dir .. ' && pwd', cwd = cwd })
    if not out or out.code ~= 0 then return fail('cd: ' .. dir .. ': No such file or directory') end
    cwd = out.stdout:gsub('\n$', '')
    cwd_name = cwd:match('[^/]+$') or cwd
    notify('Current working directory is now ' .. cwd)
end)
typable('show-directory', { 'pwd' }, 'Show the current working directory.', function() notify(cwd) end)
typable('character-info', { 'char' }, 'Get info about the character under the primary cursor.', function()
    local buf = doc.buf
    local c = cursor(buf, doc.sel.ranges[doc.sel.primary])
    local g = buf:slice(c, buf:right(c))
    local codes = {}
    for _, code in utf8.codes(g) do
        table.insert(codes, string.format('U+%04x', code))
    end
    local bytes = {}
    for i = 1, #g do
        table.insert(bytes, string.format('%02x', g:byte(i)))
    end
    local printable = g == '\n' and '\\n' or g == '\t' and '\\t' or g
    if #g == 1 then
        notify(string.format('"%s" (%s) Dec %d Hex %s', printable, codes[1], g:byte(), bytes[1]))
    else
        notify(string.format('"%s" (%s) Hex %s', printable, table.concat(codes, ' '), table.concat(bytes, ' ')))
    end
end)
typable('reload', { 'rl' }, 'Discard changes and reload from the source file.', function()
    local ok, err = reload(doc)
    if not ok then fail(err) end
end)
typable('reload-all', { 'rla' }, 'Discard changes and reload all documents from the source files.', function()
    for _, d in ipairs(docs) do
        if d.file.path then reload(d) end
    end
end)
typable('update', { 'u' }, 'Write changes only if the file has been modified.', function()
    if modified(doc) then write_cmd({}, false) end
end)
typable('goto', { 'g' }, 'Goto line number.', function(args)
    local n = tonumber(args[1])
    if n then goto_line({ count = n, has_count = true }, false) end
end)
typable('sort', {}, 'Sort ranges in selection.', function(args)
    if #doc.sel.ranges == 1 then
        return fail("'sort': Sorting requires multiple selections. Hint: split selection first")
    end
    local values = fragments()
    table.sort(values)
    if args[1] == '-r' or args[1] == '--reverse' then
        local reversed = {}
        for i = #values, 1, -1 do
            table.insert(reversed, values[i])
        end
        values = reversed
    end
    replace_each(function(_, i) return values[i] end)
end)
typable('insert-output', {}, 'Run shell command, inserting output before each selection.', function(args)
    queue, replaying = {}, {}
    local output, err = shell(table.concat(args, ' '))
    if not output then return fail(err) end
    local changes = {}
    for i, r in ipairs(doc.sel.ranges) do
        changes[i] = { from(r), from(r), output }
    end
    edit(changes)
end)
typable('append-output', {}, 'Run shell command, appending output after each selection.', function(args)
    local output, err = shell(table.concat(args, ' '))
    if not output then return fail(err) end
    local changes = {}
    for i, r in ipairs(doc.sel.ranges) do
        changes[i] = { to(r), to(r), output }
    end
    edit(changes)
end)
typable('pipe', { '|' }, 'Pipe each selection to the shell command.', function(args)
    local cmd = table.concat(args, ' ')
    local outputs = {}
    for i, r in ipairs(doc.sel.ranges) do
        local output, err = shell(cmd, fragment(r))
        if not output then return fail(err) end
        outputs[i] = output
    end
    replace_each(function(_, i) return outputs[i] end)
end)
typable('pipe-to', {}, 'Pipe each selection to the shell command, ignoring output.', function(args)
    for _, r in ipairs(doc.sel.ranges) do
        shell(table.concat(args, ' '), fragment(r))
    end
end)
typable('run-shell-command', { 'sh', '!' }, 'Run a shell command', function(args)
    local output, err = shell(table.concat(args, ' '))
    if not output then return fail(err) end
    notify(output:gsub('\n$', ''):gsub('\n', ' '))
end)
typable('clear-register', {}, 'Clear given register. If no argument is provided, clear all registers.', function(args)
    if args[1] then
        registers[args[1]] = nil
    else
        registers = {}
    end
end)
typable('redraw', {}, 'Clear and re-render the whole UI', function() end)
typable('move', { 'mv' }, 'Move the current buffer and its corresponding file to a different path', function(args)
    local target = args[1]
    if not target or not doc.file.path then return fail('move needs a path') end
    local out = coroutine.yield({ 'run', 'mv', doc.file.path, target, cwd = cwd })
    if not out or out.code ~= 0 then return fail(out and out.stderr or 'mv failed') end
    doc.file.path, doc.name = relative(target), relative(target)
    doc.file.stamp = coroutine.yield({ 'stat', doc.file.path })
end)
typable('read', { 'r' }, 'Load a file into buffer', function(args)
    if not args[1] then return fail('read needs a path') end
    local bytes, err = coroutine.yield({ 'read', args[1] })
    if not bytes then return fail(err) end
    local changes = {}
    for i, r in ipairs(doc.sel.ranges) do
        changes[i] = { from(r), from(r), bytes }
    end
    edit(changes)
end)
typable('echo', {}, 'Prints the given arguments to the statusline.', function(args) notify(table.concat(args, ' ')) end)
typable('noop', {}, 'Does nothing.', function() end)

local function run_typed(line)
    local args = {}
    for word in line:gmatch('%S+') do
        table.insert(args, word)
    end
    local name = table.remove(args, 1)
    if not name then return end
    if tonumber(name) then return goto_line({ count = tonumber(name), has_count = true }, mode == 'select') end
    local t = typed[name]
    if not t then return fail("no such command: '" .. name .. "'") end
    t.fn(args)
end

local names

-- Commands that start with `text` first, then the ones that match it fuzzily, like Helix.
local function command_names(text)
    if text:find('%s') then return {} end
    if not names then
        local list = {}
        for i, t in ipairs(typed) do
            list[i] = t.name
        end
        names = gauchito.matcher.new(list)
    end
    local out, seen = {}, {}
    for _, t in ipairs(typed) do
        if t.name:sub(1, #text) == text then
            table.insert(out, t.name)
            seen[t.name] = true
        end
    end
    for _, hit in ipairs((coroutine.yield({ 'match', names, text, #typed }))) do
        local name = typed[hit.index].name
        if not seen[name] then table.insert(out, name) end
    end
    return out
end

command('command_mode', 'Enter command mode', function()
    local line = prompt(':', {
        complete = command_names,
        doc = function(text)
            local name = text:match('^(%S+)')
            local t = name and typed[name]
            if not t then return nil end
            local lines = { t.doc }
            if #t.aliases > 0 then table.insert(lines, 'Aliases: ' .. table.concat(t.aliases, ', ')) end
            return lines
        end,
    })
    if line then run_typed(line) end
end)

command('suspend', 'Suspend and return to shell', function() coroutine.yield({ 'suspend' }) end)

command('command_palette', 'Open command palette', function()
    local bound = {}
    local function walk(node, prefix)
        for _, entry in ipairs(node.entries) do
            local key = entry[1]:match('%S+')
            if type(entry[2]) == 'table' then
                walk(entry[2], prefix .. key)
            elseif not bound[entry[2]] then
                bound[entry[2]] = prefix .. key
            end
        end
    end
    walk(keymaps[mode] or normal, '')
    local names = {}
    for name in pairs(commands) do
        table.insert(names, name)
    end
    table.sort(names)
    local items = {}
    for _, name in ipairs(names) do
        local c = commands[name]
        local keys = bound[name] and (' (' .. bound[name] .. ')') or ''
        table.insert(items, { label = name .. keys .. '  ' .. c.doc, name = name })
    end
    picker({
        items = items,
        accept = function(item) commands[item.name].fn({ count = 1 }) end,
    })
end)

command('goto_file', 'Goto files/URLs in selections', function()
    local buf = doc.buf
    for _, r in ipairs(doc.sel.ranges) do
        local path = fragment(r)
        if #path <= 1 then
            local c = cursor(buf, r)
            local line, bol = buf:line(buf:line_at(c)), buf:line_start_of(c)
            for s, word, e in line:gmatch('()([%w_%./~%-]+)()') do
                if bol + s - 1 <= c and c < bol + e - 1 then path = word end
            end
        end
        path = path:gsub('^%s+', ''):gsub('%s+$', '')
        if path ~= '' then open_at(path) end
    end
end)

command('repeat_insert', 'Repeat last insert', function(cx)
    if not last_insert then return end
    local list = {}
    for _ = 1, cx.count do
        for _, k in ipairs(last_insert) do
            table.insert(list, k)
        end
    end
    for i = #list, 1, -1 do
        table.insert(queue, 1, list[i])
    end
end)

---------------------------------------------------------------------------------------------------
-- Running keys

local function run(name, cx)
    local c = commands[name]
    if not c then return fail('unknown command ' .. name) end
    previous_goals = c.vertical and goals or nil
    goals = nil
    local ok, err = pcall(c.fn, cx)
    if not ok then fail(tostring(err)) end
end

local reader = keymap.reader({ count = true })

local function handle(key)
    status = nil
    local root = keymaps[mode]
    while true do
        local hit = reader:feed(root, key)
        if hit == false then
            pending = nil
            return
        end
        if hit then
            if not reader.typed then pending = nil end
            local cx = { count = hit.count, has_count = hit.has_count }
            cx.register, register_next = register_next, nil
            local was = mode
            run(hit.command, cx)
            if was ~= 'insert' and mode == 'insert' then capture = hit.keys end
            if not reader.typed or quit then
                reader:reset()
                pending = nil
                return
            end
        end
        local keys = ''
        for _, name in ipairs(reader.typed) do
            keys = keys .. shown(name)
        end
        pending = { keys = keys, info = reader.node ~= root and info(reader.node) or nil }
        key = next_key()
    end
end

local function handle_insert(key)
    status = nil
    if capture then table.insert(capture, key) end
    if completion.key(key) then return end
    local name = keymap.name(key)
    local entry = insert.map[name]
    local typed = false
    if entry then
        if entry[2] ~= 'insert_newline' and entry[2] ~= 'normal_mode' then doc.indented = false end
        run(entry[2], { count = 1 })
    elseif key.ch and not key.ctrl and not key.alt then
        doc.indented = false
        local ok, err = pcall(insert_char, key.ch)
        if not ok then fail(tostring(err)) end
        typed = true
    end
    completion.update(typed)
end

-- The text on screen cell x, y, or nil off it.
local function pos_on_screen(x, y)
    if picking or prompting or y >= screen.height or x < text_left then return nil end
    local view = doc.view
    local n, k = view:from_top(y)
    return view:byte_at(n, k, math.max(x - text_left - view:rows(n)[k].x, 0))
end

-- The start of the row at screen row y, when x is on the gutter.
local function row_on_gutter(x, y)
    if picking or prompting or y >= screen.height or x >= text_left then return nil end
    local view = doc.view
    local n, k = view:from_top(y)
    return view:byte_at(n, k, 0)
end

-- From handle_mouse_event in helix-term/src/ui/editor.rs: a click puts a cursor, alt adds one and
-- select mode extends; a drag extends the primary; letting go of a drag yanks it to `*`, which a
-- middle click pastes; letting go of a right click on the gutter puts the cursor at the start of
-- that row, where Helix also edits a breakpoint; the wheel scrolls `scroll-lines`.
local mouse_down

on_mouse = function(m)
    if m.action == 'scroll' then
        if m.direction == 'up' or m.direction == 'down' then
            scroll((m.direction == 'up' and -1 or 1) * SCROLL_LINES, false)
        end
        return
    end
    local pos = pos_on_screen(m.x, m.y)
    local rs, primary = ranges()
    if m.button == 'left' and m.action == 'press' and pos then
        if m.alt then
            table.insert(rs, range(pos, pos))
            set(rs, #rs)
        elseif mode == 'select' then
            set({ put_cursor(doc.buf, rs[primary], pos, true) }, 1)
        else
            set({ range(pos, pos) }, 1)
        end
        mouse_down = doc.sel.ranges[doc.sel.primary]
    elseif m.button == 'left' and m.action == 'drag' and pos then
        rs[primary] = put_cursor(doc.buf, rs[primary], pos, true)
        set(rs, primary)
    elseif m.button == 'left' and m.action == 'release' then
        local r = rs[primary]
        if mouse_down and (r.anchor ~= mouse_down.anchor or r.head ~= mouse_down.head) then
            write_register('*', { fragment(r) })
        end
        mouse_down = nil
    elseif m.button == 'middle' and m.action == 'press' and pos then
        set({ range(pos, pos) }, 1)
        paste({ count = 1 }, true, read_register('*'))
    elseif m.button == 'right' and m.action == 'release' then
        local start = row_on_gutter(m.x, m.y)
        if start then set({ range(start, start) }, 1) end
    end
end

return function()
    cwd = gauchito.cwd
    cwd_name = cwd:match('[^/]+$') or cwd
    local loaded = 0
    for _, path in ipairs(gauchito.argv) do
        local d, err = open(path)
        if d then
            loaded = loaded + 1
        else
            fail(err)
        end
    end
    if #docs == 0 then new_doc(File.new(gauchito.buf.new('\n'))) end
    focus(docs[1])
    jumplist.push()
    jumplist.current = 0
    if not status and loaded > 0 then notify(string.format('Loaded %d file%s.', loaded, loaded == 1 and '' or 's')) end

    gauchito.mouse(true)
    while not quit do
        idle = true
        local key = next_key()
        idle = false
        if mode == 'insert' then
            handle_insert(key)
            if mode == 'insert' then settle() end
        else
            handle(key)
            if not quit then
                settle()
                if mode ~= 'insert' then commit() end
            end
        end
    end
end
