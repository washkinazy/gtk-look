# Swatch

Swatch is a desktop appearance editor written in Rust and GTK 4 for Fedora
and Wayland. It shows the shared preferences, the user GTK 3 and GTK 4
`settings.ini` files, and the GTK 4 values Swatch receives.

Stage changes in **Appearance** and review the destination list before
applying. Swatch writes matching settings to GSettings and both GTK files,
preserves unrelated keys and CSS, and offers **Undo last apply** during the
session. Use **Stage sync** to copy an existing preference to its corresponding
GTK files or **Stage resets** to clear selected overrides.

- Use **Compare** to see GSettings, both toolkit files, and GTK 4’s current
  values side by side. It flags disagreements and includes the portal’s color
  preference. **Refresh** rereads the stored settings without dropping staged
  changes in **Appearance**.
- Adjust color preference, widget and icon themes, cursors, and fonts.
- Open a separate GTK 4 window to preview a selected theme and cursor.
- Expand **Typography**, **Desktop controls**, or **Sounds** for additional
  settings. Sound previews use `canberra-gtk-play` when installed.
- Use **Compatibility** to inspect session and portal settings, work with
  per-app Flatpak theme overrides, and produce opt-in GTK 2, XSettings, and
  XCursor export files. The export pane shows how to use each file.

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
binary on the host, where it uses the host's GTK 4.10 or newer runtime and desktop settings.

Launch Swatch from your graphical session. The GTK tabs read the `[Settings]`
section of `settings.ini` in GTK 3 and GTK 4's directories under
`${XDG_CONFIG_HOME:-$HOME/.config}`. The values in these files can differ from
what GTK uses in your desktop session. Use **Discard and reload** to take a fresh snapshot.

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


## Profiles and command line

Use **Profiles and reset** to save the current appearance or load a profile
into pending changes. Profile files are readable INI with a versioned
`[Profile]` section, `[Settings]` values and optional `[Reset]` entries.
Save to a new path to keep the previous profile.

```sh
swatch inspect --json
swatch save evening.swatch color-scheme gtk-theme cursor-size
swatch plan evening.swatch --json
swatch apply evening.swatch
swatch reset color-scheme
swatch reset color-scheme --apply
```

`plan` and `reset` without `--apply` report changes without writing them.
`swatch --help` lists all commands and `swatch inspect` lists the field IDs.

See [ROADMAP.md](ROADMAP.md) for the feature phases and acceptance checks.
