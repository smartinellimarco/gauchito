# Undo history

A linear history, where each step groups the batches applied since the last `commit()`:

```lua
local history = { steps = {}, redo = {}, open = {} }

-- every edit goes through here instead of buf:apply
local function edit(splices)
    local v = buf:apply(splices, sel)
    if v then table.insert(history.open, v) end
end

-- closes the current step: on leaving insert mode, after each command, or on a pause in typing
local function commit()
    if #history.open == 0 then return end
    table.insert(history.steps, { versions = history.open, ranges = sel.ranges })
    history.open, history.redo = {}, {}
end

local function undo()
    commit()
    local step = table.remove(history.steps)
    if not step then return end
    local before = sel.ranges
    local v = buf:apply(buf:inverse(step.versions), sel)
    table.insert(history.redo, { versions = { v }, ranges = before })
end

local function redo()
    local step = table.remove(history.redo)
    if not step then return end
    local v = buf:apply(buf:inverse(step.versions), sel)
    table.insert(history.steps, { versions = { v }, ranges = step.ranges })
end
```

With the tutorial's editor, `replace` calls `edit` instead of `buf:apply`, and `handle` calls
`commit()` before every key that isn't typing, so a run of typed characters is one step.

Each step saves `sel.ranges`, so a config that wants the cursor back where it was calls `sel:set`
with them after an undo. Since an undo leaves later edits alone (see
[Later edits](../concepts/undo.md#later-edits)), this history keeps working after a reload or
another user's edit.

A history with a size limit drops its oldest step and calls `buf:forget` with the last version of
that step, so the buffer's log doesn't grow forever.
