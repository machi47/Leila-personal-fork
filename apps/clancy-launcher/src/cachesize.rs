//! The shader caches' sizes on the Support page, measured on a thread of their own (tens of
//! thousands of files): Clancy's cache folder, the part of it no run uses any more, and the
//! graphics driver's own shader caches.
//!
//! Compiled pipelines are kept per card and driver (`cache\pipelines\blobs-windows-v1-<card>-
//! <driver>-<mode>`, `clancy_gpu` `pipeline::blobs`): after a driver update the old driver's
//! folder is never read again, and a few of them pile up gigabytes. The folder written last is
//! the one in use; the others are what "old versions" counts and removes.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What [`measure`] found.
#[derive(Clone, Debug, Default)]
pub struct Sizes {
    /// The whole cache folder, in MiB.
    pub total_mb: u64,
    /// The pipeline folders of other drivers or cards, and their MiB together.
    pub old: Vec<PathBuf>,
    pub old_mb: u64,
    /// The driver's shader caches found: name, folder, MiB.
    pub drivers: Vec<(&'static str, PathBuf, u64)>,
}

fn bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => bytes(&e.path()),
            Ok(_) => e.metadata().map_or(0, |m| m.len()),
            Err(_) => 0,
        })
        .sum()
}

fn mb(b: u64) -> u64 {
    (b + (1 << 19)) >> 20
}

/// The pipeline folders of `cache` other than the one written last (by each folder's own time,
/// which moves when a file is added to it).
pub fn old_blob_dirs(cache: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(cache.join("pipelines")) else { return Vec::new() };
    let mut dirs: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && e.file_name().to_string_lossy().starts_with("blobs"))
        .map(|e| (e.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH), e.path()))
        .collect();
    dirs.sort();
    dirs.pop();
    dirs.into_iter().map(|(_, p)| p).collect()
}

/// The driver's shader caches under `%LOCALAPPDATA%` that are there.
pub fn driver_caches() -> Vec<(&'static str, PathBuf)> {
    let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else { return Vec::new() };
    [("AMD DxcCache", ["AMD", "DxcCache"]), ("AMD DxCache", ["AMD", "DxCache"]), ("NVIDIA DXCache", ["NVIDIA", "DXCache"])]
        .into_iter()
        .map(|(name, [a, b])| (name, local.join(a).join(b)))
        .filter(|(_, p)| p.is_dir())
        .collect()
}

/// The sizes of the cache folder `cache` and of the driver's caches.
pub fn measure(cache: &Path) -> Sizes {
    let old = old_blob_dirs(cache);
    let old_mb = mb(old.iter().map(|d| bytes(d)).sum());
    let drivers = driver_caches().into_iter().map(|(name, dir)| {
        let size = mb(bytes(&dir));
        (name, dir, size)
    });
    Sizes { total_mb: mb(bytes(cache)), old, old_mb, drivers: drivers.collect() }
}

/// Removes the folders `dirs`; how many could not be (a file in use).
pub fn remove(dirs: &[PathBuf]) -> usize {
    dirs.iter().filter(|d| std::fs::remove_dir_all(d).is_err()).count()
}

/// Empties `dir`, keeping what is in use; how many entries stayed.
pub fn empty(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .filter(|e| {
            let p = e.path();
            if p.is_dir() { std::fs::remove_dir_all(&p).is_err() } else { std::fs::remove_file(&p).is_err() }
        })
        .count()
}

/// MiB as gigabytes with one decimal, in the text's own decimal mark (`,` or `.`).
pub fn gb(mb: u64, comma: bool) -> String {
    let s = format!("{:.1}", mb as f64 / 1024.0);
    if comma { s.replace('.', ",") } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pipeline_folder_written_last_is_kept_and_the_others_are_old() {
        let d = std::env::temp_dir().join(format!("clancy-cachesize-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("pipelines");
        for name in ["blobs-windows-v1-a-0001-plain", "blobs-windows-v1-a-0002-plain"] {
            std::fs::create_dir_all(p.join(name)).unwrap();
            std::fs::write(p.join(name).join("x"), vec![0u8; 1 << 20]).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        std::fs::write(p.join("drawn-pipelines.txt"), b"x").unwrap();
        let old = old_blob_dirs(&d);
        assert_eq!(old, vec![p.join("blobs-windows-v1-a-0001-plain")]);
        let s = measure(&d);
        assert_eq!((s.total_mb, s.old_mb), (2, 1));
        assert_eq!(remove(&old), 0);
        assert_eq!(measure(&d).total_mb, 1);
        assert_eq!(empty(&d), 0);
        assert!(std::fs::read_dir(&d).unwrap().next().is_none());
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(gb(13_824, true), "13,5");
        assert_eq!(gb(512, false), "0.5");
    }
}
