-- Names for keys.
local keys = {}

local BASES = { space = 'space', enter = 'ret' }

-- Helix's notation, which its keymaps and vim's read alike: modifiers in the order S-, A-, C-,
-- and a char carries its own shift, so shift-a is `A` and shift-tab is `S-tab`.
function keys.name(key)
    local base = key.code == 'char' and (key.ch == '-' and 'minus' or key.ch)
        or BASES[key.code]
        or key.code:gsub('^f(%d)', 'F%1')
    return (key.shift and key.code ~= 'char' and 'S-' or '')
        .. (key.alt and 'A-' or '')
        .. (key.ctrl and 'C-' or '')
        .. base
end

return keys
