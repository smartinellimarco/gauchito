# Files

The last step opens the file named on the command line, saves it with ctrl-s, and adds a status
line. Quitting with unsaved changes takes ctrl-q twice. The result is `example.lua`, in full:

```lua
{{#include ../../example.lua}}
```

Run it with `gau -c example.lua notes.txt`.

## Reading

`{ 'read', path }` answers the file's bytes and its **stamp**, a snapshot of the file's size and
modification time. A file that doesn't exist answers `nil` and `'missing'`, which here means a new
file. `gauchito.buf.new` refuses bytes that aren't UTF-8.

## Saving

`{ 'write', path, buf, expected = stamp }` writes only if the file on disk still has that stamp,
and answers the new one. If someone else changed the file since, it answers `nil` and
`'changed on disk'`, and the status line shows it. `expected = false` means there should be no
file yet, for a new one. A write never leaves a half-written file.

## Unsaved changes

`buf.version` changes with every edit. `file.saved` keeps the version the file was last saved at,
so `buf.version ~= file.saved` means unsaved changes. `save()` reads the version before the write,
so what is typed while the write runs still counts as unsaved.

## The status line

The last row shows the path, `+` for unsaved changes, and `message`. `height` is `f.h - 1` to leave
that row free.

## Errors

An `error` event reports a failure in a coroutine running in the background. This config starts
none, and shows the message if one arrives.

## Next

The [recipes](../recipes/keymaps.md) add keymaps, undo, search, a file picker and more to this
editor. The [concepts](../concepts/runtime.md) explain each part in full, and
`gauchito-script/lua/gauchito.lua` lists every call.
