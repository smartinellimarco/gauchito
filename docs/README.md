# gauchito

gauchito is a host for building text editors. The editor is a Lua file, the config, which the host
program `gau` runs, with the modules it keeps next to it.

## Motivation

Editors fix their modes, keys, menus, undo grouping, indentation and what happens when a file
changes on disk. Changing one of those takes a feature request or a plugin API. `gau` makes none
of those choices: the config defines all of them.

## What `gau` provides

- text storage that stays fast on huge files
- edits that never split a character, with `ñ`, emoji and combining marks handled
- cursors and marks that stay on their text through every edit, yours, a reload's or another
  user's
- undo of any edit, computed against everything that happened since
- saves that never leave a half-written file and detect changes made by others
- screen drawing that counts columns the way the terminal does
- regex search, fuzzy matching, listing a project, grep and running programs, off the main thread

## What the config provides

Everything else: modes, keys, layout, vertical movement, what a word is, undo grouping, when to
save, what to do with unsaved changes, pickers, prompts, the status line. `gau` has no keymap,
panes, widgets, settings or defaults.

## Size comparison

<!-- TODO: update these counts when helix.lua, micro.lua or the editors they follow change -->

| Editor | Its own source | As a gauchito config |
|---|---|---|
| Helix 25.07 | 87,789 lines of Rust | `helix.lua` and its modules in `lib/`, 4,918 lines of Lua |
| micro | 22,429 lines of Go | `micro.lua` and its modules in `lib/`, 1,522 lines of Lua |

The configs reproduce each editor's editing model: modes, keys, selections, undo, search, pickers,
prompts. They don't have syntax highlighting, language servers or splits yet.

## Status

Work in progress. The Lua API changes without notice until 1.0.

## About these docs

They assume you know Lua and nothing about editor internals. They have three parts:

- **Tutorial**: to come.
- **Concepts**: how each part of `gau` works: text, edits, selections, marks, undo, input,
  drawing, files, background work and tools.
- **Recipes**: one task per page, added to the tutorial's editor: keymaps, prompts, undo history,
  search, a file picker, and more.

The API reference is `gauchito-script/lua/gauchito.lua`, as LuaLS annotations: every call and
request with its arguments, answers and errors. Point your language server at it for completion
and types. These pages and that file are enough context for an LLM to write or change a config.
