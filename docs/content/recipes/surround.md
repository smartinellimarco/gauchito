+++
title = "Surround"
weight = 28
+++

Putting a pair around every selection, and taking away the chars that surround one:

```lua,check
local function ends(r)
    return math.min(r.anchor, r.head), math.max(r.anchor, r.head)
end

local function surround(open, close)
    local splices = {}
    for _, r in ipairs(sel.ranges) do
        local from, to = ends(r)
        if from == to then
            splices[#splices + 1] = gauchito.splice(from, from, open .. close)
        else
            splices[#splices + 1] = gauchito.splice(from, from, open)
            splices[#splices + 1] = gauchito.splice(to, to, close)
        end
    end
    buf:apply(splices)
end

local function unsurround()
    local splices = {}
    for _, r in ipairs(sel.ranges) do
        local from, to = ends(r)
        if from > 0 and to < buf:len() then
            splices[#splices + 1] = gauchito.splice(buf:left(from), from, '')
            splices[#splices + 1] = gauchito.splice(to, buf:right(to), '')
        end
    end
    buf:apply(splices)
end
```

A cursor gets both chars in one splice, since two splices at the same position would say nothing
about their order. The selections follow the edit on their own: each one still holds the text it
held.
