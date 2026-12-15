//! The title's alias pool on the host: its resources' host copies share
//! memory where the title has them share physical pages.
//!
//! The title's render targets, the other textures its passes write and its
//! pass-lifetime buffers lie in one reservation, the alias pool, whose
//! address pages show few physical pages: resources whose passes do not
//! overlap are given the same pages.
//! A drive as a Series S had 1,739 MiB of addresses over 360 MiB of pages.
//! A host copy of memory of its own for each resource holds what the
//! addresses come to, not what the pages do: 1,072 MiB for the 530
//! resources used in one run, 1,645 for all 644.
//!
//! Here the pool's resources are placed in one heap, and two of them
//! overlap in it only if the title has them share physical pages, all of
//! the smaller one's by default ([`share_min`]). That
//! restriction is what makes the title's own records enough: the title
//! takes a resource into use by a barrier from the undefined layout, with
//! the discard flag or a clear behind it for a texture, and at that barrier
//! puts every resource that shares a page with it back to undefined
//! (`crate::barriers` passes them unchanged), which is what D3D12 asks of
//! resources that share memory. Two resources the title does not have
//! share get no such barriers between them, however far apart their passes
//! are, so they never overlap here. The title's pages cannot be followed
//! page by page: it gives a resource pages that are not next to each
//! other, and a placed resource is one range of its heap. So the layer
//! packs them itself under the restriction, which came to 387 MiB for
//! those 530 resources and 476 for the 644.
//!
//! **The members** are the title's objects at addresses in the pool
//! ([`member`], at `crate::resource` `create_at_address`; [`gone`] at their
//! end). The title places the pool and creates every object of it before
//! any is used, at start-up and again at a frame reset, where it frees the
//! reservation and takes a new one.
//!
//! **The layout** of a reservation is made at the first host copy asked
//! for in it ([`texture`], [`buffer`]): each member's size and alignment
//! from the device, the physical pages under it from `clancy_hle`
//! (`crate::regions::pool_pages`), the members packed largest first at the
//! lowest offset where everything they would overlap shares the pages
//! [`share_min`] asks with them, and a heap of what that comes to. A host whose heaps hold one kind
//! of resource gets a heap for targets, one for other textures and one for
//! buffers. A member made after the layout, or whose description is not
//! the one laid out, gets memory of its own as before (counted).
//!
//! A placed resource holds its heap (private data), so a layout whose
//! reservation the title freed is dropped here and its heap goes with the
//! last resource in it.
//!
//! Sharing is on for every card (`crate::cardmem::share_pool`;
//! `CLANCY_ALIAS_SHARE=0` gives each member memory of its own, and nothing
//! here is used).
//!
//! Lock order: [`STATE`] is taken under a texture's own lock
//! (`crate::resource` `hosted`); a buffer's copy asks for its place with no
//! lock of `crate::shadow`'s held. Under it only the reservations' lock
//! (`crate::regions`) is taken, and `clancy_hle`'s table of pages is
//! asked without waiting for it. A place is fixed per member and nothing
//! is reserved by asking: a copy made and let go unused (another thread's
//! was stored first) leaves nothing behind.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_FEATURE_D3D12_OPTIONS, D3D12_FEATURE_DATA_D3D12_OPTIONS, D3D12_HEAP_DESC, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES, D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES, D3D12_HEAP_FLAG_NONE,
    D3D12_HEAP_FLAGS, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION_BUFFER,
    D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_HEAP_TIER_2, ID3D12Heap,
    ID3D12Resource,
};

const PAGE: usize = 64 << 10;

/// A title object at an address of the pool.
struct Member {
    /// The object (several may be made at one address; the last is the
    /// member).
    object: usize,
    /// The end of its title memory.
    end: usize,
    /// Its host copy's description (a buffer's: its bytes on 64 KiB), and
    /// the formats a texture's host copy is made castable to
    /// (`crate::formatviews::casts_for`).
    desc: D3D12_RESOURCE_DESC,
    casts: Box<[u32]>,
}

/// Where a member's host copy lies.
struct Place {
    heap: usize,
    offset: u64,
    desc: D3D12_RESOURCE_DESC,
}

/// A reservation's layout.
struct Layout {
    /// Each member with memory of its own (the automatic way chose it: no heaps, no places).
    apart: bool,
    range: (usize, usize),
    /// Which placement of the pool it is of
    /// (`crate::regions::pool_placements`).
    placement: u64,
    heaps: Vec<ID3D12Heap>,
    places: HashMap<usize, Place>,
}

#[derive(Default)]
struct State {
    /// By address.
    members: BTreeMap<usize, Member>,
    layouts: Vec<Layout>,
    /// Reservations (with their placement) no heap could be made for: not
    /// tried again.
    refused: Vec<(usize, usize, u64)>,
    /// The heaps of layouts the title let go, newest last, at most
    /// [`SPARES`], for the next layout to be laid out in ([`reuse`]).
    spares: Vec<ID3D12Heap>,
    /// The placement the card was last waited for before a spare was taken.
    settled: u64,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for State {}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> std::sync::MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

// Since the start.
const LAID_OUT: usize = 0;
const PLACED_TEXTURES: usize = 1;
const PLACED_BUFFERS: usize = 2;
/// A host copy asked for at a pool address that the layout does not have
/// (made after it), and one whose description is not the one laid out.
const LATE: usize = 3;
const UNLIKE: usize = 4;
/// The pages could not be asked without waiting; a heap was refused; a
/// placement was refused (the caller then makes the copy on its own).
const BUSY: usize = 5;
const NO_HEAP: usize = 6;
const REFUSED: usize = 7;
/// Heaps of let-go layouts laid out in again, and the waits for the card
/// before one was ([`reuse`]).
const REUSED: usize = 8;
const SETTLED: usize = 9;
const COUNTS: usize = 10;
static COUNT: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];
/// Of the layout made last: members, the bytes of a host copy each, the
/// heaps' bytes.
static LAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// A layout is laid out in a heap of a layout the title let go, where one
/// is large enough, instead of a heap made anew; `CLANCY_ALIAS_REUSE=0`
/// makes every layout's heaps anew, as before.
///
/// The title frees its pool's reservation at a frame reset (an upscaler
/// mode, a graphics option) and creates every object of the next before it
/// uses any; its old objects end then (`pool1`: none left at the reset).
/// The host copies of the old ones are let go only once the lists and views
/// that hold them are (30 to 60 s, `b2t2`), and any one of them holds the
/// whole heap, so the old pool's heap and the new one were on the card
/// together: native, quality, native went 1.1, 1.9, 3.1 GB and past the
/// budget. Laid out in the old heap, the new pool takes no memory more:
/// the old objects are the title's no more, and the card is waited for
/// once before a spare is taken, so nothing in flight still reads them.
/// Measured (reuse1): four mode changes held the pool at 1.1 GB (the
/// first native heap taken each time) and the frame came back to 22-26
/// fps after each, where without it native came back at 4 fps.
/// The memory holds what the old pool left there; the title clears or
/// writes its targets before it reads them, as its pool shares memory on
/// the console too.
fn reuse() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        let on = std::env::var("CLANCY_ALIAS_REUSE").as_deref().map(str::trim) != Ok("0");
        if !on {
            tracing::info!("alias pool: every layout's heaps made anew (CLANCY_ALIAS_REUSE=0)");
        }
        on
    });
    *ON
}

/// `CLANCY_ALIAS_INIT` (on; `0` turns it off): each texture placed in the pool's heap is
/// initialised (a barrier from the undefined layout to the one it was made
/// in, with the discard flag) on the graphics queue ahead of the first
/// submission after it was made ([`to_init`], `crate::host`
/// `pool_init_send`). D3D12 asks it of a placed texture before its first
/// use (`CreatePlacedResource`: a target or depth texture is cleared,
/// discarded or copied into whole first); a committed one comes ready.
/// The title, whose pool memory on the console needs nothing of the sort,
/// takes a target into use at its first frame with no discard. On a
/// budget under the pool's own memory (8 GB cards), 12 of 54 runs lost the
/// device at the world's first frames with the pool shared, 0 of 30 with
/// it unshared (committed), and 1 of 15 with every member placed apart
/// (`CLANCY_ALIAS_OWN` every format); with this on, 0 of 25, the frame
/// times alike.
pub(crate) fn init_on() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        let on = std::env::var("CLANCY_ALIAS_INIT").as_deref().map(str::trim) != Ok("0");
        if !on {
            tracing::info!("alias pool: members placed in its heap are not initialised ahead of their first use (CLANCY_ALIAS_INIT=0)");
        }
        on
    });
    *ON
}

/// Textures placed in the pool's heap and not initialised yet, with the
/// host layout each was made in ([`init_on`]).
static TO_INIT: std::sync::Mutex<Vec<(windows::Win32::Graphics::Direct3D12::ID3D12Resource, u32)>> =
    std::sync::Mutex::new(Vec::new());

/// Texture `texture`, just placed in the pool's heap in host layout
/// `layout`, is initialised ahead of the next submission ([`init_on`]).
pub(crate) fn to_init(texture: &windows::Win32::Graphics::Direct3D12::ID3D12Resource, layout: u32) {
    TO_INIT.lock().unwrap_or_else(|e| e.into_inner()).push((texture.clone(), layout));
}

/// The textures [`to_init`] gave since the last call.
pub(crate) fn take_to_init() -> Vec<(windows::Win32::Graphics::Direct3D12::ID3D12Resource, u32)> {
    let mut all = TO_INIT.lock().unwrap_or_else(|e| e.into_inner());
    if all.is_empty() {
        return Vec::new();
    }
    std::mem::take(&mut *all)
}

/// The most heaps of let-go layouts kept for [`reuse`]: the last few
/// placements (a mode and back finds the heap of the size it needs).
const SPARES: usize = 3;

/// The best spare for a heap of `desc`: of its flags, alignment at least
/// its, the least size at least its.
fn best_spare(spares: &[(u64, u64, D3D12_HEAP_FLAGS)], desc: &D3D12_HEAP_DESC) -> Option<usize> {
    spares
        .iter()
        .enumerate()
        .filter(|(_, (size, alignment, flags))| {
            *flags == desc.Flags && *alignment >= desc.Alignment && *size >= desc.SizeInBytes
        })
        .min_by_key(|(_, (size, ..))| *size)
        .map(|(i, _)| i)
}

/// The title made `object`, of host description `desc`, at `[address,
/// end)` (a buffer's: its bytes on 64 KiB): a member, if the address is in
/// the pool.
/// `casts`: the formats a texture's host copy is made castable to.
pub(crate) fn member(object: usize, address: usize, end: usize, desc: D3D12_RESOURCE_DESC, casts: Box<[u32]>) {
    if crate::regions::pool_range_of(address).is_none() {
        return;
    }
    state().get_or_insert_with(State::default).members.insert(address, Member { object, end, desc, casts });
}

/// Title objects in the pool now, and the layouts kept (with their heaps
/// alive while anything is placed in them).
pub(crate) fn alive() -> [usize; 4] {
    state().as_ref().map_or([0; 4], |s| {
        [s.members.len(), s.layouts.len(), s.spares.len(), COUNT[REUSED].load(Relaxed) as usize]
    })
}

/// `object` at `address` ended.
pub(crate) fn gone(object: usize, address: usize) {
    let mut g = state();
    let Some(s) = g.as_mut() else { return };
    if s.members.get(&address).is_some_and(|m| m.object == object) {
        s.members.remove(&address);
    }
}

/// Where the host copy of the texture at `address`, of host description
/// `desc`, is placed: the heap and the offset. `None`: it is made with
/// memory of its own.
pub(crate) fn texture(address: usize, desc: &D3D12_RESOURCE_DESC) -> Option<(ID3D12Heap, u64)> {
    let found = place(address, desc);
    if found.is_some() {
        COUNT[PLACED_TEXTURES].fetch_add(1, Relaxed);
    }
    found
}

/// As [`texture`], for the host copy of the buffer at `address` of `size`
/// bytes (on 64 KiB).
pub(crate) fn buffer(address: usize, size: u64) -> Option<(ID3D12Heap, u64)> {
    let found = place(address, &buffer_desc(size));
    if found.is_some() {
        COUNT[PLACED_BUFFERS].fetch_add(1, Relaxed);
    }
    found
}

/// A placement the host refused: the caller made the copy on its own.
pub(crate) fn refused() {
    COUNT[REFUSED].fetch_add(1, Relaxed);
}

/// `resource`, placed in `heap`, holds it until the host destroys it.
/// `false` where it cannot be made to (said once): the caller lets the
/// resource go and makes the copy on its own.
pub(crate) fn hold(resource: &ID3D12Resource, heap: &ID3D12Heap) -> bool {
    // SAFETY: a plain call on a live object; the host takes a reference of
    // its own to the heap and releases it when it destroys the resource.
    match unsafe { resource.SetPrivateDataInterface(&KEY, heap) } {
        Ok(()) => true,
        Err(e) => {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!(error = %e, "alias pool: a resource placed in its heap could not be made to hold the heap: made on its own (said once)"));
            false
        }
    }
}

/// The private data a resource placed in the pool's heap holds the heap by ([`hold`]).
// {8E0B2F64-6C1D-4E57-9A33-51D0C7A4E2B9}
const KEY: windows::core::GUID = windows::core::GUID::from_u128(0x8e0b2f64_6c1d_4e57_9a33_51d0c7a4e2b9);

/// Whether `resource` was placed in the pool's heap ([`hold`]): memory it may
/// share with other members.
pub(crate) fn in_heap(resource: &ID3D12Resource) -> bool {
    let mut size = 0u32;
    // SAFETY: a size query on a live object; no data is written.
    unsafe { resource.GetPrivateData(&KEY, &mut size, None) }.is_ok() && size > 0
}

/// The description of a host buffer of `size` bytes, as
/// `Host::uav_buffer_from` makes it.
pub(crate) fn buffer_desc(size: u64) -> D3D12_RESOURCE_DESC {
    use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_TEXTURE_LAYOUT_ROW_MAJOR};
    use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(1),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    }
}

fn same(a: &D3D12_RESOURCE_DESC, b: &D3D12_RESOURCE_DESC) -> bool {
    (a.Dimension, a.Width, a.Height, a.DepthOrArraySize, a.MipLevels, a.Format, a.SampleDesc.Count, a.SampleDesc.Quality, a.Flags)
        == (b.Dimension, b.Width, b.Height, b.DepthOrArraySize, b.MipLevels, b.Format, b.SampleDesc.Count, b.SampleDesc.Quality, b.Flags)
}

fn place(address: usize, desc: &D3D12_RESOURCE_DESC) -> Option<(ID3D12Heap, u64)> {
    let range = crate::regions::pool_range_of(address)?;
    if !crate::cardmem::share_pool() {
        return None;
    }
    let placement = crate::regions::pool_placements();
    // A layout to be made in a spare heap: the card is waited for first,
    // once a placement, with no lock of the pool's held.
    if reuse() {
        let wait = state().as_ref().is_some_and(|s| {
            s.settled != placement
                && !s.layouts.iter().any(|l| l.range == range && l.placement == placement)
                && (!s.spares.is_empty() || !s.layouts.is_empty())
        });
        if wait {
            crate::host::settle_now(crate::host::WHY_SYNC);
            if let Some(s) = state().as_mut() {
                s.settled = placement;
            }
            COUNT[SETTLED].fetch_add(1, Relaxed);
        }
    }
    let mut g = state();
    let s = g.as_mut()?;
    if !s.layouts.iter().any(|l| l.range == range && l.placement == placement) {
        // The layouts of placements before this one go, and of reservations
        // the title freed: their heaps stay with what is still placed in
        // them (and, with [`reuse`], as spares).
        let live = crate::regions::pool_ranges();
        let (keep, gone): (Vec<Layout>, Vec<Layout>) =
            std::mem::take(&mut s.layouts).into_iter().partition(|l| l.placement == placement && live.contains(&l.range));
        s.layouts = keep;
        if reuse() {
            s.spares.extend(gone.into_iter().flat_map(|l| l.heaps));
            let extra = s.spares.len().saturating_sub(SPARES);
            s.spares.drain(..extra);
        }
        s.refused.retain(|r| r.2 == placement && live.contains(&(r.0, r.1)));
        if s.refused.contains(&(range.0, range.1, placement)) {
            return None;
        }
        match lay_out(&s.members, range, placement, &mut s.spares) {
            Ok(layout) => s.layouts.push(layout),
            Err(Why::Busy) => {
                COUNT[BUSY].fetch_add(1, Relaxed);
                return None;
            }
            Err(Why::NoHeap) => {
                COUNT[NO_HEAP].fetch_add(1, Relaxed);
                s.refused.push((range.0, range.1, placement));
                return None;
            }
        }
    }
    let layout = s.layouts.iter().find(|l| l.range == range && l.placement == placement)?;
    if layout.apart {
        return None;
    }
    let Some(place) = layout.places.get(&address) else {
        COUNT[LATE].fetch_add(1, Relaxed);
        return None;
    };
    if !same(&place.desc, desc) {
        COUNT[UNLIKE].fetch_add(1, Relaxed);
        return None;
    }
    Some((layout.heaps[place.heap].clone(), place.offset))
}

enum Why {
    Busy,
    NoHeap,
}

/// Which heap a resource of `desc` goes in on a host whose heaps hold one
/// kind: targets, other textures, buffers.
fn kind(desc: &D3D12_RESOURCE_DESC) -> usize {
    if desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER {
        2
    } else if (desc.Flags & (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)).0 != 0 {
        0
    } else {
        1
    }
}

/// The layout of reservation `range`, the pool's `placement`th, for
/// `members` (module comment).
/// How far the host copies of two members may overlap, in bytes (`[i][j]`): the bytes the two
/// have in common on the console (where their ranges of one physical page meet, summed over the
/// pages; `by_page` lists each page's members as `(member, from, to)` in it), scaled to each
/// one's host copy (`sizes`: host bytes, title bytes), the smaller of the two. Where the console
/// leaves part of a member's memory to it alone, what it held there is still there at its next
/// use and the title may read it whatever its barriers say: overlapping two anywhere they share
/// a page left coloured outlines along edges on cards that share the pool. Two with no byte in
/// common get none.
fn bytes_in_common<'a>(by_page: impl Iterator<Item = &'a Vec<(usize, usize, usize)>>, sizes: &[(u64, u64)]) -> Vec<Vec<u64>> {
    let n = sizes.len();
    let mut common = vec![vec![0u64; n]; n];
    for there in by_page {
        for &(i, from_i, to_i) in there {
            for &(j, from_j, to_j) in there {
                if i != j && from_i < to_j && from_j < to_i {
                    common[i][j] += (to_i.min(to_j) - from_i.max(from_j)) as u64;
                }
            }
        }
    }
    let host = |bytes: u64, k: usize| (u128::from(bytes) * u128::from(sizes[k].0) / u128::from(sizes[k].1.max(1))) as u64;
    (0..n).map(|i| (0..n).map(|j| host(common[i][j], i).min(host(common[i][j], j))).collect()).collect()
}

/// The bytes `[from, to)` and `[at, end)` have in common.
fn overlap(from: u64, to: u64, at: u64, end: u64) -> u64 {
    to.min(end).saturating_sub(from.max(at))
}

/// Whether two members overlap by no more than their bytes in common ([`bytes_in_common`]):
/// `CLANCY_ALIAS_BYTES=1`. Off by default: on an 8 GB card's limits (`--card-budget 7178`, Series
/// S, 1.8.7) the shared pool came to 1,928 MB against 1,287 MB overlapping wherever the rules let
/// them (2,314 MB unshared), and the card's use to 7.8 GB against 7.1 GB, past its target; for
/// the coloured outlines along edges where memory is to spare.
fn alias_bytes() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("CLANCY_ALIAS_BYTES").is_ok_and(|v| matches!(v.trim(), "1" | "on")))
}

fn lay_out(
    members: &BTreeMap<usize, Member>,
    range: (usize, usize),
    placement: u64,
    spares: &mut Vec<ID3D12Heap>,
) -> Result<Layout, Why> {
    let host = crate::host::host().ok_or(Why::NoHeap)?;
    let pages = crate::regions::pool_pages(range.0, range.1).ok_or(Why::Busy)?;
    // (The pages come in address order.)
    let under = |from: usize, to: usize| {
        let first = pages.partition_point(|p| p.0 < from & !(PAGE - 1));
        pages[first..].iter().take_while(move |p| p.0 < to).copied()
    };
    struct One {
        address: usize,
        desc: D3D12_RESOURCE_DESC,
        size: u64,
        alignment: u64,
        heap: usize,
        /// Its bytes of title memory (the host copy's are `size`).
        title: u64,
    }
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
    // SAFETY: a plain query into a structure of the size given.
    let one_heap = unsafe {
        host.device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS,
            (&raw mut options).cast(),
            size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS>() as u32,
        )
    }
    .is_ok()
        && options.ResourceHeapTier.0 >= D3D12_RESOURCE_HEAP_TIER_2.0;
    let mut ones: Vec<One> = Vec::new();
    // Each physical page: the members with memory in it, and the bytes of the page each has
    // (from, to).
    let mut by_page: HashMap<[usize; 2], Vec<(usize, usize, usize)>> = HashMap::new();
    for (&address, m) in members.range(range.0..range.1) {
        // One the title gave no pages has no memory of the pool's.
        let mut any = false;
        for (at, page) in under(address, m.end) {
            let (from, to) = (address.max(at) - at, m.end.min(at + PAGE) - at);
            by_page.entry(page).or_default().push((ones.len(), from, to));
            any = true;
        }
        if !any {
            continue;
        }
        let (size, alignment) = if m.desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER {
            (m.desc.Width.next_multiple_of(PAGE as u64), PAGE as u64)
        } else {
            // SAFETY: a plain query on a live device.
            let info = unsafe { host.device.GetResourceAllocationInfo(0, &[m.desc]) };
            if info.SizeInBytes == u64::MAX || info.Alignment == 0 {
                by_page.values_mut().for_each(|v| v.retain(|&(i, ..)| i != ones.len()));
                continue;
            }
            // What it takes made castable, where the host says: no less
            // than that.
            let castable = castable_info(host, &m.desc, &m.casts);
            (
                info.SizeInBytes.max(castable.map_or(0, |c| c.0)),
                info.Alignment.max(castable.map_or(0, |c| c.1)).max(PAGE as u64),
            )
        };
        ones.push(One {
            address,
            desc: m.desc,
            size,
            alignment,
            heap: if one_heap { 0 } else { kind(&m.desc) },
            title: (m.end - address) as u64,
        });
    }
    // The pages each member has, and those each pair shares.
    let mut own_pages = vec![0u32; ones.len()];
    let mut common: HashMap<(usize, usize), u32> = HashMap::new();
    for there in by_page.values() {
        for &(i, ..) in there {
            own_pages[i] += 1;
            for &(j, ..) in there {
                if i < j {
                    *common.entry((i, j)).or_default() += 1;
                }
            }
        }
    }
    // Two members may overlap here where the title has them share pages
    // that come to at least `share_min()` of the smaller one's: a member
    // the title shares only a part of (some pages, under a resource that
    // lives from one frame into the next) keeps the rest to itself, as on
    // the console, where an overlap here would be the whole of it.
    let min = share_min();
    // `CLANCY_ALIAS_WHOLE`: a pair with a member of a format named there overlaps here only where
    // the title shares all of the smaller one's pages, whatever `min` is.
    let whole_ones: Vec<bool> = ones.iter().map(|o| whole_format(o.desc.Format.0)).collect();
    // `CLANCY_ALIAS_OWN`: a member of a format named there overlaps no other (more than all of
    // the smaller one's pages is never shared).
    let own_ones: Vec<bool> = ones.iter().map(|o| own_format(o.desc.Format.0)).collect();
    let need = |i: usize, j: usize| {
        if own_ones[i] || own_ones[j] {
            2.0
        } else if whole_ones[i] || whole_ones[j] {
            1.0
        } else {
            min
        }
    };
    let mut shares: Vec<Vec<bool>> = vec![vec![false; ones.len()]; ones.len()];
    let mut partial = Vec::new();
    for (&(i, j), &n) in &common {
        let part = f64::from(n) / f64::from(own_pages[i].min(own_pages[j]).max(1));
        if part >= need(i, j) {
            shares[i][j] = true;
            shares[j][i] = true;
        }
        if part < 1.0 {
            partial.push((part, i, j, n));
        }
    }
    if tracing::enabled!(tracing::Level::DEBUG) && !partial.is_empty() {
        partial.sort_by(|a, b| a.0.total_cmp(&b.0));
        let said = |i: usize| {
            let d = &ones[i].desc;
            format!("{:#x} {}x{} f{} mips {} ({} pages, {} KB)", ones[i].address, d.Width, d.Height, d.Format.0, d.MipLevels, own_pages[i], ones[i].size >> 10)
        };
        let mut by_tenth = [0u32; 10];
        for &(part, ..) in &partial {
            by_tenth[((part * 10.0) as usize).min(9)] += 1;
        }
        tracing::debug!("alias pool: pairs shared in part by tenths of the smaller one's pages (0-10%, ..., 90-100%): {by_tenth:?}");
        for &(part, i, j, n) in partial.iter().filter(|p| ones[p.1].desc.MipLevels > 1 || ones[p.2].desc.MipLevels > 1).take(200) {
            tracing::debug!(
                "alias pool: a pair the title shares in part: {} pages of the smaller one's, {:.0}% ({}): {} and {}",
                n,
                part * 100.0,
                if part >= need(i, j) { "overlapping here" } else { "apart here" },
                said(i),
                said(j)
            );
        }
        tracing::debug!(
            "alias pool: {} pairs the title shares in part, {} of all pairs sharing; CLANCY_ALIAS_SHARE_MIN {}",
            partial.len(),
            common.len(),
            min
        );
    }
    // How far two that may overlap do ([`bytes_in_common`]): no further than the bytes they
    // have in common on the console.
    let sizes: Vec<(u64, u64)> = ones.iter().map(|o| (o.size, o.title)).collect();
    let room = if alias_bytes() { bytes_in_common(by_page.values(), &sizes) } else { vec![vec![u64::MAX; ones.len()]; ones.len()] };
    // Largest first, each at the lowest offset (0, or the end of one
    // placed) where everything placed that it would overlap may overlap it,
    // by no more than their room.
    let heaps_n = if one_heap { 1 } else { 3 };
    let pack = |shares: &[Vec<bool>]| {
        let mut order: Vec<usize> = (0..ones.len()).collect();
        order.sort_by_key(|&i| (std::cmp::Reverse(ones[i].size), ones[i].address));
        let mut placed: Vec<Vec<(u64, u64, usize)>> = vec![Vec::new(); heaps_n];
        let mut ends: Vec<Vec<u64>> = vec![vec![0]; heaps_n];
        let mut offsets = vec![0u64; ones.len()];
        for &i in &order {
            let one = &ones[i];
            let there = &mut placed[one.heap];
            let at = ends[one.heap]
                .iter()
                .map(|&end| end.next_multiple_of(one.alignment))
                .find(|&at| {
                    there.iter().all(|&(from, to, j)| to <= at || from >= at + one.size || (shares[i][j] && overlap(from, to, at, at + one.size) <= room[i][j]))
                })
                .unwrap_or(0);
            offsets[i] = at;
            there.push((at, at + one.size, i));
            let end = at + one.size;
            let ends = &mut ends[one.heap];
            if let Err(spot) = ends.binary_search(&end) {
                ends.insert(spot, end);
            }
        }
        (offsets, placed)
    };
    let (offsets, placed) = pack(&shares);
    if tracing::enabled!(tracing::Level::DEBUG) {
        // What other limits would hold (the heaps' tops), for picking one.
        let tops = |placed: &[Vec<(u64, u64, usize)>]| -> u64 { placed.iter().map(|t| t.iter().map(|p| p.1).max().unwrap_or(0)).sum() };
        let mut said = Vec::new();
        for limit in [0.0, 0.05, 0.1, 0.25, 0.5, 0.75, 0.9, 1.0] {
            let mut s = vec![vec![false; ones.len()]; ones.len()];
            for (&(i, j), &n) in &common {
                if f64::from(n) / f64::from(own_pages[i].min(own_pages[j]).max(1)) >= limit {
                    s[i][j] = true;
                    s[j][i] = true;
                }
            }
            said.push(format!("{limit}: {} MB", tops(&pack(&s).1) >> 20));
        }
        if whole_ones.iter().any(|&w| w) {
            said.push(format!("this layout's (CLANCY_ALIAS_WHOLE, {} members): {} MB", whole_ones.iter().filter(|&&w| w).count(), tops(&placed) >> 20));
        }
        tracing::debug!("alias pool: the heaps by CLANCY_ALIAS_SHARE_MIN: {}", said.join(", "));
    }
    // The automatic way (`CLANCY_ALIAS_SHARE` unset): each member its own memory where that still
    // fits with the world's streaming and a slack ([`crate::cardmem::apart_fits`]); else shared.
    let own: u64 = ones.iter().map(|o| o.size).sum();
    if crate::cardmem::sharing() == crate::cardmem::Sharing::Auto {
        let shared: u64 = placed.iter().map(|t| t.iter().map(|p| p.1).max().unwrap_or(0)).sum();
        let apart = crate::cardmem::apart_fits(own);
        tracing::info!(
            members = ones.len(),
            own_mb = own >> 20,
            shared_mb = shared >> 20,
            stream_left_mb = crate::pager::stream_left().unwrap_or(0) >> 20,
            used_mb = crate::cardmem::figures().map_or(0, |f| f.used >> 20),
            target_mb = crate::cardmem::figures().map_or(0, |f| f.target() >> 20),
            "alias pool: {} (CLANCY_ALIAS_SHARE unset: memory of their own where it fits with the stream and {} MB more)",
            if apart { "each member with memory of its own" } else { "members shared, their own does not fit" },
            crate::cardmem::APART_SLACK >> 20,
        );
        if apart {
            return Ok(Layout { apart: true, range, placement, heaps: Vec::new(), places: HashMap::new() });
        }
    }
    let flags: [D3D12_HEAP_FLAGS; 3] = if one_heap {
        [D3D12_HEAP_FLAG_NONE; 3]
    } else {
        [D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES, D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS]
    };
    let mut heaps: Vec<ID3D12Heap> = Vec::new();
    let mut held = 0u64;
    for (n, there) in placed.iter().enumerate() {
        let top = there.iter().map(|p| p.1).max().unwrap_or(0).max(PAGE as u64).next_multiple_of(PAGE as u64);
        let alignment = there.iter().map(|p| ones[p.2].alignment).max().unwrap_or(PAGE as u64);
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: top.next_multiple_of(alignment),
            Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            Alignment: alignment,
            Flags: flags[n],
        };
        // A spare heap of a let-go layout large enough ([`reuse`]): no
        // memory more, and counted already.
        let of_spares: Vec<(u64, u64, D3D12_HEAP_FLAGS)> = spares
            .iter()
            .map(|h| {
                // SAFETY: a plain query of a live heap.
                let d = unsafe { h.GetDesc() };
                (d.SizeInBytes, d.Alignment, d.Flags)
            })
            .collect();
        if let Some(i) = best_spare(&of_spares, &desc) {
            let heap = spares.remove(i);
            COUNT[REUSED].fetch_add(1, Relaxed);
            crate::host::name(&heap, || format!("the alias pool {:#x}+{:#x}, heap {n} (a let-go layout's)", range.0, range.1 - range.0));
            held += of_spares[i].0;
            heaps.push(heap);
            continue;
        }
        // No spare is large enough: the spares go before a heap is made (they are let go once
        // nothing placed in them is left). Kept beside the new heap, a mode change from a small
        // layout to a larger one (an upscaler mode to native, RX 7800 XT) held both, and the frame
        // stayed at 4-5 fps on the new one, also when it was taken again later (26-27 fps with
        // `CLANCY_ALIAS_REUSE=0`, which never keeps them).
        if !spares.is_empty() {
            tracing::info!(
                spares = spares.len(),
                need_mb = desc.SizeInBytes >> 20,
                "alias pool: no spare heap is large enough for this layout: the spares are let go before one is made"
            );
            spares.clear();
        }
        let mut heap: Option<ID3D12Heap> = None;
        // SAFETY: plain creation.
        let made = unsafe { host.device.CreateHeap(&desc, &mut heap) };
        let Some(heap) = made.as_ref().ok().and(heap) else {
            tracing::warn!(
                error = ?made.err(),
                bytes = desc.SizeInBytes,
                "alias pool: no heap for its host copies: each gets memory of its own"
            );
            return Err(Why::NoHeap);
        };
        crate::hostmem::heap(crate::hostmem::Pool::AliasPool, &heap);
        // The pool's members are the title's render targets and depth
        // buffers; with a host copy each they are committed and tagged by
        // `crate::resource` (`residency::for_texture_flags`), placed here
        // they take their heap's priority, which is theirs (high) unless
        // turned off (`residency::alias_pool`, CLANCY_RESIDENCY_ALIAS_POOL=0).
        if crate::residency::alias_pool() {
            crate::residency::set_heap(&host.device, &heap, crate::residency::Priority::Critical);
        }
        crate::host::name(&heap, || format!("the alias pool {:#x}+{:#x}, heap {n}", range.0, range.1 - range.0));
        held += desc.SizeInBytes;
        heaps.push(heap);
    }
    COUNT[LAID_OUT].fetch_add(1, Relaxed);
    LAST[0].store(ones.len() as u64, Relaxed);
    LAST[1].store(own, Relaxed);
    LAST[2].store(held, Relaxed);
    tracing::debug!(
        "alias pool: {:#x}+{:#x} laid out on the host: {} members of {} with pages under them, {} MB with memory of its \
         own each, {} MB in {} heap(s), members overlapping only where the title has them share a page",
        range.0,
        range.1 - range.0,
        ones.len(),
        members.range(range.0..range.1).count(),
        own >> 20,
        held >> 20,
        heaps.len(),
    );
    let places = ones
        .iter()
        .enumerate()
        .map(|(i, o)| (o.address, Place { heap: o.heap, offset: offsets[i], desc: o.desc }))
        .collect();
    Ok(Layout { apart: false, range, placement, heaps, places })
}

/// The part of the smaller one's pages two members of the pool must share on
/// the title's side to overlap on the host (`CLANCY_ALIAS_SHARE_MIN`, 0 to 1).
/// See [`lay_out`].
///
/// By default 1 (all of them) on a card with 10 GiB of its own or more, 0 (any page
/// shared, as before 1.5.2) under that ([`share_min_for_card`]). With any page shared, the colour
/// copy of the scene the water reads in the next frame (2560x1440
/// R11G11B10, six mips) overlapped, as one range of the heap, the whole of
/// members the title has it share 13 to 99% of its pages with, and the
/// water's edge took texels of them (coloured dots along every waterline,
/// RX 7800 XT, `cap-water*`, gone with 1 and with `CLANCY_ALIAS_SHARE=0`).
/// The heap at 1440p native, the same place: 1129 MB at 0, 1219 at 0.5,
/// 1760 at 0.9, 2045 at 1; 3391 with memory of its own each.
/// Whether `format` is one of the formats `CLANCY_ALIAS_WHOLE` names (none by default): its members overlap
/// another only where the title shares all of the smaller one's pages.
fn whole_format(format: i32) -> bool {
    static NAMED: std::sync::OnceLock<Vec<i32>> = std::sync::OnceLock::new();
    NAMED.get_or_init(|| formats_named(std::env::var("CLANCY_ALIAS_WHOLE").ok().as_deref(), &[])).contains(&format)
}

/// Whether `format` is one of the formats whose members have memory of their own
/// (`CLANCY_ALIAS_OWN`, else R11G11B10, 26, on every card).
///
/// That is the colour copy of the scene the water reads in the next frame. Shared with
/// another member it took that one's texels at its edge: dots along waterlines. Sharing only
/// where the title shares all of the smaller one's pages (`CLANCY_ALIAS_SHARE_MIN=1`, then
/// `CLANCY_ALIAS_WHOLE=26`) kept it clean on the RX 7800 XT, not on an RX 9070 XT 16 GB (fewer
/// dots, still there), whose dots went only with no sharing at all (`CLANCY_ALIAS_SHARE=0`):
/// even a whole overlap the title asks for is not safe there, the texel layout of the PC's not
/// being the console's. Its own memory costs the copy's size (~20 MB at 1440p).
fn own_format(format: i32) -> bool {
    static NAMED: std::sync::OnceLock<Vec<i32>> = std::sync::OnceLock::new();
    NAMED.get_or_init(|| formats_named(std::env::var("CLANCY_ALIAS_OWN").ok().as_deref(), &[26])).contains(&format)
}

/// DXGI format numbers by commas or spaces (empty, or no number: none); `default` when the
/// variable is not set.
fn formats_named(var: Option<&str>, default: &[i32]) -> Vec<i32> {
    match var {
        None => default.to_vec(),
        Some(v) => v.split(|c: char| c == ',' || c.is_whitespace()).filter_map(|w| w.trim().parse::<i32>().ok()).collect(),
    }
}

#[test]
fn the_water_copy_has_its_own_memory_by_default_and_the_variables_win() {
    assert_eq!(formats_named(None, &[26]), vec![26]);
    assert_eq!(formats_named(None, &[]), Vec::<i32>::new());
    assert_eq!(formats_named(Some(""), &[26]), Vec::<i32>::new());
    assert_eq!(formats_named(Some("26, 10 24"), &[26]), vec![26, 10, 24]);
    assert_eq!(formats_named(Some("none"), &[26]), Vec::<i32>::new());
}

fn share_min() -> f64 {
    static MIN: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *MIN.get_or_init(|| {
        std::env::var("CLANCY_ALIAS_SHARE_MIN")
            .ok()
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .map_or_else(
                || share_min_for_card(crate::host::host().map_or(0, |h| h.adapter_memory())),
                |v| v.clamp(0.0, 1.0),
            )
    })
}

/// [`share_min`]'s default for a card of `physical` bytes of its own: 1 at 10 GiB or more,
/// 0 under (and with no figure). All pages shared costs about 0.9 GB of card memory (1129 to
/// 2045 MB at 1440p), and on 8 GB cards the device-removed reports (#3, #36, #39, RX 6600)
/// had the card's memory past its budget: there the dots at waterlines are kept as in 1.5.1
/// rather than that memory (the user's choice, 8 December).
fn share_min_for_card(physical: u64) -> f64 {
    if physical >= 10 << 30 { 1.0 } else { 0.0 }
}

/// The size and alignment of a texture of `desc` made castable to `casts`,
/// where there are any and the host has the call that says.
fn castable_info(host: &crate::host::Host, desc: &D3D12_RESOURCE_DESC, casts: &[u32]) -> Option<(u64, u64)> {
    use windows::Win32::Graphics::Direct3D12::{D3D12_MIP_REGION, D3D12_RESOURCE_DESC1, ID3D12Device12};
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
    use windows::core::Interface;
    if casts.is_empty() {
        return None;
    }
    let device: ID3D12Device12 = host.device.cast().ok()?;
    let desc1 = D3D12_RESOURCE_DESC1 {
        Dimension: desc.Dimension,
        Alignment: desc.Alignment,
        Width: desc.Width,
        Height: desc.Height,
        DepthOrArraySize: desc.DepthOrArraySize,
        MipLevels: desc.MipLevels,
        Format: desc.Format,
        SampleDesc: desc.SampleDesc,
        Layout: desc.Layout,
        Flags: desc.Flags,
        SamplerFeedbackMipRegion: D3D12_MIP_REGION::default(),
    };
    let formats: Vec<DXGI_FORMAT> = casts.iter().map(|&f| DXGI_FORMAT(f as i32)).collect();
    let (count, list) = (formats.len() as u32, formats.as_ptr());
    // SAFETY: one description, its one list of `count` formats.
    let info = unsafe { device.GetResourceAllocationInfo3(0, 1, &desc1, Some(&count), Some(&list), None) };
    (info.SizeInBytes != u64::MAX && info.Alignment != 0).then_some((info.SizeInBytes, info.Alignment))
}

/// The diagnostics report's line.
#[cfg(feature = "diagnostics")]
pub(crate) fn report() {
    let c: [u64; COUNTS] = std::array::from_fn(|i| COUNT[i].load(Relaxed));
    let members = state().as_ref().map_or(0, |s| s.members.len());
    tracing::debug!(
        "memory of the alias pool, shared on the host (on: {}): {members} title objects in it now; layouts made {}, the last \
         of {} members, {} MB with memory of its own each, {} MB in its heaps; host copies placed in a heap since the start: \
         {} textures, {} buffers; made with memory of their own: {} not in the layout (made after it), {} of another \
         description than laid out, {} whose placement the host refused (each expected 0); layouts put off because the \
         pages' table was busy {}, heaps refused {}",
        u8::from(crate::cardmem::share_pool()),
        c[LAID_OUT],
        LAST[0].load(Relaxed),
        LAST[1].load(Relaxed) >> 20,
        LAST[2].load(Relaxed) >> 20,
        c[PLACED_TEXTURES],
        c[PLACED_BUFFERS],
        c[LATE],
        c[UNLIKE],
        c[REFUSED],
        c[BUSY],
        c[NO_HEAP],
    );
}

#[cfg(test)]
mod share_min_tests {
    use super::share_min_for_card;

    #[test]
    fn all_pages_on_cards_of_ten_gib_or_more_any_page_under() {
        assert_eq!(share_min_for_card(16 << 30), 1.0);
        assert_eq!(share_min_for_card(10 << 30), 1.0);
        assert_eq!(share_min_for_card((8 << 30) - (46 << 20)), 0.0);
        assert_eq!(share_min_for_card(0), 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_least_spare_of_the_flags_alignment_and_size_is_taken() {
        let rt = D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES;
        let any = D3D12_HEAP_FLAG_NONE;
        let spares = [(1128 << 20, 64 << 10, any), (820 << 20, 64 << 10, any), (2000 << 20, 64 << 10, rt)];
        let want = |size: u64, alignment: u64, flags| D3D12_HEAP_DESC {
            SizeInBytes: size,
            Alignment: alignment,
            Flags: flags,
            ..Default::default()
        };
        // Quality after native: the smaller one that fits.
        assert_eq!(best_spare(&spares, &want(800 << 20, 64 << 10, any)), Some(1));
        // Native after quality: only the native-sized one.
        assert_eq!(best_spare(&spares, &want(1100 << 20, 64 << 10, any)), Some(0));
        // Larger than any of its flags, or a larger alignment: none.
        assert_eq!(best_spare(&spares, &want(1200 << 20, 64 << 10, any)), None);
        assert_eq!(best_spare(&spares, &want(100 << 20, 4 << 20, any)), None);
        // Another kind's flags: only its own.
        assert_eq!(best_spare(&spares, &want(100 << 20, 64 << 10, rt)), Some(2));
    }
}

#[cfg(test)]
mod bytes_in_common_tests {
    use super::{bytes_in_common, overlap};

    #[test]
    fn members_overlap_by_no_more_than_the_bytes_they_share_on_the_console() {
        // Two pages. Page A: member 0 has all 64 KiB, member 1 its first 16 KiB. Page B: member
        // 1 alone. Member 2 shares no byte with anyone (its own page).
        let a = vec![(0usize, 0usize, 0x10000usize), (1, 0, 0x4000)];
        let b = vec![(1usize, 0usize, 0x10000usize)];
        let c = vec![(2usize, 0usize, 0x8000usize)];
        // Host copies the size of the title's, but member 1's twice as large on the host.
        let sizes = [(0x10000u64, 0x10000u64), (0x28000, 0x14000), (0x8000, 0x8000)];
        let room = bytes_in_common([a, b, c].iter(), &sizes);
        // 16 KiB in common: 16 KiB of member 0's copy, 32 KiB of member 1's; the smaller.
        assert_eq!(room[0][1], 0x4000);
        assert_eq!(room[1][0], 0x4000);
        assert_eq!(room[0][2], 0);
        assert_eq!(room[2][1], 0);
        assert_eq!(overlap(0, 0x10000, 0xC000, 0x20000), 0x4000);
        assert_eq!(overlap(0, 0x10000, 0x10000, 0x20000), 0);
    }
}
