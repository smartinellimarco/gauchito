local TAB = 4
local TEXT_ROWS = 4

local HIDDEN = { fg = 'dark-gray' }
local TITLE = { bold = true }
local FOCUSED = { reverse = true, bold = true }
local SELECTED = { reverse = true }
local KINDS = {
    sel = { fg = 'cyan', underline = true, bold = true },
    mark = { fg = 'yellow', underline = true, bold = true },
    pin = { fg = 'magenta', underline = true, bold = true },
}

local GROWN = 'abcdefghijkl'

local HELP = {
    'tab other replica   arrows move   shift+arrows select   type, enter, backspace edit',
    'C-z undo   C-y redo   C-k mark the selection   C-p pin the cursor   C-s send to the other   C-a sync both   C-r reset   C-q quit',
    'C-t how the focused replica keeps all this   C-g type twelve letters, a batch each, to grow it',
}

local replicas, focus, pins, said
local inside = false
local names, labels = {}, 0

local function name_of(replica)
    if not names[replica] then
        labels = labels + 1
        names[replica] = 'r' .. labels
    end

    return names[replica]
end

local function short(op)
    local replica, lamport = op:match('^(%x+):(%d+)$')

    return name_of(replica) .. '.' .. lamport
end

local function shorts(ops)
    local out = {}

    for i, op in ipairs(ops) do
        out[i] = short(op)
    end

    return table.concat(out, ' ')
end

local function parsed(anchor)
    if anchor == 'start' or anchor == 'end' then return { side = anchor } end

    local side, replica, lamport, part, at = anchor:match('^(%a+) (%x+):(%d+):(%d+):(%d+)$')

    return { side = side, op = replica .. ':' .. lamport, part = tonumber(part), at = tonumber(at) }
end

local function told(anchor)
    local a = parsed(anchor)
    if not a.op then return a.side end

    return string.format('%s byte %d of %s', a.side, a.at, short(a.op))
end

local function claim(r)
    local batches = r.buf:dump().batches
    local last = batches[#batches]

    if last then names[last.op:match('^%x+')] = r.name end
end

local function made(r, version)
    table.insert(r.made, version)
    r.undone = {}
    claim(r)
end

local function fresh()
    local a = { name = 'A', buf = gauchito.buffer('hola mundo'), made = {}, undone = {}, marks = 0 }
    local b = { name = 'B', buf = gauchito.buffer(), made = {}, undone = {}, marks = 0 }

    names, labels = {}, 0
    b.buf:merge(a.buf:ops())

    for _, r in ipairs({ a, b }) do
        r.sel = gauchito.selection(r.buf)
        r.ns = gauchito.namespace()
    end

    claim(a)
    replicas, focus, pins = { a, b }, 1, {}
    said = 'B is a replica of A: an empty buffer that merged every op of A'
end

local function head(r)
    return r.sel.ranges[r.sel.primary].head
end

local function place(r, pos, extend)
    local anchor = extend and r.sel.ranges[r.sel.primary].anchor or pos

    r.sel:set({ { anchor = anchor, head = pos } })
end

local function replace(r, from, to, text)
    if from == to and text == '' then return end

    local version, edits = r.buf:apply({ gauchito.splice(from, to, text) })

    made(r, version)
    place(r, edits[1].new_to)
    said = string.format('%s made batch %s', r.name, short(r.buf:op(version)))
end

local function typed(r, text)
    local range = r.sel.ranges[r.sel.primary]

    replace(r, math.min(range.anchor, range.head), math.max(range.anchor, range.head), text)
end

local function erase(r, forward)
    local range = r.sel.ranges[r.sel.primary]
    local from, to = math.min(range.anchor, range.head), math.max(range.anchor, range.head)

    if from == to and forward then
        to = r.buf:right(to)
    elseif from == to then
        from = r.buf:left(from)
    end

    replace(r, from, to, '')
end

local function undo(r)
    local version = table.remove(r.made)
    if not version then
        said = r.name .. ' has nothing of its own to undo'
        return
    end

    local undoing = r.buf:undo({ version })

    table.insert(r.undone, undoing)
    claim(r)
    said = string.format('%s made batch %s, which takes %s out', r.name, short(r.buf:op(undoing)), short(r.buf:op(version)))
end

local function redo(r)
    local undoing = table.remove(r.undone)
    if not undoing then
        said = r.name .. ' has nothing to redo'
        return
    end

    local again = r.buf:undo({ undoing })

    table.insert(r.made, again)
    claim(r)
    said = string.format('%s made batch %s, which takes the undo %s out', r.name, short(r.buf:op(again)), short(r.buf:op(undoing)))
end

local function mark(r)
    local range = r.sel.ranges[r.sel.primary]
    local from, to = math.min(range.anchor, range.head), math.max(range.anchor, range.head)

    r.marks = r.marks + 1

    local label = 'm' .. r.marks

    r.buf:mark(r.ns, { { from = from, to = to, gravity = { 'right', 'left' }, data = label } })
    said = string.format('%s keeps mark %s on [%d, %d): it lives in this buffer and never travels', r.name, label, from, to)
end

local function pin(r)
    local text = r.buf:pin(head(r), 'left')

    table.insert(pins, { label = 'p' .. #pins + 1, text = text, by = r.name })
    said = string.format('pin p%d made in %s: "%s". It is a value, held by nobody', #pins, r.name, told(text))
end

local function vector_of(r)
    local out = {}

    for replica, count in r.buf:vector():gmatch('(%x+):(%d+)') do
        table.insert(out, count .. ' of ' .. name_of(replica))
    end

    if #out == 0 then return 'nothing' end

    return table.concat(out, ', ')
end

local function send(from, to)
    local ops = from.buf:ops(to.buf:vector())
    if ops == '' then return string.format('%s said its vector (%s) and %s has nothing more', to.name, vector_of(to), from.name) end

    local versions, _, err = to.buf:merge(ops)
    if not versions then return string.format('%s could not merge: %s', to.name, err) end

    local merged = {}

    for i, version in ipairs(versions) do
        merged[i] = short(to.buf:op(version))
    end

    return string.format('%s said its vector and merged what it lacked: %s', to.name, table.concat(merged, ' '))
end

local function anchors_of(r, dump)
    local held = {}
    local sels = 0

    for _, range in ipairs(r.sel:dump()) do
        sels = sels + 1

        local label = 'sel' .. (sels > 1 and sels or '')

        table.insert(held, { kind = 'sel', label = label .. ' anchor', anchor = range.anchor, pos = r.buf:place(range.anchor) })
        table.insert(held, { kind = 'sel', label = label .. ' head', anchor = range.head, pos = r.buf:place(range.head) })
    end

    for _, m in ipairs(dump.marks) do
        table.insert(held, { kind = 'mark', label = m.data .. ' from', anchor = m.from, pos = r.buf:place(m.from) })
        table.insert(held, { kind = 'mark', label = m.data .. ' to', anchor = m.to, pos = r.buf:place(m.to) })
    end

    for _, p in ipairs(pins) do
        local pos, err = r.buf:place(p.text)

        table.insert(held, { kind = 'pin', label = p.label, anchor = p.text, pos = pos, err = err })
    end

    return held
end

local function style_at(piece, k, held)
    for _, h in ipairs(held) do
        local a = parsed(h.anchor)

        if a.op == piece.op and a.part == piece.part and a.at == piece.start + k then return KINDS[h.kind] end
    end

    return not piece.visible and HIDDEN or nil
end

local function shown(char)
    if char == '\n' then return '⏎' end
    if char == '\t' then return '→' end
    if char == ' ' then return '·' end

    return char
end

local function quoted(text)
    local out = {}

    for _, code in utf8.codes(text) do
        table.insert(out, shown(utf8.char(code)))
    end

    return '"' .. table.concat(out) .. '"'
end

local function standing_undos(dump)
    local by = {}

    for _, batch in ipairs(dump.batches) do
        for _, undone in ipairs(batch.undoes) do
            if not batch.out then by[undone] = short(batch.op) end
        end
    end

    return by
end

local function why(piece, undone_by)
    if undone_by[piece.op] then return 'hidden: ' .. short(piece.op) .. ' is out, by ' .. undone_by[piece.op] end
    if #piece.deletes == 0 then return '' end

    local standing, lifted = {}, {}

    for _, deleter in ipairs(piece.deletes) do
        if undone_by[deleter] then
            table.insert(lifted, short(deleter) .. ' (out, by ' .. undone_by[deleter] .. ')')
        else
            table.insert(standing, short(deleter))
        end
    end

    if #standing > 0 then return 'hidden: taken out by ' .. table.concat(standing, ' ') end

    return 'back: was taken out by ' .. table.concat(lifted, ' ')
end

local PIECES = { 0, 8, 19, 25 }

local function draw_piece(f, y, piece, at, held, undone_by)
    local dim = not piece.visible and HIDDEN or nil
    local part = piece.part > 0 and '#' .. piece.part or ''
    local x = PIECES[4]
    local k = 0

    f:text(PIECES[1], y, short(piece.op) .. part, dim)
    f:text(PIECES[2], y, piece.start .. '-' .. piece.start + piece.len, dim)
    f:text(PIECES[3], y, piece.visible and tostring(at) or '-', dim)

    for _, code in utf8.codes(piece.text) do
        local char = utf8.char(code)

        f:text(x, y, shown(char), style_at(piece, k, held))
        x = x + gauchito.width(shown(char))
        k = k + #char
    end

    f:text(math.max(x + 2, PIECES[4] + 14), y, why(piece, undone_by), HIDDEN)
end

local function says(cut)
    local parts = {}

    if cut.text ~= '' then
        local where = cut.after and told(cut.after) or 'at the start'

        table.insert(parts, 'put ' .. quoted(cut.text) .. ' ' .. where)
    end

    for _, run in ipairs(cut.removed) do
        local a = parsed(run.from)

        table.insert(parts, string.format('took %d-%d of %s', a.at, a.at + run.len, short(a.op)))
    end

    return table.concat(parts, ', ')
end

local function said_by(batch)
    if #batch.undoes > 0 then return 'undo: takes ' .. shorts(batch.undoes) .. ' out' end

    local parts = {}

    for _, cut in ipairs(batch.cuts) do
        table.insert(parts, says(cut))
    end

    return table.concat(parts, '; ')
end

local function draw_text(f, r, focused)
    local at = head(r)
    local range = r.sel.ranges[r.sel.primary]
    local from, to = math.min(range.anchor, range.head), math.max(range.anchor, range.head)
    local first = math.max(r.buf:line_at(at) - TEXT_ROWS + 1, 0)

    for row = 0, TEXT_ROWS - 1 do
        local n = first + row
        if n >= r.buf:line_count() then break end

        local spans = from < to and { { from = from, to = to, style = SELECTED } } or nil
        local x = f:line(0, row, r.buf, n, 0, TAB, spans, at)

        if x and focused then f:cursor(x, row, 'bar') end
    end
end

local function draw_replica(f, r, focused)
    local dump = r.buf:dump()
    local held = anchors_of(r, dump)
    local undone_by = standing_undos(dump)
    local y = TEXT_ROWS + 2
    local at = 0

    f:text(0, 0, ' ' .. r.name .. ' ', focused and FOCUSED or TITLE)
    f:text(5, 0, 'VECTOR: the ops it has are ' .. vector_of(r))
    draw_text(f:region(0, 1, f.w, TEXT_ROWS), r, focused)

    f:text(0, y, 'FRAGMENTS: every run of bytes ever put in, in the order of the text', TITLE)
    y = y + 1
    f:text(PIECES[1], y, 'batch', HIDDEN)
    f:text(PIECES[2], y, 'its bytes', HIDDEN)
    f:text(PIECES[3], y, 'at', HIDDEN)
    f:text(PIECES[4], y, 'text', HIDDEN)

    for _, piece in ipairs(dump.fragments) do
        y = y + 1
        draw_piece(f, y, piece, at, held, undone_by)
        if piece.visible then at = at + piece.len end
    end

    y = y + 2
    f:text(0, y, 'ANCHORS: what holds on to a byte', TITLE)

    for _, h in ipairs(held) do
        y = y + 1

        local where = h.err and ('not here: ' .. h.err) or ''

        if h.pos then where = 'now at ' .. h.pos end

        f:text(0, y, string.format('%-9s', h.label), KINDS[h.kind])
        f:text(10, y, told(h.anchor) .. '  ' .. where)
    end

    y = y + 2
    f:text(0, y, 'BATCHES: what each op says, which is all that travels', TITLE)

    for _, batch in ipairs(dump.batches) do
        y = y + 1

        local line = string.format('%-7s %s', short(batch.op), said_by(batch))
        local out = batch.out and '  (out, by ' .. (undone_by[batch.op] or '?') .. ')' or ''

        f:text(0, y, line .. out, batch.out and HIDDEN or nil)
    end
end

local function by_id(dump)
    local items = {}

    for _, piece in ipairs(dump.fragments) do
        items[piece.id] = piece
    end

    return items
end

local function node_line(node)
    local kind = node.leaf and 'leaf' or 'node'
    local holds = table.concat(node.holds, ' ')
    local what = node.leaf and 'fragments' or 'nodes'

    return string.format('%s %d   visible %d  hidden %d  count %d   %s: %s', kind, node.id, node.visible, node.hidden, node.count, what, holds)
end

local function node_of(dump, id)
    for _, node in ipairs(dump.nodes) do
        if node.id == id then return node end
    end
end

local function draw_tree(f, y, dump, id, depth, path)
    local node = node_of(dump, id)

    f:text(depth * 2, y, node_line(node), path[id] and KINDS.pin or nil)
    y = y + 1

    if node.leaf then return y end

    for _, child in ipairs(node.holds) do
        y = draw_tree(f, y, dump, child, depth + 1, path)
    end

    return y
end

local function find_steps(dump, items, pos)
    local steps, path = {}, {}
    local node = node_of(dump, dump.root)
    local left = pos

    while not node.leaf do
        local into

        path[node.id] = true

        for _, child in ipairs(node.holds) do
            local c = node_of(dump, child)

            if left < c.visible then
                into = c
                table.insert(steps, string.format('node %d: %d is inside node %d, which has %d visible. go in', node.id, left, c.id, c.visible))
                break
            end

            table.insert(steps, string.format('node %d: skip node %d, %d visible. %d - %d = %d', node.id, c.id, c.visible, left, c.visible, left - c.visible))
            left = left - c.visible
        end

        if not into then return steps, path, 'past the end of the text' end

        node = into
    end

    path[node.id] = true

    local skipped, over = 0, 0

    for _, id in ipairs(node.holds) do
        local piece = items[id]
        local width = piece.visible and piece.len or 0

        if left < width then
            local found = string.format('byte %d of %s', piece.start + left, short(piece.op))

            if skipped > 0 then
                table.insert(steps, string.format('leaf %d: skip %d fragments, %d visible. %d - %d = %d', node.id, skipped, over, left + over, over, left))
            end

            table.insert(steps, string.format('leaf %d: %d is inside fragment %d, %d visible: its byte %d', node.id, left, id, width, left))
            return steps, path, found, id
        end

        skipped, over = skipped + 1, over + width
        left = left - width
    end

    return steps, path, 'past the end of the text'
end

local function around(rows, at, room)
    local first = math.max(math.min(at - room // 2, #rows - room + 1), 1)
    local shown = {}

    if first > 1 then table.insert(shown, string.format('... %d before', first - 1)) end

    for i = first, math.min(first + room - 1, #rows) do
        table.insert(shown, rows[i])
    end

    if first + room - 1 < #rows then table.insert(shown, string.format('... %d after', #rows - first - room + 1)) end

    return shown
end

local function leaf_of(dump, id)
    for _, node in ipairs(dump.nodes) do
        if node.leaf then
            for _, held in ipairs(node.holds) do
                if held == id then return node end
            end
        end
    end
end

local function place_steps(dump, items, anchor)
    local a = parsed(anchor)
    local steps = {}
    if not a.op then return steps, a.side == 'start' and 0 or node_of(dump, dump.root).visible end

    local found

    for _, entry in ipairs(dump.index) do
        if entry.op == a.op and entry.part == a.part and entry.start <= a.at then found = entry end
    end

    local piece = items[found.id]

    table.insert(steps, string.format('index: the last entry of %s at or before byte %d starts at %d: fragment %d', short(a.op), a.at, found.start, found.id))

    local node = leaf_of(dump, found.id)
    local before = 0

    for _, id in ipairs(node.holds) do
        if id == found.id then break end
        before = before + (items[id].visible and items[id].len or 0)
    end

    table.insert(steps, string.format('leaf %d: the fragments before it have %d visible', node.id, before))

    while node.parent do
        local parent = node_of(dump, node.parent)
        local skipped = 0

        for _, child in ipairs(parent.holds) do
            if child == node.id then break end
            skipped = skipped + node_of(dump, child).visible
        end

        before = before + skipped
        table.insert(steps, string.format('node %d: the nodes before node %d have %d visible. so far %d', parent.id, node.id, skipped, before))
        node = parent
    end

    if not piece.visible then
        table.insert(steps, string.format('fragment %d is hidden: the place is where it was, %d', found.id, before))
        return steps, before
    end

    local pos = before + a.at - piece.start + (a.side == 'after' and 1 or 0)

    table.insert(steps, string.format('%d + (byte %d - first byte %d)%s = %d', before, a.at, piece.start, a.side == 'after' and ' + 1, since it is after' or '', pos))

    return steps, pos
end

local function draw_rows(f, y, title, rows, style)
    f:text(0, y, title, TITLE)

    for _, row in ipairs(rows) do
        y = y + 1
        if y >= f.h then return y end
        f:text(0, y, row, style)
    end

    return y + 2
end

local function draw_inside(f, r)
    local dump = r.buf:dump()
    local items = by_id(dump)
    local at = head(r)
    local anchor = r.buf:pin(at, 'left')
    local found, path, byte, under = find_steps(dump, items, at)
    local placed, pos = place_steps(dump, items, anchor)
    local half = f.w // 2
    local left, right = f:region(0, 0, half - 2, f.h), f:region(half, 0, f.w - half, f.h)
    local rows, index = {}, {}
    local entry_at = 1
    local named = parsed(anchor)

    for id = 0, #dump.fragments - 1 do
        local piece = items[id]
        local state = piece.visible and 'visible' or 'hidden '

        table.insert(rows, string.format('%-4d %-7s %-9s %s  %s', id, short(piece.op), piece.start .. '-' .. piece.start + piece.len, state, quoted(piece.text)))
    end

    for i, entry in ipairs(dump.index) do
        table.insert(index, string.format('%-7s byte %-4d -> fragment %d', short(entry.op), entry.start, entry.id))
        if entry.op == named.op and entry.part == named.part and entry.start <= named.at then entry_at = i end
    end

    local room = math.max((f.h - TEXT_ROWS - 12) // 2, 4)

    left:text(0, 0, ' ' .. r.name .. ' ', FOCUSED)
    left:text(5, 0, 'cursor at ' .. at)
    draw_text(left:region(0, 1, left.w, TEXT_ROWS), r, true)

    local y = draw_rows(left, TEXT_ROWS + 2, 'FRAGMENTS BY ID: an array. A fragment keeps its slot for good', around(rows, (under or 0) + 1, room))

    y = draw_rows(left, y, 'INDEX: batch and first byte to fragment, sorted. It finds a byte by its name', around(index, entry_at, room))
    draw_rows(left, y, 'HIDDEN: the bytes taken out, in the order of the text', { quoted(dump.hidden) })

    right:text(0, 0, 'TREE: the fragments in the order of the text. Each node keeps the sums of what is under it', TITLE)
    y = draw_tree(right, 1, dump, dump.root, 0, path) + 1

    table.insert(found, 'so position ' .. at .. ' is ' .. byte)
    y = draw_rows(right, y, 'FROM A POSITION TO A BYTE: position ' .. at .. ', from the root down', found)

    table.insert(placed, 'so it is at ' .. pos .. '. the host says ' .. tostring(r.buf:place(anchor)))
    draw_rows(right, y, 'FROM A NAME TO A POSITION: ' .. told(anchor) .. ', from the fragment up', placed)
end

local function show()
    local f = gauchito.frame()
    local half = f.w // 2

    f:clear()

    if inside then
        draw_inside(f:region(0, 0, f.w, f.h - 5), replicas[focus])
    end

    for i, r in ipairs(replicas) do
        if not inside then draw_replica(f:region((i - 1) * half, 0, half - 2, f.h - 5), r, i == focus) end
    end

    f:text(0, f.h - 5, said, { bold = true })

    for i, line in ipairs(HELP) do
        f:text(0, f.h - 4 + i, line, HIDDEN)
    end

    f:draw()
end

local function control(r, other, ch)
    if ch == 't' then
        inside = not inside
    elseif ch == 'g' then
        for letter in GROWN:gmatch('.') do
            typed(r, letter)
        end
    elseif ch == 'z' then
        undo(r)
    elseif ch == 'y' then
        redo(r)
    elseif ch == 'k' then
        mark(r)
    elseif ch == 'p' then
        pin(r)
    elseif ch == 's' then
        said = send(r, other)
    elseif ch == 'a' then
        said = send(r, other) .. ', and ' .. send(other, r)
    elseif ch == 'r' then
        fresh()
    end
end

local function handle(key)
    local r, other = replicas[focus], replicas[3 - focus]
    local at = head(r)

    if key.ctrl then
        control(r, other, key.ch)
    elseif key.code == 'tab' then
        focus = 3 - focus
    elseif key.code == 'left' then
        place(r, r.buf:left(at), key.shift)
    elseif key.code == 'right' then
        place(r, r.buf:right(at), key.shift)
    elseif key.code == 'home' then
        place(r, r.buf:bol(r.buf:line_at(at)), key.shift)
    elseif key.code == 'end' then
        place(r, r.buf:eol(r.buf:line_at(at)), key.shift)
    elseif key.code == 'enter' then
        typed(r, '\n')
    elseif key.code == 'backspace' then
        erase(r, false)
    elseif key.code == 'del' then
        erase(r, true)
    elseif key.ch and not key.alt then
        typed(r, key.ch)
    end
end

return function()
    fresh()
    show()

    while true do
        local event = coroutine.yield({ 'input' })

        if event.kind == 'key' and event.ctrl and event.ch == 'q' then return end
        if event.kind == 'key' then
            local ok, err = pcall(handle, event)
            if not ok then said = tostring(err) end
        end

        show()
    end
end
