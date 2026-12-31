# Swatch

Swatch is a desktop appearance viewer written in Rust and GTK 4. Version 0.1.0
shows a snapshot of the desktop preferences stored in GSettings and the values
GTK 4 reports for Swatch itself. The window is read-only.

## Build and try it

On Fedora, install a Rust toolchain (1.89 or newer), a C linker, pkg-config,
Just, and `gtk4-devel`. Install `gsettings-desktop-schemas` if the GNOME interface
schema is missing.

```sh
cargo run --locked
```

Launch Swatch from your graphical session. Check the color preference, widget
theme, icon theme, cursor theme and size, and interface font. The two sections
can differ depending on how GTK gets its settings for the current session.
Reopen Swatch to take a fresh snapshot.

## Local installation

```sh
just install
```

Open **Swatch** from the application launcher or run `swatch` with
`~/.local/bin` on your PATH. Run `just uninstall` to remove the executable
and launcher.
