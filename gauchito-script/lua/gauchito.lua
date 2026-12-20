---@meta

-- # Runtime
--
-- gau runs the config once, top to bottom, and calls the function it returns: that function is
-- the editor, and gau quits when it returns. Both run in one coroutine, the main one. It and every
-- coroutine it starts ask gau for what reaches outside their own code, the disk, a program, the
-- keyboard, a timer or another coroutine, by yielding a request, a table whose first entry names
-- it, and gau continues them with the answer. A plain call answers from gau's own memory or draws,
-- and finishes before it returns; the clipboard is the one exception. See
-- [The runtime](../../concepts/runtime/).
--
-- The config sees the `gauchito` table; Lua's string, table, utf8, math and coroutine; os.time,
-- os.clock and os.date; and the base functions except print, warn, load, loadfile, dofile and _G.
-- require and package aren't there either.
--
-- A position is a byte offset from 0 to the length of the text, on a char boundary. A line counts
-- from 0 to the last one. A range goes from `from` up to `to`, without the byte at `to`, and `from`
-- is never past `to`. Anything else is a bug in the config, and every call and request that reads or
-- changes a buffer raises the same errors for it, which the calls below don't repeat: `position N
-- is not a char boundary`, for a position inside a char or past the end; `line N is past the last
-- line`; and `<name>: from N is past to M`. Drawing is the exception: what falls off the screen or
-- off the line isn't drawn.
--
-- Four more can come from any call: `bad argument #N to ...`, for a value of the wrong type or a
-- negative number where a position, a count or a size goes; `error converting Lua X to Y`, for a
-- field of a request of the wrong type; `<name>: unknown field X`, for a field a request or a table
-- gau reads doesn't have, as a misspelled option is; and, wherever a `gauchito.Text` goes, `<name>:
-- a string, a buffer or { buf, from, to }`. An error raised by a request stops the coroutine that
-- yielded it.
--
-- What a request answers is under its Answers. One that fails answers nil and a message in their
-- place, and each request says which messages are its own. See [Errors](../../concepts/errors/).

--- Everything gau gives a config: the calls below, and the requests a coroutine yields.
gauchito = {}

--- Everything a config can yield: a table whose first entry names a request.
---
--- Errors: `unknown request: ...`, for a misspelled name, a table with no name, or anything that
--- isn't a table.
---@alias gauchito.Request gauchito.InputRequest | gauchito.StartRequest | gauchito.PostRequest | gauchito.CancelRequest | gauchito.SuspendRequest | gauchito.SleepRequest | gauchito.ReadRequest | gauchito.WriteRequest | gauchito.StatRequest | gauchito.RealpathRequest | gauchito.MkdirRequest | gauchito.RenameRequest | gauchito.CopyRequest | gauchito.RemoveRequest | gauchito.EditorconfigRequest | gauchito.ChangedRequest | gauchito.RunRequest | gauchito.SpawnRequest | gauchito.SendRequest | gauchito.RecvRequest | gauchito.CloseRequest | gauchito.KillRequest | gauchito.ListenRequest | gauchito.ConnectRequest | gauchito.WatchRequest | gauchito.WalkRequest | gauchito.SearchRequest | gauchito.MatchRequest | gauchito.GrepRequest

--- The version of gau that is running, as in `0.3.2`. A config that needs a call from a later
--- version can say so with it.
---@type string
gauchito.version = nil

--- The arguments the command line left for the config, in order. gau takes its own, `-c` with its
--- path and `--version`, and hands over the rest; everything after `--` comes as it is, so `gau --
--- -c` gives `{ '-c' }`. Most configs read the files to open from here.
---@type string[]
gauchito.argv = {}

--- The file of the config that is running, as an absolute path: `-c`'s, or `init.lua` in
--- `gauchito.dirs.config`. With it a config starts another gau on itself, or reads its own text.
---@type string
gauchito.config = nil

--- The file of the gau that is running, as an absolute path. With it a config starts another gau
--- that is this very one, whatever `gau` the `PATH` has.
---@type string
gauchito.exe = nil

--- The folder gau was started in, as an absolute path.
---@type string
gauchito.cwd = nil

--- Where gau's files go, absolute. `home` is the user's home and `config` holds `init.lua`. `state`
--- is for what should survive a restart, as logs and history, and `cache` for what can be made
--- again. On every system they are `$XDG_CONFIG_HOME/gauchito`, `$XDG_STATE_HOME/gauchito` and
--- `$XDG_CACHE_HOME/gauchito`, or `~/.config/gauchito`, `~/.local/state/gauchito` and
--- `~/.cache/gauchito` when the variable is unset, empty or not an absolute path. gau makes none of
--- them: `mkdir` with `parents = true` before writing there.
---@type { home: string, config: string, state: string, cache: string }
gauchito.dirs = nil

--- The milliseconds since gau started. It only goes forward, whatever happens to the clock of the
--- machine, so the difference between two calls is the time between them: how long ago the last
--- click was, how long a request took. `os.time` and `os.date` say what time of day it is.
---
--- ```lua
--- local double = event.action == 'press' and gauchito.now() - last_click < 300
--- ```
---@return integer ms
function gauchito.now() end

-- # Input
--
-- Keys, the mouse, resizes, pastes, signals and the config's own events all arrive through one
-- queue, read with `input`. A key is never bound to anything: the config reads it and decides. See
-- [Input](../../concepts/input/).

--- Waits for the next event. Only one coroutine can wait on `input` at a time.
---
--- `only` takes the next event of that `kind` and leaves the others queued, in order. `timeout`
--- answers nil when no event comes in that many milliseconds; with 0 and nothing queued, at once.
--- A terminal that closes says so with a `signal`.
---
--- Keys, the mouse, resizes and pastes come from the terminal, so asking for them takes it; with an
--- `only` of any other kind, like one of your own posted events or `signal`, it is left alone.
---
--- Errors: `input: another coroutine is reading`.
---
--- ```lua
--- local key = coroutine.yield({ 'input', only = 'key', timeout = 1000 })
--- if key and key.ch == 'g' then place(0) end
--- ```
---@class gauchito.InputRequest
---@field [1] "input"
---@field only? string # a `kind`
---@field timeout? integer # milliseconds
---@answer gauchito.Event? event # nil when `timeout` ran out

--- Puts `event` at the end of the input queue and returns right away. Whoever reads `input` gets
--- that very table in its turn, among the keys, and `only` matches its `kind`. It is how a
--- background coroutine tells the main loop what it found.
---
--- ```lua
--- coroutine.yield({ 'post', { kind = 'counted', words = 12 } })
--- ```
---@class gauchito.PostRequest
---@field [1] "post"
---@field [2] table # event

--- What `input` answers. Its `kind` says which one it is: `key`, `mouse`, `resize`, `paste`,
--- `signal` and `error` for the ones gau makes, and whatever the config gave to a table it posted.
---@alias gauchito.Event gauchito.Key | gauchito.Mouse | gauchito.Resize | gauchito.Paste | gauchito.Signal | gauchito.Failure | table

--- A key press.
---
--- | `code` | `ch` |
--- |---|---|
--- | `char` | the character, as typed: `a`, `A`, `ñ` |
--- | `space` | `' '` |
--- | `enter`, `esc`, `backspace`, `del`, `ins`, `tab` | nil |
--- | `left`, `right`, `up`, `down`, `home`, `end`, `pageup`, `pagedown` | nil |
--- | `f1` to `f12` | nil |
--- | `unknown` | nil |
---
--- `ctrl-s` arrives as `{ code = 'char', ch = 's', ctrl = true }`. A char carries its own shift, so
--- shift-a is `{ code = 'char', ch = 'A', shift = true }`, and shift-tab is `tab` with `shift`.
---@class gauchito.Key
---@field kind "key"
---@field code string
---@field ch? string
---@field ctrl boolean
---@field alt boolean
---@field shift boolean

--- A mouse event, once the config turned the mouse on with `gauchito.mouse(true)`. `x` and `y` are
--- the cell, from 0. `button` comes with `press`, `release` and `drag`, `direction` with `scroll`.
--- Some terminals don't say which button a release or a drag is, and those come as `left`.
---@class gauchito.Mouse
---@field kind "mouse"
---@field action "press" | "release" | "drag" | "move" | "scroll"
---@field button? "left" | "right" | "middle"
---@field direction? "up" | "down" | "left" | "right"
---@field x integer
---@field y integer
---@field shift boolean
---@field ctrl boolean
---@field alt boolean

--- The terminal changed size, to `w` by `h` cells. A frame made before it keeps the old size, so
--- the config asks for a new one and draws again.
---@class gauchito.Resize
---@field kind "resize"
---@field w integer # width in cells
---@field h integer # height in cells

--- Text pasted into the terminal, whole and in one event, as the terminal sent it. Line breaks
--- often come as `\r`, so a config that inserts it turns them into the buffer's own.
---@class gauchito.Paste
---@field kind "paste"
---@field text string

--- The process got `SIGTERM` (`term`), or `SIGHUP` (`hup`) because the terminal closed. gau keeps
--- running until the config returns, so a config that ignores it never quits on a signal.
---@class gauchito.Signal
---@field kind "signal"
---@field name "term" | "hup"

--- A background coroutine failed. `message` is the error, with its traceback when Lua code raised
--- it. The coroutine never runs again, and everything else goes on.
---@class gauchito.Failure
---@field kind "error"
---@field message string

-- ## The terminal
--
-- gau takes the terminal the first time the config asks for a frame, the mouse, `suspend`, or an
-- `input` that can come from it, and gives it back when it ends.

--- The width and height of the terminal stdout is, in cells, as they are now; nil when stdout is a
--- file or a pipe. It never takes the terminal, so a config that only prints can lay its output out
--- to fit, and color it only on a terminal.
---
--- ```lua
--- local w, h = gauchito.size()
--- if not w then
---     -- stdout is a file or a pipe
--- end
--- ```
---@return integer? w
---@return integer? h
function gauchito.size() end

--- Turns mouse events on or off. Off, the terminal selects text on its own; on, every click, drag,
--- move and scroll arrives as an event. It starts off, and gau turns it off when it ends.
---
--- Errors: `mouse: no terminal, since stdout isn't one`.
---@param on boolean
function gauchito.mouse(on) end

--- Gives the terminal back and stops gau and everything it runs, as ctrl-z does in a shell. It
--- answers once the shell continues it (`fg`), with the terminal taken again, the mouse as it was,
--- and the screen cleared, so the config draws again. In raw mode ctrl-z is a key like any other,
--- and this is what a config binds it to.
---
--- Errors: `suspend: no terminal, since stdout isn't one`.
---@class gauchito.SuspendRequest
---@field [1] "suspend"

-- # Buffers
--
-- A buffer is text, the positions that live on it, and a version. `apply` is the only way the
-- text changes, and every position on the buffer follows the text through each change. See
-- [Text](../../concepts/text/), [Edits](../../concepts/edits/) and [Undo](../../concepts/undo/).

-- ## Making and changing
--
-- A buffer changes only through batches of splices, and every batch has a version to undo or to map
-- positions from.

--- Makes a buffer that holds `text`, or an empty one without it. Nothing is guessed or repaired:
--- bytes that aren't UTF-8 are refused, with nil and `not utf-8`, and a byte order mark stays in
--- the text as its first char.
---
--- A buffer made from another buffer holds the text that one has now and doesn't follow it. It
--- costs a pointer, whatever the size, so it is how to keep the text of a moment: what a search or
--- a language server was asked about, to read their answer against after the buffer moved on.
---
--- A file opens through `read` with `buffer = true`, which makes the buffer without passing its
--- text through Lua.
---
--- Errors: `buffer: a string, a buffer or { buf, from, to }`.
---
--- ```lua
--- local buf = gauchito.buffer('hola\n')
--- local then_, v = gauchito.buffer(buf), buf.version
--- ```
---@param text? gauchito.Text
---@return gauchito.Buffer?
---@return string? err # `not utf-8`
function gauchito.buffer(text) end

--- Text, the positions that live on it, and a version. A buffer has no path: the config tracks
--- which file it came from.
---
--- Every position is a byte offset from 0. A position that falls inside a char, or past the end of
--- the text, is an error. Lines count from 0, and a text that ends with a line break has an empty
--- last line a cursor can stand on.
---@class gauchito.Buffer
---@field id integer # unique for the process
---@field version gauchito.Version
local buf = {}

--- Opaque: compare it with `==` and nothing else. It changes once per batch that does something,
--- each `apply`, `undo` or `replace` and each op a `merge` takes in, and only then. It belongs to
--- its buffer: another buffer's version is an error wherever one is asked for.
---@class gauchito.Version

--- Text a request consumes: a string as given, or a buffer's text, whole or from `from` to `to`. A
--- buffer goes as a copy of its rope that costs a pointer, so its text never crosses into Lua.
---@alias gauchito.Text string | gauchito.Buffer | { [1]: gauchito.Buffer, [2]?: integer, [3]?: integer }

--- A splice that replaces the bytes from `from` to `to` with `text`. An insert has `from == to`, a
--- delete has `text == ''`. The positions are checked when the splice is applied.
---
--- Errors: `splice: from N is past to M`.
---@param from integer
---@param to integer
---@param text string
---@return gauchito.Splice
function gauchito.splice(from, to, text) end

--- One replacement for `buf:apply`, made with `gauchito.splice`. Opaque.
---@class gauchito.Splice

--- Applies `splices` as one batch. It is the only way the text changes. Every position in them
--- speaks about the text before the batch, so the order of the list doesn't matter and no splice
--- needs adjusting for the ones before it. Splices that overlap are an error.
---
--- Every position on the buffer holds on to a byte: a left one to the byte before it, a right one
--- to the byte after it, and an end of a selection range as a left one unless `sel:set` said
--- otherwise. Text put in exactly at a position goes after a left one and before a right one, so
--- such a cursor stays before what was typed at it until `sel:set` moves it. A position whose byte
--- is deleted sits where that byte was, until an undo brings it back.
---
--- The version moves once, unless nothing changes: `splices` is empty, or no splice in it takes
--- anything out or puts anything in. `undo` and `map` take versions.
---
--- Errors: `buf:apply: the splices of a batch overlap`.
---
--- ```lua
--- local head = sel.ranges[sel.primary].head
--- local _, edits = buf:apply({ gauchito.splice(head, head, 'x') })
--- sel:set({ { anchor = edits[1].new_to, head = edits[1].new_to } })
--- ```
---@param splices gauchito.Splice[]
---@return gauchito.Version? version # nil when nothing changed
---@return gauchito.Edit[] edits # what changed, empty when nothing did
function buf:apply(splices) end

--- One stretch of the text a batch changed, as `apply`, `undo`, `replace` and `merge` answer them:
--- left to right, each speaking about the text the one before it left. So `from` and the text it
--- put in, `buf:slice(from, new_to)`, are where they are now, and `removed` is the text it took
--- out. That is the order a language server's `didChange` and a parser's incremental edit take
--- them in. A stretch is as long as it goes: splices that touch come back as one edit, so the
--- list is the same where a batch is applied, where it is undone and where it is merged.
---@class gauchito.Edit
---@field from integer
---@field removed string
---@field new_to integer # where the text it put in ends

--- Takes the batches of `versions` out of the text as it is now, in one batch. Anything edited
--- since stays: what someone else typed inside these batches is kept, and what they deleted stays
--- deleted. Text these batches cut comes back with every selection and mark end it had. Any batch
--- can be undone, a reload's or another selection's too; the config chooses which.
---
--- An undo is a batch like any other, so a redo is the undo of the undo. The text a buffer was
--- made with is a batch too, named by the version the buffer starts at.
---
--- Errors: `buf:undo: a version of another buffer`.
---
--- ```lua
--- local v = buf:apply(splices)
--- local undone = buf:undo({ v })
--- buf:undo({ undone })
--- ```
---@param versions gauchito.Version[]
---@return gauchito.Version? version # nil when `versions` is empty
---@return gauchito.Edit[] edits # what changed, empty when nothing did
function buf:undo(versions) end

--- Where `pos` at version `v` is now, moved by every batch since. `gravity` says where it goes when
--- text came in exactly at it: `'left'` before the text, `'right'` after it. `pos` is a position of
--- the text as it was at `v`, and one inside a char of it or past its end is an error.
---
--- Errors: `buf:map: gravity is 'left' or 'right', not '...'`; `buf:map: a version of another
--- buffer`.
---
--- ```lua
--- local v = buf.version
--- buf:apply({ gauchito.splice(0, 0, '¡') })
--- buf:map(10, v, 'right') -- 12
--- ```
---@param pos integer
---@param v gauchito.Version
---@param gravity 'left'|'right'
---@return integer
function buf:map(pos, v, gravity) end

--- Takes in a whole new text through the edits that differ, made by nobody, so positions on text
--- that didn't change stay on it. The edits come from a diff by lines, then by chars inside each
--- changed block of up to 10,000 bytes, old and new together. This is how a reload keeps the
--- cursors in place. Bytes that aren't UTF-8 change nothing and answer the error as a third value.
---
--- ```lua
--- local new, stamp = coroutine.yield({ 'read', path, buffer = true })
--- buf:replace(new)
--- ```
---@param bytes gauchito.Text
---@return gauchito.Version? version # nil when the text was the same, or on an error
---@return gauchito.Edit[]? edits # what changed, empty when nothing did, nil on an error
---@return string? err # `not utf-8`, and nothing changes
function buf:replace(bytes) end

-- ## Replicas
--
-- Every batch is kept as an op, and ops travel as bytes. Two buffers that merged the same ops hold
-- the same text, whatever order each got them in. See [Replicas](../../concepts/replicas/).

--- Answers ops of this buffer, in the order it got them, the ones it merged from other buffers
--- among them: those that whoever has `vector` lacks. With the vector another buffer answered from
--- `buf:vector`, two buffers that meet catch up. With the one this buffer had when it last sent, it
--- keeps sending to one it already talks to.
---
--- Without a vector it answers every op from the first, the text the buffer was made with included.
--- It is all an empty buffer needs to become a replica of this one. A buffer made empty has no op
--- until it is edited.
---
--- The ops are bytes in a Lua string, to send, store or join: the bytes of two calls put end to end
--- are ops too. With nothing to answer the string is empty. A string that isn't a vector answers
--- nil and `not a vector`.
---
--- ```lua
--- local copy = gauchito.buffer()
--- copy:merge(buf:ops())
--- buf:merge(copy:ops(buf:vector()))
--- ```
---@param vector? string
---@return string? ops
---@return "not a vector"? err
function buf:ops(vector) end

--- Answers what this buffer has: for each buffer whose ops reached it, how many of them, as text
--- to send or keep. Two buffers with the same vector hold the same ops, so the same text, and the
--- vector of the moment a file was saved says later whether anything changed since. Every op,
--- an undo too, changes it.
---
--- ```lua
--- local saved = buf:vector()
--- local modified = buf:vector() ~= saved
--- ```
---@return string vector
function buf:vector() end

--- Takes in the ops another buffer answered from `ops`, and answers what they changed in this
--- text. Ops this buffer already has are skipped, so the same bytes merged twice change nothing
--- the second time, and a buffer can be sent its own ops back.
---
--- Each op is a batch of its own, and `merge` answers the version of each, in the order it took
--- them in, so any of them can be undone. Text that two buffers put in at one place, each before
--- seeing the other's, lands in the same order in both. Text deleted in either is deleted in both.
--- An undo travels as an op that names the batches it takes out, so it takes out the same ones
--- everywhere, and whatever anyone else did stays.
---
--- An op names the bytes it touched and the batches it undid, and the ops one buffer made are
--- merged in the order it made them. When `ops` name something this buffer never merged, or skip
--- an op of the buffer that made them, nothing changes and it answers `out of order`: merge the
--- ops they depend on first, which `other:ops(buf:vector())` always holds. Bytes that aren't ops
--- answer `not ops`. It is all or nothing either way.
---
--- ```lua
--- local sent = buf:vector()
--- buf:apply(splices)
--- other:merge(buf:ops(sent))
--- ```
---@param ops string
---@return gauchito.Version[]? versions # one per op taken in, none when all were here, nil on an error
---@return gauchito.Edit[]? edits # what changed, empty when nothing did, nil on an error
---@return string? err # `not ops` or `out of order`, and nothing changes
function buf:merge(ops) end

--- Answers `pos` as a pin: text that names the byte the position holds on to, the one before it
--- for `'left'` and the one after it for `'right'`. A pin means the same in every replica, so it is
--- how a position travels: a cursor to show in another window, or the range of a diagnostic.
---
--- Errors: `buf:pin: gravity is 'left' or 'right', not '...'`.
---
--- ```lua
--- local pin = buf:pin(sel.ranges[1].head, 'left')
--- local there = other:place(pin)
--- ```
---@param pos integer
---@param gravity 'left'|'right'
---@return string pin
function buf:pin(pos, gravity) end

--- Where a pin made by `buf:pin`, in this buffer or in a replica of it, is in this text now. It
--- moves as a position on the buffer does: a pin whose byte was deleted lands where that byte was.
---
--- A pin on a byte this buffer never merged answers nil and `out of order`: merge the ops that
--- put the byte in, then place it. Text that isn't a pin answers nil and `not a pin`.
---@param pin string
---@return integer? pos
---@return string? err # `not a pin` or `out of order`
function buf:place(pin) end

--- Answers the name of the batch of `version`: text that means the same batch in every replica.
--- It is how something that speaks of batches outlives a buffer or travels, as an undo history
--- kept in a file: versions belong to one buffer, and `buf:version_of` answers the version a name has
--- in another. The version an empty buffer starts at names no batch and answers nil.
---
--- Errors: `buf:name_of: a version of another buffer`.
---
--- ```lua
--- local name = buf:name_of(buf:apply(splices))
--- other:merge(buf:ops(other:vector()))
--- other:undo({ other:version_of(name) })
--- ```
---@param version gauchito.Version
---@return string? name
function buf:name_of(version) end

--- The version that the batch `buf:name_of` named, in this buffer or in a replica of it, has
--- in this buffer.
---
--- A batch this buffer never merged answers nil and `out of order`: merge its ops first. Text that
--- isn't such a name answers nil and `not a name`.
---@param name string
---@return gauchito.Version? version
---@return string? err # `not a name` or `out of order`
function buf:version_of(name) end

-- ## Reading
--
-- What the text is, and what it looks like it was written with.

--- The length of the text in bytes. It is also the last position, the one after the last char, so
--- `buf:slice(0, buf:len())` is the whole text.
---@return integer
function buf:len() end

--- How many lines the text has, as a cursor sees them. A text that ends with a line break has an
--- empty last line a cursor can stand on, and it counts: `'a\n'` has two lines, and an empty text
--- has one.
---@return integer
function buf:line_count() end

--- The char that starts at `pos`, as a string, or `''` at the end of the text. It is one char,
--- which can be less than what a user sees as one: for an `e` followed by a combining accent it
--- gives the `e`.
---@param pos integer
---@return string
function buf:char(pos) end

--- The class of the char at `pos`: `eol` for `\n` and `\r`, `whitespace` for spaces, tabs and the
--- rest of Unicode's whitespace, `word` for letters, digits and the chars in `word`, like zsh's
--- WORDCHARS, and `punct` for the rest. At the end of the text, `eol`.
---
--- ```lua
--- buf:char_class(pos, '_')
--- ```
---@param pos integer
---@param word? string
---@return "eol" | "whitespace" | "word" | "punct"
function buf:char_class(pos, word) end

--- The text from `from` to `to`, so `buf:slice(0, buf:len())` is the whole text. This copies it
--- into Lua. A request that takes text takes the buffer itself, which is the way to hand over
--- anything long.
---@param from integer
---@param to integer
---@return string
function buf:slice(from, to) end

--- The text of line `n`, without its line break.
---@param n integer
---@return string
function buf:line(n) end

--- The line ending of the first line break: `lf` for `\n`, `crlf` for `\r\n`, `cr` for a `\r`
--- alone; nil when the text has none.
---@return "lf" | "crlf" | "cr" | nil
function buf:line_ending() end

--- Whether the text ends with a line break, `\n` or `\r`.
---@return boolean
function buf:ends_with_newline() end

--- A guess at how the text is indented, from how the indentation grows from one line to the next
--- over the first 1000 lines: `{ style = 'tabs' }`, or `{ style = 'spaces', size = 4 }`. nil when
--- nothing wins clearly, as in a text with no indented line.
---@return { style: "tabs" | "spaces", size?: integer }?
function buf:indent() end

-- ## Lines
--
-- From a line to its positions and back.

--- The position where line `n` starts.
---@param n integer
---@return integer
function buf:bol(n) end

--- The position where line `n` ends, before its line break. On a last line with no line break it is
--- `buf:len()`.
---@param n integer
---@return integer
function buf:eol(n) end

--- The line `pos` is on. The position right after a final line break is on the empty last line.
---@param pos integer
---@return integer
function buf:line_at(pos) end

--- The position of the first char that isn't whitespace on the line of `pos`, or the end of that
--- line when it is blank. It is where `^` goes in Vim.
---@param pos integer
---@return integer
function buf:first_non_ws(pos) end

-- ## Moving
--
-- One grapheme at a time, so a position never lands inside a char the user sees as one.

--- The position one grapheme before `pos`, so a cursor never lands inside an emoji or between a
--- letter and its accent. At 0 it stays.
---@param pos integer
---@return integer
function buf:left(pos) end

--- The position one grapheme after `pos`. At the end of the text it stays. `\r\n` is one grapheme,
--- so a Windows line break is crossed in one step.
---@param pos integer
---@return integer
function buf:right(pos) end

--- As `buf:left`, without leaving the line: at the start of the line it answers `pos`.
---@param pos integer
---@return integer
function buf:left_inline(pos) end

--- As `buf:right`, without leaving the line: it stops at the end of the line, before the line
--- break.
---@param pos integer
---@return integer
function buf:right_inline(pos) end

-- ## Columns
--
-- Between positions and screen columns, counting tabs and wide chars the way the terminal draws
-- them.

--- The screen column of `pos` on its line, with tabs `tw` wide. A position inside a grapheme gives
--- the column where the grapheme starts. `buf:col_of(1, 4)` on `'\tab'` is 4.
---
--- Errors: `tab width must be at least 1`.
---@param pos integer
---@param tw integer # at least 1
---@return integer
function buf:col_of(pos, tw) end

--- The byte on screen column `col` of line `n`, with tabs `tw` wide. A column inside a wide char or
--- a tab gives the byte of that char; a column past the end gives the end of the line.
---
--- Errors: `tab width must be at least 1`.
---@param n integer
---@param col integer
---@param tw integer # at least 1
---@return integer
function buf:byte_of(n, col, tw) end

--- Line `n` measured in one call, grapheme by grapheme, with tabs `tw` wide: the byte where each
--- starts, its screen column, and its class as `char_class` gives it with `word`. A last entry
--- stands for the end of the line, at its `eol`, with the class `eol`, so the cells a grapheme
--- takes are the next column minus its own. It is what a config needs to wrap a line or count
--- graphemes without a call for each.
---
--- Errors: `tab width must be at least 1`.
---
--- ```lua,check
--- local buf = gauchito.buffer('\tab 日')
--- local bytes, cols, classes = buf:cells(0, 4)
--- assert(#bytes == 6 and bytes[5] == 4 and cols[5] == 7 and cols[6] == 9)
--- assert(classes[1] == 'whitespace' and classes[2] == 'word' and classes[6] == 'eol')
--- ```
---@param n integer
---@param tw integer # at least 1
---@param word? string
---@return integer[] bytes
---@return integer[] cols
---@return ("eol" | "whitespace" | "word" | "punct")[] classes
function buf:cells(n, tw, word) end

-- # Selections
--
-- A selection is one author's ranges on a buffer, a window's or a user's. Its ranges follow every
-- edit, as any position does. See [Selections](../../concepts/selections/).

--- Makes a selection on `buf`, with one cursor at 0. Each selection is an author of its own: a
--- window, a split or another user of the same buffer has one, and all of them follow every edit.
---@param buf gauchito.Buffer
---@return gauchito.Selection
function gauchito.selection(buf) end

--- The ranges of one window or user over one buffer. The ranges are live: every edit moves them, by
--- the rule in `buf:apply`.
---
--- Reading `ranges` gives them as they are now, as plain numbers: whole graphemes, sorted, with
--- ranges that overlap merged into one, as Helix does. Two that only touch stay apart, and two that
--- start at the same place are one. A merged range points backwards only when both did, and each
--- of its ends keeps the gravity it had. A cursor inside a grapheme reads as the start of it, and
--- a range grows to cover every grapheme it touches.
---
--- ```lua
--- local sel = gauchito.selection(buf)
--- sel:set({ { anchor = 0, head = 0 }, { anchor = 6, head = 6 } })
--- buf:apply({ gauchito.splice(0, 0, 'x'), gauchito.splice(6, 6, 'x') })
--- -- both cursors stay before their x: 0 and 7
--- sel:set({ { anchor = 1, head = 1 }, { anchor = 8, head = 8 } })
--- -- now after it: 1 and 8
--- ```
---@class gauchito.Selection
---@field buf gauchito.Buffer # the one it was made from
---@field ranges gauchito.Range[] # a copy, as the ranges are right now
---@field primary integer # index into `ranges`
local sel = {}

--- One range of a selection, in bytes. `anchor` is the end that stays and `head` the one that
--- moves, so a range can point backwards. With both equal it is a cursor. `gravity` says where
--- each end goes when text is put in exactly at it, the anchor's and then the head's: `'left'`
--- before the text, `'right'` after it. `sel:set` takes it as `{ 'left', 'left' }` when left out,
--- and `ranges` always answers it.
---@class gauchito.Range
---@field anchor integer
---@field head integer
---@field gravity? ('left'|'right')[]

--- Replaces every range. The ranges are normalized like `ranges` reads them, and `primary` follows
--- the range that holds it.
---
--- Errors: `sel:set: at least one range required`; `sel:set: primary N is not one of M ranges`;
--- `sel:set: gravity is 'left' or 'right', not '...'`; `sel:set: gravity is the anchor's and the
--- head's`.
---@param ranges gauchito.Range[] # at least one
---@param primary? integer # index into `ranges`, 1 when left out
function sel:set(ranges, primary) end

-- # Marks
--
-- Marks are ranges that follow the text, each with data gau never looks at: diagnostics, search
-- matches, folds, anything a config wants to keep on the text. See [Marks](../../concepts/marks/).

--- Makes a namespace, the owner of a set of marks. Each part of a config makes its own, so clearing
--- the search matches leaves the diagnostics alone.
---@return gauchito.Namespace
function gauchito.namespace() end

--- Who a set of marks belongs to, from `gauchito.namespace()`. Once nothing holds it, its marks go
--- from every buffer, since nobody can read them any more.
---@class gauchito.Namespace

--- A mark to make. By default, `{ 'right', 'left' }`, it doesn't grow: text typed at either edge
--- stays out. `gravity` says where each end goes when text comes in exactly at it, `'left'` before
--- the text and `'right'` after it, so `{ 'left', 'right' }` grows. `data` is booleans, numbers,
--- strings and tables of those, copied in; anything else, or a table that holds itself, is an
--- error.
---@class gauchito.MarkSpec
---@field from integer
---@field to integer # at least `from`
---@field gravity? { [1]: "left" | "right", [2]: "left" | "right" }
---@field data? any

--- A mark as it reads now: where its ends are after every edit so far, and a new copy of its `data`
--- on each read.
---@class gauchito.Mark
---@field id integer
---@field from integer
---@field to integer
---@field data? any

--- Makes a mark in `ns` for each entry of `marks` and answers their ids. A mark is a range that
--- follows the text, with data the host never looks at. All or none: a mark asked the wrong way
--- makes none. An emptied mark stays, with nothing between its ends, and one that doesn't grow
--- stays empty where its end is when text is typed into it.
---
--- Errors: `buf:mark: from N is past to M`; `buf:mark: gravity is 'left' or 'right', not '...'`;
--- `buf:mark: data holds itself`; `buf:mark: data is booleans, numbers, strings and tables of
--- those, not a ...`.
---
--- ```lua
--- local diagnostics = gauchito.namespace()
--- buf:mark(diagnostics, { { from = 10, to = 15, data = { severity = 'error', message = 'x is nil' } } })
--- ```
---@param ns gauchito.Namespace
---@param marks gauchito.MarkSpec[]
---@return integer[] ids # in the order of `marks`
function buf:mark(ns, marks) end

--- Takes the marks with `ids` out of `ns`. All or none: an id that isn't a live mark of `ns` is an
--- error, since marks of a live namespace only go when the config takes them out.
---
--- Errors: `buf:unmark: N is not a mark of this namespace`.
---@param ns gauchito.Namespace
---@param ids integer[]
function buf:unmark(ns, ids) end

--- The marks with `ids`, in that order.
---
--- Errors: `buf:marks: N is not a mark of this namespace`.
---@param ns gauchito.Namespace
---@param ids integer[]
---@return gauchito.Mark[]
function buf:marks(ns, ids) end

--- Takes every mark of `ns` out of this buffer. The namespace stays good for new ones.
---@param ns gauchito.Namespace
function buf:clear(ns) end

--- The marks of `ns` in the window from `from` to `to`, sorted by `from`, then `to`. The window
--- holds its bytes and its positions, `to` too: a mark is in it when it shares a byte with it, and
--- an empty mark when it sits from `from` to `to`. So the window of line `n` is `buf:bol(n)` to
--- `buf:eol(n)`, which takes its line break and an empty mark at its end, and the whole text is 0
--- to `buf:len()`. It is the one range that includes `to`: an empty mark at the end of the text has
--- no byte after it for a window to stop before.
---@param ns gauchito.Namespace
---@param from integer
---@param to integer
---@return gauchito.Mark[]
function buf:marks_in(ns, from, to) end

-- # Drawing
--
-- A frame is a blank screen the size of the terminal. The config draws text and buffer lines into
-- it, cuts regions out of it for panes and popups, and puts it on screen with `draw`. See
-- [Drawing](../../concepts/drawing/).

--- A blank frame the size of the terminal. Asking for one takes the terminal. It is an error when
--- stdout isn't a terminal.
---
--- Errors: `frame: no terminal, since stdout isn't one`.
---@return gauchito.Frame
function gauchito.frame() end

--- A blank screen the size of the terminal, to draw on. Cells count from 0 at the top left. Nothing
--- reaches the terminal until `draw`, so a frame is drawn whole, in any order, and shown at once.
---@class gauchito.Frame
---@field w integer # width in cells
---@field h integer # height in cells
local f = {}

--- How a cell is drawn. A style patches what is already in the cell: a modifier set to true adds
--- it, false takes it off, and what is left out stays as drawn before, so the order of drawing is
--- the order of the layers.
---
--- A color is one of:
---
--- - a name: `black`, `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `gray`, `dark-gray`,
---   `light-red`, `light-green`, `light-yellow`, `light-blue`, `light-magenta`, `light-cyan`,
---   `white`. These are the 16 colors every terminal has, and what each looks like is up to the
---   terminal's theme. Case, spaces, `-` and `_` don't matter, `bright` means `light` and `grey`
---   means `gray`.
--- - a number from 0 to 255, from the terminal's 256-color palette. 0 to 15 are the 16 of the
---   names.
--- - `#rrggbb`, an exact color, the same in every terminal that supports it.
--- - `reset`, the terminal's own foreground or background.
---
--- Errors, wherever a style is drawn: `fg: unknown color ...` (or `bg:`); `fg: a color index is 0
--- to 255`.
---@class gauchito.Style
---@field fg? string | integer
---@field bg? string | integer
---@field bold? boolean
---@field dim? boolean
---@field italic? boolean
---@field underline? boolean
---@field reverse? boolean

--- What `f:line` draws with `style`: the bytes from `from` to `to`, or the cell of the position
--- `at`. Where spans overlap they patch each other in order, so a match after a selection shows as
--- both.
---
--- Bytes over the line break paint the cell after the line, and a span with no bytes, `from == to`,
--- paints nothing. `at` paints the cell a cursor at that position stands on: the char that starts
--- there, or the cell after the line at its end, which is where the end of the text is too.
---
--- Errors: `f:line: a span is from and to, or at`.
---@class gauchito.Span
---@field from? integer
---@field to? integer
---@field at? integer
---@field style gauchito.Style

--- Writes `text` at cell `x`, `y` with `style`, cut at the right edge. Off the screen, it does
--- nothing. A wide char that an edge cuts leaves blank the cells of it that show, here and in
--- `f:line`.
---@param x integer
---@param y integer
---@param text string
---@param style? gauchito.Style
function f:text(x, y, text, style) end

--- Draws line `n` of `buf` from `x`, `y` to the right edge of the frame, starting at screen column
--- `col`, with tabs `tw` wide. Tabs become spaces, control chars show as `^A`, and invisible chars
--- as their code point, so every char takes visible room. Past the last line it draws nothing. To
--- stop it short of the edge, draw it into a region.
---
--- Returns the screen `x` where byte `at` landed, or nil when `at` is left out, on another line or
--- off the window.
---
--- Errors: `tab width must be at least 1`.
---@param x integer
---@param y integer
---@param buf gauchito.Buffer
---@param n integer
---@param col integer # the first screen column shown, for horizontal scroll
---@param tw integer # at least 1
---@param spans? gauchito.Span[]
---@param at? integer
---@return integer?
function f:line(x, y, buf, n, col, tw, spans, at) end

--- A frame for the rect at `x`, `y`, `w` by `h` of this one, with cells counted from its corner.
--- What falls outside the rect, or outside this frame, isn't drawn, so a pane or a popup can't
--- spill into its neighbour. It shares the cells and the cursor of the frame it was cut from, and
--- `draw` on either draws everything. Its `w` and `h` are what was asked, even past the edge.
---@param x integer
---@param y integer
---@param w integer
---@param h integer
---@return gauchito.Frame
function f:region(x, y, w, h) end

--- Blanks every cell this frame shows, symbol and style, so a popup drawn next covers what is under
--- it.
function f:clear() end

--- Patches `style` over every cell this frame shows and leaves their symbols as drawn, as a
--- highlight over a whole row does.
---@param style gauchito.Style
function f:style(style) end

--- Where the terminal cursor shows, and its shape. The last call wins, across a frame and its
--- regions. Without it the cursor is hidden, and so it is when it falls where this frame doesn't
--- show.
---
--- Errors: `unknown cursor shape: ...`.
---@param x integer
---@param y integer
---@param shape "block" | "bar" | "underline"
function f:cursor(x, y, shape) end

--- Puts the whole frame on screen, the regions cut from it too, now, sending only the cells that
--- changed. It doesn't yield.
function f:draw() end

--- How many cells `text` takes on screen, as `f:text` draws it: 2 for a wide char, 0 for a
--- combining mark, and control chars left out.
---@param text string
---@return integer
function gauchito.width(text) end

-- # Background work
--
-- `start` runs a function in a coroutine of its own, in the background: both run, taking turns
-- whenever one waits. Channels carry values between them. See
-- [Background work](../../concepts/background/).

--- Starts `f` in a coroutine of its own and answers it at once. The new one first runs when this
--- one waits. What `f` returns is dropped.
---
--- ```lua
--- local clock = coroutine.yield({ 'start', function()
---     while true do
---         coroutine.yield({ 'sleep', 1000 })
---         coroutine.yield({ 'post', { kind = 'tick' } })
---     end
--- end })
--- ```
---@class gauchito.StartRequest
---@field [1] "start"
---@field [2] function # f
---@answer thread co # for `cancel`

--- Stops what `co` waits on, closes it, and returns right away. An answer already on its way to
--- `co` is dropped; an event, or what a `recv` took, goes back to its place for the next reader. A
--- program it ran is killed, and a write in flight finishes anyway. Cancelling
--- the coroutine of the config's function ends gau. Use it instead of `coroutine.close`, which gau
--- doesn't hear about.
---
--- Errors: `cancel: a coroutine can't cancel itself`.
---@class gauchito.CancelRequest
---@field [1] "cancel"
---@field [2] thread # co

--- Answers after `ms` milliseconds, with nothing. The other coroutines run meanwhile.
---@class gauchito.SleepRequest
---@field [1] "sleep"
---@field [2] integer # ms

--- Makes a channel: a queue one coroutine waits on while others send to it. It is how background
--- coroutines hand their results over. It is read and written as every
--- [port](../../reference/ports/).
---
--- ```lua
--- local answers = gauchito.channel()
--- coroutine.yield({ 'start', function()
---     coroutine.yield({ 'send', answers, { ok = true } })
--- end })
--- local answer = coroutine.yield({ 'recv', answers })
--- ```
---@return gauchito.Port
function gauchito.channel() end

-- # Ports
--
-- A port is where things arrive in parts, and `recv` is how each of them is read. One `recv`
-- answers what its port gives:
--
-- | Port | What one `recv` answers |
-- |---|---|
-- | a program from `spawn`, a connection, `gauchito.stdio` | bytes |
-- | `gauchito.channel()` | the oldest value sent |
-- | `listen` | the next connection |
-- | `watch`, `walk`, `grep` | a list of what was found since the last one |
--
-- A port lives while something holds it, and a coroutine that waits on it does. Then it is let go
-- of: the program is killed, the listener stops and removes its file, the watch, the walk or the
-- grep stops. Keep it in a `<close>` variable to let go of it as soon as the block ends, which is
-- also when its coroutine is cancelled. Asking anything of it after that stops the coroutine with
-- `recv: the block that held it ended`, or the name of what was asked.

--- What `spawn`, `listen`, `connect`, `watch`, `walk`, `grep` and `gauchito.channel` answer, and
--- `gauchito.stdio`. Opaque.
---@class gauchito.Port

--- Sends to a program's stdin, to the other end of a connection, or to a channel, and answers true.
---
--- To a program or a connection it sends text, and answers once it is all written. It runs to the
--- end even if its coroutine is cancelled, so the program never gets half of one, and sends reach
--- it in the order they were asked. To a channel it sends any Lua value but nil and answers at
--- once: a channel holds what nobody read yet, with no limit, and the reader gets the same value, a
--- table as the same table.
---
--- Answers nil and `closed` after `close`, or the system's message when the program is gone.
---
--- Errors: `send: nothing to send`, for nil to a channel; `send: nothing can be sent there`, for a
--- listener, a watch, a walk or a grep.
---@class gauchito.SendRequest
---@field [1] "send"
---@field [2] gauchito.Port # port
---@field [3] any # what
---@answer true done

--- Answers what arrived at a port, waiting for the first of it, and nil once nothing more will.
---
--- From a program, a connection or `gauchito.stdio` it answers bytes: what has arrived; up to and
--- with `upto`; or exactly `n` of them. It is nil too when the output ends before the answer is
--- complete, and what was read by then stays for the next `recv`.
---
--- From a `watch`, a `walk` or a `grep` it answers a list of what was found since the last `recv`,
--- so a reader that sleeps between two gets fewer and longer ones.
---
--- With `all = true` both wait for the end and answer the whole of it, empty when nothing was left.
--- Channels and listeners give one thing at a time and take no option.
---
--- Answers nil and the system's message when it can't be read.
---
--- A cancelled `recv` takes nothing: what it was about to answer is for the next one. Only one
--- coroutine at a time can read bytes; on any other port several can wait, and what arrives goes to
--- the one that waits longest.
---
--- Errors: `recv: one of a non empty upto, n or all`; `recv: another coroutine is reading`, for
--- bytes.
---
--- ```lua
--- local header = coroutine.yield({ 'recv', server, upto = '\r\n\r\n' })
--- local body = coroutine.yield({ 'recv', server, n = tonumber(header:match('Content%-Length: (%d+)')) })
--- ```
---@class gauchito.RecvRequest
---@field [1] "recv"
---@field [2] gauchito.Port # port
---@field upto? string
---@field n? integer
---@field all? boolean
---@answer any what # nil once nothing more will arrive

--- Says that nothing more is wanted of a port, and answers true. What arrived before stays to be
--- read, and then `recv` answers nil, also to whoever was waiting.
---
--- On a program or a connection it closes the sending side, once the sends asked before it are
--- written: the program sees the end of its stdin, the other end reads what is left and then nil.
--- What they send still arrives, until they close too. On `gauchito.stdio` it ends stdout. A
--- listener stops listening and removes the socket's file; a watch, a walk or a grep stops.
---@class gauchito.CloseRequest
---@field [1] "close"
---@field [2] gauchito.Port # port
---@answer true done

--- Kills a spawned program at once, as gau does when it quits, and answers true; a `recv` on it
--- answers nil from then on. For a program that doesn't exit when asked to.
---
--- Errors: `kill: not a program`, for anything that `spawn` didn't answer.
---@class gauchito.KillRequest
---@field [1] "kill"
---@field [2] gauchito.Port # program
---@answer true done

-- # Files
--
-- Reading, writing and moving files, and hearing when they change. A write goes into the file in
-- place, and a stamp says whether a file is still what you last saw. See
-- [Files](../../concepts/files/).

--- A file's identity on disk at one moment: its size and modification time. Compare it with `==`.
--- `false` stands for no file. `tostring(stamp)` is its text, to keep in a file or send to another
--- gau, and `gauchito.stamp` makes the stamp again from it.
---@class gauchito.Stamp

--- The stamp that `tostring` wrote as `text`, equal to the one it was made from. It names the file
--- of the machine it was read on: on another machine it matches nothing.
---
--- ```lua
--- local stamp = gauchito.stamp(msg.stamp)
--- local now, err = coroutine.yield({ 'write', path, buf, expected = stamp })
--- ```
---@param text string
---@return gauchito.Stamp? stamp
---@return "not a stamp"? err # `text` didn't come from `tostring` of a stamp
function gauchito.stamp(text) end

--- Answers the file's bytes and its stamp. The bytes are as they are on disk; whether they are text
--- is `gauchito.buffer`'s call.
---
--- Fails with `missing`, `is not a file`, or the system's message. A read during a write of the
--- same file can see it half written; to keep them apart, ask both from one coroutine.
---
--- With `buffer = true` it answers a buffer made from the bytes instead, and fails with `not utf-8`
--- too, so opening a file never copies its text into Lua.
---
--- ```lua
--- local bytes, stamp = coroutine.yield({ 'read', path })
--- if not bytes and stamp ~= 'missing' then error(stamp) end
--- ```
---@class gauchito.ReadRequest
---@field [1] "read"
---@field [2] string # path
---@field buffer? boolean
---@answer string | gauchito.Buffer bytes # a buffer with `buffer = true`
---@answer gauchito.Stamp stamp

--- Writes the bytes into the file, in place, and answers the new stamp once they are on disk. A
--- symlink stays a symlink, and the file keeps its hard links, its owner and its permissions. A
--- write in flight finishes even when gau ends. A crash or a full disk in the middle leaves the file
--- half written, and two writes of one file at once can leave pieces of each.
---
--- One of `expected` or `force` is required. With `force = true`, `expected` isn't looked at.
---
--- Errors: `write: needs expected, or force = true`; `write: expected must be a stamp or false`.
---
--- Fails with:
---
--- - `changed on disk`: the file's stamp isn't `expected`, checked just before the write starts.
---   With `expected = false`, a file appeared.
--- - `read only`: this user can't write the file, or make it in its folder.
--- - `no folder`: the folder doesn't exist, unless `parents = true`.
--- - the system's message.
---
--- ```lua
--- local stamp, err = coroutine.yield({ 'write', path, buf, expected = stamp })
--- ```
---@class gauchito.WriteRequest
---@field [1] "write"
---@field [2] string # path
---@field [3] gauchito.Text # text
---@field expected? gauchito.Stamp | false # the stamp you last saw; false when there should be no file
---@field force? boolean # write over whatever is there
---@field parents? boolean # create the missing folders first
---@answer gauchito.Stamp stamp

--- Answers the file's stamp as it is now, or `false` when there is no file. During a write of the
--- file it can answer the stamp of the file half written.
---@class gauchito.StatRequest
---@field [1] "stat"
---@field [2] string # path
---@answer gauchito.Stamp | false stamp # false when there is no file

--- Answers the one name of the file at `path`: from the root, with `.`, `..` and every link resolved,
--- so two paths that reach the same file answer the same. It is the name `write` and `watch` go by.
--- The file need not exist: the folders that do go through the system and the rest stays as
--- written, and a link that leads nowhere answers the file it would make. A relative `path` is from
--- `gauchito.cwd`. It fails with the system's message, as when a folder can't be read.
---
--- ```lua
--- local name = coroutine.yield({ 'realpath', '../notes/./todo.md' })
--- ```
---@class gauchito.RealpathRequest
---@field [1] "realpath"
---@field [2] string # path
---@answer string name

--- Makes the folder `path` and answers true. It never takes a folder that is already there.
---
--- Fails with:
---
--- - `exists`: something is already at `path`.
--- - `no folder`: the folder it goes in doesn't exist, unless `parents = true`.
--- - the system's message.
---@class gauchito.MkdirRequest
---@field [1] "mkdir"
---@field [2] string # path
---@field parents? boolean # create the missing folders first
---@answer true done

--- Moves a file, folder or symlink to `to` and answers true. A symlink moves itself, never its
--- target. It never lands on something already at `to`; a new name that only changes case does.
---
--- Fails with `missing`, `exists`, `no folder` (unless `parents = true`), `inside itself` when a
--- folder would move into itself, or the system's message, as when `to` is on another disk.
---@class gauchito.RenameRequest
---@field [1] "rename"
---@field [2] string # from
---@field [3] string # to
---@field parents? boolean # create the missing folders first
---@answer true done

--- Copies a file, or a folder with everything inside it, to `to` and answers true. A symlink is
--- copied as a link, and a FIFO as a new FIFO. It never lands on something already at `to`.
---
--- Fails with `missing`, `exists`, `no folder` (unless `parents = true`), `inside itself`, or the
--- system's message, as for a socket or a device, which can't be copied. A copy that fails removes
--- what it made, except the folders `parents` made.
---@class gauchito.CopyRequest
---@field [1] "copy"
---@field [2] string # from
---@field [3] string # to
---@field parents? boolean # create the missing folders first
---@answer true done

--- Removes a file or symlink, or a folder with everything inside it, and answers true. A symlink
--- goes, never its target. Nothing goes to a trash.
---
--- Fails with `missing` or the system's message.
---@class gauchito.RemoveRequest
---@field [1] "remove"
---@field [2] string # path
---@answer true done

--- Answers the EditorConfig properties for `path`, values lowercased: `{ indent_style = 'space',
--- ... }`, or nil and the message when an `.editorconfig` is malformed. EditorConfig's fallbacks
--- apply, like `indent_size` from `tab_width`.
---@class gauchito.EditorconfigRequest
---@field [1] "editorconfig"
---@field [2] string # path
---@answer table<string, string> properties

--- Answers the file's stamp once it differs from `since`, right away if it already does. `false`
--- means the file is gone. It never answers while this gau writes in the folder it watches: the
--- one the file is in, or `path` itself when it is a folder.
---
--- A write of your own changes the stamp too, and its answer reaches you first. One request is one
--- answer: to keep watching, ask again with `since` set to the last answer.
---
--- Through a symlink it watches the file the link names, even one that isn't there yet, and answers
--- once it appears.
---
--- Fails with the system's message when the path can't be resolved or looked at, or its folder
--- can't be watched, as when the folder doesn't exist.
---
--- Errors: `changed: since must be a stamp or false`.
---@class gauchito.ChangedRequest
---@field [1] "changed"
---@field [2] string # path
---@field since gauchito.Stamp | false
---@answer gauchito.Stamp | false stamp # false when the file is gone

--- Watches `dir` and every folder under it, and answers a [port](../../reference/ports/) once it
--- watches, so every change after the answer is heard: `recv` on it answers a `gauchito.Change[]`,
--- in the order they happened. It takes `walk`'s options and leaves
--- out the paths `walk` leaves out. Fails with `missing`, `is not a folder`, or the system's
--- message.
---
--- A rename is its old path removed and its new one created, and a renamed path that can't be
--- looked at shows as changed. A folder removed or moved away shows alone, without what was under
--- it, and so does a folder moved in. Writes of your own show too.
---
--- On Linux a folder just created is watched a moment after it shows, so what is put in it at once
--- can be missed: list a new folder to know what it has. On macOS what happened just before the
--- answer can show too, and a new file can show as changed before it shows as created.
---
--- An ignore file that changes under `dir` is read again, and the paths it now leaves in or out
--- don't show as created or removed. The repository's exclude and git's global file aren't
--- watched: a new watch reads them as they are.
---
--- ```lua
--- local w = coroutine.yield({ 'watch', gauchito.cwd, exclude = { '.git', 'target' } })
--- ```
---@class gauchito.WatchRequest
---@field [1] "watch"
---@field [2] string # dir
---@field depth? integer # how many levels down, as in `walk`
---@field ignore? boolean
---@field skip_hidden? boolean
---@field exclude? string[] # names
---@answer gauchito.Port watch

--- One change under a watched folder.
---@class gauchito.Change
---@field path string # relative to the folder watched, as `walk` names it; a removed folder has no `/`
---@field kind "created" | "changed" | "removed"

-- # Programs
--
-- Running a program and waiting for it, or starting one that keeps running and talking to it over
-- its stdin and stdout. There is no shell in between. See [Tools](../../concepts/tools/).

--- Runs a program with no shell in between, each of its arguments a string of its own, waits for it
--- to exit, and answers `{ code, stdout, stderr }`. `code` is nil when a signal killed it. A
--- program that exits with an error still answers; only one that can't start, or a `cwd` that
--- doesn't exist, fails, with the program's name and the system's message. There is no timeout:
--- cancel the coroutine to give up on it.
---
--- `input` goes to its stdin; without it stdin is empty. The program dies with gau.
---
--- Errors: `run: no program to run`.
---
--- ```lua
--- local out = coroutine.yield({ 'run', 'wc', '-w', input = buf })
--- local words = tonumber(out.stdout)
--- ```
---@class gauchito.RunRequest
---@field [1] "run"
---@field [2] string # program
---@field input? gauchito.Text
---@field cwd? string
---@field env? table<string, string> # variables set on top of gau's own
---@answer { code?: integer, stdout: string, stderr: string } out

--- Starts a program that keeps running, with no shell in between and its arguments as in `run`, and
--- answers it at once as a [port](../../reference/ports/): `send` writes to its stdin, `recv` reads
--- its stdout, `close` ends its stdin and `kill` ends it. Its stderr goes to the end of the file
--- `stderr` names, or nowhere. It dies with gau, or once nothing holds it.
--- A program that can't start, or a `stderr` that can't be opened, answers nil and the system's
--- message.
---
--- Errors: `spawn: no program to run`.
---
--- ```lua
--- local server = coroutine.yield({ 'spawn', 'rust-analyzer', stderr = '/tmp/ra.log' })
--- ```
---@class gauchito.SpawnRequest
---@field [1] "spawn"
---@field [2] string # program
---@field cwd? string
---@field env? table<string, string> # variables set on top of gau's own
---@field stderr? string # a file its stderr goes to the end of
---@answer gauchito.Port process

--- Starts listening on a unix socket at `path` and answers the listener. Each `recv` on it answers
--- the next connection, which sends and reads as a spawned program does, nil once the listener is
--- closed, and nil and the system's message when a connection can't be taken. Several coroutines can
--- wait on it, and the next connection goes to the one that waits longest. `close` stops listening
--- and removes the socket's file, as dropping the listener does.
---
--- Only one listener at a time holds a path, and it holds it until it closes or its gau ends, however
--- it ends: a socket left there by a listener that died is taken over. A path that someone listens
--- on, or that holds anything but a socket, answers nil and `exists`; a missing folder answers nil
--- and `no folder`; a path longer than a socket's can be, about a hundred bytes, answers nil and
--- `too long`. While it listens, a file named `path` with `.lock` after it is next to the socket.
---
--- ```lua
--- local door = coroutine.yield({ 'listen', gauchito.dirs.state .. '/owner.sock' })
--- local guest = coroutine.yield({ 'recv', door })
--- local line = coroutine.yield({ 'recv', guest, upto = '\n' })
--- ```
---@class gauchito.ListenRequest
---@field [1] "listen"
---@field [2] string # path
---@answer gauchito.Port listener

--- Connects to the unix socket at `path` and answers the connection, to `send`, `recv` and `close`
--- as a spawned program. No socket there answers nil and `missing`; a socket nobody listens on any
--- more answers nil and `nobody listens`.
---
--- ```lua
--- local owner = coroutine.yield({ 'connect', gauchito.dirs.state .. '/owner.sock' })
--- coroutine.yield({ 'send', owner, 'hola\n' })
--- ```
---@class gauchito.ConnectRequest
---@field [1] "connect"
---@field [2] string # path
---@answer gauchito.Port connection

--- gau's own stdin and stdout, read and written as a spawned program is: `send` writes to stdout,
--- `recv` reads stdin, whole with `all = true`, and `close` ends stdout: a pipe or a file reading
--- it sees the end then, and later sends answer nil and `closed`.
---
--- The screen draws on the terminal, so a `send` once gau has taken it is an error. It never takes
--- it when stdout is a file or a pipe, or when the config asks for no frame, mouse, suspend or
--- input from the terminal. Keys come from the terminal, so when stdin is the terminal a `recv`
--- answers nil and `stdin is the terminal`.
---
--- Errors: `send: the screen has the terminal`.
---
--- ```lua
--- coroutine.yield({ 'send', gauchito.stdio, 'hola\n' })
--- local line = coroutine.yield({ 'recv', gauchito.stdio, upto = '\n' })
--- ```
---@type gauchito.Port
gauchito.stdio = nil

-- # Search
--
-- Regex search over a buffer, listing and grepping a folder, and fuzzy matching. They run off the
-- thread Lua runs on, so the editor keeps answering meanwhile. See [Tools](../../concepts/tools/).

--- Answers the matches of the regex `pattern` between `from` and `to`, in order, as `{ from, to }`
--- spans in bytes. The syntax is Rust's regex crate, Unicode aware: `(?i)` ignores case, `\b` is a
--- word boundary. It runs on a worker over a copy of the text that costs a pointer, so the buffer
--- can change meanwhile; the spans speak about the text as it was asked.
---
--- `from` and `to` default to the whole text. `first = n` answers only the first n matches, and it
--- stops there; `last = n` only the last n, which still reads the whole range, as a regex runs
--- forward. Both stay in text order, so the match before the cursor is the one of `last = 1` up to
--- it. Fails with the regex's message when the pattern doesn't parse.
---
--- Errors: `search: first or last, not both`.
---
--- ```lua,check
--- local buf = gauchito.buffer('uno dos uno dos')
--- local next = coroutine.yield({ 'search', buf, 'uno', 1, nil, first = 1 })
--- local before = coroutine.yield({ 'search', buf, 'dos', 0, 12, last = 1 })
--- assert(next[1].from == 8 and before[1].from == 4)
--- ```
---@class gauchito.SearchRequest
---@field [1] "search"
---@field [2] gauchito.Buffer # buf
---@field [3] string # pattern
---@field [4]? integer # from
---@field [5]? integer # to
---@field first? integer # answer only the first this many
---@field last? integer # answer only the last this many
---@answer { from: integer, to: integer }[] hits

--- `text` with a backslash before every char the regex syntax of `search`, `grep` and `match`
--- gives a meaning to, so it matches itself.
---
--- ```lua,check
--- assert(gauchito.escape('a.b*') == 'a\\.b\\*')
--- ```
---@param text string
---@return string
function gauchito.escape(text) end

--- Lists the paths under `dir`, relative to it, siblings sorted by name, and a folder ends in `/`.
--- It answers a [port](../../reference/ports/) at once, and `recv` on it a list of the paths found
--- since the last one, or all of them with `all = true`.
---
--- Every entry shows unless an option leaves it out, and what is left out takes what's under
--- it: `depth` keeps that many levels, `exclude` drops entries by name, `skip_hidden` drops the
--- names that start with `.`, and `ignore` applies ignore files. `watch` takes the same options.
---
--- With `ignore`, the first file that matches a path decides, in this order: the `.ignore` files
--- from the path's folder up to `/`, the `.gitignore` files up to the repository's root, the
--- repository's `.git/info/exclude`, and git's global ignore file. A line that starts with `!`
--- keeps the path. A folder that holds `.git` or `.jj` is a repository's root, and outside one a
--- `.gitignore` doesn't count. It is ripgrep's order, so a `!` line in a `.ignore` above the
--- repository keeps a file its `.gitignore` leaves out. Under `skip_hidden` a hidden name stays out
--- even when an ignore file keeps it.
---
--- Fails with `missing`, `is not a folder`, or the system's message. An entry it can't read is left
--- out.
---
--- ```lua
--- local found <close> = coroutine.yield({ 'walk', gauchito.cwd, ignore = true, exclude = { '.git' } })
--- local paths = coroutine.yield({ 'recv', found, all = true })
--- ```
---@class gauchito.WalkRequest
---@field [1] "walk"
---@field [2] string # dir
---@field depth? integer # how many levels down; 1 lists only what is directly in `dir`, 0 nothing
---@field ignore? boolean
---@field skip_hidden? boolean
---@field exclude? string[]
---@answer gauchito.Port found # its `recv` answers a `string[]`

--- Finds every line under `dir` that matches the regex `pattern`, in the regular files `walk` lists,
--- symlinks left out. It answers a port, as `walk` does, and each hit is
--- `{ path, line, column, text }`: the path relative to `dir`, the line and the byte of the first
--- match in it from 0, and the line without its line break. It takes `walk`'s options, and `skip_binary` skips a file with a NUL byte, as rg does.
---
--- Fails as `walk` does, with `missing`, `is not a folder`, or the system's message, and with the
--- regex's message when the pattern doesn't parse.
---
--- ```lua
--- local found <close> = coroutine.yield({ 'grep', gauchito.cwd, 'TODO', ignore = true, skip_binary = true })
--- local hits = coroutine.yield({ 'recv', found, all = true })
--- ```
---@class gauchito.GrepRequest
---@field [1] "grep"
---@field [2] string # dir
---@field [3] string # pattern
---@field depth? integer
---@field ignore? boolean
---@field skip_hidden? boolean
---@field exclude? string[]
---@field skip_binary? boolean
---@answer gauchito.Port found # its `recv` answers a `{ path: string, line: integer, column: integer, text: string }[]`

--- Makes a matcher over `items`, the list `match` ranks. The list goes into the host once, so a
--- query on a big one doesn't cross it again. `paths = true` scores the way a file picker wants: a
--- match right after a `/` counts more.
---@param items string[]
---@param opts? { paths?: boolean }
---@return gauchito.Matcher
function gauchito.matcher(items, opts) end

--- A list of strings kept in the host for `match`, so a big one crosses into Rust once.
---@class gauchito.Matcher
---@field len integer # how many items
local matcher = {}

--- Puts `items` at the end of the list, as `recv` on a walk answers them. A match already
--- asked ranks the list as it was.
---@param items string[]
function matcher:add(items) end

--- Answers the best `n` items of `matcher` for `query`, best first, and how many match at all. The
--- query is fzf's: words match in any order, `'exact`, `^prefix`, `suffix$`, `!not`, and smart
--- case. An empty query keeps the items in order. Each hit is `{ index, positions }`: where the
--- item is in the matcher's list, counting what `matcher:add` put in, and the byte where each
--- matched grapheme starts, from 0.
---
--- ```lua
--- local hits, total = coroutine.yield({ 'match', files, query, 50 })
--- ```
---@class gauchito.MatchRequest
---@field [1] "match"
---@field [2] gauchito.Matcher # matcher
---@field [3] string # query
---@field [4] integer # n
---@answer { index: integer, positions: integer[] }[] hits
---@answer integer total

-- # Data
--
-- JSON, TOML, Helix's language table, globs and the system clipboard: plain calls that finish
-- before they return.

-- ## JSON

gauchito.json = {}

--- Stands for JSON's null, which nil can't be inside a table. `decode` gives it, `encode` takes it.
---@type lightuserdata
gauchito.json.null = nil

--- Marks `t` as an array, so it encodes as `[]` even empty, and answers it. `decode` marks every
--- array it makes.
---@generic T: table
---@param t T
---@return T
function gauchito.json.array(t) end

--- Turns a Lua value into JSON text. A table with a list part encodes as an array, with only that
--- list; any other as an object, `{}` when empty. A function or any other value JSON has no form
--- for is an error, and so is a string that isn't UTF-8, since JSON holds text: bytes travel next
--- to it.
---
--- Errors: `json.encode: ...`; `json.encode: a string that is not utf-8`.
---@param value any
---@return string
function gauchito.json.encode(value) end

--- Turns JSON `text` into a Lua value: objects and arrays into tables, with the arrays marked as
--- `gauchito.json.array` marks them, and null into `gauchito.json.null`. Text that doesn't parse
--- answers nil and the parser's message.
---@param text string
---@return any
---@return string? err
function gauchito.json.decode(text) end

-- ## TOML

gauchito.toml = {}

--- Turns TOML `text` into a table, with its arrays marked as `gauchito.json.decode` marks them.
--- Text that doesn't parse answers nil and the parser's message.
---@param text string
---@return table?
---@return string? err
function gauchito.toml.decode(text) end

-- ## Languages

--- Helix's languages.toml as `gauchito.toml.decode` reads it, a new table on each call. `gau`
--- carries a copy pinned to one Helix commit, under the MPL-2.0; the header of
--- `gauchito-script/languages.toml` says which. `gau` applies none of it.
---@return { language: table[], ["language-server"]: table<string, table>, grammar: table[] }
function gauchito.languages() end

--- Whether `path` matches the glob `pattern`, as Helix's `file-types` globs match: `*` crosses `/`.
---
--- Errors: `glob: ...` for a pattern that doesn't parse.
---@param pattern string
---@param path string
---@return boolean
function gauchito.glob(pattern, path) end

-- ## The clipboard

--- The system clipboard, one for the whole run.
gauchito.clipboard = {}

--- The text on the system clipboard, or nil and the system's message when it can't be read. Over
--- ssh it is the clipboard of the machine gau runs on.
---@return string? text
---@return string? err
function gauchito.clipboard.get() end

--- Puts `text` on the system clipboard. On X11 and Wayland it stays available while gau runs, and
--- after it only if a clipboard manager took it.
---@param text gauchito.Text
---@return true? ok
---@return string? err # `not utf-8`, or the system's
function gauchito.clipboard.set(text) end
