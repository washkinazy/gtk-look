set positional-arguments

build:
    cargo build --release --locked --target-dir target

install: build
    install -Dm755 target/release/swatch "$HOME/.local/bin/swatch"
    install -Dm644 swatch.desktop "${XDG_DATA_HOME:-$HOME/.local/share}/applications/swatch.desktop"

uninstall:
    rm -f -- "$HOME/.local/bin/swatch" "${XDG_DATA_HOME:-$HOME/.local/share}/applications/swatch.desktop"

check: (_cargo "check" "--all-targets" "--locked")

test: (_cargo "test" "--locked")

run: (_cargo "build" "--locked")
    ./target/podman/build/debug/swatch

[private]
_cargo *args:
    #!/usr/bin/env bash
    set -euo pipefail
    cache_dir="$PWD/target/podman"
    mkdir -p "$cache_dir/cargo" "$cache_dir/build"
    image=$(podman build --layers --quiet --tag localhost/swatch-dev:fedora45 .)
    exec podman run --rm --userns=keep-id \
        --volume "$PWD:/workspace:ro,z" \
        --volume "$cache_dir/cargo:/cargo:rw,z" \
        --volume "$cache_dir/build:/build:rw,z" \
        --workdir /workspace \
        --env CARGO_HOME=/cargo \
        --env CARGO_TARGET_DIR=/build \
        "$image" cargo "$@"
