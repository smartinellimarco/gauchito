+++
title = "Formatting"
weight = 22
+++

Running a formatter over the buffer and taking in its output:

```lua,check
local function format()
    local v = buf.version
    local out, err = coroutine.yield({ 'run', 'stylua', '-', input = buf })
    if not out then message = err return end
    if out.code ~= 0 then message = out.stderr return end
    if buf.version == v then buf:replace(out.stdout) end
end
```

- `input = buf` sends the buffer's text to the program's stdin without copying it into Lua.
- `out` is `nil` when the program can't start, for example when it isn't installed. A program that
  ran and failed answers its `code` and `stderr`.
- [`buf:replace`](../../reference/buffers/#buf-replace) applies only the parts that changed, so cursors and marks on lines the formatter
  didn't touch stay where they were.
- If the text changed while the formatter ran, its output is for an older text, and taking it in
  would undo what was typed. The version check drops it.

Called from the main loop, `format()` blocks keys until the program exits. To keep typing while it
runs, start it as a background coroutine (see [Background work](@/concepts/background.md)); the
version check then matters even more.
