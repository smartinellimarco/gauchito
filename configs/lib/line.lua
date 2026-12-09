-- One line of text and a cursor in it, edited with insert mode's keys: `C-w` deletes the word
-- before the cursor, `C-b` and `C-f` move a char, `backspace` deletes one.
local keys = require('lib.keys')

local Line = {}

Line.__index = Line

function Line.new(text)
    text = text or ''
    return setmetatable({ text = text, pos = #text }, Line)
end

local function back(text, pos) return utf8.offset(text, -1, pos + 1) - 1 end

local function forward(text, pos) return utf8.offset(text, 2, pos + 1) - 1 end

function Line:set(text, pos)
    self.text, self.pos = text, pos
end

function Line:feed(key)
    local name = keys.name(key)
    local text, pos = self.text, self.pos

    if name == 'backspace' and pos > 0 then
        local start = back(text, pos)
        self:set(text:sub(1, start) .. text:sub(pos + 1), start)
    elseif name == 'C-w' then
        local start = text:sub(1, pos):find('[^%s]*%s*$') - 1
        self:set(text:sub(1, start) .. text:sub(pos + 1), start)
    elseif name == 'C-b' and pos > 0 then
        self.pos = back(text, pos)
    elseif name == 'C-f' and pos < #text then
        self.pos = forward(text, pos)
    elseif key.ch and not key.ctrl and not key.alt then
        self:set(text:sub(1, pos) .. key.ch .. text:sub(pos + 1), pos + #key.ch)
    end
end

-- The cells from the start of the line to the cursor.
function Line:x() return gauchito.width(self.text:sub(1, self.pos)) end

return Line
