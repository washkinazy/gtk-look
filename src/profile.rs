//! Swatch profile v1 is UTF-8 text with `[Profile]` and `version=1`.
//! `[Settings]` entries contain the intended values, and `[Reset]` entries
//! contain `key=true`. Full-line `#` and `;` comments are supported. Values
//! are literal, with no quoting, escaping, or inline comment interpretation.

use crate::settings::{Selection, find_field};
use std::collections::{BTreeMap, HashSet, btree_map::Entry};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

pub type Entries = BTreeMap<String, Selection>;

const MAX_BYTES: usize = 64 * 1024;
const VERSION: &str = "1";

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum Group {
    Profile,
    Settings,
    Reset,
}

pub fn read(path: &Path) -> Result<Entries, String> {
    let read_file = || -> io::Result<Vec<u8>> {
        if !fs::symlink_metadata(path)?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected a regular file",
            ));
        }
        let file = File::open(path)?;
        if !file.metadata()?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected a regular file",
            ));
        }
        let mut bytes = Vec::new();
        file.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes)?;
        Ok(bytes)
    };

    let bytes = read_file().map_err(|error| format!("Read {}: {error}", path.display()))?;
    if bytes.len() > MAX_BYTES {
        return Err(format!(
            "{}: profile exceeds {MAX_BYTES} bytes",
            path.display()
        ));
    }
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| format!("{}: profile is not valid UTF-8", path.display()))?;
    decode(text).map_err(|error| format!("{}: {error}", path.display()))
}

/// Serialize and publish a profile at a new path. Existing files and symlinks
/// are refused, including ones created by another process during export.
pub fn write(path: &Path, entries: &Entries) -> Result<(), String> {
    let text = encode(entries)?;
    write_new(path, text.as_bytes()).map_err(|error| format!("Write {}: {error}", path.display()))
}

fn decode(text: &str) -> Result<Entries, String> {
    let mut group = None;
    let mut groups = HashSet::new();
    let mut version = None;
    let mut entries = Entries::new();
    for (number, line) in text.lines().enumerate() {
        let invalid = |error: &str| format!("line {}: {error}", number + 1);
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(['#', ';']) {
            continue;
        }
        if trimmed.starts_with('[') {
            let next = match trimmed {
                "[Profile]" => Group::Profile,
                "[Settings]" => Group::Settings,
                "[Reset]" => Group::Reset,
                _ => return Err(invalid("unknown section")),
            };
            if !groups.insert(next) {
                return Err(invalid("repeated section"));
            }
            group = Some(next);
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| invalid("expected key=value"))?;
        let key = key.trim();
        let group = group.ok_or_else(|| invalid("key outside a section"))?;
        if group == Group::Profile {
            if key != "version" || version.replace(value.trim()).is_some() {
                return Err(invalid("expected a single profile version"));
            }
            continue;
        }

        let field = find_field(key).ok_or_else(|| invalid(&format!("unknown setting: {key:?}")))?;
        let selection = match group {
            Group::Settings => {
                field.validate(value).map_err(|error| invalid(&error))?;
                Selection::Set(value.to_owned())
            }
            Group::Reset if value.trim() == "true" => Selection::Reset,
            Group::Reset => return Err(invalid("reset entries must equal true")),
            Group::Profile => unreachable!("handled the profile header"),
        };
        match entries.entry(key.to_owned()) {
            Entry::Vacant(entry) => {
                entry.insert(selection);
            }
            Entry::Occupied(_) => return Err(invalid(&format!("repeated setting: {key}"))),
        }
    }
    match version {
        Some(VERSION) => Ok(entries),
        Some(version) => Err(format!("unsupported profile version {version:?}")),
        None => Err("missing profile version".into()),
    }
}

fn encode(entries: &Entries) -> Result<String, String> {
    let mut settings = String::new();
    let mut resets = String::new();
    for (id, selection) in entries {
        let field = find_field(id).ok_or_else(|| format!("Unknown setting: {id:?}"))?;
        match selection {
            Selection::Set(value) => {
                field.validate(value)?;
                settings.push_str(&format!("{id}={value}\n"));
            }
            Selection::Reset => resets.push_str(&format!("{id}=true\n")),
        }
    }
    let mut text = format!("[Profile]\nversion={VERSION}\n");
    if !settings.is_empty() {
        text.push_str("\n[Settings]\n");
        text.push_str(&settings);
    }
    if !resets.is_empty() {
        text.push_str("\n[Reset]\n");
        text.push_str(&resets);
    }
    Ok(text)
}

fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let parent = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (temporary, mut file) = loop {
        let temporary = parent.join(format!(
            ".swatch-profile-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match OpenOptions::new()
            .mode(0o600)
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => break (temporary, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };

    // A same-directory hard link publishes the complete file without replacing
    // an existing destination. A rename alone would overwrite whatever is there.
    let result = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::hard_link(&temporary, path));
    let cleanup = fs::remove_file(temporary);
    result.and(cleanup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::PathBuf;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            loop {
                let path = env::temp_dir().join(format!(
                    "swatch-profile-test-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("could not create profile fixture: {error}"),
                }
            }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn profile_round_trip_preserves_literal_values_and_resets() {
        let fixture = Fixture::new();
        let path = fixture.0.join("appearance.ini");
        let entries = Entries::from([
            ("color-scheme".into(), Selection::Set("prefer-dark".into())),
            ("cursor-size".into(), Selection::Reset),
            (
                "font-name".into(),
                Selection::Set("Écriture #2=Mono; 12".into()),
            ),
        ]);
        write(&path, &entries).unwrap();
        assert_eq!(read(&path).unwrap(), entries);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 1);
    }

    #[test]
    fn imports_reject_invalid_unknown_and_conflicting_settings() {
        for (profile, expected) in [
            ("[Profile]\nversion=2\n", "unsupported profile version"),
            ("[Settings]\ncursor-size=24\n", "missing profile version"),
            (
                "[Profile]\nversion=1\n[Future]\ncursor-size=24\n",
                "unknown section",
            ),
            (
                "[Profile]\nversion=1\n[Profile]\nversion=1\n",
                "repeated section",
            ),
            (
                "[Profile]\nversion=1\n[Settings]\nnew-key=text\n",
                "unknown setting",
            ),
            (
                "[Profile]\nversion=1\n[Settings]\ncursor-size=999\n",
                "invalid value",
            ),
            (
                "[Profile]\nversion=1\n[Settings]\ncursor-size=24\ncursor-size=25\n",
                "repeated setting",
            ),
            (
                "[Profile]\nversion=1\n[Settings]\ncursor-size=24\n[Reset]\ncursor-size=true\n",
                "repeated setting",
            ),
            (
                "[Profile]\nversion=1\n[Reset]\ncursor-size=false\n",
                "must equal true",
            ),
        ] {
            assert!(decode(profile).unwrap_err().contains(expected), "{profile}");
        }
    }

    #[test]
    fn export_refuses_existing_files_and_symlinks_and_validates_before_writing() {
        let fixture = Fixture::new();
        let target = fixture.0.join("target.ini");
        let alias = fixture.0.join("alias.ini");
        let invalid = fixture.0.join("invalid.ini");
        fs::write(&target, b"unchanged").unwrap();
        symlink(&target, &alias).unwrap();
        for path in [&target, &alias] {
            assert!(write(path, &Entries::new()).is_err());
        }
        assert_eq!(fs::read(&target).unwrap(), b"unchanged");
        assert!(read(&alias).unwrap_err().contains("regular file"));
        assert!(
            write(
                &invalid,
                &Entries::from([("cursor-size".into(), Selection::Set("999".into()))]),
            )
            .is_err()
        );
        assert!(!invalid.exists());
        assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 2);
    }

    #[test]
    fn import_rejects_oversized_and_non_utf8_files() {
        let fixture = Fixture::new();
        let path = fixture.0.join("large.ini");
        fs::write(&path, vec![b'#'; MAX_BYTES + 1]).unwrap();
        assert!(read(&path).unwrap_err().contains("exceeds"));
        fs::write(&path, [0xFF]).unwrap();
        assert!(read(&path).unwrap_err().contains("not valid UTF-8"));
    }
}
