# GTK Look

GTK Look lets you choose and apply a desktop look on Fedora and Wayland.
Pick a widget theme, color preference, icon theme, cursor and size, fonts,
and text scaling. Preview your choices and click **Apply** to write the
supported preferences to GSettings and both GTK 3 and GTK 4 user settings files.

- **Details…** shows which keys and files Apply will update. **Discard**
  clears your selections. Use **Undo last apply** in the same session to
  restore the previous values. GTK Look preserves unrelated settings and CSS.
- **Look** keeps choices on the left and their previews on the right. The
  widget samples update when you choose a GTK 4 widget theme. The icon gallery
  and cursor artwork sit beside the settings they reflect. Hover over a cursor
  sample to see that pointer in use.
- **Fonts** puts interface, document, and monospace fonts beside
  their live samples, with text scaling above antialiasing, hinting, and
  subpixel settings.
- **GTK 3** and **GTK 4** in the **Look** preview open native widget, icon,
  cursor, and font samples in separate windows. Use **GTK 3** to preview themes
  that only supply GTK 3 styles. The GTK 3 preview and diagnostics use GTK 3
  introspection and PyGObject (`gtk3` and `python3-gobject` on Fedora).
- **Desktop controls** and **Profiles** have dedicated tabs. Loading a
  profile fills in your selections so you can preview them before applying.
- The menu’s **Diagnostics** screen compares the configured sources and portal
  preference. Compatibility tools there include per-app Flatpak overrides,
  XSettings and XCursor exports, and a cursor snippet in Niri sessions.

## GTK settings and compositor cursors

On Niri, Umbriel, and Hyprland, **Apply** writes GTK client preferences to
GSettings and the GTK settings files. Use **Diagnostics → Compare** to see
those values alongside the portal preference reported by your session. These
sources can disagree, and apps may use different sources.

The compositor controls the pointer over the desktop. Set that pointer in
your compositor's configuration.

| Compositor | Where to set the desktop pointer |
| --- | --- |
| Niri | In the `cursor` block. GTK Look can export a KDL snippet for manual review. |
| Umbriel 1.1 | In `[input.cursor]`, set `theme` and `size`. Umbriel can also publish XSettings to its Xwayland clients. [Umbriel configuration][umbriel-config] |
| Hyprland 0.57 | For Hyprcursor themes, set `HYPRCURSOR_THEME` and `HYPRCURSOR_SIZE`. For legacy Xcursor themes, set `XCURSOR_THEME` and `XCURSOR_SIZE`. [Hyprland cursor settings][hyprland-cursor] |

The XSettings and XCursor exports are for manual session setup. If your
session already provides an XSettings manager, use that manager to configure
X11 clients. **Read GTK 3 on X11** requires a working X11 display, such as
Xwayland, in addition to the GTK 3 diagnostic dependencies.

[umbriel-config]: https://github.com/noctalia-dev/umbriel/blob/v1.1.0/docs/user/configuration.md
[hyprland-cursor]: https://wiki.hypr.land/configuring/core/environment-variables/#mouse-cursor

## Install from Fedora COPR

On Fedora 45 or Rawhide, enable the shared repository and install GTK Look.

```sh
sudo dnf copr enable washkinazy/wayland-utils
sudo dnf install gtk-look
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

Launch GTK Look from your graphical session. Under **Diagnostics**, the GTK tabs read the `[Settings]`
section of `settings.ini` in GTK 3 and GTK 4's directories under
`${XDG_CONFIG_HOME:-$HOME/.config}`. The values in these files can differ from
what GTK uses in your desktop session. Use **Refresh** to take a fresh snapshot.

GTK Look writes the system color preference to GSettings. GTK 3 and older
GTK 4 versions use `gtk-application-prefer-dark-theme` as a theme variant
request. GTK 4.20 and newer also support the direct
`gtk-interface-color-scheme` setting. **Compare** shows the portal value
separately because apps may follow the portal.

## Local installation

`just install` builds the optimized release in Podman using the same caches as
the development recipes. It installs the binary to `~/.local/bin/gtk-look` and
the desktop entry and launcher icon under `${XDG_DATA_HOME:-$HOME/.local/share}`.
The icon uses the `icons/hicolor/512x512/apps` directory.

```sh
just install
```

Open **GTK Look** from the application launcher or run `gtk-look` with
`~/.local/bin` on your PATH. Launching it again brings the settings window
forward. Run `just uninstall` to remove the executable, desktop entry, and
launcher icon.


## Profiles and command line

Use **Profiles** to save your selections, import or export named profiles,
or load a saved look. The named library lives under
`${XDG_DATA_HOME:-$HOME/.local/share}/swatch/profiles`. Existing profiles
stay in that library. GTK Look uses the `.swatch` profile format, with a
versioned `[Profile]` section and `[Settings]` values.

```sh
gtk-look inspect --json
gtk-look save evening.swatch color-scheme gtk-theme cursor-size
gtk-look plan evening.swatch --json
gtk-look apply evening.swatch
gtk-look save --named "Evening" color-scheme gtk-theme cursor-size
gtk-look profiles --json
gtk-look plan --named "Evening"
gtk-look restore --named "Evening"
```

`plan` reports the changes a profile would make.
`gtk-look --help` lists all commands and `gtk-look inspect` lists the field IDs.

See [ROADMAP.md](ROADMAP.md) for the feature phases and acceptance checks.
