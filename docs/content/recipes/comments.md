+++
title = "Comments"
weight = 26
+++

Toggling a line comment on every line the selection touches. If all of them are commented already
it takes the comment off; otherwise it comments the ones that have text. The token depends on the
language, so it is an argument:

```lua,check
local function toggle_comment(token)
    local r = sel.ranges[sel.primary]
    local first = buf:line_at(math.min(r.anchor, r.head))
    local last = buf:line_at(math.max(r.anchor, r.head))
    local escaped = token:gsub('%p', '%%%0')
    local all = true

    for n = first, last do
        local text = buf:line(n)
        if text:find('%S') and not text:find('^%s*' .. escaped) then all = false end
    end

    local splices = {}
    for n = first, last do
        local text = buf:line(n)
        local at = buf:first_non_ws(buf:bol(n))
        local _, to = text:find('^%s*' .. escaped .. ' ?')
        if all and to then
            splices[#splices + 1] = gauchito.splice(at, buf:bol(n) + to, '')
        elseif not all and text:find('%S') then
            splices[#splices + 1] = gauchito.splice(at, at, token .. ' ')
        end
    end
    buf:apply(splices)
end
```

All the splices go in one batch, so one undo takes the whole toggle back, and each position speaks
of the text before the batch: no line needs adjusting for the comments added above it.

[`gauchito.languages()`](../../reference/data/#gauchito-languages) knows the token of each language, as `comment-token`
(see [Languages](@/concepts/tools.md#languages)).
