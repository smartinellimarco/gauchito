-- gau -c example.lua file
--
-- A minimal editor. Arrows, home and end move; typing, enter, tab, backspace and del edit; ctrl-s
-- saves; ctrl-q quits, twice with unsaved changes.

local TAB = 8
local buf, sel
local file = {}
local top = 0
local message = ''
local goal_column

local function show()
    local f = gauchito.frame()
    local height = f.h - 1
    local head = sel.ranges[sel.primary].head
    local line = buf:line_at(head)
    if line < top then top = line end
    if line >= top + height then top = line - height + 1 end

    for row = 0, height - 1 do
        local n = top + row
        if n >= buf:line_count() then break end
        local x = f:line(0, row, f.w, buf, n, 0, TAB, nil, n == line and head or nil)
        if x then f:cursor(x, row, 'bar') end
    end
    local name = file.path or '[new]'
    local modified = buf.version ~= file.saved
    f:text(0, height, name .. (modified and ' +' or '') .. '  ' .. message)
    f:draw()
end

local function place(position)
    sel:set({ { anchor = position, head = position } })
end

local function replace(from, to, text)
    buf:apply({ gauchito.splice.new(from, to, text) }, sel)
end

local function save()
    if not file.path then
        message = 'no file to save to'
        return
    end
    local version = buf.version
    local stamp, err =
        coroutine.yield({ 'write', file.path, buf:slice(0, buf:len()), expected = file.stamp })
    if stamp then file.stamp, file.saved = stamp, version end
    message = stamp and 'saved' or err
end

local function vertical(lines, head)
    goal_column = goal_column or buf:col_of(head, TAB)
    local line = buf:line_at(head) + lines
    if line >= 0 and line < buf:line_count() then
        place(buf:byte_of(line, goal_column, TAB))
    end
end

local function handle(key, head)
    if key.code == 'up' then return vertical(-1, head) end
    if key.code == 'down' then return vertical(1, head) end
    goal_column = nil

    if key.ctrl and key.ch == 's' then
        save()
    elseif key.code == 'left' then
        place(buf:left(head))
    elseif key.code == 'right' then
        place(buf:right(head))
    elseif key.code == 'home' then
        place(buf:bol(buf:line_at(head)))
    elseif key.code == 'end' then
        place(buf:line_end_of(head))
    elseif key.code == 'enter' then
        replace(head, head, '\n')
    elseif key.code == 'tab' then
        replace(head, head, '\t')
    elseif key.code == 'backspace' and head > 0 then
        replace(buf:left(head), head, '')
    elseif key.code == 'del' and head < buf:len() then
        replace(head, buf:right(head), '')
    elseif key.ch and not key.ctrl and not key.alt then
        replace(head, head, key.ch)
    end
end

return function()
    file.path = gauchito.argv[1]
    -- A file that isn't there yet is expected not to be there when it is saved.
    file.stamp = false
    local bytes = ''
    if file.path then
        local read, how = coroutine.yield({ 'read', file.path })
        if read then
            bytes, file.stamp = read, how
        elseif how ~= 'missing' then
            error(file.path .. ': ' .. how)
        end
    end
    buf = assert(gauchito.buf.new(bytes))
    file.saved = buf.version
    sel = gauchito.selection.new(buf)
    show()

    local warned = false
    while true do
        local event = coroutine.yield({ 'input' })
        if event.kind == 'signal' then return end
        if event.kind == 'error' then
            message = event.message
            show()
        end
        if event.kind == 'resize' then show() end
        if event.kind == 'key' then
            message = ''
            local quitting = event.ctrl and event.ch == 'q'
            if quitting and (warned or buf.version == file.saved) then return end
            warned = quitting
            if quitting then
                message = 'unsaved changes: ctrl-q again to quit'
            else
                handle(event, sel.ranges[sel.primary].head)
            end
            show()
        end
    end
end
