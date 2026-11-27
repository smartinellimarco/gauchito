build:
    cargo build --release

test:
    cargo test

lint:
    cargo clippy --all-targets

docs:
    mdbook serve --open
