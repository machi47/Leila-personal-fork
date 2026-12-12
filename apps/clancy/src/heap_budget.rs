#![allow(dead_code)] // the Series S helpers are kept with the port, not yet called here
use anyhow::{Context, Result, ensure};
use clancy_loader::PreparedImage;

// Ported from our runtime (Leila-personal-fork r6m apps/leila/src/heap_budget.rs): the title's render-target heap
// and scene pool sized for native 3840x2160 rendering. The stock Series X table holds 2199 MB of render targets
// (13312 MB in all), sized for the console's own render sizes: at native 4K the title places targets past it.

const RETAIL_BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

fn same(bytes: &[u8], hash: &str) -> bool {
    blake3::hash(bytes).to_hex().as_str() == hash
}

pub(crate) struct HeapTable {
    table: u32,
    stock_total: u64,
    pub(crate) stock_heap: u64,
}

impl HeapTable {
    const fn rt_heap(&self) -> u32 {
        self.table + 8 + 2 * 8
    }
}

pub(crate) const SERIES_S: HeapTable =
    HeapTable { table: 0x0618_6250, stock_total: 8_572 << 20, stock_heap: 1_277 << 20 };
pub(crate) const SERIES_X: HeapTable =
    HeapTable { table: 0x0618_6250 + 0x50, stock_total: 13_312 << 20, stock_heap: 2_199 << 20 };

pub(crate) fn rt_heap_asked(console: &HeapTable) -> Option<u64> {
    let mb: u64 = std::env::var("CLANCY_RT_HEAP_MB").ok()?.trim().parse().ok()?;
    let bytes = mb.checked_mul(1 << 20)?;
    (bytes > console.stock_heap && mb <= 24 * 1024).then_some(bytes)
}

pub(crate) fn prepare_rt_heap(image: &mut PreparedImage, console: &HeapTable, bytes: u64) -> Result<()> {
    ensure!(
        image.original_hash.to_hex().as_str() == RETAIL_BUILD,
        "the render-target heap is only known for the retail build {RETAIL_BUILD}"
    );
    let total = u64::from_le_bytes(*field::<8>(image, console.table)?);
    let heap = u64::from_le_bytes(*field::<8>(image, console.rt_heap())?);
    ensure!(
        total == console.stock_total && heap == console.stock_heap,
        "the console's heap table is not the stock one (total {total:#x}, heap 2 {heap:#x})"
    );
    ensure!(bytes > heap, "the render-target heap asked for is not bigger than the stock one");
    *field::<8>(image, console.rt_heap())? = bytes.to_le_bytes();
    *field::<8>(image, console.table)? = (total + (bytes - heap)).to_le_bytes();
    Ok(())
}

const SCENE_POOL_UNITS: u32 = 0x01d4_88ac;
const STOCK_SCENE_POOL: &str = "24ee573f2d52472e3a964bcf583618cb9f02f00ec4d9d98735fdab6bd3034a88";
const STOCK_UNITS: u32 = 0x2c60;
const STOCK_UNITS_S: u32 = 0x1290;

pub(crate) fn scene_pool_s_asked() -> Option<u32> {
    let mb: u32 = std::env::var("CLANCY_SCENE_POOL_MB").ok()?.trim().parse().ok()?;
    scene_pool_s_units(mb)
}

pub(crate) const S_4K_RT_HEAP: u64 = SERIES_X.stock_heap;
pub(crate) const S_4K_SCENE_POOL: u32 = STOCK_UNITS;

fn scene_pool_s_units(mb: u32) -> Option<u32> {
    mb.checked_mul(16).filter(|units| *units > STOCK_UNITS_S && *units <= STOCK_UNITS)
}

pub(crate) fn prepare_scene_pool_s(image: &mut PreparedImage, units: u32) -> Result<()> {
    ensure!(
        image.original_hash.to_hex().as_str() == RETAIL_BUILD,
        "the scene pool is only known for the retail build {RETAIL_BUILD}"
    );
    ensure!(units > STOCK_UNITS_S && units <= STOCK_UNITS, "the scene pool asked for is not between the stock one and 710 MB");
    let counts = field::<10>(image, SCENE_POOL_UNITS)?;
    ensure!(same(&counts[..], STOCK_SCENE_POOL), "unexpected scene pool unit counts");
    counts[1..5].copy_from_slice(&units.to_le_bytes());
    Ok(())
}

pub(crate) fn scene_pool_asked() -> Option<u32> {
    let mb: u32 = std::env::var("CLANCY_SCENE_POOL_MB").ok()?.trim().parse().ok()?;
    let units = mb.checked_mul(16)?;
    (units > STOCK_UNITS && units <= 0xffff).then_some(units)
}

pub(crate) fn prepare_scene_pool(image: &mut PreparedImage, units: u32) -> Result<u32> {
    ensure!(
        image.original_hash.to_hex().as_str() == RETAIL_BUILD,
        "the scene pool is only known for the retail build {RETAIL_BUILD}"
    );
    ensure!(units > STOCK_UNITS && units <= 0xffff, "the scene pool asked for is not bigger than the stock one");
    ensure!(same(&field::<10>(image, SCENE_POOL_UNITS)?[..], STOCK_SCENE_POOL), "unexpected scene pool unit counts");
    let array = relocate_unit_array(image, units)?;
    field::<10>(image, SCENE_POOL_UNITS)?[6..10].copy_from_slice(&units.to_le_bytes());
    Ok(array)
}

const UNIT_ARRAY_LEAS: [(u32, &str); 4] = [
    (0x0247_3fa1, "b7518a48bc0007deaa9966263959502315c9561f0fbc5ef8bb2623f6f104ab2a"),
    (0x0247_4079, "16882fd85dc4b9c44488bb550045230deb00eadcb0221819e2a1b67b845321bb"),
    (0x0247_40ec, "4a927d3bf20744b6f3eb7094de6a6ac4fb05b379da6857c8e201b614de915c4a"),
    (0x05eb_278d, "91f9b4974217482cdbfa4505b428080afa2e8b1fb49d5e8b22983da0ef30bdf8"),
];

fn relocate_unit_array(image: &mut PreparedImage, units: u32) -> Result<u32> {
    for &(rva, stock) in &UNIT_ARRAY_LEAS {
        ensure!(same(&field::<7>(image, rva)?[..], stock), "the scene pool's array is not taken where the stock image takes it (+{rva:#x})");
    }
    let section = add_section(image, b".vicpool", units as usize * 8 + 0x1000)?;
    for &(rva, _) in &UNIT_ARRAY_LEAS {
        let disp = i32::try_from(i64::from(section) - (i64::from(rva) + 7)).context("the new array is out of reach")?;
        field::<7>(image, rva)?[3..7].copy_from_slice(&disp.to_le_bytes());
    }
    Ok(section)
}

fn add_section(image: &mut PreparedImage, name: &[u8; 8], size: usize) -> Result<u32> {
    const UNINITIALISED_READ_WRITE: u32 = 0xc000_0080;
    let b = &mut image.bytes;
    let u16_at = |b: &[u8], o: usize| b.get(o..o + 2).map(|v| u16::from_le_bytes([v[0], v[1]]));
    let u32_at = |b: &[u8], o: usize| b.get(o..o + 4).map(|v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]));
    let short = "incomplete image headers";
    let pe = u32_at(b, 0x3c).context(short)? as usize;
    ensure!(b.get(pe..pe + 4) == Some(b"PE\0\0".as_slice()), "no PE header");
    let file = pe + 4;
    let count = usize::from(u16_at(b, file + 2).context(short)?);
    let optional = file + 20;
    ensure!(u16_at(b, optional) == Some(0x20b), "not a PE32+ image");
    let align = u32_at(b, optional + 32).context(short)?;
    ensure!(align.is_power_of_two(), "unexpected section alignment");
    let size_of_image_at = optional + 56;
    let headers = u32_at(b, optional + 60).context(short)? as usize;
    let table = optional + usize::from(u16_at(b, file + 16).context(short)?);
    let slot = table + count * 40;
    ensure!(slot + 40 <= headers && headers <= b.len(), "no room in the headers for another section");
    ensure!(b[slot..slot + 40].iter().all(|&x| x == 0), "the next section header slot is not empty");
    let end = (0..count)
        .filter_map(|i| u32_at(b, table + i * 40 + 12)?.checked_add(u32_at(b, table + i * 40 + 8)?))
        .max()
        .context("no sections")?;
    let rva = end.checked_next_multiple_of(align).context("image too big")?;
    ensure!(Some(rva) == u32_at(b, size_of_image_at), "the last section does not end at the image's size");
    let virtual_size = u32::try_from(size).ok().and_then(|s| s.checked_next_multiple_of(align)).context("section too big")?;
    let new_size = rva.checked_add(virtual_size).context("image too big")?;
    b[slot..slot + 8].copy_from_slice(name);
    b[slot + 8..slot + 12].copy_from_slice(&virtual_size.to_le_bytes());
    b[slot + 12..slot + 16].copy_from_slice(&rva.to_le_bytes());
    b[slot + 36..slot + 40].copy_from_slice(&UNINITIALISED_READ_WRITE.to_le_bytes());
    b[file + 2..file + 4].copy_from_slice(&u16::try_from(count + 1).context("too many sections")?.to_le_bytes());
    b[size_of_image_at..size_of_image_at + 4].copy_from_slice(&new_size.to_le_bytes());
    image.info.size_of_image = new_size;
    Ok(rva)
}

fn field<const N: usize>(image: &mut PreparedImage, rva: u32) -> Result<&mut [u8; N]> {
    let offset = image.info.rva_to_file_offset(rva).context("memory budget field missing")? as usize;
    image
        .bytes
        .get_mut(offset..offset + N)
        .context("incomplete memory budget field")?
        .try_into()
        .context("invalid memory budget field length")
}

/// Whether this start renders the title natively at 3840x2160 (FSR or DLSS at scale `native` with a 4K output), where
/// the stock render-target heap is too small: then the sizes our runtime measured are taken unless set.
fn native_4k() -> bool {
    let var = |k: &str| std::env::var(k).map(|v| v.trim().to_ascii_lowercase()).unwrap_or_default();
    let output = var("CLANCY_RESOLUTION");
    matches!(output.as_str(), "4k" | "2160p" | "3840x2160") && var("CLANCY_UPSCALER_SCALE") == "native"
}

/// The render-target heap and scene pool asked for this start: `CLANCY_RT_HEAP_MB` / `CLANCY_SCENE_POOL_MB`, else at
/// native 4K on Series X 8000 MB and 1600 MB (the sizes our runtime's native acceptance runs use).
pub(crate) fn apply(image: &mut PreparedImage, series_x: bool, images: std::path::PathBuf) -> Result<std::path::PathBuf> {
    if !series_x {
        return Ok(images);
    }
    let native = native_4k();
    let mut images = images;
    // Only when asked: clancy's own hooks (`hooks` capacities: the write-combined heap, this table's row, at
    // 0xF000_0000, and the alias pool at 0xFFFF pages with its page table moved where `clancy_hle` knows it) compare
    // the stock bytes, so with these patches they stand down, and the alias pool's host layout (`poolheap`) then
    // reads a page table the title no longer uses: render targets overlap (c04-c08, smeared native pictures).
    let heap = rt_heap_asked(&SERIES_X);
    if let Some(bytes) = heap {
        match prepare_rt_heap(image, &SERIES_X, bytes) {
            Ok(()) => {
                println!("memory         render-target heap {} MB (stock {} MB)", bytes >> 20, SERIES_X.stock_heap >> 20);
                images = folder_with(&images, &format!("rtheap{}", bytes >> 20))?;
            }
            Err(e) => println!("memory         the render-target heap was not made bigger: {e:#}"),
        }
    }
    let pool = scene_pool_asked();
    if let Some(units) = pool {
        match prepare_scene_pool(image, units) {
            Ok(array) => {
                println!("memory         scene pool {} MB (stock 710 MB), its array of units in a new section at +{array:#x}", units / 16);
                images = folder_with(&images, &format!("scenepool{}", units / 16))?;
            }
            Err(e) => println!("memory         the scene pool was not made bigger: {e:#}"),
        }
    }
    if native {
        // The title's temporal scene scale (stock 2/3, the console's render size over its output) sizes its jitter,
        // history and motion vectors. A 16:9 output keeps it (`hooks::ultrawide_output` sets it for wider ones only), so
        // at a native render the temporal passes worked at 2/3 of the frame: smeared, drifting and burned-in pictures.
        let scale = field::<4>(image, TEMPORAL_SCALE)?;
        if *scale == (2.0f32 / 3.0).to_le_bytes() {
            *scale = 1.0f32.to_le_bytes();
            println!("resolution     the title's temporal scene scale 1 (stock 2/3) for the native render");
            images = folder_with(&images, "temporal1")?;
        } else {
            println!("resolution     the title's temporal scene scale is not the stock 2/3; left as it is");
        }
        // `frame_upscaler_fsr_render_size` (+0x28EF680, detoured by `hooks::fsr_render_size` at its first 5 bytes) also
        // stores the FidelityFX mode on the title's upscaler object and loads the scale it renders at: stock Quality (1)
        // and 2/3. The detour replaces only the width and height it returns, so at a native render the object still
        // said Quality and what the title derives from it worked at 2/3 of the frame. As our runtime's native path
        // (`native_1440p::prepare_upscaler`, mode DLAA): mode 0 stored, and the scaled load reading a literal of 1.
        match native_sizing(image) {
            Ok(()) => {
                println!("resolution     the title's FidelityFX mode native (0) and render scale 1 (stock Quality, 2/3)");
                images = folder_with(&images, "ffxnative")?;
            }
            Err(e) => println!("resolution     the title's FidelityFX mode left as it is: {e:#}"),
        }
    }
    Ok(images)
}

const UPSCALER_SIZING: u32 = 0x028e_f69a;
const STOCK_UPSCALER_SIZING: &str = "2ae2ac102d12ca003cb218413ef018e4dba68fc2003654a30c1743e13a820ffd";
const NATIVE_LOAD: u32 = 0x028e_f6a8;
const STOCK_NATIVE_LOAD: &str = "2579c24601d173b086a8136edf54ffd82720e6bf186f9139274bb09a45ddadf5";
const SCALED_LOAD: u32 = 0x028e_f6b2;
const STOCK_SCALED_LOAD: &str = "e218882c95d2e16163a409d55b3451519414eb87c4d6220785dc09852d4e14f4";

/// The title's FidelityFX mode and render scale for a native render (our runtime's `prepare_upscaler` for DLAA).
fn native_sizing(image: &mut PreparedImage) -> Result<()> {
    anyhow::ensure!(same(&field::<14>(image, UPSCALER_SIZING)?[..], STOCK_UPSCALER_SIZING), "unexpected upscaler render size selection");
    anyhow::ensure!(same(&field::<10>(image, NATIVE_LOAD)?[..], STOCK_NATIVE_LOAD), "unexpected upscaler native scale load");
    anyhow::ensure!(same(&field::<8>(image, SCALED_LOAD)?[..], STOCK_SCALED_LOAD), "unexpected upscaler scaled load");
    // mov eax, 0 (FidelityFX native AA); mov [r14+0x90], eax; jmp +10 (past the stock mode's own store).
    *field::<14>(image, UPSCALER_SIZING)? = [0xb8, 0, 0, 0, 0, 0x41, 0x89, 0x86, 0x90, 0, 0, 0, 0xeb, 0x0a];
    let literal = NATIVE_LOAD + 4;
    *field::<4>(image, literal)? = 1.0f32.to_le_bytes();
    let displacement = literal as i32 - (SCALED_LOAD as i32 + 8);
    *field::<4>(image, SCALED_LOAD + 4)? = displacement.to_le_bytes();
    Ok(())
}

/// The title's temporal scene scale, an `f32` of 2/3 in the retail build (our runtime's `native_1440p::TEMPORAL_SCALE`).
const TEMPORAL_SCALE: u32 = 0x028f_1e7e;

/// A patched image is written to a folder of its own beside the stock one's.
fn folder_with(images: &std::path::Path, suffix: &str) -> Result<std::path::PathBuf> {
    let name = images.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = images.with_file_name(format!("{name}-{suffix}"));
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn retail() -> Option<Vec<u8>> {
        Some(std::fs::read(std::env::var_os("CLANCY_DISPLAY_PROFILE_TEST_IMAGE")?).unwrap())
    }

    #[test]
    fn grows_the_render_target_heap() {
        let Some(bytes) = retail() else { return };
        for console in [&SERIES_S, &SERIES_X] {
            let mut image = clancy_loader::prepare(&bytes).unwrap();
            prepare_rt_heap(&mut image, console, 8_000 << 20).unwrap();
            assert_eq!(u64::from_le_bytes(*field::<8>(&mut image, console.rt_heap()).unwrap()), 8_000 << 20);
            assert_eq!(
                u64::from_le_bytes(*field::<8>(&mut image, console.table).unwrap()),
                console.stock_total + (8_000 << 20) - console.stock_heap
            );
            let mut fresh = clancy_loader::prepare(&bytes).unwrap();
            let mut patched = image;
            for at in (0..20).map(|n| SERIES_S.table + n * 8).filter(|&at| at != console.table && at != console.rt_heap()) {
                assert_eq!(field::<8>(&mut fresh, at).unwrap(), field::<8>(&mut patched, at).unwrap());
            }
            assert!(prepare_rt_heap(&mut patched, console, 9_000 << 20).is_err());
        }
    }

    #[test]
    fn grows_the_scene_pool() {
        let Some(bytes) = retail() else { return };
        let mut image = clancy_loader::prepare(&bytes).unwrap();
        let before = image.info.size_of_image;
        let stock = *field::<10>(&mut image, SCENE_POOL_UNITS).unwrap();
        let units = 1_600 * 16;
        assert_eq!(prepare_scene_pool(&mut image, units).unwrap(), before);
        let now = *field::<10>(&mut image, SCENE_POOL_UNITS).unwrap();
        assert_eq!(now[..6], stock[..6]);
        assert_eq!(now[6..], units.to_le_bytes());
        assert!(image.info.size_of_image >= before + units * 8);
        for (rva, _) in UNIT_ARRAY_LEAS {
            let lea = *field::<7>(&mut image, rva).unwrap();
            let disp = i32::from_le_bytes(lea[3..].try_into().unwrap());
            assert_eq!(rva.wrapping_add(7).wrapping_add_signed(disp), before);
        }
        assert!(prepare_scene_pool(&mut image, units).is_err());
    }

    #[test]
    fn grows_the_series_s_scene_pool() {
        assert_eq!(scene_pool_s_units(297), None);
        assert_eq!(scene_pool_s_units(710), Some(STOCK_UNITS));
        assert_eq!(scene_pool_s_units(711), None);
        assert_eq!(scene_pool_s_units(u32::MAX), None);
        let Some(bytes) = retail() else { return };
        let mut image = clancy_loader::prepare(&bytes).unwrap();
        let stock = *field::<10>(&mut image, SCENE_POOL_UNITS).unwrap();
        assert_eq!(stock[1..5], STOCK_UNITS_S.to_le_bytes());
        prepare_scene_pool_s(&mut image, STOCK_UNITS).unwrap();
        let now = *field::<10>(&mut image, SCENE_POOL_UNITS).unwrap();
        assert_eq!(now[1..5], STOCK_UNITS.to_le_bytes());
        assert_eq!((now[0], &now[5..]), (stock[0], &stock[5..]));
        assert!(prepare_scene_pool_s(&mut image, STOCK_UNITS).is_err());
    }

    #[test]
    fn adds_sections_after_the_last() {
        let Some(bytes) = retail() else { return };
        let mut image = clancy_loader::prepare(&bytes).unwrap();
        let before = image.info.size_of_image;
        let rva = add_section(&mut image, b".victest", 0x2345).unwrap();
        assert_eq!(rva, before);
        assert_eq!(image.info.size_of_image, before + 0x3000);
        assert_eq!(add_section(&mut image, b".victwo\0", 1).unwrap(), before + 0x3000);
    }
}
