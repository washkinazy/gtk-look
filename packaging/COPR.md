# Swatch on Fedora COPR

Swatch builds for Fedora 45 and Rawhide in
[washkinazy/wayland-utils](https://copr.fedorainfracloud.org/coprs/washkinazy/wayland-utils/).

```sh
sudo dnf copr enable washkinazy/wayland-utils
sudo dnf install swatch
```

A new release tag from Release Please automatically submits the matching
sources and RPM spec to both COPR targets. The tag, Cargo package, release
manifest, and RPM spec must agree on the version. The workflow authenticates
with the repository’s `COPR_CONFIG` secret.

A documentation-only pull request gets the lightweight merge check. Its merge
skips release and COPR automation. The Fedora matrix checks app and packaging
changes. Version-only Release Please pull requests validate version files
before the tag is published.

To retry a published version, use **Actions → Build Swatch in COPR → Run
workflow** with its release tag. The job prints the COPR build URL after the
submission is accepted.
