-- gau -c ~/.config/gauchito/micro.lua [files...]
--
-- micro 2 with its default settings, from internal/action/defaults_other.go and
-- internal/config/settings.go: no modes, shift selects, the system clipboard, tabs for files,
-- multiple cursors, find with regexes, the command bar and the mouse. No splits, no macros, no
-- colors.

-- Pieces of a screen. Each draws into the frame or region it is given, from its corner, and knows
-- nothing about modes, documents or keys; what they show and where is the config's.
local ui = {}
do
    local width = gauchito.width

    -- Row `y` across `f` in `style`, with `left` from its left edge and `right` against the right
    -- one. Where they meet, `left` shows.
    function ui.bar(f, y, left, right, style)
        f:region(0, y, f.w, 1):clear()
        f:text(0, y, string.rep(' ', f.w), style)
        if right then f:text(math.max(f.w - width(right), 0), y, right, style) end
        f:text(0, y, left, style)
    end

    -- The lines of `view` from its top, into `f` past a gutter `opts.gutter` cells wide. Answers the
    -- cell where byte `opts.at` landed, when it shows.
    --
    -- `opts.spans(n)` styles line `n`, `opts.left` is how many columns are scrolled off, and
    -- `opts.number(g, n)` draws line `n`'s gutter into its region `g`.
    function ui.pane(f, view, opts)
        local buf, gw = view.buf, opts.gutter or 0
        local text = f:region(gw, 0, math.max(f.w - gw, 0), f.h)
        local line = opts.at and buf:line_at(opts.at)
        local top = view:top()
        local cx, cy
        for y = 0, f.h - 1 do
            local n = top + y
            if n >= buf:line_count() then break end
            if opts.number then opts.number(f:region(0, y, gw, 1), n) end
            local spans = opts.spans and opts.spans(n)
            local x =
                text:line(0, y, buf, n, opts.left or 0, view.tab_width, spans, n == line and opts.at or nil)
            if x then
                cx, cy = gw + x, y
            end
        end
        return cx, cy
    end
end

-- Keys to commands, by name. A map is built from { keys, command } entries, where keys are the
-- names of the keys that reach the command, separated by spaces.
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

    function keymap.map(entries)
        local map = {}
        for _, entry in ipairs(entries) do
            for name in entry[1]:gmatch('%S+') do
                map[name] = entry[2]
            end
        end
        return map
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

    function Prompt:insert(text)
        self:edit(self.text:sub(1, self.pos) .. text .. self.text:sub(self.pos + 1), self.pos + #text)
    end

    function Prompt:paste(text)
        self:insert(text)
        self.completions = self.complete and self.complete(self.text) or nil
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
            self:insert(key.ch)
        end
        self.completions = self.complete and self.complete(self.text) or nil
    end

    -- Into row 0 of `f`, across it, in `style`. Answers the cell of the cursor.
    function Prompt:draw(f, style)
        ui.bar(f, 0, self.label .. self.text, nil, style)
        return gauchito.width(self.label) + gauchito.width(self.text:sub(1, self.pos)), 0
    end
end

-- A linear undo history over one buffer and one selection. Edits go through `edit` and pile up in
-- an open step until `commit`: the versions of its batches. Undoing a step undoes its batches and
-- keeps the version of that undo, so redoing it is the undo of the undo. A step
-- restores the selection it started from on undo, and the one it ended with on redo.
--
-- `index` is how many steps are applied, and `open` the step still collecting edits, if any.
local History = {}
do
    History.__index = History

    function History.new(buf, sel)
        return setmetatable({ buf = buf, sel = sel, steps = {}, index = 0, saved = 0 }, History)
    end

    -- Remembers this point as the one on disk. Undoing back to it, or redoing to it, isn't a
    -- change.
    function History:mark_saved()
        self:commit()
        self.saved = self.index
    end

    function History:modified() return self.open ~= nil or self.index ~= self.saved end

    -- The version of the batch that undoes `versions`, in a list that is empty when nothing changes.
    local function revert(buf, versions)
        if #versions == 0 then return {} end
        return { (buf:undo(versions)) }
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
        if not self.open then self.open = { before = self.sel.ranges, primary = self.sel.primary, versions = {} } end
        local splices = {}
        for i, c in ipairs(changes) do
            splices[i] = gauchito.splice(c[1], c[2], c[3])
        end
        local before, primary, v0 = by and by.ranges, by and by.primary, self.buf.version
        table.insert(self.open.versions, (self.buf:apply(splices)))
        if by then carry(self.buf, by, before, primary, v0, changes, order, spans) end
        return spans
    end

    -- A batch made outside `edit`, as a step of its own that started from `before`.
    function History:take(version, before, primary)
        self:commit()
        self.open = { before = before, primary = primary, versions = { version } }
        self:commit()
    end

    function History:commit()
        local open = self.open
        if not open then return end
        self.open = nil
        for i = #self.steps, self.index + 1, -1 do
            self.steps[i] = nil
        end
        open.after, open.after_primary = self.sel.ranges, self.sel.primary
        table.insert(self.steps, open)
        self.index = #self.steps
    end

    -- Both answer the ranges and primary to restore, or nil at the end of the history.
    function History:undo()
        self:commit()
        local step = self.steps[self.index]
        if not step then return nil end
        step.undone = revert(self.buf, step.versions)
        self.index = self.index - 1
        return step.before, step.primary
    end

    function History:redo()
        self:commit()
        local step = self.steps[self.index + 1]
        if not step then return nil end
        step.versions = revert(self.buf, step.undone)
        self.index = self.index + 1
        return step.after, step.after_primary
    end
end

-- What part of a buffer is on screen, one row per line. The first line on screen is a mark at its
-- start, so the view stays on its text when lines come or go above it.
--
-- `size` is a { width, height } table the config keeps up to date.
local View = {}
do
    View.__index = View

    function View.new(buf, opts)
        return setmetatable({
            buf = buf,
            size = opts.size,
            tab_width = opts.tab_width,
            ns = gauchito.namespace(),
        }, View):set_top(0)
    end

    function View:top() return self.buf:line_at(self.buf:marks(self.ns, { self.anchor })[1].from) end

    function View:set_top(n)
        if self.anchor then self.buf:unmark(self.ns, { self.anchor }) end
        local at = self.buf:bol(n)
        self.anchor = self.buf:mark(self.ns, { { from = at, to = at } })[1]
        return self
    end

    -- `delta` lines down from `pos`, or up when negative, at the column `goal`, which is where `pos`
    -- is when nil. Answers the new position and the goal, for the next move to keep.
    function View:move(pos, delta, goal)
        local buf = self.buf
        goal = goal or buf:col_of(pos, self.tab_width)
        local n = math.max(math.min(buf:line_at(pos) + delta, buf:line_count() - 1), 0)
        return buf:byte_of(n, goal, self.tab_width), goal
    end

    -- Scrolls as little as keeps `pos` at least `margin` lines inside the view.
    function View:follow(pos, margin)
        local n, top, height = self.buf:line_at(pos), self:top(), self.size.height
        if n < top + margin then
            self:set_top(math.max(n - margin, 0))
        elseif n > top + height - 1 - margin then
            self:set_top(n - (height - 1 - margin))
        end
    end
end

-- The file a buffer came from: its path, its stamp when it was last read or written (false for a
-- file that isn't there yet), and the buffer's version then. With these the four states of the
-- book's Files chapter fall out: modified is the version moving, and a change on disk is the stamp.
-- Opening, saving and reloading never copy the text into Lua.
local File = {}
do
    File.__index = File

    -- A file that isn't there opens empty, and saving it expects it still isn't.
    function File.open(path)
        local buf, stamp = coroutine.yield({ 'read', path, buffer = true })
        if not buf then
            if stamp ~= 'missing' then return nil, stamp end
            buf, stamp = gauchito.buffer(), false
        end
        return setmetatable({ path = path, buf = buf, stamp = stamp, saved = buf.version }, File)
    end

    -- A buffer with no file yet; it gets one on its first save with a path.
    function File.new(buf) return setmetatable({ buf = buf, stamp = false, saved = buf.version }, File) end

    function File:modified() return self.buf.version ~= self.saved end

    -- Writes the buffer to `path`, which becomes its path. It is refused with `changed on disk`
    -- when someone else wrote the file since.
    function File:save(path)
        local version = self.buf.version
        local expected = path == self.path and self.stamp or false
        local stamp, err = coroutine.yield({ 'write', path, self.buf, expected = expected })
        if not stamp then return nil, err end
        self.path, self.stamp, self.saved = path, stamp, version
        return true
    end

    -- Takes in the file as it is on disk through the edits that differ.
    function File:reload()
        local new, stamp = coroutine.yield({ 'read', self.path, buffer = true })
        if not new then return nil, stamp end
        self.buf:replace(new)
        self.stamp, self.saved = stamp, self.buf.version
        return true
    end
end

-- micro's IsWordChar: letters, digits and `_`.
local WORD = '_'

local TABSIZE = 4
local SCROLLMARGIN = 3
local SCROLLSPEED = 2

local screen = { width = 80, height = 22 }
local docs = {}
local doc
local message
local prompting
local ruler = true
local last_search
local histories = {}
local quit = false

---------------------------------------------------------------------------------------------------
-- Ranges: anchor and head, a cursor when they are equal.

local function from(r) return math.min(r.anchor, r.head) end
local function to(r) return math.max(r.anchor, r.head) end
local function ranges() return doc.sel.ranges, doc.sel.primary end
local function head() return doc.sel.ranges[doc.sel.primary].head end

local function set(rs, primary) doc.sel:set(rs, primary) end

-- Moves every cursor to what `f` answers for it; `extend` keeps the anchor, as shift does.
local function each(f, extend)
    local rs, primary = ranges()
    for i, r in ipairs(rs) do
        local pos = f(r)
        rs[i] = { anchor = extend and r.anchor or pos, head = pos }
    end
    set(rs, primary)
end

local function selected() return from(doc.sel.ranges[doc.sel.primary]) ~= to(doc.sel.ranges[doc.sel.primary]) end

---------------------------------------------------------------------------------------------------
-- Documents

local function new_doc(file)
    local d = { file = file, buf = file.buf, sel = gauchito.selection(file.buf), left = 0 }
    d.history = History.new(d.buf, d.sel)
    d.view = View.new(d.buf, { size = screen, tab_width = TABSIZE })
    return d
end

local function name(d) return d.file.path or 'No name' end

-- Undoing back to what was saved isn't a change, as micro compares with the file.
local function modified(d) return d.history:modified() end

local function open(path)
    local file, err = File.open(path)
    if not file then return nil, path .. ': ' .. err end
    return new_doc(file)
end

local function close(d)
    d.closed = true
    for i, other in ipairs(docs) do
        if other == d then
            table.remove(docs, i)
            doc = docs[math.min(i, #docs)]
        end
    end
    if not doc then quit = true end
end

---------------------------------------------------------------------------------------------------
-- Edits. One command is one undo step, and a run of typed chars is one too.

local typing = false

local function edit(changes)
    if #changes == 0 then return end
    doc.history:edit(changes, doc.sel)
    local rs, primary = ranges()
    for i, r in ipairs(rs) do
        rs[i] = { anchor = r.head, head = r.head }
    end
    set(rs, primary)
end

-- Replaces every selection, or inserts at every cursor.
local function insert(text)
    local changes = {}
    for i, r in ipairs(doc.sel.ranges) do
        changes[i] = { from(r), to(r), type(text) == 'function' and text(r) or text }
    end
    edit(changes)
end

-- Deletes every selection, or what `span(head)` answers next to each cursor.
local function delete(span)
    local changes = {}
    for _, r in ipairs(doc.sel.ranges) do
        if from(r) ~= to(r) then
            table.insert(changes, { from(r), to(r), '' })
        else
            local p, q = span(r.head)
            if p ~= q then table.insert(changes, { p, q, '' }) end
        end
    end
    edit(changes)
end

---------------------------------------------------------------------------------------------------
-- Motions, from internal/buffer/cursor.go. They stop at the edges of a line, except a step past
-- them, which crosses it.

local function word_right(buf, pos)
    local eol = buf:eol(buf:line_at(pos))
    if pos == eol then return buf:right(pos) end
    local function class(p) return p < eol and buf:char_class(p, WORD) or 'eol' end
    while class(pos) == 'whitespace' do
        pos = buf:right(pos)
    end
    if pos == eol then return pos end
    if class(pos) == 'punct' and class(buf:right(pos)) ~= 'word' then
        while class(pos) == 'punct' do
            pos = buf:right(pos)
        end
        return pos
    end
    pos = buf:right(pos)
    while class(pos) == 'word' do
        pos = buf:right(pos)
    end
    return pos
end

local function word_left(buf, pos)
    local bol = buf:bol(buf:line_at(pos))
    if pos == bol then return buf:left(pos) end
    pos = buf:left(pos)
    local function class(p) return buf:char_class(p, WORD) end
    while pos > bol and class(pos) == 'whitespace' do
        pos = buf:left(pos)
    end
    if pos == bol and class(pos) == 'whitespace' then return pos end
    if class(pos) == 'punct' and (pos == bol or class(buf:left(pos)) ~= 'word') then
        while pos > bol and class(buf:left(pos)) == 'punct' do
            pos = buf:left(pos)
        end
        return pos
    end
    while pos > bol and class(buf:left(pos)) == 'word' do
        pos = buf:left(pos)
    end
    return pos
end

-- Home goes to the first char that isn't blank, and from there to the start of the line.
local function start_of_text(buf, pos)
    local first = buf:first_non_ws(pos)
    if pos == first then return buf:bol(buf:line_at(pos)) end
    return first
end

local function paragraph(buf, pos, dir)
    local n = buf:line_at(pos) + dir
    while n > 0 and n < buf:line_count() - 1 and buf:line(n) ~= '' do
        n = n + dir
    end
    n = math.max(math.min(n, buf:line_count() - 1), 0)
    return buf:bol(n)
end

-- Up and down keep the column they started from, until something else moves the cursor.
local goal

local function vertical(lines, extend)
    local buf = doc.buf
    local rs, primary = ranges()
    goal = goal or {}
    for i, r in ipairs(rs) do
        local pos = r.head
        if not extend and r.anchor ~= r.head then pos = lines < 0 and from(r) or to(r) end
        -- Past the first or the last line, micro goes to the start or the end of the text.
        local n = buf:line_at(pos) + lines
        if n < 0 then
            pos = 0
        elseif n >= buf:line_count() then
            pos = buf:len()
        else
            pos, goal[i] = doc.view:move(pos, lines, goal[i])
        end
        rs[i] = { anchor = extend and r.anchor or pos, head = pos }
    end
    set(rs, primary)
end

-- Left and right on a selection land on its edge, like micro's Deselect.
local function horizontal(step, edge, extend)
    each(function(r)
        if not extend and r.anchor ~= r.head then return edge(r) end
        return step(doc.buf, r.head)
    end, extend)
end

---------------------------------------------------------------------------------------------------
-- Lines

local function line_range(buf, r)
    local first, last = buf:line_at(from(r)), buf:line_at(to(r))
    if last > first and to(r) == buf:bol(last) then last = last - 1 end
    local stop = last + 1 < buf:line_count() and buf:bol(last + 1) or buf:len()
    return buf:bol(first), stop, first, last
end

local function indent_of(buf, pos)
    local line = buf:slice(buf:bol(buf:line_at(pos)), pos)
    return line:match('^[ \t]*')
end

-- Each selection's lines, or the cursor's line, by `f(bol)` answering a change.
local function each_line(f)
    local buf, changes = doc.buf, {}
    local seen = {}
    for _, r in ipairs(doc.sel.ranges) do
        local _, _, first, last = line_range(buf, r)
        for n = first, last do
            if not seen[n] then
                seen[n] = true
                local change = f(buf:bol(n), n)
                if change then table.insert(changes, change) end
            end
        end
    end
    doc.history:edit(changes, doc.sel)
end

local function outdent(bol, n)
    local line = doc.buf:line(n)
    local cut = line:match('^\t') or line:match('^' .. string.rep(' ?', TABSIZE))
    if cut and #cut > 0 then return { bol, bol + #cut, '' } end
end

-- The line above or below the selection's lines goes to their other side, and the cursor goes with
-- its text.
local function move_lines(dir)
    local buf = doc.buf
    local r = doc.sel.ranges[doc.sel.primary]
    local _, _, first, last = line_range(buf, r)
    local count = buf:line_count() - (buf:ends_with_newline() and 1 or 0)
    local other = dir < 0 and first - 1 or last + 1
    if other < 0 or other >= count then return end
    local nl = buf:line_ending() == 'crlf' and '\r\n' or '\n'
    local a, b = math.min(first, other), math.max(last, other)
    local lines = {}
    for n = a, b do
        table.insert(lines, buf:line(n))
    end
    if dir < 0 then
        table.insert(lines, table.remove(lines, 1))
    else
        table.insert(lines, 1, table.remove(lines))
    end
    local delta = (#buf:line(other) + #nl) * dir
    doc.history:edit({ { buf:bol(a), buf:eol(b), table.concat(lines, nl) } })
    set({ { anchor = r.anchor + delta, head = r.head + delta } })
end

---------------------------------------------------------------------------------------------------
-- Clipboard. With no selection, copy and cut take the whole line, like CopyLine and CutLine.

-- What copy, cut and duplicate act on: each selection, or each cursor's line, in order, and two
-- cursors on one line take it once.
local function targets()
    local buf, out = doc.buf, {}
    for _, r in ipairs(doc.sel.ranges) do
        local p, q = from(r), to(r)
        if p == q then
            p, q = line_range(buf, r)
        end
        local last = out[#out]
        if last and p < last[2] then
            last[2] = math.max(last[2], q)
        else
            table.insert(out, { p, q, line = from(r) == to(r) })
        end
    end
    return out
end

local function clip_text()
    local parts = {}
    for _, t in ipairs(targets()) do
        table.insert(parts, doc.buf:slice(t[1], t[2]))
    end
    return table.concat(parts, '\n')
end

local function cut_lines()
    local changes = {}
    for _, t in ipairs(targets()) do
        table.insert(changes, { t[1], t[2], '' })
    end
    edit(changes)
end

---------------------------------------------------------------------------------------------------
-- Drawing

local width = gauchito.width

local REVERSE = { reverse = true }

local FILETYPES = {
    lua = 'lua',
    go = 'go',
    rs = 'rust',
    py = 'python',
    js = 'javascript',
    ts = 'typescript',
    c = 'c',
    h = 'c',
    cpp = 'c++',
    md = 'markdown',
    sh = 'shell',
    json = 'json',
    toml = 'toml',
    yml = 'yaml',
    yaml = 'yaml',
    html = 'html',
    css = 'css',
    zig = 'zig',
    txt = 'unknown',
}

local function statusline(f, y)
    local buf, h = doc.buf, head()
    local ext = doc.file.path and doc.file.path:match('%.([^./]+)$')
    local left = string.format(
        '%s %s(%d,%d) | ft:%s | %s | utf-8',
        name(doc),
        modified(doc) and '+ ' or '',
        buf:line_at(h) + 1,
        buf:col_of(h, TABSIZE) + 1,
        FILETYPES[ext] or 'unknown',
        buf:line_ending() == 'crlf' and 'dos' or 'unix'
    )
    ui.bar(f, y, left, 'Alt-g: bindings, Ctrl-g: help', REVERSE)
end

-- Where things landed on the last frame, for the mouse to find them.
local layout = { top_y = 0, gutter = 0, rows = 0, tabs = {} }

local function tabbar(f)
    local x = 0
    layout.tabs = {}
    for _, d in ipairs(docs) do
        local label = ' ' .. name(d) .. ' '
        f:text(x, 0, label, d == doc and REVERSE or nil)
        table.insert(layout.tabs, { x, x + width(label), d })
        x = x + width(label) + 1
    end
end

local function draw_text(f, gutter)
    local d, buf = doc, doc.buf
    local h = head()
    local col = buf:col_of(h, TABSIZE)
    if col < d.left then d.left = col end
    if col >= d.left + screen.width then d.left = col - screen.width + 1 end
    local spans = {}
    for _, r in ipairs(d.sel.ranges) do
        if from(r) ~= to(r) then table.insert(spans, { from = from(r), to = to(r), style = REVERSE }) end
    end
    return ui.pane(f, d.view, {
        gutter = gutter,
        left = d.left,
        at = h,
        spans = function() return spans end,
        number = ruler and function(g, n)
            local number = tostring(n + 1)
            g:text(gutter - 1 - #number, 0, number)
        end,
    })
end

local function render()
    local f = gauchito.frame()
    local top_y = #docs > 1 and 1 or 0
    local gutter = ruler and #tostring(doc.buf:line_count()) + 1 or 0
    local rows = math.max(f.h - 2 - top_y, 1)
    screen.width, screen.height = math.max(f.w - gutter, 1), rows
    layout.top_y, layout.gutter, layout.rows = top_y, gutter, rows
    -- The wheel scrolls the view and leaves the cursor where it is, until the next key or click.
    if not doc.scrolled then doc.view:follow(head(), math.min(SCROLLMARGIN, (rows - 1) // 2)) end
    if top_y == 1 then tabbar(f) end
    local cx, cy = draw_text(f:region(0, top_y, f.w, rows), gutter)
    if cy then cy = cy + top_y end
    statusline(f, f.h - 2)
    if prompting then
        cx, cy = prompting:draw(f:region(0, f.h - 1, f.w, 1))
        cy = cy + f.h - 1
    elseif message then
        f:text(0, f.h - 1, message)
    end
    if cx then f:cursor(cx, cy, 'block') end
    f:draw()
end

---------------------------------------------------------------------------------------------------
-- Input

-- micro's ExternallyModified, asked before each event as BufPane.HandleEvent does: the stamp on disk
-- when it differs from the one held, and nil for a file it can't stat. With reload off, the stamp is
-- taken as is, so a save writes over the change as micro's does.
local function outside(d)
    if not d.file.path then return nil end
    local now = coroutine.yield({ 'stat', d.file.path })
    if not now or now == d.file.stamp then return nil end
    if d.no_reload then
        d.file.stamp = now
        return nil
    end
    return now
end

-- The next key, or with `mouse` the next click, drag, scroll or paste too. A prompt reads keys
-- only, and takes a paste into its line; the mouse waits for it to end.
local function next_event(mouse)
    if quit then return { kind = 'key', code = 'esc', ctrl = false, alt = false, shift = false } end
    render()
    while true do
        local event = coroutine.yield({ 'input' })
        if event.kind == 'key' then return event end
        if event.kind == 'paste' then
            if mouse then return event end
            if prompting then prompting:paste(event.text) end
            render()
        elseif event.kind == 'mouse' then
            if mouse and event.action ~= 'move' then return event end
        else
            if event.kind == 'signal' then
                quit = true
                return { kind = 'key', code = 'esc', ctrl = false, alt = false, shift = false }
            end
            if event.kind == 'error' then message = event.message end
            render()
        end
    end
end

local function next_key() return next_event(false) end

-- The infobar: answers the line, or nil on esc. `change` runs on every edit of it.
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
        local done = p:feed(next_key())
        if done then
            prompting = nil
            if done == 'accept' then return p.text end
            return nil
        end
    end
end

local function yes_no(question)
    message = question
    while true do
        local key = next_key()
        if key.ch == 'y' or key.ch == 'n' then
            message = nil
            return key.ch == 'y'
        end
        if key.code == 'esc' or quit then
            message = nil
            return nil
        end
    end
end

---------------------------------------------------------------------------------------------------
-- Commands

local function save(path)
    if not path and not doc.file.path then
        path = prompt('Filename: ')
        if not path or path == '' then return false end
    end
    -- eofnewline: a file that doesn't end with a line break gets one.
    local buf = doc.buf
    if buf:len() > 0 and not buf:ends_with_newline() then
        doc.history:edit({ { buf:len(), buf:len(), buf:line_ending() == 'crlf' and '\r\n' or '\n' } })
    end
    local ok, err = doc.file:save(path or doc.file.path)
    if not ok then
        message = err == 'changed on disk' and 'The file on disk has changed since it was opened' or err
        return false
    end
    doc.history:mark_saved()
    message = 'Saved ' .. doc.file.path
    return true
end

-- micro's ReOpen: the file as it is on disk, as one undo step, and nothing unsaved after it.
local function reload(d)
    d.history:commit()
    local version, ranges, primary = d.buf.version, d.sel.ranges, d.sel.primary
    local ok, err = d.file:reload()
    if not ok then return nil, err end
    if d.buf.version ~= version then d.history:take(d.buf.version, ranges, primary) end
    d.history:mark_saved()
    return true
end

-- micro's reload = prompt: y reloads, n keeps the text and takes the new modtime, esc also stops
-- asking for this buffer.
local function ask_reload(d, stamp)
    local answer = yes_no('The file on disk has changed. Reload file? (y,n,esc)')
    if answer == nil then d.no_reload = true end
    if not answer then
        d.file.stamp = stamp
        return
    end
    local ok, err = reload(d)
    if not ok then message = err end
end

local function quit_doc()
    if modified(doc) then
        local answer = yes_no('Save changes to ' .. name(doc) .. ' before closing? (y,n,esc)')
        if answer == nil then return end
        if answer and not save() then return end
    end
    close(doc)
end

local function open_in_tab(path, replace)
    local d, err = open(path)
    if not d then
        message = err
        return
    end
    if replace then
        for i, other in ipairs(docs) do
            if other == doc then
                other.closed = true
                docs[i] = d
            end
        end
    else
        table.insert(docs, d)
    end
    doc = d
end

local function goto_line(arg)
    local line, col = arg:match('^(%d+):?(%d*)$')
    if not line then
        message = 'Invalid line number'
        return
    end
    local buf = doc.buf
    local n = math.max(math.min(tonumber(line) - 1, buf:line_count() - 1), 0)
    local pos = buf:byte_of(n, math.max((tonumber(col) or 1) - 1, 0), TABSIZE)
    set({ { anchor = pos, head = pos } })
end

-- micro ignores case by default; `flags` says otherwise.
local function search(regex, start, dir, flags)
    local spans = coroutine.yield({ 'search', doc.buf, (flags or '(?mi)') .. regex })
    if not spans or #spans == 0 then return nil end
    if dir > 0 then
        for _, s in ipairs(spans) do
            if s.from >= start then return s end
        end
        return spans[1]
    end
    for i = #spans, 1, -1 do
        if spans[i].to <= start and spans[i].from < start then return spans[i] end
    end
    return spans[#spans]
end

local function find_next(dir)
    if not last_search then return end
    local r = doc.sel.ranges[doc.sel.primary]
    local s = search(last_search, dir > 0 and to(r) or from(r), dir)
    if not s then
        message = 'No matches found'
        return
    end
    set({ { anchor = s.from, head = s.to } })
end

local function find()
    local before, primary = ranges()
    local start = head()
    local regex = prompt('Find (regex): ', {
        change = function(text)
            set(before, primary)
            local s = text ~= '' and search(text, start, 1)
            if s then set({ { anchor = s.from, head = s.to } }) end
        end,
    })
    if not regex or regex == '' then
        set(before, primary)
        return
    end
    last_search = regex
end

-- Alt-n: the word under the cursor, then the next match of the selection as one more cursor.
local function spawn_cursor()
    local buf = doc.buf
    local rs, primary = ranges()
    local r = rs[primary]
    if from(r) == to(r) then
        if buf:char_class(r.head, WORD) ~= 'word' then return end
        local p, q = r.head, r.head
        while p > 0 and buf:char_class(buf:left(p), WORD) == 'word' do
            p = buf:left(p)
        end
        while q < buf:len() and buf:char_class(q, WORD) == 'word' do
            q = buf:right(q)
        end
        rs[primary] = { anchor = p, head = q }
        return set(rs, primary)
    end
    -- Rust's regex takes any escaped punctuation but < and >.
    local literal = buf:slice(from(r), to(r))
        :gsub('%p', function(c) return (c == '<' or c == '>') and c or '\\' .. c end)
    local s = search(literal, to(r), 1, '')
    if not s or s.from == from(r) then return end
    table.insert(rs, { anchor = s.from, head = s.to })
    set(rs, #rs)
end

local commands

local function command_mode(text)
    local line = prompt('> ', {
        text = text,
        complete = function(t)
            if t:find('%s') then return {} end
            local out = {}
            for _, n in ipairs({ 'goto', 'open', 'quit', 'replaceall', 'save', 'tab' }) do
                if n:sub(1, #t) == t then table.insert(out, n) end
            end
            return out
        end,
    })
    if not line then return end
    local cmd, arg = line:match('^(%S+)%s*(.-)%s*$')
    if cmd == 'save' then
        save(arg ~= '' and arg or nil)
    elseif cmd == 'quit' then
        quit_doc()
    elseif cmd == 'open' then
        open_in_tab(arg, true)
    elseif cmd == 'tab' then
        open_in_tab(arg, false)
    elseif cmd == 'goto' then
        goto_line(arg)
    elseif cmd == 'replaceall' then
        local search_text, value = arg:match('^"(.-)"%s+"(.-)"$')
        if not search_text then
            search_text, value = arg:match('^(%S+)%s+(%S*)$')
        end
        if not search_text then
            message = 'Usage: replaceall "search" "value"'
            return
        end
        local spans = coroutine.yield({ 'search', doc.buf, '(?m)' .. search_text })
        local changes = {}
        for _, s in ipairs(spans or {}) do
            table.insert(changes, { s.from, s.to, value })
        end
        doc.history:edit(changes, doc.sel)
        message = 'Replaced ' .. #changes .. ' occurrences of ' .. search_text
    elseif cmd then
        message = 'Unknown command ' .. cmd
    end
end

commands = {
    CursorUp = function() vertical(-1, false) end,
    CursorDown = function() vertical(1, false) end,
    SelectUp = function() vertical(-1, true) end,
    SelectDown = function() vertical(1, true) end,
    CursorPageUp = function() vertical(-screen.height, false) end,
    CursorPageDown = function() vertical(screen.height, false) end,
    SelectPageUp = function() vertical(-screen.height, true) end,
    SelectPageDown = function() vertical(screen.height, true) end,
    CursorLeft = function()
        horizontal(function(buf, p) return buf:left(p) end, from, false)
    end,
    CursorRight = function()
        horizontal(function(buf, p) return buf:right(p) end, to, false)
    end,
    SelectLeft = function()
        horizontal(function(buf, p) return buf:left(p) end, from, true)
    end,
    SelectRight = function()
        horizontal(function(buf, p) return buf:right(p) end, to, true)
    end,
    WordLeft = function() horizontal(word_left, from, false) end,
    WordRight = function() horizontal(word_right, to, false) end,
    SelectWordLeft = function() horizontal(word_left, from, true) end,
    SelectWordRight = function() horizontal(word_right, to, true) end,
    StartOfTextToggle = function()
        each(function(r) return start_of_text(doc.buf, r.head) end)
    end,
    SelectToStartOfTextToggle = function()
        each(function(r) return start_of_text(doc.buf, r.head) end, true)
    end,
    StartOfText = function()
        each(function(r) return doc.buf:first_non_ws(r.head) end)
    end,
    EndOfLine = function()
        each(function(r) return doc.buf:eol(doc.buf:line_at(r.head)) end)
    end,
    SelectToEndOfLine = function()
        each(function(r) return doc.buf:eol(doc.buf:line_at(r.head)) end, true)
    end,
    CursorStart = function() set({ { anchor = 0, head = 0 } }) end,
    CursorEnd = function() set({ { anchor = doc.buf:len(), head = doc.buf:len() } }) end,
    SelectToStart = function()
        each(function() return 0 end, true)
    end,
    SelectToEnd = function()
        each(function() return doc.buf:len() end, true)
    end,
    ParagraphPrevious = function()
        each(function(r) return paragraph(doc.buf, r.head, -1) end)
    end,
    ParagraphNext = function()
        each(function(r) return paragraph(doc.buf, r.head, 1) end)
    end,
    SelectAll = function() set({ { anchor = 0, head = doc.buf:len() } }) end,

    InsertNewline = function()
        insert(function(r) return '\n' .. indent_of(doc.buf, from(r)) end)
    end,
    Backspace = function()
        delete(function(p) return doc.buf:left(p), p end)
    end,
    Delete = function()
        delete(function(p) return p, doc.buf:right(p) end)
    end,
    DeleteWordLeft = function()
        delete(function(p) return word_left(doc.buf, p), p end)
    end,
    InsertTab = function()
        if selected() then
            return each_line(function(bol) return { bol, bol, '\t' } end)
        end
        insert('\t')
    end,
    OutdentSelection = function() each_line(outdent) end,
    MoveLinesUp = function() move_lines(-1) end,
    MoveLinesDown = function() move_lines(1) end,
    Duplicate = function()
        local buf = doc.buf
        local changes = {}
        for _, t in ipairs(targets()) do
            local text = buf:slice(t[1], t[2])
            if t.line and t[2] == buf:len() and text:sub(-1) ~= '\n' then text = '\n' .. text end
            table.insert(changes, { t[2], t[2], text })
        end
        doc.history:edit(changes, doc.sel)
    end,
    Copy = function()
        gauchito.clipboard.set(clip_text())
        message = selected() and 'Copied selection' or 'Copied line'
    end,
    Cut = function()
        gauchito.clipboard.set(clip_text())
        cut_lines()
        message = 'Cut'
    end,
    CutLine = function()
        each(function(r) return r.head end)
        gauchito.clipboard.set(clip_text())
        cut_lines()
        message = 'Cut line'
    end,
    Paste = function(text)
        text = text or gauchito.clipboard.get()
        if text then
            insert(text)
            message = 'Pasted clipboard'
        end
    end,
    Undo = function()
        local rs, primary = doc.history:undo()
        if rs then
            set(rs, primary)
        else
            message = 'Nothing to undo'
        end
    end,
    Redo = function()
        local rs, primary = doc.history:redo()
        if rs then
            set(rs, primary)
        else
            message = 'Nothing to redo'
        end
    end,

    Save = function() save() end,
    Quit = quit_doc,
    OpenFile = function() command_mode('open ') end,
    CommandMode = function() command_mode() end,
    GotoLine = function() command_mode('goto ') end,
    Find = find,
    FindNext = function() find_next(1) end,
    FindPrevious = function() find_next(-1) end,
    ToggleRuler = function() ruler = not ruler end,
    AddTab = function()
        table.insert(docs, new_doc(File.new(gauchito.buffer())))
        doc = docs[#docs]
    end,
    PreviousTab = function()
        for i, d in ipairs(docs) do
            if d == doc then
                doc = docs[(i - 2) % #docs + 1]
                return
            end
        end
    end,
    NextTab = function()
        for i, d in ipairs(docs) do
            if d == doc then
                doc = docs[i % #docs + 1]
                return
            end
        end
    end,
    SpawnMultiCursor = spawn_cursor,
    RemoveMultiCursor = function()
        local rs = ranges()
        if #rs > 1 then
            table.remove(rs)
            set(rs, #rs)
        end
    end,
    RemoveAllMultiCursors = function()
        local r = doc.sel.ranges[doc.sel.primary]
        set({ r })
    end,
    Escape = function()
        local r = doc.sel.ranges[doc.sel.primary]
        set({ { anchor = r.head, head = r.head } })
        message = nil
    end,
}

-- defaults_other.go, in Helix's names for keys.
local keys = keymap.map({
    { 'up', 'CursorUp' },
    { 'down', 'CursorDown' },
    { 'left', 'CursorLeft' },
    { 'right', 'CursorRight' },
    { 'S-up', 'SelectUp' },
    { 'S-down', 'SelectDown' },
    { 'S-left', 'SelectLeft' },
    { 'S-right', 'SelectRight' },
    { 'C-left A-b', 'WordLeft' },
    { 'C-right A-f', 'WordRight' },
    { 'S-C-left', 'SelectWordLeft' },
    { 'S-C-right', 'SelectWordRight' },
    { 'A-up', 'MoveLinesUp' },
    { 'A-down', 'MoveLinesDown' },
    { 'A-left home', 'StartOfTextToggle' },
    { 'A-right end A-e', 'EndOfLine' },
    { 'A-a', 'StartOfText' },
    { 'S-A-left S-home', 'SelectToStartOfTextToggle' },
    { 'S-A-right S-end', 'SelectToEndOfLine' },
    { 'C-up C-home', 'CursorStart' },
    { 'C-down C-end', 'CursorEnd' },
    { 'S-C-up S-C-home', 'SelectToStart' },
    { 'S-C-down S-C-end', 'SelectToEnd' },
    { 'A-{', 'ParagraphPrevious' },
    { 'A-}', 'ParagraphNext' },
    { 'ret', 'InsertNewline' },
    { 'backspace C-h', 'Backspace' },
    { 'A-backspace', 'DeleteWordLeft' },
    { 'tab', 'InsertTab' },
    { 'S-tab', 'OutdentSelection' },
    { 'del', 'Delete' },
    { 'C-o', 'OpenFile' },
    { 'C-s F2', 'Save' },
    { 'C-f F3 F7', 'Find' },
    { 'C-n', 'FindNext' },
    { 'C-p', 'FindPrevious' },
    { 'C-z', 'Undo' },
    { 'C-y', 'Redo' },
    { 'C-c', 'Copy' },
    { 'C-x', 'Cut' },
    { 'C-k', 'CutLine' },
    { 'C-d', 'Duplicate' },
    { 'C-v', 'Paste' },
    { 'C-a', 'SelectAll' },
    { 'C-t', 'AddTab' },
    { 'A-,', 'PreviousTab' },
    { 'A-.', 'NextTab' },
    { 'pageup', 'CursorPageUp' },
    { 'pagedown', 'CursorPageDown' },
    { 'S-pageup', 'SelectPageUp' },
    { 'S-pagedown', 'SelectPageDown' },
    { 'C-r', 'ToggleRuler' },
    { 'C-l', 'GotoLine' },
    { 'C-q F4 F10', 'Quit' },
    { 'C-e', 'CommandMode' },
    { 'esc', 'Escape' },
    { 'A-n', 'SpawnMultiCursor' },
    { 'A-p', 'RemoveMultiCursor' },
    { 'A-c', 'RemoveAllMultiCursors' },
})

local VERTICAL = {
    CursorUp = true,
    CursorDown = true,
    SelectUp = true,
    SelectDown = true,
    CursorPageUp = true,
    CursorPageDown = true,
    SelectPageUp = true,
    SelectPageDown = true,
}

-- SelectWord and SelectLine, from internal/buffer/cursor.go: what a second and a third click on
-- one place select, and what a drag after them grows by.
local function word_start(buf, pos)
    local bol = buf:bol(buf:line_at(pos))
    while pos > bol and buf:char_class(buf:left(pos), WORD) == 'word' do
        pos = buf:left(pos)
    end
    return pos
end

local function word_end(buf, pos)
    local eol = buf:eol(buf:line_at(pos))
    while buf:right(pos) < eol and buf:char_class(buf:right(pos), WORD) == 'word' do
        pos = buf:right(pos)
    end
    return buf:right(pos)
end

local function word_around(buf, pos)
    local n = buf:line_at(pos)
    if buf:bol(n) == buf:eol(n) then return pos, pos end
    if pos == buf:eol(n) or buf:char_class(pos, WORD) ~= 'word' then return pos, buf:right(pos) end
    return word_start(buf, pos), word_end(buf, pos)
end

local function line_around(buf, pos)
    local n = buf:line_at(pos)
    return buf:bol(n), buf:right(buf:eol(n))
end

-- DoubleClickThreshold, from internal/config/globals.go.
local DOUBLE_CLICK = 400
local click = { count = 0 }

-- How many clicks this one makes on its place: a second within the threshold selects the word, a
-- third the line, and one more the word again.
local function count_click(pos)
    local now = gauchito.now()
    local again = click.pos == pos and click.time and now - click.time < DOUBLE_CLICK
    click.pos, click.time = pos, now
    if not again then
        click.count = 1
    elseif click.count == 2 then
        click.count = 3
    else
        click.count = 2
    end
    return click.count
end

-- AddWordToSelection and AddLineToSelection: a drag that leaves what the clicks selected grows it
-- to the word or the line under the mouse.
local function grown(buf, pos)
    if pos < click.from and click.count == 2 then return word_start(buf, pos), click.to end
    if pos < click.from then return buf:bol(buf:line_at(pos)), click.to end
    if pos > click.to and click.count == 2 then return click.from, word_end(buf, pos) end
    if pos > click.to then return click.from, buf:right(buf:eol(buf:line_at(pos))) end
    return click.from, click.to
end

-- MousePress, MouseDrag, MouseMultiCursor and the wheel. A click on a tab goes to it.
local function on_mouse(m)
    if m.action == 'scroll' then
        local rows = m.direction == 'up' and -SCROLLSPEED or m.direction == 'down' and SCROLLSPEED or 0
        doc.view:set_top(math.max(math.min(doc.view:top() + rows, doc.buf:line_count() - 1), 0))
        doc.scrolled = true
        return
    end
    if m.button ~= 'left' then return end
    if layout.top_y == 1 and m.y == 0 then
        for _, tab in ipairs(layout.tabs) do
            if m.action == 'press' and m.x >= tab[1] and m.x < tab[2] then doc = tab[3] end
        end
        return
    end
    if m.y < layout.top_y or m.y >= layout.top_y + layout.rows then return end
    local buf = doc.buf
    local n = math.min(doc.view:top() + m.y - layout.top_y, buf:line_count() - 1)
    local pos = buf:byte_of(n, math.max(m.x - layout.gutter, 0) + doc.left, TABSIZE)
    doc.scrolled, goal = false, nil
    if typing then
        doc.history:commit()
        typing = false
    end
    local rs, primary = ranges()
    if m.action == 'press' and m.ctrl then
        table.insert(rs, { anchor = pos, head = pos })
        set(rs, #rs)
    elseif m.action == 'press' then
        local count = count_click(pos)
        click.from, click.to = pos, pos
        if count == 2 then click.from, click.to = word_around(buf, pos) end
        if count == 3 then click.from, click.to = line_around(buf, pos) end
        set({ { anchor = click.from, head = click.to } })
    elseif m.action == 'drag' and click.count > 1 then
        local p, q = grown(buf, pos)
        rs[primary] = { anchor = p, head = q }
        set(rs, primary)
    elseif m.action == 'drag' then
        rs[primary].head = pos
        set(rs, primary)
    end
end

local function run(command, ...)
    if not VERTICAL[command] then goal = nil end
    if typing then
        doc.history:commit()
        typing = false
    end
    message = nil
    -- A command that fails says so and leaves the editor, and what isn't saved, alone.
    local ok, err = pcall(commands[command], ...)
    if not ok then message = tostring(err) end
    if doc and not quit then doc.history:commit() end
end

local function handle(key)
    doc.scrolled = false
    local command = keys[keymap.name(key)]
    if command then
        run(command)
    elseif key.ch and not key.ctrl and not key.alt then
        goal = nil
        typing = true
        insert(key.ch)
    end
end

return function()
    for _, path in ipairs(gauchito.argv) do
        local d, err = open(path)
        if d then
            table.insert(docs, d)
        else
            message = err
        end
    end
    if #docs == 0 then table.insert(docs, new_doc(File.new(gauchito.buffer()))) end
    doc = docs[1]
    gauchito.mouse(true)
    while not quit do
        local event = next_event(true)
        -- micro checks the pane the event goes to, and opens the prompt after handling the event.
        local d = doc
        local stamp = outside(d)
        if event.kind == 'mouse' then
            on_mouse(event)
        elseif event.kind == 'paste' then
            -- micro's BufPane takes a paste as its Paste action, with the terminal's line breaks.
            doc.scrolled = false
            run('Paste', (event.text:gsub('\r\n?', '\n')))
        else
            handle(event)
        end
        if stamp and not d.closed and not quit then ask_reload(d, stamp) end
    end
end
