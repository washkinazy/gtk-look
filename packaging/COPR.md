# GTK Look on Fedora COPR

GTK Look builds for Fedora 45 and Rawhide in
[washkinazy/wayland-utils](https://copr.fedorainfracloud.org/coprs/washkinazy/wayland-utils/).

```sh
sudo dnf copr enable washkinazy/wayland-utils
sudo dnf install gtk-look
```

The Fedora package named `swatch` belongs to a separate log-monitoring tool.
Use `gtk-look` to install the appearance manager. The GTK Look RPM and
command can coexist with Fedora's `swatch`.

A new release tag from Release Please automatically submits the matching
sources and RPM spec to both COPR targets. The release workflow checks that the
tag, Cargo package, release manifest, and RPM spec agree on the version. The
archives and COPR both use the verified commit on `main`. COPR authentication
uses the repository’s `COPR_CONFIG` secret.

A documentation-only pull request gets the lightweight merge check. Its merge
skips release and COPR automation. The Fedora matrix checks app and packaging
changes. Version-only Release Please pull requests validate version files
before the tag is published.

To retry a COPR build, use **Actions → Build GTK Look in COPR → Run workflow**
with a GTK Look release tag (v0.7.4 or later).

The GitHub release includes separate Fedora 45 and Rawhide archives with the
binary, desktop entry, and icon. Each archive has a SHA-256 checksum. To
rebuild the archives for a published tag, run **Release GTK Look** on `main`
and set `assets_tag` to that tag. Leave the field empty to run Release Please.
