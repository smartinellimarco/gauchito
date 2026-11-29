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

    -- A rounded line border around `f` with `title` on its top edge. Answers the region inside it.
    function ui.box(f, title)
        title = title or ''
        local inner = math.max(f.w - 2, 0)
        f:clear()
        f:text(0, 0, '╭' .. title .. string.rep('─', inner - width(title)) .. '╮')
        for y = 1, f.h - 2 do
            f:text(0, y, '│' .. string.rep(' ', inner) .. '│')
        end
        if f.h > 1 then f:text(0, f.h - 1, '╰' .. string.rep('─', inner) .. '╯') end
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

    function keymap.menu(title, entries)
        local node = { title = title, entries = entries, map = {} }
        for _, entry in ipairs(entries) do
            for name in entry[1]:gmatch('%S+') do
                node.map[name] = entry
            end
        end
        return node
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

    -- A reader walks menus as keys arrive. Digits before the first key say how many times, as in
    -- Helix and Vim.
    --
    -- `feed(root, key)` answers nil while it waits for more keys, false for a key nothing is bound
    -- to, and otherwise { command, count, has_count }. While it waits, `node` is the menu it is in.
    local Reader = {}
    Reader.__index = Reader

    function keymap.reader() return setmetatable({}, Reader) end

    function Reader:reset()
        self.node, self.count, self.counting = nil, nil, nil
    end

    function Reader:feed(root, key)
        local name = keymap.name(key)
        if not self.node then
            self.node, self.counting = root, true
        end
        if self.counting and name:match(self.count and '^%d$' or '^[1-9]$') then
            self.count = (self.count or 0) * 10 + tonumber(name)
            return nil
        end
        self.counting = false
        local entry = self.node.map[name]
        if not entry then
            self:reset()
            return false
        end
        if is_menu(entry[2]) then
            self.node = entry[2]
            return nil
        end
        local hit = { command = entry[2], count = self.count or 1, has_count = self.count ~= nil }
        self:reset()
        return hit
    end
end

-- A line of text after a `label`, edited with insert mode's keys. It is fed one key at a time and
-- says when the line is accepted or cancelled.
--
-- `complete(text)` gives what the menu offers for the last word, chosen and taken with the keys of
-- the completion menu, and `change(text)` runs on every edit.
local Prompt = {}
do
    Prompt.__index = Prompt

    function Prompt.new(opts)
        local text = opts.text or ''
        local p = setmetatable({
            label = opts.label or '',
            text = text,
            pos = #text,
            complete = opts.complete,
            change = opts.change,
        }, Prompt)
        p:offer()
        return p
    end

    local function back(text, pos) return utf8.offset(text, -1, pos + 1) - 1 end

    local function last_word(text) return text:match('(%S*)$') end

    -- The menu for the text as it is: nothing on an empty line, and never the word already typed.
    function Prompt:offer()
        self.completions, self.choice, self.offset = {}, 1, 0
        if not self.complete or self.text == '' then return end

        local word = last_word(self.text)
        for _, item in ipairs(self.complete(self.text)) do
            if item ~= word then table.insert(self.completions, item) end
        end
    end

    function Prompt:edit(text, pos)
        self.text, self.pos = text, pos
        if self.change then self.change(text) end
        self:offer()
    end

    -- The chosen item in place of the last word.
    function Prompt:take()
        local item = self.completions[self.choice]
        local text = self.text:sub(1, #self.text - #last_word(self.text)) .. item
        self.text, self.pos = text, #text
        if self.change then self.change(text) end
        self.completions = {}
    end

    function Prompt:feed(key)
        local name = keymap.name(key)
        local count = #self.completions

        if name == 'C-c' then return 'cancel' end
        if name == 'ret' then return 'accept' end

        if count > 0 and name == 'C-n' then
            self.choice = self.choice % count + 1
        elseif count > 0 and name == 'C-p' then
            self.choice = (self.choice - 2) % count + 1
        elseif count > 0 and name == 'C-y' then
            self:take()
        elseif count > 0 and name == 'C-e' then
            self.completions = {}
        elseif name == 'backspace' and self.pos > 0 then
            local start = back(self.text, self.pos)
            self:edit(self.text:sub(1, start) .. self.text:sub(self.pos + 1), start)
        elseif name == 'C-w' then
            local start = self.text:sub(1, self.pos):find('[^%s]*%s*$') - 1
            self:edit(self.text:sub(1, start) .. self.text:sub(self.pos + 1), start)
        elseif key.ch and not key.ctrl and not key.alt then
            self:edit(self.text:sub(1, self.pos) .. key.ch .. self.text:sub(self.pos + 1), self.pos + #key.ch)
        end
    end

    -- Into row 0 of `f`, across it, in `style`. Answers the cell of the cursor.
    function Prompt:draw(f, style)
        ui.bar(f, 0, self.label .. self.text, nil, style)
        return gauchito.width(self.label) + gauchito.width(self.text:sub(1, self.pos)), 0
    end

    -- Where the last word starts on screen, for the menu to sit under it.
    function Prompt:word_x()
        local before = self.text:sub(1, #self.text - #last_word(self.text))
        return gauchito.width(self.label) + gauchito.width(before)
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
        if name == 'C-c' then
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

    local function lower_then_upper(buf, left, right)
        return buf:char(left):match('^%l$') ~= nil and buf:char(right):match('^%u$') ~= nil
    end

    local function in_subword(buf, at)
        return buf:char_class(at, TextObject.word_chars) == 'word' and buf:char(at) ~= '_'
    end

    -- A subword around `pos`, cut where the subword motions cut; around it, the `_` after it, or
    -- the one before when there is none after.
    function TextObject.subword(buf, pos, inside)
        if not in_subword(buf, pos) then return nil end

        local s, e = pos, buf:right(pos)
        while s > 0 and in_subword(buf, buf:left(s)) and not lower_then_upper(buf, buf:left(s), s) do
            s = buf:left(s)
        end
        while e < buf:len() and in_subword(buf, e) and not lower_then_upper(buf, buf:left(e), e) do
            e = buf:right(e)
        end

        if inside then return s, e end

        if e < buf:len() and buf:char(e) == '_' then return s, buf:right(e) end
        if s > 0 and buf:char(buf:left(s)) == '_' then return buf:left(s), e end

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
-- Opening and saving never copy the text into Lua.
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
end

-- Helix's char_is_word: letters, digits and `_`.
local WORD = '_'

local SCROLLOFF = 5
local SCROLL_LINES = 3
local WRAP = '↪ '
local INDENT_GUIDE_SKIP = 1
local INSERT_CURSOR = 'bar'

-- TODO: with tree-sitter, no pair inside a string or a comment, and the pairs of each language.
local AUTO_PAIRS = { ['('] = ')', ['['] = ']', ['{'] = '}', ["'"] = "'", ['"'] = '"', ['`'] = '`' }
local MODES = { normal = 'NOR', insert = 'INS', visual = 'VIS' }

-- `made` numbers documents as Helix's DocumentId does, and `focused` orders them by last focus.
local docs, made, focused = {}, 0, 0
local doc
local mode = 'normal'
local registers = {}
local macro, replaying
local status
local queue = {}
local recording
local cwd, cwd_name = '.', '.'
-- Helix's JumpList (helix-view/src/view.rs): `current` counts the jumps before where you stand, so
-- it equals #list at the head. 30 is JUMP_LIST_CAPACITY.
local jumplist = { list = {}, current = 0, capacity = 30 }
-- Jumps are marks, so they stay on their text through any edit.
local JUMPS = gauchito.ns()
local screen = { width = 80, height = 22 }
-- Where the text starts on screen, past the gutter, for the mouse.
local text_left = 0
local quit = false
local pending, prompting, picking, labels
local goals, previous_goals
local last_picker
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

-- Matches of `regex` from `from` to `to`, the whole text by default, with Helix's smart case and
-- `^` and `$` at every line, and the regex's error when it doesn't parse.
local function matches(regex, from_pos, to_pos)
    if regex == '' then return {} end
    regex = (regex:find('%u') and '(?m)' or '(?mi)') .. regex
    local spans, err = coroutine.yield({ 'search', doc.buf, regex, from_pos, to_pos })
    return spans or {}, err
end

-- A mark keeps from and to; `data` says whether the range faced backward and the column of its
-- cursor. A jump whose text was deleted lands on that column of the line where the text was, as
-- Vim keeps a jump in deleted lines on the first line after them.
function jumplist.ranges(j)
    local buf = j.doc.buf
    local rs = {}
    for i, m in ipairs(buf:marks(JUMPS, j.ids)) do
        if m.from == m.to and m.data.wide then
            local pos = buf:byte_of(buf:line_at(m.from), m.data.col, j.doc.tw)
            rs[i] = range(pos, pos)
        elseif m.data.backward then
            rs[i] = range(m.to, m.from)
        else
            rs[i] = range(m.from, m.to)
        end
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
    local buf = doc.buf
    local marks = {}
    for i, r in ipairs(doc.sel.ranges) do
        local data = {
            backward = r.anchor > r.head,
            wide = to(r) > from(r),
            col = buf:col_of(cursor(buf, r), doc.tw),
        }
        marks[i] = { from = from(r), to = to(r), data = data }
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

-- Bottom right, above row `bottom` when it fits, like helix-term/src/ui/info.rs.
local function infobox(f, title, items, text_width, bottom)
    local kw, tw = 0, 0
    for _, item in ipairs(items) do
        kw = math.max(kw, width(item[1]))
        tw = math.max(tw, width(item[2]))
    end
    local w = math.min((text_width or kw + 2 + tw) + 4, f.w)
    local y = math.max(bottom - #items - 2, 0)
    local inner = ui.box(f:region(f.w - w, y, w, math.min(#items + 2, bottom - y)), title)
    for i = 1, inner.h do
        inner:text(1, i - 1, pad(items[i][1], kw) .. '  ' .. items[i][2])
    end
end

local function cursor_shape() return mode == 'insert' and INSERT_CURSOR or 'block' end

-- A menu as blink.cmp draws it in the old ~/.config/nvim: rounded, its left edge on cell `x`, under
-- row `y` or over it when there is no room, ten rows at most. An item is { label, kind, positions },
-- the kind with its icon after the labels and `positions` the bytes of the label that matched.
-- Answers the offset, for the next draw to keep.
local draw_menu
do
    -- blink.cmp's default kind_icons.
    local ICONS = { Text = '󰉿', File = '󰈔', Folder = '󰉋' }
    -- blink.cmp's menu.max_height.
    local MAX_HEIGHT = 10

    local function kind_of(item) return ICONS[item.kind] .. ' ' .. item.kind end

    local function draw_item(r, item, chosen, label_width)
        local style = chosen and SELECTED or nil
        r:text(0, 0, string.rep(' ', r.w), style)
        r:text(1, 0, item.label, style)
        for _, p in ipairs(item.positions or {}) do
            local x = 1 + width(item.label:sub(1, p))
            r:text(x, 0, item.label:match(utf8.charpattern, p + 1), { bold = true })
        end
        if item.kind then r:text(2 + label_width, 0, kind_of(item), style) end
    end

    function draw_menu(f, x, y, items, choice, offset)
        local label_width, kind_width = 0, 0
        for _, item in ipairs(items) do
            label_width = math.max(label_width, width(item.label))
            if item.kind then kind_width = math.max(kind_width, width(kind_of(item)) + 1) end
        end

        local inner = 1 + label_width + 1 + kind_width
        local h = math.min(#items, MAX_HEIGHT)
        local box = ui.box(ui.popup(f, x - 1, y, inner + 2, h + 2))

        local function row(r, i, chosen) draw_item(r, items[i], chosen, label_width) end

        return ui.list(box, #items, choice, offset, row)
    end
end

-- Completion as blink.cmp was set up in the old ~/.config/nvim: the words of every open buffer and
-- the paths of a folder, with the menu's left edge on the cursor, as blink's align_to = 'cursor'.
local completion = { open = false, items = {}, hits = {}, choice = 1, offset = 0 }

function completion.draw(f, cx, cy)
    if not completion.open then return end

    local shown = {}
    for i, hit in ipairs(completion.hits) do
        local item = completion.items[hit.index]
        shown[i] = { label = item.label, kind = item.kind, positions = hit.positions }
    end

    completion.offset = draw_menu(f, cx, cy, shown, completion.choice, completion.offset)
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
                    text:text(row.x + col - row.from, y, label.text:sub(#label.typed + 1), label.style)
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

local function statusline(f, d, primary_cursor, y)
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
    if recording then right = ' [@]' .. right end
    if pending then right = ' ' .. pending.keys .. right end
    ui.bar(f, y, left, right)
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

local function draw_picker(f, h)
    local p = picking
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

-- On the last row, with its menu over it under the word being completed.
local function draw_prompt(f)
    local p = prompting
    local y = f.h - 1
    local cx = p:draw(f:region(0, y, f.w, 1))

    if #p.completions > 0 then
        local items = {}
        for i, name in ipairs(p.completions) do
            items[i] = { label = name }
        end
        p.offset = draw_menu(f, p:word_x(), y, items, p.choice, p.offset)
    end

    return cx, y
end

-- The last row is there only while the command line or a message needs it, as nvim's
-- cmdheight = 0; the statusline sits on the row above it, or on the last one.
local function render()
    local f = gauchito.frame()
    local d = doc
    local gutter = 3 + digits(d.buf)

    local bar = f.h - 1
    if prompting or status then bar = f.h - 2 end

    text_left = gutter
    screen.width, screen.height = math.max(f.w - gutter, 1), math.max(bar, 1)
    follow_cursor()

    local primary = cursor(d.buf, d.sel.ranges[d.sel.primary])
    local cx, cy
    if not picking then
        cx, cy = draw_text(f:region(0, 0, f.w, screen.height), d, gutter, primary)
    end

    statusline(f, d, primary, bar)
    if mode == 'insert' and cx then completion.draw(f, cx, cy) end
    if status and not prompting then put(f, 0, f.h - 1, status.text) end
    if pending and pending.info then infobox(f, pending.info.title, pending.info.items, pending.info.width, bar) end

    local shape = cursor_shape()
    if picking then
        cx, cy = draw_picker(f, bar)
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

-- What every reader of keys takes as giving up, sent to them all when gau has to quit.
local CANCEL = { kind = 'key', code = 'char', ch = 'c', ctrl = true, alt = false, shift = false }

local function next_key()
    while #queue > 0 do
        local key = table.remove(queue, 1)
        if key.kind ~= 'replayed' then return key end
        replaying = false
    end
    if quit then return CANCEL end
    render()
    while true do
        local event = coroutine.yield({ 'input' })
        if event.kind == 'key' then
            if recording then table.insert(recording.keys, event) end
            return event
        elseif event.kind == 'signal' then
            quit = true
            return CANCEL
        elseif event.kind == 'error' then
            fail(event.message)
            render()
        elseif event.kind == 'resize' then
            render()
        elseif event.kind == 'mouse' and idle and event.action ~= 'move' then
            completion.close()
            on_mouse(event)
            if mode == 'normal' then collapse() end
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
    if keymap.name(key) == 'C-c' then return nil end
    return key.ch
end

local function prompt(label, opts)
    opts = opts or {}
    local p = Prompt.new({
        label = label,
        text = opts.text,
        complete = opts.complete,
        change = opts.change,
    })
    prompting = p
    while true do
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
-- Word motions, as Vim's. A word is a run of one class of chars, letters and digits or punctuation,
-- and a subword also ends at `_` and where a lowercase letter meets an uppercase one, so
-- `fooBar_baz` is three; between them, blanks, where a subword counts `_` too. An empty line is a
-- word of its own, as in Vim. Case is ASCII only: Lua has no Unicode case.

local Word = {}
do
    function Word.is_space(class) return class == 'whitespace' or class == 'eol' end

    local function is_blank(buf, pos, sub)
        if Word.is_space(buf:char_class(pos, WORD)) then return true end
        return sub and buf:char(pos) == '_'
    end

    function Word.empty_line(buf, pos) return buf:char_class(pos) == 'eol' and pos == buf:line_start_of(pos) end

    -- Whether `a` and the grapheme after it, `b`, are of the same word or subword.
    local function joined(buf, a, b, sub)
        local class = buf:char_class(a, WORD)
        if class ~= buf:char_class(b, WORD) then return false end
        if not sub or class ~= 'word' then return true end
        local lower_then_upper = buf:char(a):match('^%l$') and buf:char(b):match('^%u$')
        return not lower_then_upper
    end

    -- The start of the word after `pos`: out of the one it is in, then past the blanks.
    function Word.next_start(buf, pos, sub)
        local size = buf:len()
        local start = pos

        if pos < size and not is_blank(buf, pos, sub) then
            while buf:right(pos) < size and joined(buf, pos, buf:right(pos), sub) do
                pos = buf:right(pos)
            end
            pos = buf:right(pos)
        end

        while pos < size and is_blank(buf, pos, sub) do
            if pos ~= start and Word.empty_line(buf, pos) then return pos end
            pos = buf:right(pos)
        end

        return pos
    end

    -- The start of the word before `pos`: back past the blanks, then to where the word begins.
    function Word.prev_start(buf, pos, sub)
        if pos == 0 then return 0 end
        pos = buf:left(pos)

        while pos > 0 and is_blank(buf, pos, sub) and not Word.empty_line(buf, pos) do
            pos = buf:left(pos)
        end
        while pos > 0 and not is_blank(buf, pos, sub) and joined(buf, buf:left(pos), pos, sub) do
            pos = buf:left(pos)
        end

        return pos
    end

    -- The end of the word after `pos`: past the blanks, then to the word's last char.
    function Word.next_end(buf, pos, sub)
        local size = buf:len()
        if pos >= size then return pos end
        pos = buf:right(pos)

        while pos < size and is_blank(buf, pos, sub) do
            pos = buf:right(pos)
        end
        while buf:right(pos) < size and not is_blank(buf, pos, sub) and joined(buf, pos, buf:right(pos), sub) do
            pos = buf:right(pos)
        end

        return pos
    end
end

---------------------------------------------------------------------------------------------------
-- The grammar. A motion takes a cursor somewhere, an object is a range around a cursor, an operator
-- waits for one of the two and changes what they cover, and an action changes the selections as
-- they are. The mode decides what a motion does: normal moves the cursor to it, visual extends the
-- selection to it, and after an operator it marks the text the operator takes.
--
-- What a motion marks for an operator is its `kind`: exclusive leaves the target out, inclusive
-- takes it, and linewise takes every line between.

local motions = {}

-- `fn(buf, cursor, cx, i)` answers where cursor `i` goes, or nil to stay; a vertical motion also
-- answers the column it aims for, which the next vertical motion keeps. `ask(cx)` runs once
-- before, and answering false calls the motion off.
local function motion(name, doc_text, kind, fn, opts)
    opts = opts or {}
    motions[name] = {
        name = name,
        doc = doc_text,
        kind = kind,
        fn = fn,
        ask = opts.ask,
        jump = opts.jump,
        vertical = opts.vertical,
    }
end

-- `h` and `l` stay on their line. `l` reaches the line break, so `dl` takes the last char; a cursor
-- never stays there.
motion('left', 'Move left', 'exclusive', function(buf, c, cx)
    local start = buf:line_start_of(c)
    for _ = 1, cx.count do
        if c <= start then break end
        c = buf:left(c)
    end
    return c
end)

motion('right', 'Move right', 'exclusive', function(buf, c, cx)
    local stop = buf:line_end_of(c)
    for _ = 1, cx.count do
        if c >= stop then break end
        c = buf:right(c)
    end
    return c
end)

local function vertical(name, doc_text, dir, logical)
    motion(name, doc_text, 'linewise', function(buf, c, cx, i)
        local d = doc
        local goal = previous_goals and previous_goals[i]

        if not logical then return d.view:move(c, dir * cx.count, goal) end

        local col = goal or buf:col_of(c, d.tw)
        local n = math.max(math.min(buf:line_at(c) + dir * cx.count, buf:line_count() - 1), 0)

        return buf:byte_of(n, col, d.tw), col
    end, { vertical = true })
end

vertical('down', 'Move down', 1, false)
vertical('up', 'Move up', -1, false)
vertical('line_down', 'Move down a line', 1, true)
vertical('line_up', 'Move up a line', -1, true)

local function word_motion(name, doc_text, kind, step, sub)
    motion(name, doc_text, kind, function(buf, c, cx)
        for _ = 1, cx.count do
            c = step(buf, c, sub)
        end
        return c
    end)
end

word_motion('next_subword_start', 'Move to start of next subword', 'exclusive', Word.next_start, true)
word_motion('prev_subword_start', 'Move to start of previous subword', 'exclusive', Word.prev_start, true)
word_motion('next_subword_end', 'Move to end of next subword', 'inclusive', Word.next_end, true)
word_motion('next_word_start', 'Move to start of next word', 'exclusive', Word.next_start, false)
word_motion('prev_word_start', 'Move to start of previous word', 'exclusive', Word.prev_start, false)
word_motion('next_word_end', 'Move to end of next word', 'inclusive', Word.next_end, false)

motion('file_start', 'Goto line number <n> else file start', 'linewise', function(buf, _, cx)
    if not cx.has_count then return 0 end
    local n = math.min(cx.count, last_line(buf) + 1) - 1
    return buf:bol(n)
end, { jump = true })

motion('file_end', 'Goto last line', 'linewise', function(buf) return buf:bol(last_line(buf)) end, { jump = true })

motion('line_start', 'Goto line start', 'exclusive', function(buf, c) return buf:line_start_of(c) end)

motion('first_nonblank', 'Goto first non-blank in line', 'exclusive', function(buf, c)
    local first = buf:first_non_ws(c)
    if first == buf:line_end_of(c) then return c end
    return first
end)

motion('line_end', 'Goto line end', 'inclusive', function(buf, c)
    return math.max(buf:left(buf:line_end_of(c)), buf:line_start_of(c))
end)

motion('column', 'Goto column', 'exclusive', function(buf, c, cx)
    local pos = buf:line_start_of(c)
    for _ = 2, cx.count do
        if pos >= buf:line_end_of(c) then break end
        pos = buf:right(pos)
    end
    return pos
end)

local function window_row(where, cx)
    if where == 'top' then return margin() + cx.count - 1 end
    if where == 'center' then return screen.height // 2 end
    return screen.height - 1 - margin()
end

local function window_motion(name, doc_text, where)
    motion(name, doc_text, 'linewise', function(_, _, cx)
        local n, k = doc.view:from_top(window_row(where, cx))
        return doc.view:byte_at(n, k, 0)
    end)
end

window_motion('window_top', 'Goto window top', 'top')
window_motion('window_center', 'Goto window center', 'center')
window_motion('window_bottom', 'Goto window bottom', 'bottom')

motion('last_modification', 'Goto last modification', 'exclusive', function()
    return doc.history:last_edit()
end, { jump = true })

motion('matching_bracket', 'Goto matching bracket', 'inclusive', function(buf, c)
    return TextObject.matching(buf, c)
end, { jump = true })

-- The first match after `c`, or before it going backward, wrapping around the document.
local function next_match(found, c, backward)
    if #found == 0 then return nil end

    if backward then
        for i = #found, 1, -1 do
            if found[i].from < c then return found[i].from end
        end
        notify('Wrapped around document')
        return found[#found].from
    end

    for _, m in ipairs(found) do
        if m.from > c then return m.from end
    end
    notify('Wrapped around document')
    return found[1].from
end

local function copy_ranges(rs)
    local out = {}
    for i, r in ipairs(rs) do
        out[i] = r
    end
    return out
end

-- The prompt shows where the primary cursor would land while the pattern is typed.
local function ask_search(backward)
    return function(cx)
        local buf = doc.buf
        local before, primary = ranges()
        local label = '/'
        if backward then label = '?' end

        local regex = prompt(label, {
            change = function(text)
                set(copy_ranges(before), primary)
                if text == '' then return end

                local pos = next_match(matches(text), cursor(buf, before[primary]), backward)
                if not pos then return end

                local shown = copy_ranges(before)
                shown[primary] = range(pos, pos)
                set(shown, primary)
            end,
            cancel = function() set(before, primary) end,
        })
        set(before, primary)

        if not regex or regex == '' then return false end

        registers['/'] = { regex }
        cx.found, cx.backward = matches(regex), backward

        return true
    end
end

local function ask_again(backward)
    return function(cx)
        local regex = (registers['/'] or {})[1]
        if not regex then
            fail('no search pattern')
            return false
        end

        cx.found, cx.backward = matches(regex), backward

        return true
    end
end

local function to_match(_, c, cx) return next_match(cx.found, c, cx.backward) end

motion('search', 'Search for regex pattern', 'exclusive', to_match, { ask = ask_search(false), jump = true })
motion('rsearch', 'Reverse search for regex pattern', 'exclusive', to_match, { ask = ask_search(true), jump = true })
motion('search_next', 'Goto next search match', 'exclusive', to_match, { ask = ask_again(false), jump = true })
motion('search_prev', 'Goto previous search match', 'exclusive', to_match, { ask = ask_again(true), jump = true })

-- Objects, after `i` for inside and `a` for around, and a char that names them: `w` a word, `s` a
-- subword, `p` a paragraph, `m` the closest pair, and any other char its pair.
local function object_range(buf, c, kind, inside)
    if kind == 's' then return TextObject.subword(buf, c, inside) end
    return TextObject.select(buf, c, kind, inside)
end

---------------------------------------------------------------------------------------------------
-- Actions. Each gets a context with the count typed before it.

local commands = {}

local function command(name, doc_text, fn)
    commands[name] = { name = name, doc = doc_text, fn = fn }
end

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

---------------------------------------------------------------------------------------------------
-- Modes

local function enter_insert() mode = 'insert' end

-- A cursor sits on a char of its line, never on the line break unless the line is empty, as in Vim.
local function on_text(buf, pos)
    if buf:char_class(pos) == 'eol' and pos > buf:line_start_of(pos) then return buf:left(pos) end
    return pos
end

-- Each selection down to its cursor, a grapheme wide, which is all normal mode keeps.
local function collapse()
    local buf = doc.buf
    each(function(r)
        local c = on_text(buf, cursor(buf, r))
        return range(c, c)
    end)
end

local function leave_insert()
    local buf = doc.buf

    if doc.indented then
        local changes = {}
        for _, r in ipairs(doc.sel.ranges) do
            local n = buf:line_at(cursor(buf, r))
            if buf:line(n):match('^[ \t]+$') then table.insert(changes, { buf:bol(n), buf:eol(n), '' }) end
        end
        edit(changes)
    end

    -- Each cursor steps back onto the char before it, unless it is at the start of its line.
    each(function(r)
        local c = cursor(buf, r)
        if c > buf:line_start_of(c) then c = buf:left(c) end
        return range(c, c)
    end)

    doc.indented = false
    commit()
end

-- One level back: insert and visual go to normal, and normal with several cursors keeps the primary.
command('normal_mode', 'Back to normal mode', function()
    if mode == 'insert' then
        leave_insert()
    elseif mode == 'normal' then
        local rs, primary = ranges()
        set({ rs[primary] }, 1)
    end
    mode = 'normal'
end)

command('visual_mode', 'Toggle visual mode', function()
    if mode == 'visual' then
        mode = 'normal'
    else
        mode = 'visual'
    end
end)

command('insert_mode', 'Insert before selection', function()
    enter_insert()
    each(function(r) return range(to(r), from(r)) end)
end)
-- After the selection's last char; a cursor on an empty line has none, and inserts on that line.
command('append_mode', 'Append after selection', function()
    enter_insert()
    local buf = doc.buf
    local rs = doc.sel.ranges
    local last = rs[#rs]
    if last.anchor ~= last.head and to(last) == buf:len() then
        local primary = doc.sel.primary
        edit({ { buf:len(), buf:len(), doc.newline } })
        set(rs, primary)
    end
    each(function(r)
        if Word.empty_line(buf, from(r)) then return range(from(r), from(r)) end
        return range(from(r), buf:right(to(r)))
    end)
end)

local function insert_with_indent(at_end)
    return function()
        enter_insert()
        local buf = doc.buf
        each(function(r)
            local n = buf:line_at(cursor(buf, r))
            local pos = at_end and buf:eol(n) or buf:first_non_ws(buf:bol(n))
            return range(pos, pos)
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
    notify(string.format('yanked %d selection%s', #values, #values == 1 and '' or 's'))
end

local function linewise()
    local buf = doc.buf
    for _, r in ipairs(doc.sel.ranges) do
        local first, last = lines_of(buf, r)
        if from(r) ~= buf:bol(first) or to(r) ~= line_start(buf, last + 1) then return false end
    end
    return true
end

-- Deleting copies what goes, and changing whole lines leaves an empty one to type in.
local function delete(change)
    write_register('"', fragments())
    local whole = linewise()
    local changes = {}
    for i, r in ipairs(doc.sel.ranges) do
        changes[i] = { from(r), to(r), '' }
    end
    edit(changes)
    if not change then
        mode = 'normal'
    elseif whole then
        commands.open_above.fn({ count = 1 })
    else
        enter_insert()
    end
end

-- In normal mode `x` and `~` take the char under each cursor and as many after it as the count
-- says, never past the line, as Vim's `dl`; on an empty line there is nothing to take. Answers
-- whether anything is left to act on.
local function chars_ahead(cx)
    if mode ~= 'normal' then return true end
    local buf = doc.buf
    local rs, primary = ranges()
    local out = {}
    for _, r in ipairs(rs) do
        local c = cursor(buf, r)
        local e = motions.right.fn(buf, c, cx)
        if e > c then table.insert(out, range(c, e)) end
    end
    if #out == 0 then return false end
    set(out, math.min(primary, #out))
    return true
end

command('delete_selection', 'Delete selection', function(cx)
    if chars_ahead(cx) then delete(false) end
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

command('paste_after', 'Paste after selection', function(cx) paste(cx, false, read_register('"')) end)
command('paste_before', 'Paste before selection', function(cx) paste(cx, true, read_register('"')) end)

command('replace_with_yanked', 'Replace selections with yanked text', function(cx)
    local values = read_register('"')
    if #values == 0 then return end
    replace_each(function(_, i) return (values[i] or values[#values]):rep(cx.count) end)
end)

-- In normal mode the cursor ends after what it toggled, as Vim's `~`.
command('switch_case', 'Switch (toggle) case', function(cx)
    if not chars_ahead(cx) then return end
    local toggling = mode == 'normal'
    replace_each(function(r)
        return (
            fragment(r):gsub('%a', function(c)
                local up = c:upper()
                return up == c and c:lower() or up
            end)
        )
    end)
    if toggling then each(function(r) return range(to(r), to(r)) end) end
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

command('join_selections', 'Join lines inside selection', function()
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
    edit(changes)
end)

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

---------------------------------------------------------------------------------------------------
-- Selections

command('select_all', 'Select whole document', function()
    set({ range(0, doc.buf:len()) }, 1)
    mode = 'visual'
end)

command('flip_selections', 'Flip selection cursor and anchor', function()
    each(function(r) return range(r.head, r.anchor) end)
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

-- A selection for every match of the regex inside the selections, shown while it is typed.
command('select_regex', 'Select all regex matches inside selections', function()
    local before, primary = ranges()

    local function apply(regex)
        local out = {}
        for _, r in ipairs(before) do
            for _, m in ipairs(matches(regex, from(r), to(r))) do
                table.insert(out, range(m.from, m.to))
            end
        end
        return out
    end

    local regex = prompt('select:', {
        change = function(text)
            local out = apply(text)
            if #out > 0 then
                set(out, 1)
            else
                set(copy_ranges(before), primary)
            end
        end,
        cancel = function() set(before, primary) end,
    })
    if not regex then return end

    set(copy_ranges(before), primary)
    jumplist.push()

    local out = apply(regex)
    if #out == 0 then
        set(before, primary)
        return fail('nothing selected')
    end
    set(out, 1)
end)

---------------------------------------------------------------------------------------------------
-- Surround, as nvim-surround's defaults: an opening bracket puts a space inside each side and a
-- closing one doesn't, a quote or any other char goes on both sides, and `a b B r` name `> ) } ]`.
-- To find a pair, `q` is the nearest quote and `s` the nearest of all of them.

local Surround = {}
do
    local ALIASES = { a = '>', b = ')', B = '}', r = ']' }
    local NEAREST = { q = { '"', "'", '`' }, s = { '}', ']', ')', '>', '"', "'", '`' } }
    local SPACED = { ['('] = true, ['{'] = true, ['<'] = true, ['['] = true }

    function Surround.delimiters(ch)
        ch = ALIASES[ch] or ch
        local opener, closer = TextObject.pair_of(ch)
        if SPACED[ch] then return opener .. ' ', ' ' .. closer end
        return opener, closer
    end

    -- The pair `ch` names around `pos`, the nearest one when it names several, as where its opener
    -- starts and ends and where its closer starts and ends. An opening bracket takes a space inside
    -- each side too, as nvim-surround deletes it.
    local function find(buf, pos, ch)
        ch = ALIASES[ch] or ch
        local best, best_ch

        for _, candidate in ipairs(NEAREST[ch] or { ch }) do
            local opener, closer = TextObject.pair_of(candidate)
            local l, r = TextObject.surrounding(buf, pos, opener, closer)
            if l and (not best or l > best[1]) then
                best, best_ch = { l, r }, candidate
            end
        end

        if not best then return nil end

        local opener, closer = TextObject.pair_of(best_ch)
        local open_end, close_start = best[1] + #opener, best[2]

        if SPACED[ch] then
            if buf:char(open_end) == ' ' then open_end = open_end + 1 end
            if close_start > open_end and buf:char(buf:left(close_start)) == ' ' then close_start = close_start - 1 end
        end

        return best[1], open_end, close_start, best[2] + #closer
    end

    -- The pair around every cursor, each once, replaced with the opener and closer `make()` gives.
    function Surround.edit(ch, make)
        local buf = doc.buf
        local changes, seen = {}, {}

        for _, r in ipairs(doc.sel.ranges) do
            local open_from, open_to, close_from, close_to = find(buf, cursor(buf, r), ch)
            if not open_from then return fail('no surrounding pair') end

            if not seen[open_from] then
                seen[open_from] = true
                local opener, closer = make()
                table.insert(changes, { open_from, open_to, opener })
                table.insert(changes, { close_from, close_to, closer })
            end
        end

        edit(changes)
    end
end

command('surround_delete', 'Delete the surrounding pair', function()
    local ch = next_char()
    if not ch then return end
    Surround.edit(ch, function() return '', '' end)
end)

command('surround_change', 'Change the surrounding pair', function()
    local old = next_char()
    if not old then return end
    local new = next_char()
    if not new then return end
    Surround.edit(old, function() return Surround.delimiters(new) end)
end)

---------------------------------------------------------------------------------------------------
-- Leap, as leap.nvim's defaults: two chars find every pair on screen, nearest first. When the rest
-- fit in the safe labels the cursor jumps to the nearest at once, and a key that is no label goes on
-- as a key; otherwise every match gets a label and nothing moves until one is typed. A label covers
-- the first char of its pair. Case is smart, and the chars of each of leap's equivalence classes
-- match each other.

local Leap = {}
do
    local SAFE_LABELS = 'sfnut/SFNLHMUGTZ?'
    local LABELS = 'sfnjklhodweimbuyvrgtaqpcxz/SFNJKLHODWEIMBUYVRGTAQPCXZ?'
    local CLASSES = { ' \t\r\n', '([{', ')]}', '\'"`' }
    -- LeapLabel in the old ~/.config/nvim.
    local STYLE = { fg = '#ECD8AE', bold = true }

    local function key_of(ch, exact)
        for _, class in ipairs(CLASSES) do
            if class:find(ch, 1, true) then return class end
        end
        if exact then return ch end
        return ch:lower()
    end

    local function grapheme(buf, pos) return buf:slice(pos, buf:right(pos)) end

    -- leap's rank: the distance on screen, columns counted at 0.3 of a row, and the cursor's line
    -- first, ahead of the cursor before behind it.
    local function rank(rows, cols, ahead)
        local distance = math.sqrt((cols * 0.3) ^ 2 + rows ^ 2)
        if rows ~= 0 then return distance end
        if ahead then return distance - 1998 end
        return distance - 999
    end

    -- Every position on screen where the pair starts, nearest to `c` first.
    local function targets(d, c, first, second)
        local buf = d.buf
        local exact = (first .. second):find('%u') ~= nil
        local want = { key_of(first, exact), key_of(second, exact) }

        local start = buf:bol((d.view:top()))
        local stop = line_start(buf, d.view:from_top(screen.height - 1) + 1)
        local line, col = buf:line_at(c), buf:col_of(c, d.tw)
        local found = {}

        local pos = start
        while pos < stop do
            local nxt = buf:right(pos)
            local matches_pair = key_of(grapheme(buf, pos), exact) == want[1]
                and nxt < buf:len()
                and key_of(grapheme(buf, nxt), exact) == want[2]
            if matches_pair and pos ~= c then
                local rows = math.abs(buf:line_at(pos) - line)
                local cols = math.abs(buf:col_of(pos, d.tw) - col)
                table.insert(found, { pos = pos, rank = rank(rows, cols, pos > c) })
            end
            pos = nxt
        end

        table.sort(found, function(a, b) return a.rank < b.rank end)

        return found
    end

    local function go(pos)
        jumplist.push()
        set({ range(pos, pos) }, 1)
    end

    function Leap.run()
        pending = { keys = 's' }
        local first = next_char()
        if not first then
            pending = nil
            return
        end

        pending = { keys = 's' .. first }
        local second = next_char()
        pending = nil
        if not second then return end

        local d = doc
        local found = targets(d, cursor(d.buf, d.sel.ranges[d.sel.primary]), first, second)
        if #found == 0 then return notify('not found') end
        if #found == 1 then return go(found[1].pos) end

        local auto = #found - 1 <= #SAFE_LABELS
        local alphabet, labeled = LABELS, found
        if auto then
            go(found[1].pos)
            alphabet = SAFE_LABELS
            labeled = { table.unpack(found, 2) }
        end

        labels = {}
        local by_label = {}
        for i, t in ipairs(labeled) do
            if i > #alphabet then break end
            local label = alphabet:sub(i, i)
            by_label[label] = t.pos
            table.insert(labels, { pos = t.pos, text = label, typed = '', style = STYLE })
        end

        local key = next_key()
        labels = nil

        local pos = key.ch and not key.ctrl and not key.alt and by_label[key.ch]
        if pos then return go(pos) end
        if auto then table.insert(queue, 1, key) end
    end
end

---------------------------------------------------------------------------------------------------
-- History, macros, jumps

command('leap', 'Jump to a pair of chars on screen', function() Leap.run() end)

command('undo', 'Undo change', function(cx) undo(cx.count) end)
command('redo', 'Redo change', function(cx) redo(cx.count) end)

-- One macro, as Helix's default register: Q records and stops, q replays it.
command('record_macro', 'Record macro', function()
    if recording then
        local keys = recording.keys
        table.remove(keys)
        macro = keys
        notify('Recorded macro')
        recording = nil
    else
        recording = { keys = {} }
        notify('Recording macro')
    end
end)

-- Its end frees the macro once the keys before it have run, so a macro that replays itself is
-- refused instead of queueing its keys forever.
command('replay_macro', 'Replay macro', function(cx)
    if replaying then return fail('Cannot replay the macro while it is replaying') end
    if not macro then return fail('No macro recorded') end
    local list = {}
    for _ = 1, cx.count do
        for _, k in ipairs(macro) do
            table.insert(list, k)
        end
    end
    table.insert(list, { kind = 'replayed' })
    replaying = true
    for i = #list, 1, -1 do
        table.insert(queue, 1, list[i])
    end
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
        rs[primary] = put_cursor(buf, r, target, mode == 'visual')
        set(rs, primary)
    end
end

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
command('align_view_center', 'Align view center', function() align('center') end)
command('align_view_top', 'Align view top', function() align('top') end)
command('align_view_bottom', 'Align view bottom', function() align('bottom') end)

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
    -- stays in the word filters it again, anything else closes it. Entering insert mode counts as
    -- typing, so a word already begun or a path opens it there.
    function completion.update(typed)
        if mode ~= 'insert' then return completion.close() end

        local ctx = context()
        local same = completion.ctx ~= nil and completion.ctx.key == ctx.key

        if not same and not typed then return completion.close() end
        if ctx.cursor == ctx.from and not ctx.dir then return completion.close() end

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

    local function step(buf, pos, count, forward)
        for _ = 1, count do
            if forward then
                pos = buf:right(pos)
            else
                pos = buf:left(pos)
            end
        end
        return pos
    end

    -- At every cursor with the same text around it as the primary's, as Helix completes; the
    -- others are left as they are.
    local function accept()
        local ctx = completion.ctx
        local item = completion.items[completion.hits[completion.choice].index]
        local buf = doc.buf
        local before, after = buf:slice(ctx.from, ctx.cursor), buf:slice(ctx.cursor, ctx.to)
        local back, ahead = graphemes(buf, ctx.from, ctx.cursor), graphemes(buf, ctx.cursor, ctx.to)

        local rs, primary = ranges()
        local changes, which = {}, {}

        for i, r in ipairs(rs) do
            local c = cursor(buf, r)
            local s, e = step(buf, c, back, false), step(buf, c, ahead, true)
            if buf:slice(s, c) == before and buf:slice(c, e) == after then
                table.insert(changes, { s, e, item.label })
                table.insert(which, i)
            end
        end

        local spans = edit(changes)
        for j, span in ipairs(spans) do
            rs[which[j]] = range(span[2], span[2])
        end
        set(rs, primary)

        completion.close()
    end

    -- The keymap of the old blink setup. Answers whether the menu took the key.
    function completion.key(key)
        if not completion.open then return false end

        local name = keymap.name(key)

        local count = #completion.hits

        if name == 'C-n' then
            completion.choice = completion.choice % count + 1
        elseif name == 'C-p' then
            completion.choice = (completion.choice - 2) % count + 1
        elseif name == 'C-y' then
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

local function step_insert(forward)
    return function()
        local buf = doc.buf
        each(function(r)
            local c = cursor(buf, r)
            if forward then
                c = buf:right(c)
            else
                c = buf:left(c)
            end
            return range(c, c)
        end)
    end
end
command('move_char_back', 'Move back a char', step_insert(false))
command('move_char_forward', 'Move forward a char', step_insert(true))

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
command('delete_word_backward', 'Delete previous word', function()
    local buf = doc.buf
    local changes = {}
    for i, r in ipairs(doc.sel.ranges) do
        local c = cursor(buf, r)
        changes[i] = { Word.prev_start(buf, c, false), c, '' }
    end
    edit(changes)
end)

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
-- Operators. Each changes the selections the target left, and normal mode keeps only cursors after.

local operators = {}

operators.delete = { doc = 'Delete', fn = function() delete(false) end }
operators.change = { doc = 'Change', fn = function() delete(true) end }
operators.surround = {
    doc = 'Surround',
    fn = function()
        local ch = next_char()
        if not ch then return end
        local opener, closer = Surround.delimiters(ch)
        replace_each(function(r) return opener .. fragment(r) .. closer end)
        each(function(r) return range(from(r), from(r)) end)
    end,
}
operators.yank = {
    doc = 'Yank',
    fn = function()
        yank_to('"')
        each(function(r) return range(from(r), from(r)) end)
    end,
}

---------------------------------------------------------------------------------------------------
-- Keymaps. A list of { keys, target }, where a target is an action's name, a motion as
-- { motion = name }, an operator as { operator = name }, an object as { object = 'inside' } or
-- { object = 'around' }, the line under an operator as { line = true }, or a menu.

local menu = keymap.menu

local function M(name) return { motion = name } end
local function O(name) return { operator = name } end

local function concat(...)
    local out = {}
    for _, list in ipairs({ ... }) do
        for _, entry in ipairs(list) do
            table.insert(out, entry)
        end
    end
    return out
end

local MOTION_KEYS = {
    { 'h', M('left') },
    { 'j', M('down') },
    { 'k', M('up') },
    { 'l', M('right') },
    { 'w', M('next_subword_start') },
    { 'b', M('prev_subword_start') },
    { 'e', M('next_subword_end') },
    { 'W', M('next_word_start') },
    { 'B', M('prev_word_start') },
    { 'E', M('next_word_end') },
    { '/', M('search') },
    { '?', M('rsearch') },
    { 'n', M('search_next') },
    { 'N', M('search_prev') },
}

-- Helix's match mode: the bracket that pairs with the cursor's, and the objects to select, which
-- an operator takes with `i` and `a` straight away.
local MATCH = menu('Match', {
    { 'm', M('matching_bracket') },
    { 'i', { object = 'inside' } },
    { 'a', { object = 'around' } },
})

local GOTO_MOTIONS = {
    { 'g', M('file_start') },
    { 'e', M('file_end') },
    { 'h', M('line_start') },
    { 's', M('first_nonblank') },
    { 'l', M('line_end') },
    { 't', M('window_top') },
    { 'c', M('window_center') },
    { 'b', M('window_bottom') },
    { 'j', M('line_down') },
    { 'k', M('line_up') },
    { '.', M('last_modification') },
    { '|', M('column') },
}

local GOTO = menu(
    'Goto',
    concat(GOTO_MOTIONS, {
        { 'f', 'goto_file' },
        { 'a', 'goto_last_accessed_file' },
        { 'm', 'goto_last_modified_file' },
        { 'n', 'goto_next_buffer' },
        { 'p', 'goto_previous_buffer' },
    })
)

local OBJECTS = {
    { 'i', { object = 'inside' } },
    { 'a', { object = 'around' } },
}

local OPERATORS = {
    { 'd', O('delete') },
    { 'c', O('change') },
    { 'y', O('yank') },
}

local VIEW = menu('View', {
    { 'z', 'align_view_center' },
    { 't', 'align_view_top' },
    { 'b', 'align_view_bottom' },
})

local SPACE = menu('Space', {
    { 'f', 'file_picker' },
    { 'F', 'file_picker_in_current_directory' },
    { 'e', 'file_explorer' },
    { '.', 'file_explorer_in_current_buffer_directory' },
    { 'b', 'buffer_picker' },
    { 'j', 'jumplist_picker' },
    { 'g', 'changed_file_picker' },
    { "'", 'last_picker' },
    { '/', 'global_search' },
    { 'c', 'toggle_comments' },
    { '?', 'command_palette' },
})

-- i and a insert before and after each selection, and I and A at the start and end of its line, so
-- in normal mode, where a selection is one char, they are Vim's.
local EVERYWHERE = {
    { 'g', GOTO },
    { 'm', MATCH },
    { 'i', 'insert_mode' },
    { 'a', 'append_mode' },
    { 'I', 'insert_at_line_start' },
    { 'A', 'insert_at_line_end' },
    { 'z', VIEW },
    { 'space', SPACE },
    { ':', 'command_mode' },
    { '%', 'select_all' },
    { 'C-c', 'normal_mode' },
    { 'C-u', 'page_cursor_half_up' },
    { 'C-d', 'page_cursor_half_down' },
    { 'x', 'delete_selection' },
    { '~', 'switch_case' },
    { '>', 'indent' },
    { '<', 'unindent' },
    { 'J', 'join_selections' },
}

local normal = menu(
    'Normal mode',
    concat(MOTION_KEYS, OPERATORS, EVERYWHERE, {
        { 'p', 'paste_after' },
        { 'P', 'paste_before' },
        { 'u', 'undo' },
        { 'U', 'redo' },
        { 'Q', 'record_macro' },
        { 'q', 'replay_macro' },
        { 'o', 'open_below' },
        { 'O', 'open_above' },
        { 'v', 'visual_mode' },
        { 's', 'leap' },
        { 'C-o', 'jump_backward' },
        { 'C-i tab', 'jump_forward' },
        { 'C-z', 'suspend' },
    })
)

local visual = menu(
    'Visual mode',
    concat(MOTION_KEYS, OPERATORS, EVERYWHERE, {
        { 'p', 'replace_with_yanked' },
        { 'o', 'flip_selections' },
        { 's', 'select_regex' },
        { 'S', O('surround') },
        { '&', 'align_selections' },
        { 'v', 'normal_mode' },
    })
)

-- What an operator waits for: a motion, an object, or what `extra` adds, like its own key again
-- for the line. After `ys` the line is its text, from the first non-blank to the line break.
local function pending_map(extra)
    local entries = concat(MOTION_KEYS, OBJECTS, {
        { 'g', menu('Goto', GOTO_MOTIONS) },
        { 'm', menu('Match', { { 'm', M('matching_bracket') } }) },
    }, extra)
    return menu('Operator', entries)
end

local operator_maps = {
    delete = pending_map({ { 'd', { line = true } }, { 's', 'surround_delete' } }),
    change = pending_map({ { 'c', { line = true } }, { 's', 'surround_change' } }),
    yank = pending_map({ { 'y', { line = true } }, { 's', O('surround') } }),
    surround = pending_map({ { 's', { line = 'text' } } }),
}

local insert = menu('Insert mode', {
    { 'C-c', 'normal_mode' },
    { 'C-w', 'delete_word_backward' },
    { 'C-b', 'move_char_back' },
    { 'C-f', 'move_char_forward' },
    { 'backspace', 'delete_char_backward' },
    { 'ret', 'insert_newline' },
    { 'tab', 'insert_tab' },
})

local keymaps = { normal = normal, visual = visual, insert = insert }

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

local function describe(target)
    if type(target) == 'string' then return commands[target].doc end
    if target.motion then return motions[target.motion].doc end
    if target.operator then return operators[target.operator].doc end
    if target.object then return 'Select ' .. target.object .. ' object' end
    return 'The line'
end

local function info(node)
    return keymap.info(node, describe, function(names)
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
local dispatch

local function typable(name, aliases, fn)
    local t = { name = name, aliases = aliases, fn = fn }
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

local function write_cmd(args, force)
    local message, err = write(doc, args[1], force)
    if not message then return fail(err) end
    notify(message)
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

typable('q', {}, function() quit_all(false) end)
typable('q!', {}, function() quit_all(true) end)
typable('qa', {}, function() quit_all(false) end)
typable('qa!', {}, function() quit_all(true) end)
typable('w', {}, function(args) write_cmd(args, false) end)
typable('w!', {}, function(args) write_cmd(args, true) end)
typable('wq', { 'x' }, function(args)
    if write_cmd(args, false) then quit_all(false) end
end)
typable('wq!', {}, function(args)
    if write_cmd(args, true) then quit_all(true) end
end)
typable('wa', {}, function() write_all(false) end)
typable('wa!', {}, function() write_all(true) end)
typable('wqa', { 'xa' }, function()
    if write_all(false) then quit_all(false) end
end)
typable('wqa!', {}, function()
    write_all(true)
    quit_all(true)
end)

local function run_typed(line)
    local args = {}
    for word in line:gmatch('%S+') do
        table.insert(args, word)
    end
    local name = table.remove(args, 1)
    if not name then return end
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
    local line = prompt(':', { complete = command_names })
    if line then run_typed(line) end
end)

command('suspend', 'Suspend and return to shell', function() coroutine.yield({ 'suspend' }) end)

-- Every action and motion, with the first key that reaches it in this mode.
command('command_palette', 'Open command palette', function()
    local bound = {}

    local function id(target)
        if type(target) == 'string' then return target end
        if target.motion then return 'motion ' .. target.motion end
        return nil
    end

    local function walk(node, prefix)
        for _, entry in ipairs(node.entries) do
            local key = entry[1]:match('%S+')
            local target = entry[2]
            if type(target) == 'table' and target.map then
                walk(target, prefix .. key)
            elseif id(target) and not bound[id(target)] then
                bound[id(target)] = prefix .. key
            end
        end
    end
    walk(keymaps[mode] or normal, '')

    local items = {}
    local function add(target, name, doc_text)
        local keys = ''
        if bound[id(target)] then keys = ' (' .. bound[id(target)] .. ')' end
        table.insert(items, { label = name .. keys .. '  ' .. doc_text, target = target })
    end
    for name, c in pairs(commands) do
        add(name, name, c.doc)
    end
    for name, m in pairs(motions) do
        add(M(name), name, m.doc)
    end
    table.sort(items, function(a, b) return a.label < b.label end)

    picker({
        items = items,
        accept = function(item) dispatch(item.target, { count = 1 }, '') end,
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

---------------------------------------------------------------------------------------------------
-- Running keys

local function run(name, cx) commands[name].fn(cx) end

-- Normal mode moves each cursor to where the motion says, visual extends each selection to it.
local function move(name, cx)
    local m = motions[name]
    previous_goals = m.vertical and goals or nil
    goals = nil

    if m.ask and not m.ask(cx) then return end
    if m.jump then jumplist.push() end

    local buf = doc.buf
    local rs, primary = ranges()
    local kept = {}

    for i, r in ipairs(rs) do
        local pos, goal = m.fn(buf, cursor(buf, r), cx, i)
        kept[i] = goal
        if pos then pos = on_text(buf, pos) end
        if pos and mode == 'visual' then
            rs[i] = put_cursor(buf, r, pos, true)
        elseif pos then
            rs[i] = range(pos, pos)
        end
    end

    set(rs, primary)

    if m.vertical then goals = kept end
end

local function select_object(inside)
    local kind = next_char()
    if not kind then return end

    local buf = doc.buf
    each(function(r)
        local s, e = object_range(buf, cursor(buf, r), kind, inside)
        if s then return range(s, e) end
    end)
end

-- Under an operator a word motion takes the word under the cursor and never the blanks after it,
-- so `dw`, `cw` and `yw` agree, as Vim's `cw` does; from a blank it takes the blanks.
local TO_WORD_END = { next_subword_start = 'next_subword_end', next_word_start = 'next_word_end' }

-- The text a target covers from cursor `c`, as a forward range, or nil when it covers nothing.
local function covered(buf, c, target, cx, i)
    if target.line == 'text' then
        local n = buf:line_at(c)
        return range(buf:first_non_ws(buf:bol(n)), buf:eol(n))
    end

    if target.line then
        local first = buf:line_at(c)
        local last = math.min(first + cx.count - 1, last_line(buf))
        return range(buf:bol(first), line_start(buf, last + 1))
    end

    if target.object then
        local s, e = object_range(buf, c, cx.object, target.object == 'inside')
        if not s then return nil end
        return range(s, e)
    end

    local m = motions[target.motion]
    local pos = m.fn(buf, c, cx, i)
    if not pos then return nil end

    local s, e = math.min(c, pos), math.max(c, pos)

    if m.kind == 'linewise' then return range(buf:bol(buf:line_at(s)), line_start(buf, buf:line_at(e) + 1)) end
    if m.kind == 'inclusive' then return range(s, buf:right(e)) end

    -- An exclusive motion that lands at the start of a later line stops at the end of the one before.
    local n = buf:line_at(e)
    if e == buf:bol(n) and n > buf:line_at(s) then e = math.max(buf:eol(n - 1), s) end
    if e == s then return nil end

    return range(s, e)
end

-- Reads keys in `map` until they make a target, showing the keys so far and the menu they are in.
local function read_target(map, keys)
    local reader = keymap.reader()

    while true do
        pending = { keys = keys, info = reader.node and reader.node ~= map and info(reader.node) or nil }
        local key = next_key()
        local hit = reader:feed(map, key)

        if hit ~= nil then
            pending = nil
            return hit or nil
        end

        keys = keys .. shown(keymap.name(key))
    end
end

-- In normal mode an operator waits for its target and acts on what it covers from each cursor.
local function operate(name, cx, keys)
    local hit = read_target(operator_maps[name], keys)
    if not hit then return end

    local target = hit.command
    local total = { count = cx.count * hit.count, has_count = cx.has_count or hit.has_count }
    previous_goals, goals = nil, nil

    if type(target) == 'string' then return run(target, total) end
    if target.operator then return operate(target.operator, total, keys .. 's') end

    if target.object then
        total.object = next_char()
        if not total.object then return end
    end

    if target.motion then
        local m = motions[target.motion]
        if m.ask and not m.ask(total) then return end
    end

    local buf = doc.buf
    local rs, primary = ranges()
    local out = {}

    for i, r in ipairs(rs) do
        local c = cursor(buf, r)
        local t = target
        local on_word = not Word.is_space(buf:char_class(c, WORD))
        if target.motion and TO_WORD_END[target.motion] and on_word then
            t = M(TO_WORD_END[target.motion])
        end

        local span = covered(buf, c, t, total, i)
        if span then table.insert(out, span) end
    end

    if #out == 0 then return end

    set(out, math.min(primary, #out))
    operators[name].fn(total)
end

function dispatch(target, cx, keys)
    local is_vertical = type(target) == 'table' and target.motion and motions[target.motion].vertical
    if not is_vertical then goals = nil end

    -- An action that changes the text ends visual mode, as in Vim.
    if type(target) == 'string' then
        local version = doc.buf.version
        run(target, cx)
        if mode == 'visual' and doc.buf.version ~= version then mode = 'normal' end
        return
    end

    if target.motion then return move(target.motion, cx) end
    if target.object then
        select_object(target.object == 'inside')
        mode = 'visual'
        return
    end

    if mode == 'visual' then
        operators[target.operator].fn(cx)
        if mode == 'visual' then mode = 'normal' end
        return
    end

    operate(target.operator, cx, keys)
end

local reader = keymap.reader()

local function handle(key)
    status = nil
    local root = keymaps[mode]
    local keys = ''

    while true do
        local hit = reader:feed(root, key)

        if hit == false then
            pending = nil
            return
        end

        keys = keys .. shown(keymap.name(key))

        if hit then
            pending = nil
            local cx = { count = hit.count, has_count = hit.has_count }
            local ok, err = pcall(dispatch, hit.command, cx, keys)
            if not ok then fail(tostring(err)) end
            return
        end

        pending = { keys = keys, info = reader.node ~= root and info(reader.node) or nil }
        key = next_key()
    end
end

local function handle_insert(key)
    status = nil
    if completion.key(key) then return end

    local entry = insert.map[keymap.name(key)]
    local inserted = false

    if entry then
        if entry[2] ~= 'insert_newline' and entry[2] ~= 'normal_mode' then doc.indented = false end
        local ok, err = pcall(run, entry[2], { count = 1 })
        if not ok then fail(tostring(err)) end
    elseif key.ch and not key.ctrl and not key.alt then
        doc.indented = false
        local ok, err = pcall(insert_char, key.ch)
        if not ok then fail(tostring(err)) end
        inserted = true
    end

    completion.update(inserted)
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
        elseif mode == 'visual' then
            set({ put_cursor(doc.buf, rs[primary], pos, true) }, 1)
        else
            set({ range(pos, pos) }, 1)
        end
        mouse_down = doc.sel.ranges[doc.sel.primary]
    elseif m.button == 'left' and m.action == 'drag' and pos then
        rs[primary] = put_cursor(doc.buf, rs[primary], pos, true)
        set(rs, primary)
        if mode == 'normal' then mode = 'visual' end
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
        local was = mode
        if was == 'insert' then
            handle_insert(key)
        else
            handle(key)
        end
        if was ~= 'insert' and mode == 'insert' then completion.update(true) end
        if not quit then
            if mode == 'normal' then
                collapse()
            else
                settle()
            end
            if mode ~= 'insert' then commit() end
        end
    end
end
