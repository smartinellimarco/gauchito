+++
title = "Auto pairs"
weight = 27
+++

Typing an opening bracket inserts its pair and leaves the cursor between them. Typing the closing
one when it is already there steps over it, and backspace between a pair deletes both:

```lua,check
local PAIRS = { ['('] = ')', ['['] = ']', ['{'] = '}', ['"'] = '"' }
local CLOSERS = {}
for _, closer in pairs(PAIRS) do
    CLOSERS[closer] = true
end

local function type_char(head, ch)
    if CLOSERS[ch] and buf:char(head) == ch then return place(buf:right(head)) end
    if not PAIRS[ch] then return replace(head, head, ch) end
    replace(head, head, ch .. PAIRS[ch])
    place(head + #ch)
end

local function backspace(head)
    local before = head > 0 and buf:char(buf:left(head)) or ''
    if PAIRS[before] and buf:char(head) == PAIRS[before] then
        return replace(buf:left(head), buf:right(head), '')
    end
    replace(buf:left(head), head, '')
end
```

`handle` calls `type_char(head, key.ch)` where the tutorial calls `replace(head, head, key.ch)`, and
`backspace(head)` for the backspace key.

Helix keeps each language's pairs in `auto-pairs`, which [`gauchito.languages()`](../../reference/data/#gauchito-languages) answers
(see [Languages](@/concepts/tools.md#languages)).
