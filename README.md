# Swatch

Swatch is a desktop appearance viewer written in Rust and GTK 4. Version 0.1.0
shows three read-only views:

- **GSettings** shows the shared desktop appearance preferences.
- **GTK 3** shows the user GTK 3 `settings.ini` file.
- **GTK 4** shows the user GTK 4 `settings.ini` file and the effective GTK 4
  settings in Swatch.

## Build and try it

On Fedora, install a Rust toolchain (1.89 or newer), a C linker, pkg-config,
Just, and `gtk4-devel`. Install `gsettings-desktop-schemas` if the GNOME interface
schema is missing.

```sh
cargo run --locked
```

Launch Swatch from your graphical session. The GTK tabs read the `[Settings]`
section of `settings.ini` in GTK 3 and GTK 4's directories under
`${XDG_CONFIG_HOME:-$HOME/.config}`. The values in these files can differ from
what GTK uses in your desktop session. Reopen Swatch to take a fresh snapshot.

## Local installation

```sh
just install
```

Open **Swatch** from the application launcher or run `swatch` with
`~/.local/bin` on your PATH. Run `just uninstall` to remove the executable
and launcher.
