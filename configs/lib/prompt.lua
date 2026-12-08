-- A line of text edited with readline's keys, after a `label`. It is fed one key at a time and says
-- when the line is accepted or cancelled.
--
-- `history` is a list the prompt reads with up and down and adds an accepted line to.
-- `complete(text)` gives what tab cycles through, put in place of the last word, and
-- `change(text)` runs on every edit.
local keys = require('lib.keys')
local ui = require('lib.ui')

local Prompt = {}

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
    local action = KEYS[keys.name(key)]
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

return Prompt
