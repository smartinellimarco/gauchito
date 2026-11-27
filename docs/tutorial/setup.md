# Setup

## Install

```sh
cargo install --path gauchito-cli
```

This installs `gau`.

## Example configs

Two configs imitate Helix and micro:

```sh
git clone https://github.com/smartinellimarco/gauchito-configs
gau -c gauchito-configs/helix.lua somefile.txt
gau -c gauchito-configs/micro.lua somefile.txt
```

## Running a config

```text
gau [-c config.lua] [--version] [-- args...]
```

`gau -c config.lua` runs that file. Without `-c`, it runs `init.lua` from your config folder:
`$XDG_CONFIG_HOME/gauchito` if that variable is set, else `~/.config/gauchito` if it exists, else
your system's config folder.

Any argument `gau` doesn't recognize, and everything after `--`, goes to the config in the list
`gauchito.argv`. `gau -c config.lua notes.txt` gives `gauchito.argv[1] == 'notes.txt'`.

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

It shows a line of text, waits for a key, and quits.

- The file returns a function. `gau` runs it, and when the function returns, `gau` quits.
- `gauchito.frame()` gives a blank screen to draw on. `f:text(0, 0, ...)` writes at column 0, row 0.
  Nothing appears until `f:draw()`.
- `coroutine.yield({ 'input' })` pauses the function until a key arrives. A table yielded to `gau`
  is a **request**: `gau` does what it names and continues the function with the answer. Everything
  that waits, for a key, a file or a program, is a request. See
  [The runtime](../concepts/runtime.md).

The next four pages build `example.lua`, a minimal editor, one step at a time. Each step shows what
it adds, and the last one is the whole file.
