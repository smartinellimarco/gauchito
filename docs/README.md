# gauchito

gauchito is for building editor distributions, or, if you dare, your own editor. The editor you end
up with is a single Lua file.

## Why

Every editor decides for you. Someone else picks the modes, the keys, the menus, how undo groups,
what a tab inserts and what happens when the file changes on disk. When a choice doesn't fit you,
you open an issue, wait for a release, or fight a plugin API that wasn't built for what you want.
Each line a maintainer draws between basic and bloat is wrong for somebody.

gauchito takes the line out. The host, a program called `gau`, makes no decisions about how your
editor behaves. You write the editor, by hand or with an LLM, and when you want something
different you change your file.

## What the host does for you

The parts nobody should have to write again, done right and without opinions:

- text storage that stays fast on huge files
- edits that never cut a character in half, with `ñ`, emoji and combining marks handled
- cursors and marks that stay on their text through every edit, yours, a reload's or another
  user's
- undo of any edit, worked out against everything that happened since
- saving that never leaves a half-written file and notices when someone else changed it
- screen drawing that counts columns the way the terminal does
- regex search, fuzzy matching, walking a project, grep and running programs, off the main thread

## What you decide

Everything else: modes or none, every key, what's on screen and where, how up and down move, what
a word is, how undo steps group, when to save, what to do with unsaved changes, pickers, prompts,
the status line. The host has no keymap, no panes, no widgets, no settings and no defaults. If
your config doesn't do something, it doesn't happen.

## How much code

<!-- TODO: update these counts when helix.lua, micro.lua or the editors they follow change -->

| Editor | Its own source | As a gauchito config |
|---|---|---|
| Helix 25.07 | 87,789 lines of Rust | `helix.lua`, 4,871 lines of Lua |
| micro | 22,429 lines of Go | `micro.lua`, 1,430 lines of Lua |

The configs reproduce how each editor edits: modes, keys, selections, undo, search, pickers,
prompts. They don't have syntax highlighting, language servers or splits yet, so the comparison is
about the editing model, not the whole editor.

## With an LLM

The whole API fits in these pages and in `gauchito-script/lua/gauchito.lua`. A config is one file
with no plugins and no hidden behavior, so an LLM that has read them can write an editor from a
description, or change yours from a sentence: "make `x` delete the line", "add a file picker on
space f", "behave like Helix". Give it these docs and the annotations, and ask.

## Status

Work in progress. The Lua API changes without notice until 1.0.

## Reading these pages

They assume you know Lua and nothing about how editors work inside. Read them in order: each page
uses only what the ones before it explained.

1. [Getting started](getting-started.md): install `gau` and run a first config
2. [How a config runs](running.md): coroutines, requests, and what Lua you get
3. [Text](text.md): how text is stored, what a position is, lines, columns
4. [Changing text](edits.md): splices, batches, versions
5. [Cursors and selections](selections.md): ranges, and how they follow edits
6. [Keys and events](input.md): reading input, naming keys, keymaps, modes
7. [Drawing](drawing.md): putting text, cursors and colors on screen
8. [Files](files.md): opening, saving safely, noticing changes on disk
9. [Undo](undo.md): taking edits back, redo, a history
10. [Marks](marks.md): ranges that stay on their text
11. [Tools](tools.md): programs, search, folders, grep, fuzzy matching, clipboard
12. [Background work](background.md): doing several things at once
13. [Errors](errors.md): every way a call can fail, and what to do
14. [Reference](reference.md): every call in one place

`gauchito-script/lua/gauchito.lua` has the whole API as LuaLS annotations. Point your language
server at it for completion and types.
