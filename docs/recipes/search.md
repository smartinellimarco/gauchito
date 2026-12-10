# Search

## Next match

Searching forward from the cursor, wrapping around to the start when nothing is after it. The match
is selected, with the cursor at its end, so the next search starts after it:

```lua check
local function search_next(pattern)
    local head = sel.ranges[sel.primary].head
    local hits, err = coroutine.yield({ 'search', buf, pattern, head })
    if not hits then message = err return end
    if #hits == 0 then hits = coroutine.yield({ 'search', buf, pattern }) end
    local hit = hits[1]
    if not hit then message = 'no match' return end
    sel:set({ { anchor = hit.from, head = hit.to } })
end
```

`pattern` uses Rust's regex syntax: `(?i)hola` ignores case. A pattern that doesn't parse answers
`nil` and the parser's message, which goes to the status line.
[Reading a line](prompts.md#reading-a-line) reads the pattern from the user.

## Highlighting every match

The matches go into marks, so they follow the text while the user keeps typing:

```lua check
local matches = gauchito.ns()

local function highlight(pattern)
    local v = buf.version
    local hits = coroutine.yield({ 'search', buf, pattern })
    if not hits or buf.version ~= v then return end
    buf:clear(matches)
    buf:mark(matches, hits)
end
```

A hit is `{ from, to }`, which is already a mark. Hits for a text that changed during the search
are dropped (see [Stale results](../concepts/background.md#stale-results)). `show()` turns the marks on each line into spans:

```lua
local function match_spans(n)
    local spans = {}
    for _, m in ipairs(buf:marks_in(matches, buf:bol(n), buf:eol(n))) do
        -- a match whose text was deleted is empty, and an empty span still colors a cell
        if m.from < m.to then
            spans[#spans + 1] = { from = m.from, to = m.to, style = { bg = 'yellow', fg = 'black' } }
        end
    end
    return spans
end

-- in show(), for every line
local x = f:line(0, row, buf, n, 0, TAB, match_spans(n), n == line and head or nil)
```

## Search as you type

A search over a big buffer takes time, and a new key makes the previous search useless. Each key
cancels the previous search and starts a new one in the background, which posts its result:

```lua check
local searching

local function search_as_you_type(query)
    if searching then coroutine.yield({ 'cancel', searching }) end
    searching = coroutine.create(function()
        local v = buf.version
        local hits = coroutine.yield({ 'search', buf, query })
        coroutine.yield({ 'post', { kind = 'hits', hits = hits, version = v } })
    end)
    coroutine.yield(searching)
end
```

The main loop receives `{ kind = 'hits' }` like a key. If `buf.version` is no longer the event's
`version`, the text changed during the search and the positions are stale (see
[Stale results](../concepts/background.md#stale-results)).
