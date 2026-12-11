+++
title = "Clipboard"
weight = 25
+++

Copying the primary selection and pasting at the cursor:

```lua,check
local function copy()
    local r = sel.ranges[sel.primary]
    local from, to = math.min(r.anchor, r.head), math.max(r.anchor, r.head)
    local ok, err = gauchito.clipboard.set({ buf, from, to })
    if not ok then message = err end
end

local function paste()
    local text, err = gauchito.clipboard.get()
    if not text then message = err return end
    local head = sel.ranges[sel.primary].head
    replace(head, head, text)
end
```

`{ buf, from, to }` hands a part of the buffer to the clipboard without copying it into Lua first.
Both are plain calls, with no yield. Over ssh they reach the clipboard of the machine `gau` runs on
(see [Tools](@/concepts/tools.md#the-clipboard)).
