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

# record the demos of the docs again
demo:
    ls docs/demos/*.tape | xargs -n 1 vhs
    ls docs/demos/*.tape | xargs -I % sh -c "sed 's/Latte/Mocha/; s/^Output \\(.*\\)\\.gif/Output \\1-dark.gif/' % | vhs"
