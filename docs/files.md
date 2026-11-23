# Files

A buffer doesn't know where its text came from. To edit a file, your config reads it into a buffer,
and later writes the buffer's text back. This page shows the requests for that, and how to do it
without losing anyone's work.

## Stamps

A **stamp** is a snapshot of a file's identity on disk at one moment, made from its size and the
time it was last modified. Every read and write answers the file's stamp. Keep it: comparing it
later with `==` tells you whether someone else changed the file since. A stamp has no other use.
`false` stands for "no file".

## Reading

```lua
local bytes, stamp = coroutine.yield({ 'read', path })
```

It answers the file's bytes, as they are on disk, and its stamp. To edit them, make a buffer:

```lua
local buf, err = gauchito.buf.new(bytes)   -- nil and 'not utf-8' if they aren't text
```

With `buffer = true`, `read` makes the buffer for you and answers it instead of the bytes. The text
never passes through Lua, which matters for big files:

```lua
local buf, stamp = coroutine.yield({ 'read', path, buffer = true })
```

Use `buffer = true` for a file you are going to edit. Plain `read` gives you the bytes as a Lua
string, for everything else: inserting the contents of another file into a buffer (as `:read` does
in Vim), checking whether a file is text before opening it, or reading a small file you parse and
never edit.

When it fails, it answers `nil` and one of:

| Message | Means |
|---|---|
| `'missing'` | there is no file there. For an editor that usually means a new file: start an empty buffer |
| `'is not a file'` | the path is a folder or something else |
| `'not utf-8'` | only with `buffer = true`: the file isn't UTF-8 text |
| anything else | the system's own message, like a permission error; show it |

## Writing

```lua
local stamp, err = coroutine.yield({ 'write', path, buf, expected = stamp })
```

| Argument | What |
|---|---|
| `path` | where to write |
| the text | a string, a buffer, or `{ buf, from, to }` for part of one |
| `expected` | what you expect to find on disk, explained next |
| `force` | `true` to write no matter what is there |
| `parents` | `true` to create missing folders on the way |

The danger when saving is overwriting changes someone else made to the file after you opened it.
So every write must say what it expects to find, and it refuses when the file isn't that:

- `expected = stamp`, the stamp you got from your last read or write: "write only if the file is
  still the one I know".
- `expected = false`: "write only if there is no file", for a file you are creating.
- `force = true` instead: "write over whatever is there".

A write with neither `expected` nor `force` is a mistake in the config, and stops it with an error.

On success it answers the new stamp. Store it: it is what you expect next time. On failure it
answers `nil` and one of:

| Message | Means |
|---|---|
| `'changed on disk'` | the file isn't what `expected` said; with `expected = false`, a file appeared there |
| `'read only'` | you don't have permission to write it |
| `'no folder'` | the folder doesn't exist; ask again with `parents = true` to create it |
| anything else | the system's message |

On `'changed on disk'` your config decides: reload the file, ask the user, or write again with
`force = true`.

A write never leaves a half-written file: if the machine crashes in the middle, the disk has the old
content or the new one. A file that is a symlink stays a symlink. A write that started always
finishes, even if `gau` quits.

## Saving while typing

`gau` copies the text when you ask for the write, so you can keep typing while it saves. To know
later whether there are unsaved changes, keep the buffer's [version](edits.md#versions) from before
the write:

```lua
local v = buf.version
local stamp, err = coroutine.yield({ 'write', path, buf, expected = file.stamp })
if stamp then file.stamp, file.saved = stamp, v end
-- buf.version ~= file.saved means unsaved changes, including what was typed during the save
```

## A file table

These four functions are what most configs need. Copy them and adapt. They keep the path, the
stamp, and the version last saved, for one buffer `buf`:

```lua
local file = {}

function file.open(path)
    local new, how = coroutine.yield({ 'read', path, buffer = true })
    if not new and how ~= 'missing' then return nil, how end
    local stamp = new and how or false       -- a missing file is expected not to exist on save
    new = new or gauchito.buf.new()
    file.path, file.stamp, file.saved = path, stamp, new.version
    return new
end

function file.modified()
    return buf.version ~= file.saved
end

function file.save(force)
    local v = buf.version
    local stamp, err =
        coroutine.yield({ 'write', file.path, buf, expected = file.stamp, force = force })
    if not stamp then return nil, err end
    file.stamp, file.saved = stamp, v
    return true
end

function file.reload()
    local new, stamp = coroutine.yield({ 'read', file.path, buffer = true })
    if not new then return nil, stamp end
    buf:replace(new)
    file.stamp, file.saved = stamp, buf.version
    return true
end
```

`file.reload` uses [`buf:replace`](edits.md#replacing-the-whole-text), so cursors on lines that
didn't change stay where they were.

## Noticing changes on disk

```lua
local now = coroutine.yield({ 'changed', path, since = stamp })
```

It waits until the file's stamp is different from `since`, then answers the new stamp, or `false`
if the file was deleted. If it is already different, it answers at once.

Your own writes change the stamp too, so after a save `changed` answers with the stamp you just
stored; compare with it to skip your own saves. To wait for the next change, ask again with `since`
set to the last answer. One request is one answer: to keep watching, ask again in a loop.

Waiting on `changed` in your main loop would block your keys. It belongs in a coroutine of its own,
running in the background; [Background work](background.md#watching-a-file) shows the watcher.

## Two processes on one file

Each read and write holds a lock on the file's folder while it touches the disk, so two `gau`
processes working on the same file take turns, and a read never sees another `gau`'s write halfway.
Other programs don't take part: the lock only binds programs that ask for it. What protects you
from them is `expected`, which refuses to write over a change you haven't seen, and the write
itself, which never leaves a half-written file.
