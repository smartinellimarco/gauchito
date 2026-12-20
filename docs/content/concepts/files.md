+++
title = "Files"
weight = 11
+++

A buffer doesn't know where its text came from. To edit a file, the config reads it into a buffer,
and later writes the buffer's text back.

## Stamps

A **stamp** is a snapshot of a file's identity on disk at one moment, made from its size and the
time it was last modified. Every read and write answers the file's stamp. Keep it: comparing it
later with `==` tells you whether someone else changed the file since.

A stamp crosses to another `gau`, or to a file, as text: `tostring(stamp)` writes it and
`gauchito.stamp(text)` makes the same stamp again. So a `gau` that edits a file through another
one, on the machine the file is in, can hold the stamp of what it last saw there (see
[An owner and its windows](@/recipes/owner.md)).

```lua
local _, stamp = coroutine.yield({ 'read', path })
local text = tostring(stamp)

gauchito.stamp(text) == stamp   -- true
gauchito.stamp('hola')          -- nil, 'not a stamp'
```
`false` stands for "no file".

## Reading

```lua
local bytes, stamp = coroutine.yield({ 'read', path })
```

It answers the file's bytes, as they are on disk, and its stamp. To edit them, make a buffer:

```lua
local buf, err = gauchito.buffer(bytes)   -- nil and 'not utf-8' if they aren't text
```

With `buffer = true`, `read` makes the buffer itself and answers it instead of the bytes. The text
never passes through Lua, which matters for big files:

```lua
local buf, stamp = coroutine.yield({ 'read', path, buffer = true })
```

Use `buffer = true` for a file you are going to edit. Plain `read` gives the bytes as a Lua string,
for everything else: inserting the contents of another file into a buffer, checking whether a file
is text before opening it, or reading a small file you parse and never edit.

When it fails, it answers `nil` and a message, `'missing'` when there is no file, usually a new
one (see [Errors](@/concepts/errors.md#request-failures)).

## Writing

```lua
local stamp, err = coroutine.yield({ 'write', path, buf, expected = stamp })
```

The text can be a string, a buffer, or `{ buf, from, to }` for part of one. The
[reference](../../reference/files/#write-request) has every option.

The danger when saving is overwriting changes someone else made to the file after you opened it.
So every write says what it expects to find, and it refuses when the file isn't that:

- `expected = stamp`, the stamp from the last read or write: "write only if the file is still the
  one I know".
- `expected = false`: "write only if there is no file", for a file you are creating.
- `force = true` instead: "write over whatever is there".

A write with neither `expected` nor `force` is a mistake in the config, and stops it with an error.

On success it answers the new stamp. Store it: it is what you expect next time. On failure it
answers `nil` and a message (see [Errors](@/concepts/errors.md#request-failures)). On `'changed on disk'` the
config decides: reload the file, ask the user, or write again with `force = true`.

A write goes into the file itself, as most editors save: a symlink stays a symlink, and the file
keeps its other hard links, its owner and its permissions. It answers once the bytes are on disk,
and a write that started always finishes, even if `gau` quits.

A crash or a full disk in the middle of a write leaves the file half written. `expected` is checked
just before the write starts, so a program that writes the file in that moment loses its change.

### Why in place

The system has no way to replace a file only if it is still the one you saw, so no editor closes
the moment between the check and the write. What each one chooses is what a crash costs. Writing
the new text beside the file and renaming it over leaves the old file or the new one after a crash,
and the rename makes a new file: the file's other hard links keep the old text, and its owner and
extended attributes stay with the old one. Writing in place keeps the file as it was, and a crash
in the middle leaves it half written. `gau` writes in place, as Zed and VS Code do; Vim and Helix
copy the file aside before they write.

To keep the old text through a crash, copy it aside yourself and remove the copy once the write
answers, as Vim does:

```lua
local old = coroutine.yield({ 'read', path })
if old then coroutine.yield({ 'write', path .. '~', old, force = true }) end
local stamp, err = coroutine.yield({ 'write', path, buf, expected = file.stamp })
if stamp and old then coroutine.yield({ 'remove', path .. '~' }) end
```

## Editing during a write

`gau` copies the text when you ask for the write, so the user can keep typing while it saves. To
know later whether there are unsaved changes, keep the buffer's [version](@/concepts/edits.md#versions) from
before the write:

```lua
local v = buf.version
local stamp, err = coroutine.yield({ 'write', path, buf, expected = file.stamp })
if stamp then file.stamp, file.saved = stamp, v end
-- buf.version ~= file.saved means unsaved changes, including what was typed during the save
```

## The stamp now

```lua
local now = coroutine.yield({ 'stat', path })
```

It answers the file's stamp as it is, or `false` if there is no file, without waiting for a change.
It is quick enough to ask on every key, which is how micro notices a change: compare `now` with the
stamp you hold.

## The name of a file

```lua
local name = coroutine.yield({ 'realpath', path })
```

Two paths can reach one file: `./a.txt` and `a.txt`, a link and what it points to. `realpath` answers
the one name, from the root with every link followed, so a config that keeps one buffer per file
compares these. It is the name `write` and `watch` go by. The file doesn't need to exist yet.

## Watching for changes

```lua
local now = coroutine.yield({ 'changed', path, since = stamp })
```

It waits until the file's stamp is different from `since`, then answers the new stamp, or `false`
if the file was deleted. If it is already different, it answers at once. A folder's stamp changes
when an entry in it is added, removed or renamed, so `changed` on a folder answers then; a change
inside one of its files leaves the folder's stamp as it was.

Your own writes change the stamp too, so after a save `changed` answers with the stamp you just
stored; compare with it to skip your own saves. One request is one answer: to keep watching, ask
again with `since` set to the last answer.

Most programs save a file in place, `gau` among them: they empty it, then write the new text. `changed` can answer
between the two, with the file empty or half written, and answer again once it is whole; on Linux
it often does. A config that reloads on every answer reloads twice and shows the half for a moment.
To act only on a whole file, wait for the stamp to stop changing: sleep a moment and ask `stat`
until it answers the same stamp twice (see [The watcher](@/recipes/external-changes.md#the-watcher)).

Waiting on `changed` in the main loop would block keys, so it runs in a background coroutine (see
[External file changes](@/recipes/external-changes.md)). It tells you of a change with no key in
between; `stat` only when you ask.

### Watching a whole folder

`changed` says that a file or a folder changed, not what changed inside it. To hear of every file
created, changed or removed under a folder and its subfolders, as a language server asks for,
`watch` it:

```lua
local w = coroutine.yield({ 'watch', gauchito.cwd, exclude = { '.git', 'target' } })

while true do
    local changes = coroutine.yield({ 'recv', w })   -- { { path = 'src/a.rs', kind = 'created' }, ... }
    if not changes then break end
end
```

| Request | What |
|---|---|
| `watch` | starts watching `dir`, with the options of `walk`, and answers a [port](../../reference/ports/) once it watches |
| `recv` | answers the changes since the last `recv`, in order, waiting for the first: each `{ path, kind }`, `kind` being `'created'`, `'changed'` or `'removed'`; `nil` after `close` |
| `close` | stops watching |

A path is relative to the folder watched and a folder ends in `/`, as `walk` names them, and the
options leave out the paths `walk` leaves out. A removed path has nothing left to look at, so a
removed folder comes without its `/`. A rename is its old path removed and its new one created. A
folder removed or moved away comes alone, without what was under it, and so does a folder moved
in. Your own writes show too, as changes of the file. The watch stops once nothing holds it.

`watch` answers once it watches, so a listing taken after the answer misses no change. To keep the
listing of a folder up to date, as a file tree does, watch first, walk second, and apply each
change to the listing:

```lua
local w = coroutine.yield({ 'watch', dir, ignore = true })
local listing = {}
local found <close> = coroutine.yield({ 'walk', dir, ignore = true })
for _, path in ipairs(coroutine.yield({ 'recv', found, all = true })) do listing[path] = true end

for _, change in ipairs(coroutine.yield({ 'recv', w })) do
    if change.kind == 'created' then
        listing[change.path] = true   -- a folder moved in: walk it for what it holds
    elseif change.kind == 'removed' then
        for path in pairs(listing) do
            if path == change.path or path:sub(1, #change.path + 1) == change.path .. '/' then listing[path] = nil end
        end
    end
end
```

When an ignore file changes, walk again: what it now leaves in or out doesn't show as a change.

## Making, moving and removing

```lua
local ok, err = coroutine.yield({ 'mkdir', 'src/new', parents = true })
local ok, err = coroutine.yield({ 'rename', 'old.txt', 'docs/new.txt' })
local ok, err = coroutine.yield({ 'copy', 'src', 'src-backup' })
local ok, err = coroutine.yield({ 'remove', 'build' })
```

Each answers `true`, or `nil` and the reason. None of them lands on something that is already there:
`mkdir`, `rename` and `copy` answer `'exists'` instead, so a config never loses a file by moving
another onto it. A rename that only changes the case of a name goes through.

`rename`, `copy` and `remove` take a symlink as the link itself, never what it points to. A folder is
copied and removed with everything inside it; `remove` deletes for good, with no trash. A copy that
fails removes what it had made, so it can be asked again. `parents = true` makes the missing folders
on the way, as for `write`.

Like a write, one that started finishes even if `gau` quits.

## Where gau keeps its files

`gauchito.dirs` holds the folders a config writes its own files to, all absolute:

`home`, `config`, `state` for what should survive a restart, and `cache` for what can be made again.
The [reference](../../reference/runtime/#gauchito-dirs) says where each one is.

`gau` makes none of them. Make the one you use before writing to it:

```lua
coroutine.yield({ 'mkdir', gauchito.dirs.state, parents = true })
```

## Two writes at once

Nothing keeps two requests on one file apart. Two writes of one file at once can leave pieces of
each, and a read or a `stat` during a write can see the file half written. Ask for the reads and
writes of a file from one coroutine, and they go one after the other.

Another `gau` or another program is caught by `expected` on your next write, and `changed` tells
you as soon as it writes.
