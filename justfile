set positional-arguments

build:
    cargo build --release --locked --target-dir target

install: build
    install -Dm755 target/release/swatch "$HOME/.local/bin/swatch"
    install -Dm644 swatch.desktop "${XDG_DATA_HOME:-$HOME/.local/share}/applications/swatch.desktop"

uninstall:
    rm -f -- "$HOME/.local/bin/swatch" "${XDG_DATA_HOME:-$HOME/.local/share}/applications/swatch.desktop"
