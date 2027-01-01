# Swatch

Swatch lets you choose and apply a desktop look on Fedora and Wayland.
Pick a widget theme, color preference, icon theme, cursor and size, fonts,
and text scaling. Preview your choices and click **Apply** to write the
supported preferences to GSettings and both GTK 3 and GTK 4 user settings files.

- **Details…** shows the exact keys and files for the staged look. Use **Undo
  last apply** in the same session to restore the previous values. Swatch
  preserves unrelated settings and CSS.
- **Look** keeps choices on the left and their previews on the right. The
  widget samples, icon gallery, and cursor artwork sit beside the settings
  they reflect. Hover over a cursor sample to see that pointer in use.
  Sample inputs leave staged settings alone.
- **Font rendering** puts interface, document, and monospace fonts beside
  their live samples, with text scaling above antialiasing, hinting, and
  subpixel settings.
- **GTK 3** and **GTK 4** in the **Look** preview open native widget, icon,
  cursor, and font samples in separate windows. The GTK 3 preview and diagnostics use GTK 3
  introspection and PyGObject (`gtk3` and `python3-gobject` on Fedora).
- **Font rendering**, **Desktop controls**, and **Profiles and reset** are
  separate tabs. Stage sync and reset choices in **Profiles and reset**.
  Apply, Details, and Undo cover staged changes from every tab. Older
  profiles load supported settings and report retired sound settings
  they skipped.
- The menu’s **Diagnostics** screen compares the configured sources and portal
  preference. Compatibility tools there include per-app Flatpak overrides,
  XSettings and XCursor exports, and a Niri cursor snippet.

## Install from Fedora COPR

On Fedora 45 or Rawhide, enable the shared repository and install Swatch.

```sh
sudo dnf copr enable washkinazy/wayland-utils
sudo dnf install swatch
```

See [COPR publishing](packaging/COPR.md) for release and retry details.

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

Launch Swatch from your graphical session. Under **Diagnostics**, the GTK tabs read the `[Settings]`
section of `settings.ini` in GTK 3 and GTK 4's directories under
`${XDG_CONFIG_HOME:-$HOME/.config}`. The values in these files can differ from
what GTK uses in your desktop session. Use **Refresh** to take a fresh snapshot.

Swatch writes the system color preference to GSettings. GTK 3 and older
GTK 4 versions use `gtk-application-prefer-dark-theme` as a theme variant
request. GTK 4.20 and newer also support the direct
`gtk-interface-color-scheme` setting. **Compare** shows the portal value
separately because apps may follow the portal.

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

Use **Profiles and reset** to save the current appearance, import and
export named profiles, or load a profile into pending changes. The named
library lives under `${XDG_DATA_HOME:-$HOME/.local/share}/swatch/profiles`. Profile files are readable INI with a versioned
`[Profile]` section, `[Settings]` values and optional `[Reset]` entries.
Save to a new path to keep the previous profile.

```sh
swatch inspect --json
swatch save evening.swatch color-scheme gtk-theme cursor-size
swatch plan evening.swatch --json
swatch apply evening.swatch
swatch save --named "Evening" color-scheme gtk-theme cursor-size
swatch profiles --json
swatch plan --named "Evening"
swatch restore --named "Evening"
swatch reset color-scheme
swatch reset color-scheme --apply
```

`plan` and `reset` without `--apply` report changes without writing them.
`swatch --help` lists all commands and `swatch inspect` lists the field IDs.

See [ROADMAP.md](ROADMAP.md) for the feature phases and acceptance checks.
