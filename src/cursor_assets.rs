use std::collections::HashSet;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

use gtk::glib;

use crate::discovery::{cursor_roots, index_list};

const IMAGE_TYPE: u32 = 0xfffd_0002;
const FILE_HEADER: u64 = 16;
const IMAGE_HEADER: u64 = 36;
const TOC_ENTRY: u64 = 12;
const MAX_TOC_ENTRIES: u32 = 4096;
const MAX_DIMENSION: u32 = 512;
const MAX_THEME_ROOTS: usize = 32;
const MAX_INHERITED_THEMES: usize = 32;
const MAX_INDEX_BYTES: u64 = 64 * 1024;

pub struct CursorImage {
    pub width: u32,
    pub height: u32,
    pub hotspot_x: u32,
    pub hotspot_y: u32,
    pub nominal_size: u32,
    /// Image pixels in premultiplied RGBA order.
    pub pixels: Vec<u8>,
}

pub fn load(theme: &str, shape: &str, size: u32) -> Option<CursorImage> {
    load_from(&cursor_roots(), theme, shape, size)
}

fn load_from(roots: &[PathBuf], theme: &str, shape: &str, size: u32) -> Option<CursorImage> {
    if !valid_name(theme) || !valid_name(shape) {
        return None;
    }
    let roots = &roots[..roots.len().min(MAX_THEME_ROOTS)];
    lookup(roots, theme, shape, size, &mut HashSet::new())
}

fn valid_name(name: &str) -> bool {
    if name.len() > 255 || name.chars().any(char::is_control) {
        return false;
    }
    let mut components = Path::new(name).components();
    matches!(components.next(), Some(Component::Normal(part)) if part == name)
        && components.next().is_none()
}

fn lookup(
    roots: &[PathBuf],
    theme: &str,
    shape: &str,
    size: u32,
    visited: &mut HashSet<String>,
) -> Option<CursorImage> {
    if visited.len() >= MAX_INHERITED_THEMES || !visited.insert(theme.to_owned()) {
        return None;
    }
    for root in roots {
        let path = root.join(theme).join("cursors").join(shape);
        if let Some(image) =
            regular_file(&path).and_then(|file| decode(&mut BufReader::new(file), size))
        {
            return Some(image);
        }
    }
    let parents = roots
        .iter()
        .find_map(|root| inherits(&root.join(theme).join("index.theme")))?;
    parents
        .iter()
        .filter(|parent| valid_name(parent))
        .take(MAX_INHERITED_THEMES)
        .find_map(|parent| lookup(roots, parent, shape, size, visited))
}

fn regular_file(path: &Path) -> Option<File> {
    // Installed themes commonly alias individual cursor files with symlinks.
    // Check the target type to avoid reading devices or blocking on a FIFO.
    if !path.is_file() {
        return None;
    }
    let file = File::open(path).ok()?;
    file.metadata().ok()?.is_file().then_some(file)
}

fn inherits(path: &Path) -> Option<Vec<String>> {
    let mut text = String::new();
    regular_file(path)?
        .take(MAX_INDEX_BYTES + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() as u64 > MAX_INDEX_BYTES {
        return None;
    }
    let index = glib::KeyFile::new();
    index.load_from_data(&text, glib::KeyFileFlags::NONE).ok()?;
    let parents = index_list(&index, "Inherits");
    (!parents.is_empty()).then_some(parents)
}

fn decode(input: &mut (impl Read + Seek), size: u32) -> Option<CursorImage> {
    // See the X.Org Xcursor(3) file format. Image subtypes give nominal size.
    let mut magic = [0; 4];
    input.read_exact(&mut magic).ok()?;
    if &magic != b"Xcur" {
        return None;
    }
    let [header_size, version, toc_count] = read_words(input)?;
    let toc_start = u64::from(header_size);
    if toc_start < FILE_HEADER || version >> 16 != 1 || toc_count > MAX_TOC_ENTRIES {
        return None;
    }
    input.seek(SeekFrom::Start(toc_start)).ok()?;
    let mut best: Option<(u32, u32)> = None;
    for _ in 0..toc_count {
        let [kind, nominal_size, offset] = read_words(input)?;
        if kind == IMAGE_TYPE
            && nominal_size != 0
            && best
                .is_none_or(|(previous, _)| nominal_size.abs_diff(size) < previous.abs_diff(size))
        {
            best = Some((nominal_size, offset));
        }
    }
    let (nominal_size, offset) = best?;
    let offset = u64::from(offset);
    if offset < toc_start + u64::from(toc_count) * TOC_ENTRY {
        return None;
    }
    input.seek(SeekFrom::Start(offset)).ok()?;
    let [
        size,
        kind,
        subtype,
        version,
        width,
        height,
        hotspot_x,
        hotspot_y,
        _delay,
    ] = read_words(input)?;
    let size = u64::from(size);
    if size < IMAGE_HEADER
        || kind != IMAGE_TYPE
        || subtype != nominal_size
        || version < 1
        || !(1..=MAX_DIMENSION).contains(&width)
        || !(1..=MAX_DIMENSION).contains(&height)
        || hotspot_x >= width
        || hotspot_y >= height
    {
        return None;
    }
    input.seek(SeekFrom::Start(offset + size)).ok()?;
    let mut pixels = vec![0; (width * height * 4) as usize];
    input.read_exact(&mut pixels).ok()?;
    for pixel in pixels.as_chunks_mut::<4>().0 {
        // Xcursor pixels are little-endian ARGB and already premultiplied.
        pixel.swap(0, 2);
        let alpha = pixel[3];
        for channel in &mut pixel[..3] {
            *channel = (*channel).min(alpha);
        }
    }
    Some(CursorImage {
        width,
        height,
        hotspot_x,
        hotspot_y,
        nominal_size,
        pixels,
    })
}

fn read_words<const N: usize>(input: &mut impl Read) -> Option<[u32; N]> {
    let mut words = [0; N];
    let mut bytes = [0; 4];
    for word in &mut words {
        input.read_exact(&mut bytes).ok()?;
        *word = u32::from_le_bytes(bytes);
    }
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Cursor;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn append_words(bytes: &mut Vec<u8>, words: &[u32]) {
        for word in words {
            bytes.extend(word.to_le_bytes());
        }
    }

    fn cursor(frames: &[(u32, u32)]) -> Vec<u8> {
        let mut bytes = b"Xcur".to_vec();
        append_words(&mut bytes, &[16, 0x0001_0000, frames.len() as u32]);
        let start = 16 + frames.len() as u32 * 12;
        for (i, (size, _)) in frames.iter().enumerate() {
            append_words(&mut bytes, &[IMAGE_TYPE, *size, start + i as u32 * 44]);
        }
        for (size, pixel) in frames {
            append_words(
                &mut bytes,
                &[36, IMAGE_TYPE, *size, 1, 2, 1, 1, 0, 20, *pixel, *pixel],
            );
        }
        bytes
    }

    #[test]
    fn loads_the_first_frame_at_the_nearest_nominal_size() {
        let bytes = cursor(&[(24, 0xff102030), (48, 0x80402010), (48, 0xff203040)]);
        let image = decode(&mut Cursor::new(&bytes), 41).unwrap();
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!((image.hotspot_x, image.hotspot_y), (1, 0));
        assert_eq!(image.nominal_size, 48);
        assert_eq!(image.pixels, [0x40, 0x20, 0x10, 0x80].repeat(2));
        let tie = decode(&mut Cursor::new(&bytes), 36).unwrap();
        assert_eq!(tie.nominal_size, 24);
    }

    #[test]
    fn rejects_short_headers_impossible_offsets_and_invalid_geometry() {
        let bytes = cursor(&[(24, 0xff000000)]);
        for len in 0..bytes.len() {
            assert!(decode(&mut Cursor::new(&bytes[..len]), 24).is_none());
        }
        for (offset, replacement) in [
            (4, 15),
            (12, MAX_TOC_ENTRIES + 1),
            (24, 16),
            (28, 32),
            (36, 48),
            (44, u32::MAX),
            (52, 2),
        ] {
            let mut bad = bytes.clone();
            bad[offset..offset + 4].copy_from_slice(&replacement.to_le_bytes());
            assert!(decode(&mut Cursor::new(&bad), 24).is_none());
        }
    }

    #[test]
    fn follows_parent_aliases_and_uses_the_first_root() {
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        struct Scratch(PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let scratch = Scratch(std::env::temp_dir().join(format!(
            "swatch-cursor-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        )));
        fs::create_dir(&scratch.0).unwrap();
        let roots = [scratch.0.join("user"), scratch.0.join("system")];
        for root in &roots {
            fs::create_dir_all(root.join("Parent/cursors")).unwrap();
        }
        for (root, color) in roots.iter().zip([0xff102030, 0xff304050]) {
            let directory = root.join("Parent/cursors");
            fs::write(directory.join("default"), cursor(&[(24, color)])).unwrap();
            symlink("default", directory.join("left_ptr")).unwrap();
        }
        for (theme, parents) in [("Alias", "Cycle,../outside,Parent"), ("Cycle", "Alias")] {
            let directory = roots[0].join(theme);
            fs::create_dir(&directory).unwrap();
            fs::write(
                directory.join("index.theme"),
                format!("[Icon Theme]\nInherits={parents}\n"),
            )
            .unwrap();
        }
        let image = load_from(&roots, "Alias", "left_ptr", 24).unwrap();
        assert_eq!(&image.pixels[..4], [0x10, 0x20, 0x30, 0xff]);
        assert!(load_from(&roots, "Alias", "missing", 24).is_none());
        assert!(load_from(&roots, "Alias", "../default", 24).is_none());
        assert!(load_from(&roots, "../Parent", "left_ptr", 24).is_none());
    }
}
