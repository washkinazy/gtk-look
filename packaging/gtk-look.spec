%global debug_package %{nil}

Name:           gtk-look
# x-release-please-start-version
Version:        0.7.5
# x-release-please-end
Release:        1%{?dist}
Summary:        Desktop appearance picker for GTK
License:        MIT
URL:            https://github.com/washkinazy/gtk-look
Source0:        %{url}/archive/refs/tags/v%{version}.tar.gz#/%{name}-%{version}.tar.gz

BuildRequires:  cargo
BuildRequires:  rust >= 1.89
BuildRequires:  gcc
BuildRequires:  desktop-file-utils
BuildRequires:  glib2
BuildRequires:  pkgconf-pkg-config
BuildRequires:  pkgconfig(gtk4) >= 4.10
Requires:       gsettings-desktop-schemas
Recommends:     gtk3
Recommends:     python3-gobject

%description
GTK Look selects and previews GTK themes, icons, cursors, fonts, and color
preferences. It applies the selected look to GSettings and the GTK 3 and GTK 4
user settings files where supported.

%prep
%autosetup

%build
cargo fetch --locked
cargo build --release --locked --offline

%install
install -Dm755 "${CARGO_TARGET_DIR:-target}/release/gtk-look" %{buildroot}%{_bindir}/gtk-look
install -Dm644 io.github.washkinazy.GtkLook.desktop %{buildroot}%{_datadir}/applications/io.github.washkinazy.GtkLook.desktop
install -Dm644 assets/gtk-look.png %{buildroot}%{_datadir}/icons/hicolor/512x512/apps/gtk-look.png

%check
cargo test --release --locked --offline
desktop-file-validate %{buildroot}%{_datadir}/applications/io.github.washkinazy.GtkLook.desktop

%files
%license LICENSE
%doc README.md CHANGELOG.md
%{_bindir}/gtk-look
%{_datadir}/applications/io.github.washkinazy.GtkLook.desktop
%{_datadir}/icons/hicolor/512x512/apps/gtk-look.png

%changelog
* Thu Dec 31 2026 Washkinazy <noreply@github.com> - 0.6.0-1
- Initial RPM packaging.
