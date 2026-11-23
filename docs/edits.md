# Changing text

## Splices

A **splice** describes one change: replace the bytes from position `p` to position `q` with some
text.

```lua
gauchito.splice.new(3, 3, 'x')      -- insert: nothing between 3 and 3 is replaced by 'x'
gauchito.splice.new(1, 3, '')       -- delete: the bytes from 1 to 3 are replaced by nothing
gauchito.splice.new(0, 4, 'chau')   -- replace the first 4 bytes
```

`p` must not be greater than `q`, and both must be valid positions (see [Text](text.md#positions)).

## Applying them

`buf:apply` is the only way to change the text. It takes a list of splices:

```lua
local buf = gauchito.buf.new('hola')
buf:apply({ gauchito.splice.new(4, 4, '!') })
buf:slice(0, buf:len())   -- 'hola!'
```

The list is a **batch**, and every position in it refers to the text as it was before the batch.
You never adjust one splice for another, and the order of the list doesn't matter:

```lua
local buf = gauchito.buf.new('abcdef')
buf:apply({ gauchito.splice.new(4, 4, 'Y'), gauchito.splice.new(1, 1, 'X') })
-- 'aXbcdYef': Y went where 'e' was in the old text, even though X came first
```

If two splices in a batch overlap, or a position falls inside a character, `apply` raises an error
and changes nothing.

`buf:apply` takes a second argument, the selection making the edit. Leave it out for now;
[Cursors and selections](selections.md) explains what it does.

## Versions

Every buffer has a `buf.version`, which changes each time a batch changes the text and at no other
time. Keep one, compare it later, and you know whether the text changed in between:

```lua
local saved = buf.version
buf:apply({ gauchito.splice.new(0, 0, 'x') })
buf.version == saved   -- false: the text changed since
```

This is how a config knows whether there are unsaved changes, or whether the text changed while it
was waiting for something. `buf:apply` returns the new version too, or `nil` when the list was
empty and nothing changed.

A version isn't a number you can do arithmetic on. Inside, it holds which buffer it belongs to and
a count of that buffer's batches, and you can't read either: you can't add to it, subtract from it,
or tell which of two is newer. The only things you can do with one are compare it with `==`, and
hand it back to its buffer. The undo page shows calls that take a version and answer what happened
to the text since then. Since a version knows its buffer, handing it to a different one is an
error, which catches the bug where a config mixes up two buffers.

## Replacing the whole text

`buf:replace(text)` makes the buffer hold a new text. It compares the new text with the old one and
applies only the parts that differ:

```lua
buf:replace('uno\nDOS\ntres\n')
```

That matters for the cursors and marks you will meet in the next pages: those on text that didn't
change stay where they were. This is what you use when a file is reloaded from disk. With bytes that
aren't UTF-8 it answers `nil` and `'not utf-8'`, and nothing changes.

## Recipes

Deleting the line the position `pos` is on, with its line break:

```lua
local n = buf:line_at(pos)
local to = n + 1 < buf:line_count() and buf:bol(n + 1) or buf:len()
buf:apply({ gauchito.splice.new(buf:bol(n), to, '') })
```

Trimming spaces at the end of every line, all in one batch:

```lua
local splices = {}
for n = 0, buf:line_count() - 1 do
    local text = buf:line(n)
    local trimmed = text:match('^(.-)%s*$')
    if #trimmed < #text then
        splices[#splices + 1] = gauchito.splice.new(buf:bol(n) + #trimmed, buf:eol(n), '')
    end
end
buf:apply(splices)
```
