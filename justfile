config := justfile_directory() / "configs"

build:
    cargo build --release

test:
    cargo test

perf:
    cargo test --release -p gauchito-core perf:: -- --ignored --nocapture

lint:
    cargo clippy --all-targets

helix *args: build
    target/release/gau -c {{config}}/helix.lua {{args}}

micro *args: build
    target/release/gau -c {{config}}/micro.lua {{args}}

[positional-arguments]
compare fixture *steps: build
    uv run -q {{config}}/compare/compare.py "$@"

docs:
    mdbook serve --open
