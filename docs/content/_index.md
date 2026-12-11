+++
title = "gauchito"
sort_by = "weight"
+++

gauchito is a host for building text editors. The editor is a single Lua file, the config, which
the host program `gau` runs.

It is a work in progress: the Lua API changes without notice until 1.0.

<img class="light" src="demos/tour.gif" alt="An editor made with gauchito: every total in a function changes at once under four cursors, then a file picker opens another file and a search finds a word in it">
<img class="dark" src="demos/tour-dark.gif" alt="An editor made with gauchito: every total in a function changes at once under four cursors, then a file picker opens another file and a search finds a word in it">

This editor is `configs/helix.lua` in the repository, a config modeled on Helix.

## Motivation

Every editor decides for you how undo groups edits, what a word is, how indentation is guessed and
what happens when the file changes on disk. When one of those doesn't fit, what is left is a
setting if there is one, a plugin if the API reaches that far, or a fork.

`gau` makes none of those decisions. It does the parts that are hard to get right and the same in
every editor: storing text, keeping cursors on their text through every edit, undo, safe saves,
drawing on a terminal. The config decides the rest, in Lua functions you read and change.

The API is small and each call does one exact thing, so a config reads straight through, and a
language model given these docs can write one or change one for you.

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

## Examples

The [tutorial](@/tutorial.md) builds a small editor. `configs/` in the repository holds two large
configs modeled on Helix's and micro's editing model: modes, keys, selections, undo, search,
pickers and prompts. They have no syntax highlighting, language servers or splits.

## About these docs

They assume you know Lua and nothing about editor internals. They have four parts:

- **Tutorial**: a small editor, from an empty file to saving.
- **Concepts**: how each part of `gau` works: text, edits, selections, marks, undo, input,
  drawing, files, background work and tools.
- **Recipes**: one task per page, added to the tutorial's editor: keymaps, prompts, undo history,
  search, a file picker, and more.
- **Reference**: every call and request, with its arguments, answers, errors and edge cases.

The reference is made from `gauchito-script/lua/gauchito.lua`, the LuaLS annotations your language
server reads for completion and types, so both say the same. The concepts explain how each part
works and leave those details to it. Examples that
show a result are run by the tests, so they match the code.
