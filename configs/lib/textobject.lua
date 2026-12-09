-- Pairs and text objects, by position. They walk the buffer from the cursor and stop at what they
-- find, so they cost the distance to it and never the size of the file. Each answers bytes, or nil
-- when there is nothing there.
local TextObject = {}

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
-- Other names a pair goes by, each for the char of a pair. A config sets them.
TextObject.aliases = {}
-- Names for the nearest of several pairs: `m` is the nearest of all, brackets or quotes, which are
-- Helix's PAIRS. A config may add more.
TextObject.nearest = { m = { '"', "'", '`' } }
for opener in pairs(TextObject.pairs) do
    table.insert(TextObject.nearest.m, opener)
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
        local bol, eol = buf:bol(buf:line_at(pos)), buf:eol(buf:line_at(pos))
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

-- The pair a char belongs to, through its alias; any other char pairs with itself, like a quote.
function TextObject.pair_of(ch)
    ch = TextObject.aliases[ch] or ch
    if TextObject.pairs[ch] then return ch, TextObject.pairs[ch] end
    for opener, closer in pairs(TextObject.pairs) do
        if closer == ch then return opener, closer end
    end
    return ch, ch
end

-- The pair `name` names around `pos`, the innermost when it names several, as the byte of its
-- opener and of its closer, and the opener and closer it is.
function TextObject.pair(buf, pos, name)
    local best
    for _, ch in ipairs(TextObject.nearest[name] or { name }) do
        local opener, closer = TextObject.pair_of(ch)
        local l, r = TextObject.surrounding(buf, pos, opener, closer)
        if l and (not best or l > best.l) then best = { l = l, r = r, opener = opener, closer = closer } end
    end
    if best then return best.l, best.r, best.opener, best.closer end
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

-- What a name selects besides a pair, each a function of `buf`, `pos` and `inside`. A config sets
-- them.
TextObject.objects = {
    w = function(buf, pos, inside) return TextObject.word(buf, pos, false, inside) end,
    W = function(buf, pos, inside) return TextObject.word(buf, pos, true, inside) end,
    p = function(buf, pos, inside) return TextObject.paragraph(buf, pos, inside) end,
}

-- The object `kind` names around `pos`: one of `objects`, or the pair `kind` names. Inside a pair
-- leaves its two chars out.
function TextObject.select(buf, pos, kind, inside)
    local object = TextObject.objects[kind]
    if object then return object(buf, pos, inside) end
    local l, r = TextObject.pair(buf, pos, kind)
    if not l then return nil end
    -- A step of a char, not a byte: « and 「 take more than one.
    if inside then return buf:right(l), r end
    return l, buf:right(r)
end

return TextObject
