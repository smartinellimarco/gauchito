+++
title = "Completion"
weight = 30
+++

Completing the word before the cursor with the words of the buffer. The same shape serves any
source: a language server's answer is another list of candidates.

## Candidates

The words come from a search over the buffer, which runs off the main thread, and a matcher ranks
them against what was typed:

```lua,check
local function prefix(head)
    local from = head
    while from > 0 and buf:char_class(buf:left(from), '_') == 'word' do from = buf:left(from) end
    return from, buf:slice(from, head)
end

local function candidates(head)
    local from, typed = prefix(head)
    if typed == '' then return {}, from end

    local seen, words = { [typed] = true }, {}
    for _, hit in ipairs(coroutine.yield({ 'search', buf, '\\w+' })) do
        local word = buf:slice(hit.from, hit.to)
        if not seen[word] then
            seen[word] = true
            words[#words + 1] = word
        end
    end

    local found = {}
    for _, hit in ipairs(coroutine.yield({ 'match', gauchito.matcher(words), '^' .. typed, 10 })) do
        found[#found + 1] = words[hit.index]
    end
    return found, from
end
```

`^` in the query asks for words that start with what was typed. Without it the match is fuzzy, as
in a picker.

## The menu

The menu is a state `show()` draws, and its keys are read where the menu opens, as in a
[prompt](@/recipes/prompts.md):

```lua,check
local menu

local function complete(head)
    local words, from = candidates(head)
    if #words == 0 then return end
    menu = { words = words, selected = 1 }
    while true do
        show()
        local key = coroutine.yield({ 'input', only = 'key' })
        if key.code == 'down' or key.code == 'tab' then
            menu.selected = menu.selected % #words + 1
        elseif key.code == 'up' then
            menu.selected = (menu.selected - 2) % #words + 1
        elseif key.code == 'enter' then
            replace(from, head, words[menu.selected])
            break
        else
            break
        end
    end
    menu = nil
end
```

## Drawing it

Under the cursor, in a region as wide as the longest word. `x` and `row` are where `show()` put the
cursor:

```lua
local function draw_menu(f, x, row)
    local w = 0
    for _, word in ipairs(menu.words) do
        w = math.max(w, gauchito.width(word))
    end
    local box = f:region(x, row + 1, w + 2, #menu.words)
    box:clear()
    for i, word in ipairs(menu.words) do
        box:text(1, i - 1, word, i == menu.selected and { reverse = true } or nil)
    end
end

-- at the end of show(), before f:draw()
if menu then draw_menu(f, x, row) end
```

A region clips what it draws, so a menu at the bottom of the screen is cut and never spills. A
config that wants it above the cursor in that case checks `row + 1 + #menu.words > f.h` first.
