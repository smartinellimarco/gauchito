# gauchito

[![CI](https://github.com/smartinellimarco/gauchito/actions/workflows/ci.yml/badge.svg)](https://github.com/smartinellimarco/gauchito/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/smartinellimarco/gauchito)](https://github.com/smartinellimarco/gauchito/releases/latest)
[![License](https://img.shields.io/github/license/smartinellimarco/gauchito)](LICENSE)

A Lua API to build your own terminal editor. The binary is `gau`.

> [!WARNING]
> Work in progress. The Lua API changes without notice until 1.0.

## Install

With Homebrew, on macOS or Linux:

```
brew install smartinellimarco/tap/gauchito
```

From a checkout, with Rust:

```
cargo install --path gauchito-cli
```

## Usage

```
gau [-c init.lua] [--version] [-- ...]
```

`gau` runs `init.lua` in `$XDG_CONFIG_HOME/gauchito`, or `~/.config/gauchito`, unless `-c` names
another config.
Whatever the host doesn't take, and everything after `--`, reaches the config
as `gauchito.argv`.

`zola --root docs serve --open` serves the docs, from `docs/`.
