# Indentation options

What a tab inserts, what enter inserts and how wide a tab is can come from the config's defaults,
the file's language, what the text already does, and the project's `.editorconfig`. This function
applies them in layers, each one overriding the one before:

```lua
-- per language, by extension
local languages = {
    lua = { indent = '    ', tab_width = 4 },
    go = { indent = '\t', tab_width = 4 },
}

local function options(path)
    -- the config's defaults
    local opts = { indent = '\t', tab_width = 8, newline = '\n' }

    -- the file's language
    local lang = path and languages[path:match('%.(%w+)$')]
    if lang then opts.indent, opts.tab_width = lang.indent, lang.tab_width end

    -- what the file already does
    local guess = buf:indent()
    if guess then opts.indent = guess.style == 'tabs' and '\t' or string.rep(' ', guess.size) end
    if buf:line_ending() == 'crlf' then opts.newline = '\r\n' end

    -- the project's .editorconfig, last, so it wins
    local ec = path and coroutine.yield({ 'editorconfig', path }) or {}
    if ec.indent_style == 'tab' then opts.indent = '\t' end
    if ec.indent_style == 'space' then
        opts.indent = string.rep(' ', tonumber(ec.indent_size) or 4)
    end
    if ec.tab_width then opts.tab_width = tonumber(ec.tab_width) end
    if ec.end_of_line == 'crlf' then opts.newline = '\r\n' end
    if ec.end_of_line == 'lf' then opts.newline = '\n' end

    return opts
end
```

Tab inserts `opts.indent`, enter inserts `opts.newline`, and `opts.tab_width` is the `tw` passed to
the column calls and to `f:line`.

This is Helix's order. Another editor may let the file win over `.editorconfig`.
