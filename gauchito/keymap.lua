-- Keys to commands. A menu is a list of { keys, target } entries, where keys are the names of the
-- keys that reach it, separated by spaces, and the target is a command, which the keymap never
-- looks into, or another menu. A reader is fed one key at a time and says when a command is ready.

local M = {}

local BASES = { space = 'space', enter = 'ret' }

-- Helix's notation, which its keymaps and vim's read alike: modifiers in the order S-, A-, C-, and a
-- char carries its own shift, so shift-a is `A` and shift-tab is `S-tab`.
function M.name(key)
    local base = key.code == 'char' and (key.ch == '-' and 'minus' or key.ch)
        or BASES[key.code] or key.code:gsub('^f(%d)', 'F%1')
    return (key.shift and key.code ~= 'char' and 'S-' or '')
        .. (key.alt and 'A-' or '')
        .. (key.ctrl and 'C-' or '')
        .. base
end

local function is_menu(target) return type(target) == 'table' and target.map ~= nil end

-- A sticky menu stays open after a command, until esc or a key it doesn't have.
function M.menu(title, entries, sticky)
    local node = { title = title, entries = entries, map = {}, sticky = sticky }
    for _, entry in ipairs(entries) do
        for name in entry[1]:gmatch('%S+') do node.map[name] = entry end
    end
    return node
end

-- `over` wins key by key; where both have a menu on the same key, the two menus merge.
function M.merge(base, over)
    local entries = {}
    local replaced = {}
    for _, entry in ipairs(over.entries) do
        for name in entry[1]:gmatch('%S+') do replaced[name] = entry end
    end
    for _, entry in ipairs(base.entries) do
        local first = entry[1]:match('%S+')
        local o = replaced[first]
        if o and is_menu(o[2]) and is_menu(entry[2]) then
            table.insert(entries, { entry[1], M.merge(entry[2], o[2]) })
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
    return M.menu(base.title, entries, base.sticky)
end

-- What an infobox lists for a menu: `label(names)` spells the keys of an entry, and
-- `describe(command)` what a command does. A menu is described by its title.
function M.info(node, describe, label)
    label = label or function(names) return table.concat(names, ', ') end
    local items = {}
    for _, entry in ipairs(node.entries) do
        local names = {}
        for name in entry[1]:gmatch('%S+') do table.insert(names, name) end
        local text = is_menu(entry[2]) and entry[2].title or describe(entry[2])
        table.insert(items, { label(names), text })
    end
    return { title = node.title, items = items }
end

-- A reader walks menus as keys arrive. With `count`, digits before the first key say how many
-- times, as in Helix and Vim.
--
-- `feed(root, key)` answers nil while it waits for more keys, false for a key nothing is bound to,
-- and otherwise { command, count, has_count, keys }, with every key it took. While it waits, `typed`
-- has the names so far and `node` the menu it is in.
local Reader = {}
Reader.__index = Reader

function M.reader(opts)
    return setmetatable({ count_keys = opts and opts.count }, Reader)
end

function Reader:reset()
    self.typed, self.keys, self.node, self.count, self.counting = nil, nil, nil, nil, nil
end

function Reader:feed(root, key)
    local name = M.name(key)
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

return M
