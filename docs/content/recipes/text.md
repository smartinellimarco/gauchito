+++
title = "Words and lines"
weight = 16
+++

## Next word

[`buf:char_class`](../../reference/buffers/#buf-char_class) sorts each char into `'word'`, `'whitespace'`, `'eol'` or `'punct'`. A word motion
skips the chars of the current class, then the spaces after them. Here `_` counts as part of a word:

```lua,check
local function next_word(pos)
    local class = buf:char_class(pos, '_')
    while pos < buf:len() and buf:char_class(pos, '_') == class do pos = buf:right(pos) end
    while pos < buf:len() and buf:char_class(pos, '_') == 'whitespace' do pos = buf:right(pos) end
    return pos
end
```

## Selecting the word under the cursor

```lua,check
local function select_word()
    local head = sel.ranges[sel.primary].head
    local from, to = head, head
    while from > 0 and buf:char_class(buf:left(from), '_') == 'word' do from = buf:left(from) end
    while to < buf:len() and buf:char_class(to, '_') == 'word' do to = buf:right(to) end
    sel:set({ { anchor = from, head = to } })
end
```

## Deleting a line

The line `pos` is on, with its line break. The last line has none, so it ends at the end of the
text:

```lua,check
local function delete_line(pos)
    local n = buf:line_at(pos)
    local to = n + 1 < buf:line_count() and buf:bol(n + 1) or buf:len()
    replace(buf:bol(n), to, '')
end
```

## Trimming trailing spaces

One splice per line, all in one batch. Every position refers to the text before the batch, so no
splice needs adjusting for the ones before it:

```lua,check
local function trim()
    local splices = {}
    for n = 0, buf:line_count() - 1 do
        local text = buf:line(n)
        local trimmed = text:match('^(.-)%s*$')
        if #trimmed < #text then
            splices[#splices + 1] = gauchito.splice(buf:bol(n) + #trimmed, buf:eol(n), '')
        end
    end
    buf:apply(splices)
end
```

`buf:bol(n) + #trimmed` is arithmetic on a position, which is safe here: `#trimmed` counts the bytes
of whole characters, so the sum lands on a character boundary.
