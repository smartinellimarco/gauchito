# gauchito

A Lua API to build your own terminal editor. The binary is `gau`.

> [!WARNING]
> Work in progress. The Lua API changes without notice until 1.0.

## Install

```
cargo install --path gauchito-cli
```

## Usage

```
gau [-c init.lua] [--version] [-- ...]
```

`gau` runs `~/.config/gauchito/init.lua` unless `-c` names another config.
Whatever the host doesn't take, and everything after `--`, reaches the config
as `gauchito.argv`.

`gau -c example.lua file` runs a minimal editor.

`mdbook serve --open` serves the docs, from `docs/`.
