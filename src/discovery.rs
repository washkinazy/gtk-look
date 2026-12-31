use gtk::glib;
use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

const ICON_GROUP: &str = "Icon Theme";
const SOUND_GROUP: &str = "Sound Theme";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Theme,
    Icon,
    Cursor,
    Sound,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    /// Directory useful for identifying the entry or previewing it with GTK 4.
    pub path: PathBuf,
    pub gtk3: bool,
    pub gtk4: bool,
}

pub fn discover(kind: Kind) -> Vec<Entry> {
    let home = glib::home_dir();
    let user_data = glib::user_data_dir();
    let system_data = glib::system_data_dirs();
    let (directory, legacy) = match kind {
        Kind::Theme => ("themes", Some(".themes")),
        Kind::Icon | Kind::Cursor => ("icons", Some(".icons")),
        Kind::Sound => ("sounds", None),
    };
    let mut roots = vec![user_data.join(directory)];
    roots.extend(legacy.map(|directory| home.join(directory)));
    roots.extend(system_data.iter().map(|root| root.join(directory)));
    if matches!(kind, Kind::Icon | Kind::Cursor) {
        roots.extend(system_data.iter().map(|root| root.join("pixmaps")));
    }
    if kind == Kind::Cursor
        && let Some(path) = env::var_os("XCURSOR_PATH").filter(|path| !path.is_empty())
    {
        roots = env::split_paths(&path)
            .filter(|root| !root.as_os_str().is_empty())
            .map(|root| match root.strip_prefix("~") {
                Ok(rest) => home.join(rest),
                Err(_) => root,
            })
            .collect();
    }
    discover_from(kind, &roots, gtk::minor_version())
}

fn discover_from(kind: Kind, roots: &[PathBuf], gtk4_minor: u32) -> Vec<Entry> {
    let mut locations = BTreeMap::<String, Vec<PathBuf>>::new();
    let mut visited = HashSet::new();
    for root in roots.iter().filter(|root| visited.insert(*root)) {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(id) = entry.file_name().into_string() else {
                continue;
            };
            let path = entry.path();
            if !id.starts_with('.') && path.is_dir() {
                locations.entry(id).or_default().push(path);
            }
        }
    }

    let mut entries: Vec<Entry> = match kind {
        Kind::Theme => locations
            .into_iter()
            .filter_map(|(id, locations)| widget_theme(id, &locations, gtk4_minor))
            .collect(),
        Kind::Icon | Kind::Cursor => icon_or_cursor_themes(kind, &locations),
        Kind::Sound => locations
            .into_iter()
            .filter_map(|(id, locations)| sound_theme(id, &locations))
            .collect(),
    };
    entries.sort_by_cached_key(|entry| (entry.name.to_lowercase(), entry.id.clone()));
    entries
}

fn widget_theme(id: String, locations: &[PathBuf], gtk4_minor: u32) -> Option<Entry> {
    // GTK searches each toolkit independently, in root priority order.
    let gtk3 = locations.iter().find(|path| has_stylesheet(path, 3, 24));
    let gtk4 = locations
        .iter()
        .find(|path| has_stylesheet(path, 4, gtk4_minor));
    let path = gtk4.or(gtk3)?.clone();
    let name = read_index(&path)
        .and_then(|index| display_name(&index, "Desktop Entry"))
        .unwrap_or_else(|| id.clone());
    Some(Entry {
        id,
        name,
        path,
        gtk3: gtk3.is_some(),
        gtk4: gtk4.is_some(),
    })
}

fn sound_theme(id: String, locations: &[PathBuf]) -> Option<Entry> {
    // Metadata comes from the first matching index. A hidden user theme can
    // intentionally hide a system theme with the same ID.
    let (path, index) = locations.iter().find_map(|path| {
        let index = read_index(path)?;
        index.has_group(SOUND_GROUP).then_some((path, index))
    })?;
    if index.boolean(SOUND_GROUP, "Hidden").unwrap_or(false) {
        return None;
    }
    let name = display_name(&index, SOUND_GROUP).unwrap_or_else(|| id.clone());
    Some(Entry {
        id,
        name,
        path: path.clone(),
        gtk3: true,
        gtk4: true,
    })
}

fn has_stylesheet(theme: &Path, major: u32, minor: u32) -> bool {
    (0..=minor).step_by(2).any(|minor| {
        theme
            .join(format!("gtk-{major}.{minor}"))
            .join("gtk.css")
            .is_file()
    })
}

fn read_index(path: &Path) -> Option<glib::KeyFile> {
    let filename = path.join("index.theme");
    if !filename.is_file() {
        return None;
    }
    let key_file = glib::KeyFile::new();
    key_file
        .load_from_file(filename, glib::KeyFileFlags::KEEP_TRANSLATIONS)
        .ok()?;
    Some(key_file)
}

fn display_name(index: &glib::KeyFile, group: &str) -> Option<String> {
    index
        .locale_string(group, "Name", None)
        .ok()
        .filter(|name| !name.trim().is_empty())
        .map(Into::into)
}

struct IconOrCursorTheme {
    name: String,
    path: PathBuf,
    hidden: bool,
    has_assets: bool,
    inherits: Vec<String>,
}

fn icon_or_cursor_themes(kind: Kind, locations: &BTreeMap<String, Vec<PathBuf>>) -> Vec<Entry> {
    let candidates: BTreeMap<_, _> = locations
        .iter()
        .filter_map(|(id, paths)| Some((id.as_str(), describe_icon_or_cursor(id, kind, paths)?)))
        .collect();

    candidates
        .iter()
        .filter(|(id, theme)| {
            !theme.hidden && has_inherited_assets(id, &candidates, &mut HashSet::new())
        })
        .map(|(id, theme)| Entry {
            id: (*id).into(),
            name: theme.name.clone(),
            path: theme.path.clone(),
            gtk3: true,
            gtk4: true,
        })
        .collect()
}

fn describe_icon_or_cursor(id: &str, kind: Kind, paths: &[PathBuf]) -> Option<IconOrCursorTheme> {
    let indexed = paths.iter().find_map(|path| {
        let index = read_index(path)?;
        index.has_group(ICON_GROUP).then_some((path, index))
    });
    let name = indexed
        .as_ref()
        .and_then(|(_, index)| display_name(index, ICON_GROUP))
        .unwrap_or_else(|| id.into());
    let inherits = indexed
        .as_ref()
        .map(|(_, index)| index_list(index, "Inherits"))
        .unwrap_or_default();

    if kind == Kind::Cursor {
        let assets = paths.iter().find(|path| has_cursors(&path.join("cursors")));
        let path = assets.or_else(|| indexed.as_ref().map(|(path, _)| *path))?;
        return Some(IconOrCursorTheme {
            name,
            path: path.clone(),
            hidden: false,
            has_assets: assets.is_some(),
            inherits,
        });
    }

    let (path, index) = indexed?;
    let mut directories = index_list(&index, "Directories");
    directories.extend(index_list(&index, "ScaledDirectories"));
    if directories.is_empty()
        && !index.has_key(ICON_GROUP, "Directories").unwrap_or(false)
        && !index
            .has_key(ICON_GROUP, "ScaledDirectories")
            .unwrap_or(false)
    {
        return None;
    }
    let has_assets = directories.iter().any(|directory| {
        let directory = Path::new(directory);
        directory
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
            && paths.iter().any(|path| has_icons(&path.join(directory)))
    });

    Some(IconOrCursorTheme {
        name,
        path: path.clone(),
        hidden: index.boolean(ICON_GROUP, "Hidden").unwrap_or(false),
        has_assets,
        inherits,
    })
}

fn index_list(index: &glib::KeyFile, key: &str) -> Vec<String> {
    index
        .string(ICON_GROUP, key)
        .ok()
        .map(|value| {
            value
                .split([',', ';'])
                .map(str::trim)
                .filter(|entry| !entry.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn has_icons(directory: &Path) -> bool {
    fs::read_dir(directory).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let path = entry.path();
            matches!(
                path.extension().and_then(|extension| extension.to_str()),
                Some("png" | "svg" | "xpm")
            ) && path.is_file()
        })
    })
}

fn has_cursors(directory: &Path) -> bool {
    fs::read_dir(directory).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let path = entry.path();
            if !path.is_file() {
                return false;
            }
            let mut magic = [0; 4];
            File::open(path)
                .and_then(|mut file| file.read_exact(&mut magic))
                .is_ok()
                && &magic == b"Xcur"
        })
    })
}

fn has_inherited_assets<'a>(
    id: &'a str,
    themes: &'a BTreeMap<&str, IconOrCursorTheme>,
    visited: &mut HashSet<&'a str>,
) -> bool {
    if !visited.insert(id) {
        return false;
    }
    themes.get(id).is_some_and(|theme| {
        theme.has_assets
            || theme
                .inherits
                .iter()
                .any(|parent| has_inherited_assets(parent, themes, visited))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            loop {
                let path = env::temp_dir().join(format!(
                    "swatch-discovery-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("could not create discovery fixture: {error}"),
                }
            }
        }

        fn write(&self, path: &str, data: &[u8]) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }

        fn roots(&self) -> [PathBuf; 2] {
            [self.0.join("user"), self.0.join("system")]
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn widget_themes_support_each_gtk_generation_independently() {
        let fixture = Fixture::new();
        fixture.write("user/Shared/gtk-3.20/gtk.css", b"/* gtk 3 */");
        fixture.write("system/Shared/gtk-4.0/gtk.css", b"/* gtk 4 */");
        fixture.write("system/Just3/gtk-3.0/gtk.css", b"/* gtk 3 */");
        fixture.write("system/Just4/gtk-4.12/gtk.css", b"/* gtk 4 */");
        fixture.write("system/TooNew/gtk-4.14/gtk.css", b"/* gtk 4 */");
        fixture.write("system/Incomplete/gtk-4.0/settings.ini", b"[Settings]");
        fixture.write(
            "system/Shared/index.theme",
            b"[Desktop Entry]\nName=Shared style\n",
        );

        let themes = discover_from(Kind::Theme, &fixture.roots(), 12);
        let shared = themes.iter().find(|entry| entry.id == "Shared").unwrap();
        assert_eq!(shared.name, "Shared style");
        assert_eq!(shared.path, fixture.0.join("system/Shared"));
        assert!(shared.gtk3 && shared.gtk4);
        let gtk3 = themes.iter().find(|entry| entry.id == "Just3").unwrap();
        assert!(gtk3.gtk3 && !gtk3.gtk4);
        let gtk4 = themes.iter().find(|entry| entry.id == "Just4").unwrap();
        assert!(!gtk4.gtk3 && gtk4.gtk4);
        assert_eq!(themes.len(), 3);
    }

    #[test]
    fn symlinked_themes_follow_root_precedence_and_skip_broken_links() {
        let fixture = Fixture::new();
        fixture.write("elsewhere/gtk-4.0/gtk.css", b"/* symlink target */");
        fixture.write("system/Linked/gtk-4.0/gtk.css", b"/* lower priority */");
        fs::create_dir(fixture.0.join("user")).unwrap();
        symlink(fixture.0.join("elsewhere"), fixture.0.join("user/Linked")).unwrap();
        symlink(fixture.0.join("not-here"), fixture.0.join("user/Broken")).unwrap();

        let themes = discover_from(Kind::Theme, &fixture.roots(), 0);
        assert_eq!(themes.len(), 1);
        assert_eq!(themes[0].id, "Linked");
        assert_eq!(themes[0].path, fixture.0.join("user/Linked"));
    }

    #[test]
    fn icon_themes_use_first_index_and_look_for_assets_across_roots() {
        let fixture = Fixture::new();
        fixture.write(
            "user/Split/index.theme",
            b"[Icon Theme]\nName=User naming\nDirectories=scalable/apps\n",
        );
        fixture.write(
            "system/Split/index.theme",
            b"[Icon Theme]\nName=System naming\nDirectories=scalable/apps\n",
        );
        fixture.write("system/Split/scalable/apps/app.svg", b"<svg/>");
        fixture.write(
            "user/Hidden/index.theme",
            b"[Icon Theme]\nHidden=true\nDirectories=scalable/apps\n",
        );
        fixture.write(
            "system/Hidden/index.theme",
            b"[Icon Theme]\nName=Lower-priority visible copy\nDirectories=scalable/apps\n",
        );
        fixture.write("system/Hidden/scalable/apps/app.svg", b"<svg/>");
        fixture.write(
            "system/Empty/index.theme",
            b"[Icon Theme]\nDirectories=scalable/apps\n",
        );
        fixture.write("system/Empty/scalable/apps/README", b"No icons installed");
        fixture.write(
            "system/Child/index.theme",
            b"[Icon Theme]\nDirectories=\nInherits=Hidden;Split\n",
        );

        let icons = discover_from(Kind::Icon, &fixture.roots(), 0);
        assert_eq!(
            icons
                .iter()
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>(),
            ["Child", "Split"]
        );
        assert_eq!(icons[1].name, "User naming");
        assert_eq!(icons[1].path, fixture.0.join("user/Split"));
    }

    #[test]
    fn sound_themes_prefer_user_metadata_and_omit_hidden_or_unindexed_entries() {
        let fixture = Fixture::new();
        fixture.write(
            "user/bell/index.theme",
            b"[Sound Theme]\nName=Quiet bells\n",
        );
        fixture.write(
            "system/bell/index.theme",
            b"[Sound Theme]\nName=System bells\n",
        );
        fixture.write("user/hidden/index.theme", b"[Sound Theme]\nHidden=true\n");
        fixture.write(
            "system/hidden/index.theme",
            b"[Sound Theme]\nName=Hidden by user\n",
        );
        fixture.write("system/missing-index/README", b"No theme metadata");
        fixture.write("user/other/index.theme", b"[Icon Theme]\nName=Icon theme\n");
        fixture.write(
            "system/freedesktop/index.theme",
            b"[Sound Theme]\nName=Default\nDirectories=stereo\n",
        );

        let themes = discover_from(Kind::Sound, &fixture.roots(), 0);
        assert_eq!(
            themes
                .iter()
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>(),
            ["freedesktop", "bell"]
        );
        assert_eq!(themes[1].name, "Quiet bells");
        assert_eq!(themes[1].path, fixture.0.join("user/bell"));
    }

    #[test]
    fn cursor_themes_support_parent_aliases_and_skip_invalid_or_cyclic_entries() {
        let fixture = Fixture::new();
        fixture.write("system/Base/cursors/left_ptr", b"Xcur\x00\x00\x00\x00");
        fixture.write("user/default/index.theme", b"[Icon Theme]\nInherits=Base\n");
        fixture.write("user/Incomplete/cursors/left_ptr", b"Not an Xcursor");
        fixture.write("user/Loop/index.theme", b"[Icon Theme]\nInherits=Loop2\n");
        fixture.write("system/Loop2/index.theme", b"[Icon Theme]\nInherits=Loop\n");
        fixture.write(
            "user/Adwaita/index.theme",
            b"[Icon Theme]\nName=Named cursor\nInherits=Base\n",
        );

        let cursors = discover_from(Kind::Cursor, &fixture.roots(), 0);
        assert_eq!(
            cursors
                .iter()
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>(),
            ["Base", "default", "Adwaita"]
        );
        assert!(cursors.iter().all(|entry| entry.gtk3 && entry.gtk4));
    }
}
