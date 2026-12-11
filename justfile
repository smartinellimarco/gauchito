[private]
default:
    @just --list --unsorted

# build gau: dev (debug) or release
build profile="dev":
    cargo build --profile {{profile}}

# run every test
test:
    cargo test

# clippy over the code and the tests
lint:
    cargo clippy --all-targets

# serve the docs and open them
docs:
    zola --root docs serve --open

# record the demo on the docs' front page again
demo:
    vhs docs/demos/tour.tape
