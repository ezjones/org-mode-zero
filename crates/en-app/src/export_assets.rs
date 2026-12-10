//! The images an export embeds (plan 11, Task 9). Read-only: only a linked file with an image
//! extension, a regular file under the caps, is opened, and only its own format's bytes are kept.
//! No GPUI; callers run it on the background executor.
use crate::links::{is_foreign_unc, link_home, resolve};
use org_export::ir::{Export, Kind, Node};
use org_export::Assets;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The most one image may weigh.
pub const IMAGE_MAX_BYTES: u64 = 20 << 20;
/// The most all of an export's images may weigh together.
pub const ASSETS_MAX_BYTES: u64 = 200 << 20;

/// The images `e` links to, resolved as Org's `file:` links from `source`'s folder, and one
/// `"<src>: <reason>"` line for each that was not loaded. Each src is looked at once; a network
/// path is never touched.
pub fn collect_assets(e: &Export, source: &Path) -> (Assets, Vec<String>) {
    let base = source.parent().unwrap_or(Path::new("."));
    let home = link_home(&source.to_string_lossy()).map(PathBuf::from).or_else(dirs::home_dir).unwrap_or_default();
    let (mut assets, mut not_loaded) = (Assets::default(), Vec::new());
    let (mut seen, mut total) = (BTreeSet::new(), 0u64);
    // A stack, not recursion: headings have no depth cap.
    let mut stack: Vec<&Node> = vec![&e.root];
    while let Some(node) = stack.pop() {
        stack.extend(node.children.iter().rev());
        let Kind::Image(src) = &node.kind else { continue };
        if !seen.insert(src.as_str()) {
            continue;
        }
        let full = resolve(src, base, &home);
        if is_network(src, &full) {
            not_loaded.push(format!("{src}: network paths are not loaded"));
            continue;
        }
        match load(&full, ASSETS_MAX_BYTES - total) {
            Ok(bytes) => {
                total += bytes.len() as u64;
                assets.images.insert(src.clone(), bytes);
            }
            Err(reason) => not_loaded.push(format!("{src}: {reason}")),
        }
    }
    (assets, not_loaded)
}

/// Another host's share, as written or as resolved: even a stat would reach out to it. Link previews'
/// rule: three leading slashes (`file:///home/..`) are a local path.
fn is_network(written: &str, full: &Path) -> bool {
    let three = written.len() >= 3 && written.bytes().take(3).all(|c| matches!(c, b'/' | b'\\'));
    (!three && is_foreign_unc(Path::new(written))) || is_foreign_unc(full)
}

/// What the file's first bytes must be, by its extension.
#[derive(Clone, Copy)]
enum ImageType {
    Png,
    Jpeg,
    Gif,
    Svg,
}

impl ImageType {
    fn of(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "gif" => Some(Self::Gif),
            "svg" => Some(Self::Svg),
            _ => None,
        }
    }

    fn matches(self, bytes: &[u8]) -> bool {
        match self {
            Self::Png => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            Self::Jpeg => bytes.starts_with(b"\xff\xd8\xff"),
            Self::Gif => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
            Self::Svg => std::str::from_utf8(bytes).is_ok() && bytes[..bytes.len().min(1024)].windows(4).any(|w| w == b"<svg"),
        }
    }
}

/// The bytes of the image at `path`, if it is one and fits in `room`. The type of file and its
/// size are checked before it is opened (opening a FIFO would block).
fn load(path: &Path, room: u64) -> Result<Vec<u8>, String> {
    let kind = ImageType::of(path).ok_or("not an image")?;
    let meta = std::fs::metadata(path).map_err(io_reason)?;
    if !meta.is_file() {
        return Err("not a file".to_string());
    }
    check_size(meta.len(), room)?;
    // The file may have grown since: never take more than one byte past the cap.
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).map_err(io_reason)?;
    file.take(IMAGE_MAX_BYTES.min(room) + 1).read_to_end(&mut bytes).map_err(io_reason)?;
    check_size(bytes.len() as u64, room)?;
    if !kind.matches(&bytes) {
        return Err("not an image".to_string());
    }
    Ok(bytes)
}

fn check_size(len: u64, room: u64) -> Result<(), String> {
    if len > IMAGE_MAX_BYTES {
        Err("too large".to_string())
    } else if len > room {
        Err("over the total size limit".to_string())
    } else {
        Ok(())
    }
}

fn io_reason(e: std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "not found".to_string(),
        _ => e.to_string(),
    }
}
