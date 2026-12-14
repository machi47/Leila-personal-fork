//! `clancy dstorage-prefill`: every BCPack texture of the title's `.ttpf`
//! packs decoded into the decoded-result store ([`super::store`]) ahead of
//! play, so a streamed texture is a read of the store while the title runs,
//! never a decode, the first time an area streams in included.
//!
//! The entries come from the packs' own tables, not from the title: the
//! table names each entry's offset, sizes and BCPack format, which are the
//! request the title makes for it (read against the store's 19,267 requests
//! of 49 packs, 2026-12-13: every offset, source size, decoded size and
//! option as the title asked). The key is made by the store from a request
//! built here as the title's would be, and the bytes by the same decoder as
//! a request's ([`super::unpack`]), so an entry is the one a run would have
//! stored.

use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use super::{BCPACK, Request, store};

/// A `.ttpf` pack's table ("RDS5"): a 24-byte header with the entry count at
/// byte 4, then 8 bytes an entry in file order. Bytes 0-2: the entry's offset
/// in 256-byte units. Bytes 3-5: bits 2-4 the BCPack format (1, 3, 4, 5, 6,
/// 7; 0: none), bit 5 zlib alone (a `78 da` stream that inflates to the
/// decoded size; 918,223 of the 1,026,829 entries, which the store does not
/// keep), bits 6-23 the running total of
/// decoded bytes in 4 KiB units, modulo 2^18. Bytes 6-7: bits 4-15 the
/// unused bytes at the end of the entry's slot. An entry's sizes are the
/// differences to the next entry, so the last one has none and is left out.
const MAGIC: &[u8; 4] = b"RDS5";
const HEADER: usize = 24;

/// One BCPack entry: the request the title makes for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) offset: u64,
    pub(crate) source_size: u32,
    pub(crate) destination_size: u32,
    pub(crate) options: u64,
}

/// The BCPack entries of a pack whose first bytes are `head` (header and
/// table); `None` when it is no `RDS5` table or the table runs past `head`.
pub(crate) fn entries(head: &[u8]) -> Option<Vec<Entry>> {
    if head.len() < HEADER || &head[..4] != MAGIC {
        return None;
    }
    let count = u32::from_le_bytes(head[4..8].try_into().ok()?) as usize;
    let table = head.get(HEADER..HEADER + count * 8)?;
    let field = |i: usize| {
        let e = &table[i * 8..i * 8 + 8];
        let offset = u64::from(e[0]) | u64::from(e[1]) << 8 | u64::from(e[2]) << 16;
        let decoded = u32::from(e[3]) | u32::from(e[4]) << 8 | u32::from(e[5]) << 16;
        let unused = u16::from_le_bytes([e[6], e[7]]) >> 4;
        (offset * 256, decoded, u64::from(unused))
    };
    let mut out = Vec::with_capacity(count);
    for i in 0..count.saturating_sub(1) {
        let (offset, decoded, unused) = field(i);
        let (next, next_decoded, _) = field(i + 1);
        // Bits 2-4: the BC format (the request's options bits 1-4 hold it); bit 5: zlib alone.
        let kind = decoded & 63;
        let options = u64::from(kind >> 2 & 7) << 1 | u64::from(kind >> 5 & 1);
        let source = next.checked_sub(offset).and_then(|s| s.checked_sub(unused)).unwrap_or(0);
        let destination = ((next_decoded >> 6).wrapping_sub(decoded >> 6) & ((1 << 18) - 1)) as u64 * 4096;
        if options & BCPACK == 0 || options & !BCPACK != 0 || source == 0 || destination == 0 {
            continue;
        }
        let (Ok(source_size), Ok(destination_size)) = (u32::try_from(source), u32::try_from(destination)) else {
            continue;
        };
        out.push(Entry { offset, source_size, destination_size, options });
    }
    Some(out)
}

/// The path the title opens `file` by: `g:\pack\…` for a file under the
/// title's `pack` folder, `g:\.\…` for the rest (as the store's entries of
/// both kinds name them).
pub(crate) fn title_path(game: &Path, file: &Path) -> Option<String> {
    let rel = file.strip_prefix(game).ok()?;
    let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    let first = parts.first()?;
    let joined = parts.join("\\");
    Some(if first.eq_ignore_ascii_case("pack") { format!("g:\\{joined}") } else { format!("g:\\.\\{joined}") })
}

fn packs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for entry in read.flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            packs(&path, out);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ttpf")) {
            out.push(path);
        }
    }
}

/// What a prefill did.
#[derive(Debug, Default)]
pub struct Prefilled {
    pub packs: usize,
    pub entries: u64,
    pub held: u64,
    pub decoded: u64,
    pub decoded_bytes: u64,
    pub failed: u64,
    /// Entries left undone because the store stopped taking them (its cap or
    /// its drive's free space).
    pub left: u64,
}

/// Decodes every BCPack entry of the `.ttpf` packs under `game` whose path
/// contains one of `only` (all with none) into the store in `cache` (the
/// runtime's `<cache>/dstorage`), on `workers` threads, skipping what the
/// store holds. `dry_run` counts what would be decoded and decodes nothing.
pub fn prefill(game: &Path, cache: PathBuf, workers: usize, only: &[String], dry_run: bool) -> Result<Prefilled, String> {
    let mut files = Vec::new();
    packs(game, &mut files);
    files.sort();
    files.retain(|f| {
        let s = f.to_string_lossy().to_lowercase();
        only.is_empty() || only.iter().any(|o| s.contains(&o.to_lowercase()))
    });
    if files.is_empty() {
        return Err(format!("no .ttpf packs under {}", game.display()));
    }
    store::open(cache);
    let started = Instant::now();
    loop {
        match store::ready() {
            Some(true) => break,
            Some(false) => std::thread::sleep(Duration::from_millis(50)),
            None => return Err("the decoded-result store cannot be opened".into()),
        }
    }
    let (held_entries, held_bytes) = store::size();
    println!(
        "store: {held_entries} entries, {:.1} GB, read in {:.1} s; {} packs",
        held_bytes as f64 / 1e9,
        started.elapsed().as_secs_f64(),
        files.len()
    );
    let tables = super::bcpack_tables().map_err(|_| "the built-in BCPack tables did not load".to_string())?;
    let mut done = Prefilled { packs: files.len(), ..Prefilled::default() };
    let stop = AtomicBool::new(false);
    for file in &files {
        if stop.load(Relaxed) {
            break;
        }
        let Some(path) = title_path(game, file) else { continue };
        let handle = std::fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let Some(id) = store::FileId::of(&path, &handle) else { continue };
        let mut head = vec![0u8; HEADER];
        handle.seek_read(&mut head, 0).map_err(|e| format!("{}: {e}", file.display()))?;
        let count = u32::from_le_bytes(head[4..8].try_into().unwrap_or_default()) as usize;
        head.resize(HEADER + count * 8, 0);
        if &head[..4] != MAGIC || handle.seek_read(&mut head, 0).ok() != Some(head.len()) {
            println!("{path}: no RDS5 table, left out");
            continue;
        }
        let Some(list) = entries(&head) else { continue };
        let next = AtomicUsize::new(0);
        let held = AtomicU64::new(0);
        let decoded = AtomicU64::new(0);
        let bytes = AtomicU64::new(0);
        let failed = AtomicU64::new(0);
        let left = AtomicU64::new(0);
        let pack_started = Instant::now();
        std::thread::scope(|scope| {
            for _ in 0..workers.max(1) {
                scope.spawn(|| {
                    let Ok(source_file) = std::fs::File::open(file) else { return };
                    let mut source = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Relaxed);
                        let Some(e) = list.get(i) else { break };
                        let request = Request {
                            options: e.options,
                            destination: std::ptr::null_mut(),
                            _page_offset: 0,
                            destination_size: e.destination_size,
                            source: std::ptr::null(),
                            offset: e.offset,
                            source_size: e.source_size,
                            intermediate_size: 0,
                            tag: 0,
                            name: std::ptr::null(),
                        };
                        let Some(wanted) = store::wanted(&request, Some(&id)) else { break };
                        if wanted.held() {
                            held.fetch_add(1, Relaxed);
                            continue;
                        }
                        if dry_run {
                            decoded.fetch_add(1, Relaxed);
                            bytes.fetch_add(u64::from(e.destination_size), Relaxed);
                            continue;
                        }
                        if stop.load(Relaxed) || !store::taking() {
                            stop.store(true, Relaxed);
                            left.fetch_add(1, Relaxed);
                            continue;
                        }
                        source.resize(e.source_size as usize, 0);
                        let got = source_file.seek_read(&mut source, e.offset);
                        if got.as_ref().ok() != Some(&source.len()) {
                            if failed.fetch_add(1, Relaxed) < 4 {
                                println!("  read failed: {e:?}: {got:?}");
                            }
                            continue;
                        }
                        let mut out = vec![0u8; e.destination_size as usize];
                        let bc = ((e.options & BCPACK) >> 1) as u8;
                        if let Err(why) = clancy_formats::bcpack::decode(bc, &source, &mut out, tables) {
                            if failed.fetch_add(1, Relaxed) < 4 {
                                println!("  decode failed: {e:?}: {why}");
                            }
                            continue;
                        }
                        let Some(kept) = wanted.keep_waiting(&out) else {
                            stop.store(true, Relaxed);
                            left.fetch_add(1, Relaxed);
                            continue;
                        };
                        wanted.put(kept);
                        decoded.fetch_add(1, Relaxed);
                        bytes.fetch_add(out.len() as u64, Relaxed);
                    }
                });
            }
        });
        let (h, d, b, f, l) = (held.into_inner(), decoded.into_inner(), bytes.into_inner(), failed.into_inner(), left.into_inner());
        println!(
            "{path}: {} entries, {h} held, {d} {} ({:.2} GB), {f} failed{} in {:.1} s",
            list.len(),
            if dry_run { "to decode" } else { "decoded" },
            b as f64 / 1e9,
            if l > 0 { format!(", {l} left (the store stopped taking)") } else { String::new() },
            pack_started.elapsed().as_secs_f64()
        );
        done.entries += list.len() as u64;
        done.held += h;
        done.decoded += d;
        done.decoded_bytes += b;
        done.failed += f;
        done.left += l;
    }
    // The writer stores what was kept: wait for it before the process ends.
    while store::pending() > 0 {
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: &[(u32, u32, u16)]) -> Vec<u8> {
        let mut head = Vec::from(&MAGIC[..]);
        head.extend_from_slice(&(rows.len() as u32).to_le_bytes());
        head.resize(HEADER, 0);
        for &(offset, decoded, unused) in rows {
            head.extend_from_slice(&offset.to_le_bytes()[..3]);
            head.extend_from_slice(&decoded.to_le_bytes()[..3]);
            head.extend_from_slice(&unused.to_le_bytes());
        }
        head
    }

    // Entries 160-162 of ttdb_terrain_7_7.ttpf and the title's requests for
    // the first two: offset 21689088 source 8584 decoded 12288 option 2,
    // offset 21697792 source 25140 decoded 32768 option 2.
    #[test]
    fn entries_are_the_titles_requests() {
        let head = table(&[(0x014af3, 0x083404, 0x0780), (0x014b15, 0x0834c4, 0x0cc0), (0x014b78, 0x0836c4, 0x0f90)]);
        let list = entries(&head).unwrap();
        assert_eq!(list, vec![
            Entry { offset: 21_689_088, source_size: 8584, destination_size: 12288, options: 2 },
            Entry { offset: 21_697_792, source_size: 25140, destination_size: 32768, options: 2 },
        ]);
    }

    // The decoded total wraps at 2^18 units (ttdb_maps_2_7.ttpf entry 10115:
    // 1048576 decoded across the wrap); option 14 (BC7) kept.
    #[test]
    fn decoded_total_wraps() {
        let before = (((1u32 << 18) - 64) << 6) | 28;
        let after = (192u32 << 6) | 28;
        let head = table(&[(0x100, before, 0x0010), (0x200, after, 0)]);
        let list = entries(&head).unwrap();
        assert_eq!(list[0].destination_size, 256 * 4096);
        assert_eq!(list[0].options, 14);
        assert_eq!(list[0].source_size, 256 * 256 - 1);
    }

    // Kind 32 is zlib alone (left out: the store keeps BCPack only); kind 16 is BC4.
    #[test]
    fn zlib_alone_left_out() {
        let head = table(&[(0x10, (1 << 6) | 32, 0), (0x20, (9 << 6) | 16, 0), (0x30, (17 << 6) | 4, 0)]);
        let list = entries(&head).unwrap();
        assert_eq!(list, vec![Entry { offset: 0x2000, source_size: 4096, destination_size: 8 * 4096, options: 8 }]);
    }

    #[test]
    fn title_paths() {
        let game = Path::new(r"D:\Games\GTA6\GrandTheftAutoVI");
        assert_eq!(
            title_path(game, &game.join(r"data\ttdb\terrain\ttdb_terrain_7_7.ttpf")).unwrap(),
            r"g:\.\data\ttdb\terrain\ttdb_terrain_7_7.ttpf"
        );
        assert_eq!(
            title_path(game, &game.join(r"pack\story000\data\ttdb\maps\ttdb_maps.ttpf")).unwrap(),
            r"g:\pack\story000\data\ttdb\maps\ttdb_maps.ttpf"
        );
    }
}
