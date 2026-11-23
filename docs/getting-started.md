# Getting started

## Install

```sh
cargo install --path gauchito-cli
```

This installs `gau`.

## Try it

Two configs imitate editors you may know:

```sh
git clone https://github.com/smartinellimarco/gauchito-configs
gau -c gauchito-configs/helix.lua somefile.txt
gau -c gauchito-configs/micro.lua somefile.txt
```

`example.lua` in this repo is the smallest one, about 130 lines you can read in a few minutes.

## Run a config

```text
gau [-c config.lua] [--version] [-- args...]
```

`gau -c config.lua` runs that file. Without `-c`, it runs `init.lua` from your config folder:
`$XDG_CONFIG_HOME/gauchito` if that variable is set, else `~/.config/gauchito` if it exists, else
your system's config folder.

Any argument `gau` doesn't recognize, and everything after `--`, is passed to your config in the
list `gauchito.argv`. `gau -c config.lua notes.txt` gives `gauchito.argv[1] == 'notes.txt'`.

## A first config

Save this as `hello.lua` and run `gau -c hello.lua`:

```lua
return function()
    local f = gauchito.frame()
    f:text(0, 0, 'hola, press any key')
    f:draw()
    coroutine.yield({ 'input' })
end
```

It shows a line of text, waits for a key, and quits. Line by line:

- The file returns a function. `gau` runs it, and when the function returns, `gau` quits.
- `gauchito.frame()` gives a blank screen to draw on. `f:text(0, 0, ...)` writes at column 0, row 0.
  Nothing appears until `f:draw()`.
- `coroutine.yield({ 'input' })` pauses the function until you press a key.
  [How a config runs](running.md) explains what that line is.

## A first editor

This one lets you type, move left and right, delete with backspace, and quit with ctrl-q:

```lua
return function()
    local buf = gauchito.buf.new()
    local sel = gauchito.selection.new(buf)

    local function show()
        local f = gauchito.frame()
        local head = sel.ranges[sel.primary].head
        local line = buf:line_at(head)
        for n = 0, math.min(buf:line_count(), f.h) - 1 do
            local x = f:line(0, n, f.w, buf, n, 0, 8, nil, n == line and head or nil)
            if x then f:cursor(x, n, 'bar') end
        end
        f:draw()
    end

    show()
    while true do
        local ev = coroutine.yield({ 'input' })
        if ev.kind == 'signal' then return end
        if ev.kind == 'key' then
            local head = sel.ranges[sel.primary].head
            if ev.ctrl and ev.ch == 'q' then
                return
            elseif ev.code == 'enter' then
                buf:apply({ gauchito.splice.new(head, head, '\n') }, sel)
            elseif ev.code == 'backspace' then
                buf:apply({ gauchito.splice.new(buf:left(head), head, '') }, sel)
            elseif ev.code == 'left' then
                sel:set({ { anchor = buf:left(head), head = buf:left(head) } })
            elseif ev.code == 'right' then
                sel:set({ { anchor = buf:right(head), head = buf:right(head) } })
            elseif ev.ch and not ev.ctrl and not ev.alt then
                buf:apply({ gauchito.splice.new(head, head, ev.ch) }, sel)
            end
        end
        show()
    end
end
```

The pieces, each one explained in its own page:

- `buf` is a **buffer**, the text being edited. See [Text](text.md).
- `buf:apply(...)` changes the text: insert a char, a line break, or delete one. See
  [Changing text](edits.md).
- `sel` is a **selection**, which holds the cursor. `sel.ranges[sel.primary].head` is where the
  cursor is, and after an edit it has moved on its own. See
  [Cursors and selections](selections.md).
- The loop reads one event at a time: a key, or a signal asking `gau` to stop. See
  [Keys and events](input.md).
- `show()` redraws the whole screen after every event. See [Drawing](drawing.md).

`example.lua` in the repo goes a step further: it opens and saves a file, moves with home, end, up
and down, and asks before quitting with unsaved changes.
