use gtk::glib;
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::ops::Range;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const GROUP: &str = "Settings";
const INI_LIMIT: usize = 1024 * 1024;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct IniSnapshot {
    path: PathBuf,
    file: Option<ExistingFile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ExistingFile {
    identity: Identity,
    bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Identity {
    device: u64,
    inode: u64,
    mode: u32,
    uid: u32,
    gid: u32,
    changed: (i64, i64),
    modified: (i64, i64),
}

impl Identity {
    fn from(metadata: &fs::Metadata) -> Self {
        Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            mode: metadata.mode(),
            uid: metadata.uid(),
            gid: metadata.gid(),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
        }
    }

    fn same_inode(&self, other: &Self) -> bool {
        self.device == other.device && self.inode == other.inode
    }
}

impl IniSnapshot {
    pub fn read(path: &Path) -> Result<Self, String> {
        if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
            return Err(at(
                path,
                "expected an absolute config path without parent traversal",
            ));
        }
        check_directories(path, false)?;
        let file = match fs::symlink_metadata(path) {
            Ok(metadata) => {
                if !metadata.is_file() || metadata.nlink() != 1 {
                    return Err(at(
                        path,
                        "expected a regular file with no symlinks or hard links",
                    ));
                }

                let expected = Identity::from(&metadata);
                let file = open_read(path, libc::O_NOFOLLOW).map_err(|error| at(path, error))?;
                if Identity::from(&file.metadata().map_err(|error| at(path, error))?) != expected {
                    return Err(at(path, "file changed while opening it"));
                }
                let bytes = read_bounded(&file).map_err(|error| at(path, error))?;
                if Identity::from(&fs::symlink_metadata(path).map_err(|error| at(path, error))?)
                    != expected
                    || Identity::from(&file.metadata().map_err(|error| at(path, error))?)
                        != expected
                {
                    return Err(at(path, "file changed while reading it"));
                }
                validate(&bytes).map_err(|error| at(path, error))?;
                Some(ExistingFile {
                    identity: expected,
                    bytes,
                })
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(at(path, error)),
        };
        Ok(Self {
            path: path.to_owned(),
            file,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn bytes(&self) -> Option<&[u8]> {
        self.file.as_ref().map(|file| file.bytes.as_slice())
    }

    pub fn value(&self, key: &str) -> Option<&str> {
        let contents = self.text();
        let parsed = inspect(contents, GROUP);
        parsed
            .entries
            .into_iter()
            .rev()
            .find(|entry| entry.key == key)
            .map(|entry| &contents[entry.value])
    }

    pub fn changes(&self, edits: &[(&str, Option<&str>)]) -> Result<Option<Vec<u8>>, String> {
        edit_group(self.text(), GROUP, edits, &self.path)
            .map(|contents| contents.map(String::into_bytes))
    }

    pub fn changes_in_groups(
        &self,
        edits: &[(&str, &str, Option<&str>)],
    ) -> Result<Option<Vec<u8>>, String> {
        let mut by_group = BTreeMap::<_, Vec<_>>::new();
        for &(group, key, desired) in edits {
            if group.is_empty()
                || !group
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            {
                return Err(at(&self.path, format!("invalid settings group: {group:?}")));
            }
            by_group.entry(group).or_default().push((key, desired));
        }

        let mut modified: Option<String> = None;
        for (group, edits) in by_group {
            let contents = modified.as_deref().unwrap_or_else(|| self.text());
            if let Some(edit) = edit_group(contents, group, &edits, &self.path)? {
                modified = Some(edit);
            }
        }
        Ok(modified.map(String::into_bytes))
    }

    /// Return the new snapshot after changing this exact on-disk state.
    /// Pass `None` to restore an absent file.
    pub fn apply(&self, desired: Option<&[u8]>) -> Result<Self, String> {
        self.check_current()?;
        if self.bytes() == desired {
            return Ok(self.clone());
        }
        if let Some(existing) = &self.file
            && existing.identity.mode & 0o200 == 0
        {
            return Err(at(&self.path, "the file is read-only"));
        }

        if let Some(bytes) = desired {
            validate(bytes).map_err(|error| at(&self.path, error))?;
            check_directories(&self.path, true)?;
            let (temp, mut staged) = TempFile::create(&self.path)?;
            if let Some(existing) = &self.file {
                let metadata = staged.metadata().map_err(|error| at(&self.path, error))?;
                if metadata.uid() != existing.identity.uid
                    || metadata.gid() != existing.identity.gid
                {
                    return Err(at(&self.path, "cannot preserve the file's owner or group"));
                }
                staged
                    .set_permissions(fs::Permissions::from_mode(existing.identity.mode & 0o7777))
                    .map_err(|error| at(&self.path, error))?;
            }
            staged
                .write_all(bytes)
                .map_err(|error| at(&self.path, error))?;
            staged.sync_all().map_err(|error| at(&self.path, error))?;
            let staged_id =
                Identity::from(&staged.metadata().map_err(|error| at(&self.path, error))?);
            self.check_current()?;

            if self.file.is_some() {
                fs::rename(&temp.0, &self.path).map_err(|error| at(&self.path, error))?;
            } else {
                // Install a new file without replacing a file created after our last check.
                fs::hard_link(&temp.0, &self.path).map_err(|error| at(&self.path, error))?;
            }
            drop(temp);

            let current = Self::read(&self.path)?;
            if !current
                .file
                .as_ref()
                .is_some_and(|file| staged_id.same_inode(&file.identity) && file.bytes == bytes)
            {
                return Err(at(&self.path, "file changed immediately after writing it"));
            }
            Ok(current)
        } else {
            fs::remove_file(&self.path).map_err(|error| at(&self.path, error))?;
            let current = Self::read(&self.path)?;
            if current.file.is_some() {
                return Err(at(
                    &self.path,
                    "file was recreated immediately after removal",
                ));
            }
            Ok(current)
        }
    }

    fn text(&self) -> &str {
        std::str::from_utf8(self.bytes().unwrap_or_default()).expect("validated INI text")
    }

    fn check_current(&self) -> Result<(), String> {
        if Self::read(&self.path)?.file != self.file {
            return Err(at(&self.path, "the file changed since it was read"));
        }
        Ok(())
    }
}

fn edit_group(
    contents: &str,
    group: &str,
    edits: &[(&str, Option<&str>)],
    path: &Path,
) -> Result<Option<String>, String> {
    let parsed = inspect(contents, group);
    let mut replacements = Vec::new();
    let mut new_keys = Vec::new();

    for (index, &(key, desired)) in edits.iter().enumerate() {
        if key.is_empty()
            || !key
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            || edits[..index].iter().any(|(previous, _)| *previous == key)
        {
            return Err(at(
                path,
                format!("invalid or repeated settings key: {key:?}"),
            ));
        }
        let occurrences: Vec<_> = parsed
            .entries
            .iter()
            .filter(|entry| entry.key == key)
            .collect();
        if let Some(value) = desired {
            if value.contains(['\n', '\r', '\0']) || value.trim_ascii_start() != value {
                return Err(at(path, format!("invalid one-line value for {key}")));
            }
            if let Some(last) = occurrences.last() {
                if contents[last.value.clone()] != *value {
                    replacements.push((last.value.clone(), value.to_owned()));
                }
            } else {
                new_keys.push((key, value));
            }
        } else {
            replacements.extend(
                occurrences
                    .into_iter()
                    .map(|entry| (entry.line.clone(), String::new())),
            );
        }
    }

    if !new_keys.is_empty() {
        let offset = parsed.insertion.unwrap_or(contents.len());
        let before = &contents[..offset];
        let ending = match before.rfind('\n') {
            Some(index) if before[..index].ends_with('\r') => "\r\n",
            _ => "\n",
        };
        let mut added = String::new();
        if !before.is_empty() && !before.ends_with('\n') {
            added.push_str(ending);
        }
        if parsed.insertion.is_none() {
            added.push('[');
            added.push_str(group);
            added.push(']');
            added.push_str(ending);
        }
        for (key, value) in new_keys {
            added.push_str(key);
            added.push('=');
            added.push_str(value);
            added.push_str(ending);
        }
        replacements.push((offset..offset, added));
    }

    if replacements.is_empty() {
        return Ok(None);
    }
    replacements.sort_by_key(|(range, _)| range.start);
    let mut result = String::with_capacity(contents.len());
    let mut offset = 0;
    for (range, replacement) in replacements {
        result.push_str(&contents[offset..range.start]);
        result.push_str(&replacement);
        offset = range.end;
    }
    result.push_str(&contents[offset..]);
    Ok(Some(result))
}

struct Entry<'a> {
    key: &'a str,
    line: Range<usize>,
    value: Range<usize>,
}

struct Parsed<'a> {
    entries: Vec<Entry<'a>>,
    insertion: Option<usize>,
}

/// Inspect a key file without using the editor's stricter link policy.
pub(crate) fn read_key_file(
    path: &Path,
    flags: glib::KeyFileFlags,
) -> Result<Option<glib::KeyFile>, String> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => return Err(at(path, "expected a regular file")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(at(path, error)),
    }
    let file = match open_read(path, 0) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(at(path, error)),
    };
    let bytes = read_bounded(&file).map_err(|error| at(path, error))?;
    parse_key_file(&bytes, flags)
        .map(Some)
        .map_err(|error| at(path, error))
}

fn open_read(path: &Path, flags: i32) -> io::Result<File> {
    // A regular file checked by path may become a FIFO before open.
    OpenOptions::new()
        .read(true)
        .custom_flags(flags | libc::O_NONBLOCK)
        .open(path)
}

fn read_bounded(file: &File) -> Result<Vec<u8>, String> {
    let metadata = file.metadata().map_err(|error| error.to_string())?;
    if !metadata.is_file() {
        return Err("expected a regular file".into());
    }
    if metadata.len() > INI_LIMIT as u64 {
        return Err("settings file exceeds 1 MiB".into());
    }
    let mut bytes = Vec::new();
    file.take((INI_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    Ok(bytes)
}

fn validate(bytes: &[u8]) -> Result<(), String> {
    parse_key_file(bytes, glib::KeyFileFlags::KEEP_TRANSLATIONS).map(|_| ())
}

fn parse_key_file(bytes: &[u8], flags: glib::KeyFileFlags) -> Result<glib::KeyFile, String> {
    if bytes.len() > INI_LIMIT {
        return Err("settings file exceeds 1 MiB".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
    if text.contains('\0') {
        return Err("settings file contains NUL bytes".into());
    }
    let key_file = glib::KeyFile::new();
    key_file
        .load_from_data(text, flags)
        .map_err(|error| error.to_string())?;
    Ok(key_file)
}

fn inspect<'a>(contents: &'a str, group: &str) -> Parsed<'a> {
    let mut parsed = Parsed {
        entries: Vec::new(),
        insertion: None,
    };
    let mut in_group = false;
    let mut offset = 0;
    for line in contents.split_inclusive('\n') {
        let body = line.strip_suffix('\n').unwrap_or(line);
        let body = body.strip_suffix('\r').unwrap_or(body);
        let trimmed = body.trim_ascii();
        if trimmed.starts_with('[') {
            in_group = trimmed
                .strip_prefix('[')
                .and_then(|name| name.strip_suffix(']'))
                == Some(group);
        } else if in_group
            && !trimmed.starts_with('#')
            && let Some((key, value)) = body.split_once('=')
        {
            let start = offset + body.len() - value.trim_ascii_start().len();
            parsed.entries.push(Entry {
                key: key.trim_ascii(),
                line: offset..offset + line.len(),
                value: start..offset + body.len(),
            });
        }
        offset += line.len();
        if in_group {
            parsed.insertion = Some(offset);
        }
    }
    parsed
}

fn check_directories(path: &Path, create: bool) -> Result<(), String> {
    let directories: Vec<_> = path.ancestors().skip(1).collect();
    for dir in directories.into_iter().rev() {
        match fs::symlink_metadata(dir) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Err(at(dir, "expected a real directory, without symlinks")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if !create {
                    return Ok(());
                }
                match fs::create_dir(dir) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                        if !fs::symlink_metadata(dir)
                            .map_err(|error| at(dir, error))?
                            .is_dir()
                        {
                            return Err(at(dir, "expected a real directory, without symlinks"));
                        }
                    }
                    Err(error) => return Err(at(dir, error)),
                }
            }
            Err(error) => return Err(at(dir, error)),
        }
    }
    Ok(())
}

struct TempFile(PathBuf);

impl TempFile {
    fn create(target: &Path) -> Result<(Self, File), String> {
        let parent = target
            .parent()
            .ok_or_else(|| at(target, "missing parent directory"))?;
        loop {
            let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(".swatch-{}-{sequence}.tmp", std::process::id()));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
            {
                Ok(file) => return Ok((Self(path), file)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(at(target, error)),
            }
        }
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn at(path: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let base = fs::canonicalize(std::env::temp_dir()).unwrap();
            let path = base.join(format!("swatch-ini-test-{}-{sequence}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn settings(&self) -> PathBuf {
            self.0.join("gtk-3.0").join("settings.ini")
        }

        fn file(&self, bytes: &[u8]) -> PathBuf {
            let path = self.settings();
            fs::create_dir(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            path
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn key_file_inspection_rejects_oversized_and_nonregular_files() {
        let fixture = Fixture::new();
        let path = fixture.file(b"[Settings]\nkey=value\n");
        OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len((INI_LIMIT + 1) as u64)
            .unwrap();
        let flags = glib::KeyFileFlags::NONE;
        assert!(
            matches!(read_key_file(&path, flags), Err(error) if error.contains("exceeds 1 MiB"))
        );
        assert!(
            matches!(read_key_file(path.parent().unwrap(), flags), Err(error) if error.contains("expected a regular file"))
        );
        fs::remove_file(&path).unwrap();
        assert!(read_key_file(&path, flags).unwrap().is_none());
    }

    #[test]
    fn key_file_inspection_preserves_translations_in_linked_theme_indexes() {
        let fixture = Fixture::new();
        let original = fixture.file(b"[Icon Theme]\nName=Example\nName[fr]=Exemple\n");
        let link = fixture.0.join("index.theme");
        symlink(original, &link).unwrap();
        let key_file = read_key_file(&link, glib::KeyFileFlags::KEEP_TRANSLATIONS)
            .unwrap()
            .unwrap();
        assert_eq!(
            key_file
                .locale_string("Icon Theme", "Name", Some("fr"))
                .unwrap(),
            "Exemple"
        );
    }

    #[test]
    fn edits_the_last_duplicate_and_keeps_the_other_bytes() {
        let fixture = Fixture::new();
        let original = concat!(
            "# keep\r\n[Settings]\r\n  gtk-theme-name = first\r\n",
            "other-key=yes  \r\n[Other]\r\ngtk-theme-name=other\r\n",
            "[Settings]\r\n\tgtk-theme-name\t=  last\r\n# trailing\r\n[Final]\r\n",
        )
        .as_bytes();
        let path = fixture.file(original);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        let first = IniSnapshot::read(&path).unwrap();
        assert_eq!(first.path(), path);
        assert_eq!(first.value("gtk-theme-name"), Some("last"));
        assert_eq!(
            first.changes(&[("gtk-theme-name", Some("last"))]).unwrap(),
            None
        );

        let edited = first
            .changes(&[
                ("gtk-theme-name", Some("new")),
                ("gtk-icon-theme-name", Some("icons")),
            ])
            .unwrap()
            .unwrap();
        assert_eq!(
            edited,
            concat!(
                "# keep\r\n[Settings]\r\n  gtk-theme-name = first\r\n",
                "other-key=yes  \r\n[Other]\r\ngtk-theme-name=other\r\n",
                "[Settings]\r\n\tgtk-theme-name\t=  new\r\n# trailing\r\n",
                "gtk-icon-theme-name=icons\r\n[Final]\r\n",
            )
            .as_bytes(),
        );
        let second = first.apply(Some(&edited)).unwrap();
        assert_eq!(second.value("gtk-theme-name"), Some("new"));
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );

        let removed = second
            .changes(&[("gtk-theme-name", None)])
            .unwrap()
            .unwrap();
        let third = second.apply(Some(&removed)).unwrap();
        assert_eq!(third.value("gtk-theme-name"), None);
        assert!(
            std::str::from_utf8(&removed)
                .unwrap()
                .contains("gtk-theme-name=other")
        );
        third.apply(first.bytes()).unwrap();
        assert_eq!(fs::read(path).unwrap(), original);
    }

    #[test]
    fn creates_then_removes_a_previously_absent_file() {
        let fixture = Fixture::new();
        let path = fixture.settings();
        let before = IniSnapshot::read(&path).unwrap();
        assert_eq!(before.changes(&[("gtk-theme-name", None)]).unwrap(), None);
        let bytes = before
            .changes(&[("gtk-theme-name", Some("Adwaita"))])
            .unwrap()
            .unwrap();
        let after = before.apply(Some(&bytes)).unwrap();
        assert_eq!(
            fs::read(&path).unwrap(),
            b"[Settings]\ngtk-theme-name=Adwaita\n"
        );
        assert_eq!(after.apply(before.bytes()).unwrap().bytes(), None);
        assert!(!path.exists());
    }

    #[test]
    fn rejects_external_changes_and_read_only_files() {
        let fixture = Fixture::new();
        let path = fixture.file(b"[Settings]\ngtk-theme-name=Adwaita\n");
        let before = IniSnapshot::read(&path).unwrap();
        fs::write(&path, b"[Settings]\ngtk-theme-name=Other\n").unwrap();
        assert!(before.apply(None).unwrap_err().contains("changed since"));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
        let read_only = IniSnapshot::read(&path).unwrap();
        let desired = read_only
            .changes(&[("gtk-theme-name", Some("Adwaita"))])
            .unwrap()
            .unwrap();
        assert!(
            read_only
                .apply(Some(&desired))
                .unwrap_err()
                .contains("read-only")
        );
        assert_eq!(
            fs::read(path).unwrap(),
            b"[Settings]\ngtk-theme-name=Other\n"
        );
    }

    #[test]
    fn rejects_symlinks_and_malformed_documents() {
        let fixture = Fixture::new();
        let path = fixture.file(b"[Settings]\ninvalid line\n");
        assert!(IniSnapshot::read(&path).is_err());

        let real = fixture.0.join("external.ini");
        fs::write(&real, b"[Settings]\ngtk-theme-name=Adwaita\n").unwrap();
        fs::remove_file(&path).unwrap();
        symlink(&real, &path).unwrap();
        assert!(
            IniSnapshot::read(&path)
                .unwrap_err()
                .contains("no symlinks")
        );

        let symlink_dir = fixture.0.join("managed");
        symlink(path.parent().unwrap(), &symlink_dir).unwrap();
        assert!(
            IniSnapshot::read(&symlink_dir.join("settings.ini"))
                .unwrap_err()
                .contains("without symlinks")
        );
        assert_eq!(
            fs::read(real).unwrap(),
            b"[Settings]\ngtk-theme-name=Adwaita\n"
        );
    }

    #[test]
    fn handles_missing_section_and_unterminated_last_entry() {
        let fixture = Fixture::new();
        let path = fixture.file(b"[Other]\nkey=value");
        let before = IniSnapshot::read(&path).unwrap();
        let new_group = before
            .changes(&[("gtk-theme-name", Some("Adwaita"))])
            .unwrap()
            .unwrap();
        assert_eq!(
            new_group,
            b"[Other]\nkey=value\n[Settings]\ngtk-theme-name=Adwaita\n"
        );

        fs::write(&path, b"[Settings]\r\ngtk-theme-name=old").unwrap();
        let before = IniSnapshot::read(&path).unwrap();
        let changed = before
            .changes(&[
                ("gtk-theme-name", Some("new")),
                ("gtk-icon-theme-name", Some("icons")),
            ])
            .unwrap()
            .unwrap();
        assert_eq!(
            changed,
            b"[Settings]\r\ngtk-theme-name=new\r\ngtk-icon-theme-name=icons\r\n"
        );
    }
}
