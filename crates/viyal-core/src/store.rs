//! Where files live in the library folder. Everything is named by content hash, so the same
//! icon is stored once however many sets it's in.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TMP: AtomicU64 = AtomicU64::new(0);

use crate::Kind;

/// Pixel side of grid thumbnails.
pub struct ThumbSide;

impl ThumbSide {
    pub const PX: u32 = 128;
}

fn shard(hash: &str) -> &str {
    &hash[..2.min(hash.len())]
}

pub fn original_path(root: &Path, hash: &str, kind: Kind) -> PathBuf {
    root.join("originals").join(shard(hash)).join(format!("{hash}.{}", kind.ext()))
}

pub fn optimized_path(root: &Path, hash: &str) -> PathBuf {
    root.join("optimized").join(shard(hash)).join(format!("{hash}.svg"))
}

pub fn thumb_path(root: &Path, hash: &str) -> PathBuf {
    root.join("thumbs").join(shard(hash)).join(format!("{hash}.png"))
}

/// Writes `bytes` to `path` through a temp file and rename, so a crash never leaves half a file.
/// Skips the write when the file already exists (content-addressed files never change).
pub fn write_once(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("tmp{}-{}", std::process::id(), TMP.fetch_add(1, Ordering::Relaxed)));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
    }
    std::fs::rename(&tmp, path)
}
