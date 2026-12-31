# Swatch

Swatch is a desktop appearance viewer written in Rust and GTK 4. Version 0.1.0
shows three read-only views:

- **GSettings** shows the shared desktop appearance preferences.
- **GTK 3** shows the user GTK 3 `settings.ini` file.
- **GTK 4** shows the user GTK 4 `settings.ini` file and the effective GTK 4
  settings in Swatch.

## Local development with Podman

Install Just and Podman on the host. The Fedora image in the `Containerfile`
supplies Rust, the linker, pkg-config, and the GTK 4 development libraries.

```sh
just check
just test
just run
```

The recipes share the Cargo downloads and compilation outputs under
`target/podman/`. The first invocation builds the dev image and fetches
locked Cargo dependencies. Later invocations reuse the image layers and
the Cargo caches. `just run` builds in the container and starts the resulting
binary on the host, where it uses the host's GTK runtime and desktop settings.

Launch Swatch from your graphical session. The GTK tabs read the `[Settings]`
section of `settings.ini` in GTK 3 and GTK 4's directories under
`${XDG_CONFIG_HOME:-$HOME/.config}`. The values in these files can differ from
what GTK uses in your desktop session. Reopen Swatch to take a fresh snapshot.

## Local installation

`just install` builds the optimized release in Podman using the same caches as
the development recipes. It installs the binary to `~/.local/bin/swatch` and
the desktop entry to
`${XDG_DATA_HOME:-$HOME/.local/share}/applications/swatch.desktop`.

```sh
just install
```

Open **Swatch** from the application launcher or run `swatch` with
`~/.local/bin` on your PATH. Run `just uninstall` to remove the executable
and launcher.
