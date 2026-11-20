-- Pairs and text objects, by position. They walk the buffer from the cursor and stop at what they
-- find, so they cost the distance to it and never the size of the file. Each answers bytes, or nil
-- when there is nothing there.

local M = {}

-- Brackets that nest, Helix's BRACKETS (helix-core/src/match_brackets.rs); `matching` and
-- `surrounding` read them, and a config may change them.
M.pairs = {
    ['('] = ')', ['['] = ']', ['{'] = '}', ['<'] = '>',
    ['‘'] = '’', ['“'] = '”', ['«'] = '»', ['「'] = '」', ['（'] = '）',
}
-- The chars besides letters and digits that `word` takes as part of a word.
M.word_chars = '_'
-- Helix's PAIRS: the brackets and the quotes, which don't nest.
M.closest_pairs = { ['"'] = '"', ["'"] = "'", ['`'] = '`' }
for opener, closer in pairs(M.pairs) do M.closest_pairs[opener] = closer end

function M.matching(buf, pos)
    local ch = buf:char(pos)
    local closer = M.pairs[ch]
    local opener
    for o, c in pairs(M.pairs) do
        if c == ch then opener = o end
    end
    if not closer and not opener then return nil end
    local depth, at = 0, pos
    if closer then
        while at < buf:len() do
            local c = buf:char(at)
            if c == ch then depth = depth + 1 elseif c == closer then depth = depth - 1 end
            if depth == 0 then return at end
            at = buf:right(at)
        end
    else
        while true do
            local c = buf:char(at)
            if c == ch then depth = depth + 1 elseif c == opener then depth = depth - 1 end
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

-- The pair of `opener` and `closer` around `pos`, as the byte of each. A quote pairs with another
-- on the same line.
function M.surrounding(buf, pos, opener, closer, skip)
    skip = skip or 0
    if opener == closer then
        local bol, eol = buf:line_start_of(pos), buf:line_end_of(pos)
        if eol == bol then return nil end
        local left
        local at = math.min(pos, buf:left(eol))
        while true do
            if buf:char(at) == opener then left = at break end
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
                if skip == 0 then left = at break end
                skip = skip - 1
            else
                depth = depth - 1
            end
        end
        if at == 0 then break end
        at = buf:left(at)
    end
    if not left then return nil end
    local right = M.matching(buf, left)
    if right then return left, right end
end

-- The nearest pair around `pos`, of brackets or quotes.
function M.closest(buf, pos)
    local best
    for opener, closer in pairs(M.closest_pairs) do
        local l, r = M.surrounding(buf, pos, opener, closer)
        if l and (not best or l > best[1]) then best = { l, r } end
    end
    if best then return best[1], best[2] end
end

-- The pair a char belongs to; any other char pairs with itself, like a quote.
function M.pair_of(ch)
    if M.pairs[ch] then return ch, M.pairs[ch] end
    for opener, closer in pairs(M.pairs) do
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

-- A run of one class of chars around `pos`; `big` joins word and punctuation, as Helix's `W` does.
-- Around it, the blanks after it, or the ones before when there are none after.
function M.word(buf, pos, big, inside)
    local class = buf:char_class(pos, M.word_chars)
    if class == 'eol' then return nil end
    local function same(at)
        local k = buf:char_class(at, M.word_chars)
        if big then return is_space(k) == is_space(class) end
        return k == class
    end
    local s, e = pos, buf:right(pos)
    while s > 0 and same(buf:left(s)) do s = buf:left(s) end
    while e < buf:len() and same(e) do e = buf:right(e) end
    if not inside then
        local e2 = e
        while e2 < buf:len() and buf:char_class(e2) == 'whitespace' do e2 = buf:right(e2) end
        if e2 > e then
            e = e2
        else
            while s > 0 and buf:char_class(buf:left(s)) == 'whitespace' do s = buf:left(s) end
        end
    end
    return s, e
end

-- The lines around `pos` that are all blank or all not; around it, the blank lines after.
function M.paragraph(buf, pos, inside)
    local n = buf:line_at(pos)
    local blank = buf:line(n):match('^%s*$') ~= nil
    local first, last = n, n
    local function same(m) return (buf:line(m):match('^%s*$') ~= nil) == blank end
    while first > 0 and same(first - 1) do first = first - 1 end
    while last < last_line(buf) and same(last + 1) do last = last + 1 end
    if not inside then
        while last < last_line(buf) and buf:line(last + 1):match('^%s*$') do last = last + 1 end
    end
    return buf:bol(first), line_start(buf, last + 1)
end

-- The object `kind` names around `pos`: `w` and `W` words, `p` a paragraph, `m` the closest pair,
-- or the pair of that char. Inside a pair leaves its two chars out.
function M.select(buf, pos, kind, inside)
    if kind == 'w' or kind == 'W' then return M.word(buf, pos, kind == 'W', inside) end
    if kind == 'p' then return M.paragraph(buf, pos, inside) end
    local l, r
    if kind == 'm' then
        l, r = M.closest(buf, pos)
    else
        local opener, closer = M.pair_of(kind)
        l, r = M.surrounding(buf, pos, opener, closer)
    end
    if not l then return nil end
    -- A step of a char, not a byte: « and 「 take more than one.
    if inside then return buf:right(l), r end
    return l, buf:right(r)
end

return M
