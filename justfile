[private]
default:
    @just --list --unsorted

# build gau, optimized
build:
    cargo build --release

# run every test
test:
    cargo test

# clippy over the code and the tests
lint:
    cargo clippy --all-targets

# serve the book and open it
docs:
    mdbook serve --open
