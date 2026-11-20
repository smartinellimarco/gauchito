-- Per-language defaults, from Helix's languages.toml, keyed by file name or extension: the tab
-- width, the indent unit and the line comment token.

local M = {}

M.defaults = {
    lua = { tab_width = 2, indent = '  ', comment = '--' },
    rockspec = { tab_width = 2, indent = '  ', comment = '--' },
    rs = { tab_width = 4, indent = '    ', comment = '//' },
    zig = { tab_width = 4, indent = '    ', comment = '//' },
    go = { tab_width = 4, indent = '\t', comment = '//' },
    c = { tab_width = 2, indent = '  ', comment = '//' },
    h = { tab_width = 2, indent = '  ', comment = '//' },
    cc = { tab_width = 2, indent = '  ', comment = '//' },
    cpp = { tab_width = 2, indent = '  ', comment = '//' },
    hpp = { tab_width = 2, indent = '  ', comment = '//' },
    java = { tab_width = 2, indent = '  ', comment = '//' },
    js = { tab_width = 2, indent = '  ', comment = '//' },
    mjs = { tab_width = 2, indent = '  ', comment = '//' },
    cjs = { tab_width = 2, indent = '  ', comment = '//' },
    jsx = { tab_width = 2, indent = '  ', comment = '//' },
    ts = { tab_width = 2, indent = '  ', comment = '//' },
    mts = { tab_width = 2, indent = '  ', comment = '//' },
    tsx = { tab_width = 2, indent = '  ', comment = '//' },
    py = { tab_width = 4, indent = '    ', comment = '#' },
    rb = { tab_width = 2, indent = '  ', comment = '#' },
    sh = { tab_width = 2, indent = '  ', comment = '#' },
    bash = { tab_width = 2, indent = '  ', comment = '#' },
    zsh = { tab_width = 2, indent = '  ', comment = '#' },
    fish = { tab_width = 4, indent = '    ', comment = '#' },
    nix = { tab_width = 2, indent = '  ', comment = '#' },
    toml = { tab_width = 2, indent = '  ', comment = '#' },
    yml = { tab_width = 2, indent = '  ', comment = '#' },
    yaml = { tab_width = 2, indent = '  ', comment = '#' },
    json = { tab_width = 2, indent = '  ' },
    md = { tab_width = 2, indent = '  ' },
    html = { tab_width = 2, indent = '  ' },
    css = { tab_width = 2, indent = '  ' },
    sql = { tab_width = 4, indent = '    ', comment = '--' },
    mk = { tab_width = 4, indent = '\t', comment = '#' },
    just = { tab_width = 4, indent = '    ', comment = '#' },
    Makefile = { tab_width = 4, indent = '\t', comment = '#' },
    makefile = { tab_width = 4, indent = '\t', comment = '#' },
    justfile = { tab_width = 4, indent = '    ', comment = '#' },
    Justfile = { tab_width = 4, indent = '    ', comment = '#' },
    Dockerfile = { tab_width = 2, indent = '  ', comment = '#' },
    ['Cargo.lock'] = { tab_width = 2, indent = '  ', comment = '#' },
}

-- The defaults for `path`, by its name first and then its extension, or nil.
function M.of(path)
    local base = path and path:match('[^/]+$') or ''
    return M.defaults[base] or M.defaults[base:match('%.([^.]+)$') or '']
end

return M
