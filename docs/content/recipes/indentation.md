+++
title = "Indentation options"
weight = 18
+++

What a tab inserts, what enter inserts and how wide a tab is can come from the config's defaults,
the file's language, what the text already does, and the project's `.editorconfig`. This function
applies them in layers, each one overriding the one before:

```lua,check
-- Helix's languages.toml, which gau carries
local LANGUAGES = gauchito.languages().language

-- A file type is an extension, a whole file name, or { glob = ... }
local function language_of(path)
    local name = path:match('[^/]+$')
    local extension = name:match('%.([^.]+)$')
    for _, language in ipairs(LANGUAGES) do
        for _, kind in ipairs(language['file-types'] or {}) do
            if type(kind) == 'table' and gauchito.glob(kind.glob, path) then return language end
            if kind == extension or kind == name then return language end
        end
    end
end

local NEWLINES = { lf = '\n', crlf = '\r\n', cr = '\r' }

local function options(path)
    -- the config's defaults
    local opts = { indent = '\t', tab_width = 8, newline = '\n' }

    -- the file's language
    local lang = path and language_of(path)
    if lang and lang.indent then opts.indent, opts.tab_width = lang.indent.unit, lang.indent['tab-width'] end

    -- what the file already does
    local guess = buf:indent()
    if guess then opts.indent = guess.style == 'tabs' and '\t' or string.rep(' ', guess.size) end
    opts.newline = NEWLINES[buf:line_ending()] or opts.newline

    -- the project's .editorconfig, last, so it wins
    local ec = path and coroutine.yield({ 'editorconfig', path }) or {}
    if ec.indent_style == 'tab' then opts.indent = '\t' end
    if ec.indent_style == 'space' then
        opts.indent = string.rep(' ', tonumber(ec.indent_size) or 4)
    end
    if ec.tab_width then opts.tab_width = tonumber(ec.tab_width) end
    opts.newline = NEWLINES[ec.end_of_line] or opts.newline

    return opts
end
```

Tab inserts `opts.indent`, enter inserts `opts.newline`, and `opts.tab_width` is the `tw` passed to
the column calls and to [`f:line`](../../reference/drawing/#f-line).

This is Helix's order. Another editor may let the file win over `.editorconfig`.
