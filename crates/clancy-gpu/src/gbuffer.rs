//! GTA VI G-buffer MRT discovery and one-shot GPU readback dumper
//! (`CLANCY_GBUFFER_DUMP`).
//!
//! When `CLANCY_GBUFFER_DUMP` is unset (the default), [`enabled`] is a single
//! `OnceLock` load with zero locks and zero allocations.
//!
//! When enabled (`CLANCY_GBUFFER_DUMP=1` or `CLANCY_GBUFFER_DUMP=<folder>`):
//! 1. [`note_targets`] (called from `crate::draw` on `OMSetRenderTargets`)
//!    records every multi-render-target pass (`targets.len() >= 2`) bound in
//!    the current frame: RTV/DSV title pointers, DXGI formats, dimensions, and
//!    bind counts.
//! 2. [`finish_frame`] (called from `crate::dlss::dispatch` right
//!    before NGX evaluation) waits until the world is live
//!    (`dispatch >= 120` and a render-resolution MRT pass with at least 3 RTVs
//!    was seen in the frame), logs every distinct render-resolution MRT pass,
//!    and performs a **one-shot** GPU copy of the primary G-buffer MRT pass
//!    (all RTVs, DSV depth plane, optional stencil plane) plus the upscaler's
//!    `color`, `depth`, and `vectors` into D3D12 readback buffers.
//! 3. Once the command list's GPU execution finishes, a background worker writes
//!    raw `.bin` files and `manifest.json` (format, dimensions, row pitch,
//!    pointer aliases) into the dump folder for offline channel inspection.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use crate::barriers::{
    ACCESS_COMMON, ACCESS_SHADER_RESOURCE, ACCESS_UNORDERED_ACCESS, LAYOUT_COMMON,
    LAYOUT_UNORDERED_ACCESS, SYNC_ALL,
};
use crate::host::HostList;
use crate::object::This;
use crate::resource::HostTexture;

/// Minimum upscale dispatches before triggering the one-shot G-buffer dump
/// (skips boot/menu frames so the 3D world G-buffer is active).
pub(crate) const MIN_DISPATCHES: u64 = 120;

/// Minimum colour render targets required for a pass to qualify as the primary
/// deferred G-buffer pass.
pub(crate) const MIN_GBUFFER_RTVS: usize = 3;

/// Upper bound on distinct MRT passes retained per frame to bound memory even
/// under unusual command-list patterns.
const MAX_PASSES_PER_FRAME: usize = 128;

/// Resolved output directory if `CLANCY_GBUFFER_DUMP` is enabled, else `None`.
fn dump_dir() -> Option<&'static PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let val = std::env::var("CLANCY_GBUFFER_DUMP").ok();
        let capture = std::env::var("CLANCY_CAPTURE").ok();
        let dir = parse_dump_env(val.as_deref(), capture.as_deref());
        if let Some(ref path) = dir {
            tracing::info!(
                path = %path.display(),
                min_dispatches = MIN_DISPATCHES,
                min_rtvs = MIN_GBUFFER_RTVS,
                "gbuffer: CLANCY_GBUFFER_DUMP enabled (one-shot MRT discovery & readback)"
            );
        }
        dir
    })
    .as_ref()
}

/// Parses `CLANCY_GBUFFER_DUMP` (with optional `CLANCY_CAPTURE` fallback when
/// set to a truthy boolean flag like `"1"` or `"true"`).
fn parse_dump_env(val: Option<&str>, capture_dir: Option<&str>) -> Option<PathBuf> {
    let raw = val?.trim();
    if raw.is_empty() {
        return None;
    }
    if raw.eq_ignore_ascii_case("0")
        || raw.eq_ignore_ascii_case("off")
        || raw.eq_ignore_ascii_case("false")
        || raw.eq_ignore_ascii_case("no")
    {
        return None;
    }
    if raw == "1"
        || raw.eq_ignore_ascii_case("on")
        || raw.eq_ignore_ascii_case("true")
        || raw.eq_ignore_ascii_case("yes")
    {
        if let Some(cap) = capture_dir.map(str::trim).filter(|s| !s.is_empty()) {
            return Some(PathBuf::from(cap).join("gbuffer"));
        }
        return Some(PathBuf::from("gbuffer-dump"));
    }
    Some(PathBuf::from(raw))
}

/// Whether G-buffer MRT discovery and one-shot dumping is active.
///
/// Fast path when `CLANCY_GBUFFER_DUMP` is unset: a single `OnceLock` check
/// with zero locks and zero allocations.
#[inline]
pub(crate) fn enabled() -> bool {
    dump_dir().is_some()
}

/// Whether `crate::draw::targets_viewed` should record MRT passes for either
/// one-shot dumping (`CLANCY_GBUFFER_DUMP`) or live DLSS Ray Reconstruction.
#[inline]
pub(crate) fn should_track() -> bool {
    enabled() || crate::dlssd::active() || crate::dlssd::requested()
}

/// Title resource pointers for the 3 primary GTA VI RAGE G-buffer MRTs
/// needed by DLSS Ray Reconstruction (Pass 3 `rtv0..2`):
/// - `diffuse`: `t160` (`R8G8B8A8_TYPELESS`/UNORM/SRGB, sRGB diffuse albedo + alpha)
/// - `normal_roughness`: `t140` (`R8G8B8A8_UNORM`, `.x`=smoothness, `.yzw`=12:12 oct normal)
/// - `specular`: `te0` (`R8G8B8A8_UNORM`, double-sqrt perceptual specular F0)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FrameTargets {
    pub diffuse: This,
    pub normal_roughness: This,
    pub specular: This,
}

/// Camera world-space basis and projection focal scales for reconstructing
/// per-pixel view rays during `EnvBRDFApprox2` specular albedo integration.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CameraBasis {
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub back: [f32; 3],
    pub scale_x: f32,
    pub scale_y: f32,
}

/// Unpacked linear float G-buffer textures produced by [`unpack_frame`] for
/// direct consumption by `crate::dlssd::Feature::evaluate`
/// (`RoughnessMode::PackedInNormalsW`, roughness packed in `normals.w`).
#[derive(Clone)]
pub(crate) struct UnpackedBuffers {
    pub diffuse_albedo: ID3D12Resource,
    pub specular_albedo: ID3D12Resource,
    pub normals: ID3D12Resource,
    pub specular_hit_distance: Option<ID3D12Resource>,
    pub reactive_mask: Option<ID3D12Resource>,
}

/// Metadata captured for a bound render target or depth-stencil texture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TargetInfo {
    pub(crate) title_ptr: usize,
    pub(crate) format: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) mip_levels: u16,
    pub(crate) array_size: u16,
    pub(crate) sample_count: u32,
}

/// A distinct multi-render-target binding (`rtvs.len() >= 2`) seen in a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MrtPass {
    pub(crate) rtvs: Vec<TargetInfo>,
    pub(crate) depth: Option<TargetInfo>,
    pub(crate) bind_count: u32,
    pub(crate) first_seen: u32,
}

impl MrtPass {
    fn matches_ptrs(&self, targets: &[usize], depth: usize) -> bool {
        let depth_matches = self.depth.as_ref().map_or(0, |d| d.title_ptr) == depth;
        depth_matches
            && self.rtvs.len() == targets.len()
            && self.rtvs.iter().zip(targets).all(|(t, &p)| t.title_ptr == p)
    }

    /// True when every RTV in this pass is single-sampled and matches `render`.
    pub(crate) fn matches_render(&self, render: [u32; 2]) -> bool {
        !self.rtvs.is_empty()
            && self
                .rtvs
                .iter()
                .all(|t| t.width == render[0] && t.height == render[1] && t.sample_count <= 1)
    }
}

/// Maximum consecutive frames a cached G-buffer target set may bridge before
/// expiring (covers 1-2 frames of worker-thread Pass-3 / dispatch ordering
/// jitter while preventing stale alias-pool reads during menus/loading).
const MAX_CACHE_MISS_STREAK: u32 = 2;

#[derive(Default)]
struct FrameState {
    passes: Vec<MrtPass>,
    next_order: u32,
    /// Last validated `(render, [rtv0, rtv1, rtv2])` G-buffer target set.
    last_targets: Option<([u32; 2], [usize; 3])>,
    /// Consecutive `finish_frame` misses since the last strict G-buffer hit.
    cache_miss_streak: u32,
}

impl FrameState {
    fn record_hit(&mut self, render: [u32; 2], ptrs: [usize; 3]) {
        self.last_targets = Some((render, ptrs));
        self.cache_miss_streak = 0;
    }

    fn take_cached_on_miss(&mut self, render: [u32; 2]) -> Option<[usize; 3]> {
        self.cache_miss_streak = self.cache_miss_streak.saturating_add(1);
        if self.cache_miss_streak > MAX_CACHE_MISS_STREAK {
            self.last_targets = None;
            return None;
        }
        self.last_targets
            .filter(|(cached_render, _)| *cached_render == render)
            .map(|(_, ptrs)| ptrs)
    }
}

static FRAME: Mutex<FrameState> = Mutex::new(FrameState {
    passes: Vec::new(),
    next_order: 0,
    last_targets: None,
    cache_miss_streak: 0,
});
static DISPATCH_COUNT: AtomicU64 = AtomicU64::new(0);
static DUMPED: AtomicBool = AtomicBool::new(false);

fn describe_title_target(ptr: usize) -> TargetInfo {
    if let Some(tex) = crate::resource::host_resource(ptr as This) {
        // SAFETY: live host resource owned by the title resource table.
        let desc = unsafe { tex.GetDesc() };
        TargetInfo {
            title_ptr: ptr,
            format: desc.Format.0 as u32,
            width: desc.Width as u32,
            height: desc.Height,
            mip_levels: desc.MipLevels,
            array_size: desc.DepthOrArraySize,
            sample_count: desc.SampleDesc.Count,
        }
    } else {
        TargetInfo {
            title_ptr: ptr,
            format: 0,
            width: 0,
            height: 0,
            mip_levels: 0,
            array_size: 0,
            sample_count: 0,
        }
    }
}

/// Records an `OMSetRenderTargets` binding from `crate::draw::targets_viewed`.
///
/// Must only be called when [`should_track`] is true. Ignores single-target
/// passes (`targets.len() < 2`) and becomes a relaxed atomic no-op once the
/// one-shot dump has completed unless DLSS-RR is active or requested.
pub(crate) fn note_targets(targets: &[usize], depth: usize) {
    if targets.len() < 2 {
        return;
    }
    let rr_needed = crate::dlssd::active() || crate::dlssd::requested();
    let dump_needed = enabled() && !DUMPED.load(Ordering::Relaxed);
    if !dump_needed && !rr_needed {
        return;
    }
    // Fast path: if this exact (targets, depth) set was already recorded in
    // this frame, just bump its bind count without calling `GetDesc()`.
    {
        let mut frame = FRAME.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = frame.passes.iter_mut().find(|p| p.matches_ptrs(targets, depth)) {
            existing.bind_count = existing.bind_count.saturating_add(1);
            return;
        }
        if frame.passes.len() >= MAX_PASSES_PER_FRAME {
            return;
        }
    }

    // First time seeing this MRT pass in this frame: query descriptors outside
    // the frame mutex.
    let rtvs: Vec<TargetInfo> = targets.iter().copied().map(describe_title_target).collect();
    let depth_info = (depth != 0).then(|| describe_title_target(depth));

    let mut frame = FRAME.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = frame.passes.iter_mut().find(|p| p.matches_ptrs(targets, depth)) {
        existing.bind_count = existing.bind_count.saturating_add(1);
        return;
    }
    if frame.passes.len() >= MAX_PASSES_PER_FRAME {
        return;
    }
    let first_seen = frame.next_order;
    frame.next_order = frame.next_order.saturating_add(1);
    frame.passes.push(MrtPass {
        rtvs,
        depth: depth_info,
        bind_count: 1,
        first_seen,
    });
}

/// Selects the primary G-buffer MRT pass from `passes` matching `render`
/// resolution.
///
/// Qualification:
/// - `rtvs.len() >= MIN_GBUFFER_RTVS` (at least 3 colour targets)
/// - Every RTV matches `render[0] x render[1]` and is single-sampled
///
/// Ranking (highest wins):
/// 1. Largest RTV count
/// 2. Has a bound depth buffer (`depth.is_some()`)
/// 3. Highest `bind_count` (main geometry pass binds many draws)
/// 4. Earliest `first_seen` order (deterministic tie-break)
pub(crate) fn select_primary_pass(passes: &[MrtPass], render: [u32; 2]) -> Option<usize> {
    if render[0] == 0 || render[1] == 0 {
        return None;
    }
    passes
        .iter()
        .enumerate()
        .filter(|(_, p)| p.rtvs.len() >= MIN_GBUFFER_RTVS && p.matches_render(render))
        .max_by(|(_, a), (_, b)| {
            a.rtvs
                .len()
                .cmp(&b.rtvs.len())
                .then_with(|| a.depth.is_some().cmp(&b.depth.is_some()))
                .then_with(|| a.bind_count.cmp(&b.bind_count))
                .then_with(|| b.first_seen.cmp(&a.first_seen))
        })
        .map(|(idx, _)| idx)
}

/// Returns whether a dump should fire for `(dispatch_count, passes, render)`.
fn should_trigger_dump(dispatch_count: u64, passes: &[MrtPass], render: [u32; 2]) -> Option<usize> {
    if dispatch_count < MIN_DISPATCHES {
        return None;
    }
    select_primary_pass(passes, render)
}

/// True for the RGBA8 formats RAGE uses on G-buffer targets `rtv0..2`
/// (`R8G8B8A8_TYPELESS`, `R8G8B8A8_UNORM`, `R8G8B8A8_UNORM_SRGB`).
fn is_gbuffer_rgba8(fmt: u32) -> bool {
    matches!(fmt, 27 | 28 | 29)
}

/// Selects the GTA VI RAGE G-buffer MRT pass from `passes` for live DLSS-RR
/// unpacking, matching Pass 3's empirically verified fingerprint:
/// - `matches_render(render)` and `rtvs.len() >= 3`
/// - `rtvs[0..3]` formats in `[27, 28, 29]` (`R8G8B8A8_TYPELESS/UNORM/SRGB`)
/// - `rtvs[4] == vectors` (Pass 3 velocity slot) OR `depth == dsv` (Pass 3 / Pass 5)
///
/// Never falls back to non-RGBA8 passes (such as Pass 4 or Pass 6), which would
/// feed invalid data into the octahedral normal / F0 / sRGB unpack shader.
pub(crate) fn select_gbuffer_pass(
    passes: &[MrtPass],
    render: [u32; 2],
    depth: This,
    vectors: This,
) -> Option<usize> {
    if render[0] == 0 || render[1] == 0 {
        return None;
    }
    let depth_ptr = depth as usize;
    let vectors_ptr = vectors as usize;

    passes
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            if p.rtvs.len() < MIN_GBUFFER_RTVS || !p.matches_render(render) {
                return false;
            }
            if !p.rtvs[..3].iter().all(|t| is_gbuffer_rgba8(t.format)) {
                return false;
            }
            let has_vectors = vectors_ptr != 0
                && p.rtvs.get(4).is_some_and(|t| t.title_ptr == vectors_ptr);
            let has_depth = depth_ptr != 0
                && p.depth.as_ref().is_some_and(|d| d.title_ptr == depth_ptr);
            has_vectors || has_depth
        })
        .max_by(|(_, a), (_, b)| {
            let a_vec = vectors_ptr != 0
                && a.rtvs.get(4).is_some_and(|t| t.title_ptr == vectors_ptr);
            let b_vec = vectors_ptr != 0
                && b.rtvs.get(4).is_some_and(|t| t.title_ptr == vectors_ptr);
            let a_dep = depth_ptr != 0
                && a.depth.as_ref().is_some_and(|d| d.title_ptr == depth_ptr);
            let b_dep = depth_ptr != 0
                && b.depth.as_ref().is_some_and(|d| d.title_ptr == depth_ptr);
            a_vec
                .cmp(&b_vec)
                .then_with(|| a_dep.cmp(&b_dep))
                .then_with(|| a.rtvs.len().cmp(&b.rtvs.len()))
                .then_with(|| a.bind_count.cmp(&b.bind_count))
                .then_with(|| b.first_seen.cmp(&a.first_seen))
        })
        .map(|(idx, _)| idx)
}

/// Validates that a cached `[rtv0, rtv1, rtv2]` set still resolves to live
/// single-sampled RGBA8 textures of exact `render` dimensions.
fn validate_cached_targets(ptrs: [usize; 3], render: [u32; 2]) -> Option<FrameTargets> {
    if ptrs.contains(&0) {
        return None;
    }
    for ptr in ptrs {
        let tex = crate::resource::host_resource(ptr as This)?;
        // SAFETY: live host resource owned by the title resource table.
        let desc = unsafe { tex.GetDesc() };
        if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
            || desc.Width as u32 != render[0]
            || desc.Height != render[1]
            || desc.SampleDesc.Count != 1
            || !is_gbuffer_rgba8(desc.Format.0 as u32)
        {
            return None;
        }
    }
    Some(FrameTargets {
        diffuse: ptrs[0] as This,
        normal_roughness: ptrs[1] as This,
        specular: ptrs[2] as This,
    })
}

/// Drains this frame's recorded MRT passes at `dlss::dispatch`, triggers the
/// one-shot `CLANCY_GBUFFER_DUMP` readback if armed, and returns the 3 primary
/// G-buffer target pointers for DLSS-RR unpacking (falling back to the last
/// validated render-resolution targets for at most [`MAX_CACHE_MISS_STREAK`]
/// consecutive misses to bridge worker-thread Pass-3 / dispatch jitter).
pub(crate) fn finish_frame(
    list: &HostList,
    render: [u32; 2],
    color: This,
    depth: This,
    vectors: This,
) -> Option<FrameTargets> {
    let passes = {
        let mut frame = FRAME.lock().unwrap_or_else(|e| e.into_inner());
        frame.next_order = 0;
        std::mem::take(&mut frame.passes)
    };

    if let Some(out_dir) = dump_dir()
        && !DUMPED.load(Ordering::Relaxed)
    {
        let dispatch = DISPATCH_COUNT.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        if let Some(primary_idx) = should_trigger_dump(dispatch, &passes, render)
            && !DUMPED.swap(true, Ordering::AcqRel)
        {
            run_one_shot_dump(list, render, color, depth, vectors, dispatch, &passes, primary_idx, out_dir);
        }
    }

    if let Some(idx) = select_gbuffer_pass(&passes, render, depth, vectors) {
        let pass = &passes[idx];
        let rtv0 = pass.rtvs.first()?.title_ptr;
        let rtv1 = pass.rtvs.get(1)?.title_ptr;
        let rtv2 = pass.rtvs.get(2)?.title_ptr;
        if rtv0 != 0 && rtv1 != 0 && rtv2 != 0 {
            let mut frame = FRAME.lock().unwrap_or_else(|e| e.into_inner());
            frame.record_hit(render, [rtv0, rtv1, rtv2]);
            return Some(FrameTargets {
                diffuse: rtv0 as This,
                normal_roughness: rtv1 as This,
                specular: rtv2 as This,
            });
        }
    }

    let cached_ptrs = {
        let mut frame = FRAME.lock().unwrap_or_else(|e| e.into_inner());
        frame.take_cached_on_miss(render)
    }?;
    if let Some(targets) = validate_cached_targets(cached_ptrs, render) {
        return Some(targets);
    }
    // Cached pointers are no longer valid (freed/resized): clear the cache.
    let mut frame = FRAME.lock().unwrap_or_else(|e| e.into_inner());
    if frame.last_targets == Some((render, cached_ptrs)) {
        frame.last_targets = None;
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn run_one_shot_dump(
    list: &HostList,
    render: [u32; 2],
    color: This,
    depth: This,
    vectors: This,
    dispatch: u64,
    passes: &[MrtPass],
    primary_idx: usize,
    out_dir: &PathBuf,
) {
    let render_passes: Vec<(usize, &MrtPass)> = passes
        .iter()
        .enumerate()
        .filter(|(_, p)| p.matches_render(render))
        .collect();

    log_render_mrt_summary(dispatch, render, &passes, &render_passes, primary_idx, out_dir);

    let Some(host) = crate::host::host() else {
        tracing::warn!("gbuffer: host device unavailable; skipping readback dump");
        return;
    };

    let primary = &passes[primary_idx];
    let mut entries: Vec<ReadbackEntry> = Vec::new();

    // 1. Copy all RTVs of the primary render-resolution MRT pass.
    for (i, rtv) in primary.rtvs.iter().enumerate() {
        let name = format!("gbuffer_rtv{i}");
        if let Some(copy) = crate::resource::host_copy(rtv.title_ptr as This) {
            if let Some(entry) = copy_host_texture(
                &host.device,
                list,
                &copy,
                0,
                name,
                "gbuffer_rtv",
                rtv.title_ptr,
            ) {
                entries.push(entry);
            }
        } else {
            tracing::warn!(
                name,
                title_ptr = format_args!("{:#x}", rtv.title_ptr),
                "gbuffer: primary MRT RTV has no host copy; skipped"
            );
        }
    }

    // 2. Copy the primary MRT pass's DSV (depth plane, plus stencil plane if 2-plane).
    if let Some(dsv) = &primary.depth {
        if let Some(copy) = crate::resource::host_copy(dsv.title_ptr as This) {
            if let Some(entry) = copy_host_texture(
                &host.device,
                list,
                &copy,
                0,
                "gbuffer_dsv".to_owned(),
                "gbuffer_dsv",
                dsv.title_ptr,
            ) {
                entries.push(entry);
            }
            // If this is a 2-plane depth-stencil texture (mip=1, array=1),
            // also capture plane 1 (stencil / material classification bits).
            if copy.shape() == [1, 1, 2]
                && let Some(entry) = copy_host_texture(
                    &host.device,
                    list,
                    &copy,
                    1,
                    "gbuffer_dsv_stencil".to_owned(),
                    "gbuffer_dsv_stencil",
                    dsv.title_ptr,
                )
            {
                entries.push(entry);
            }
        } else {
            tracing::warn!(
                title_ptr = format_args!("{:#x}", dsv.title_ptr),
                "gbuffer: primary MRT DSV has no host copy; skipped"
            );
        }
    }

    // 3. Copy upscaler inputs (color, depth, motion vectors) through the same
    //    `host_copy` -> `layout_of_now` -> `barriers::around` path so textures
    //    in `LAYOUT_DIRECT_QUEUE_SHADER_RESOURCE` (or any non-copy-source
    //    layout) are bracketed symmetrically.
    for (name, role, title_ptr) in [
        ("upscale_color", "upscale_color", color),
        ("upscale_depth", "upscale_depth", depth),
        ("upscale_vectors", "upscale_vectors", vectors),
    ] {
        if let Some(copy) = crate::resource::host_copy(title_ptr) {
            if let Some(entry) = copy_host_texture(
                &host.device,
                list,
                &copy,
                0,
                name.to_owned(),
                role,
                title_ptr as usize,
            ) {
                entries.push(entry);
            }
        } else {
            tracing::warn!(
                name,
                title_ptr = format_args!("{:#x}", title_ptr as usize),
                "gbuffer: upscaler input has no host copy; skipped"
            );
        }
    }

    // 4. Copy RT reflection specular hit-distance texture (if captured).
    if let Some(held) = take_hit_distance() {
        let title_ptr = held.get() as usize;
        match (
            crate::dlss::input_resource(list, held.get()),
            crate::resource::host_copy(held.get()),
        ) {
            (Some(hit_tex), Some(copy)) => {
                // SAFETY: live host resource owned by `held`.
                let desc = unsafe { hit_tex.GetDesc() };
                if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
                    || desc.SampleDesc.Count != 1
                {
                    tracing::warn!(
                        title_ptr = format_args!("{title_ptr:#x}"),
                        dim = desc.Dimension.0,
                        samples = desc.SampleDesc.Count,
                        "gbuffer: hit-distance texture is non-2D or multisampled; skipped"
                    );
                } else {
                    // Only bracket if `hit_tex` is `copy.texture` and its known
                    // layout is non-UNDEFINED and lacks `ACCESS_COPY_SOURCE`.
                    // Otherwise (e.g. `None` / `LAYOUT_UNDEFINED` because
                    // `6d7fe7745ab9c6d8` ran on another list, or an alias copy),
                    // order with `Wait::CopyBefore` / `Wait::CopyAfter` without
                    // discarding contents.
                    let same_resource = std::ptr::eq(hit_tex.as_raw(), copy.texture.as_raw());
                    let bracket = if same_resource && copy.rest().is_none() {
                        list.layout_of_now(&copy, 0)
                            .filter(|&l| {
                                l != crate::barriers::LAYOUT_UNDEFINED
                                    && !crate::barriers::holds(
                                        l,
                                        crate::barriers::ACCESS_COPY_SOURCE,
                                    )
                            })
                            .map(|l| {
                                crate::barriers::around(
                                    &copy.texture,
                                    FIRST_SUBRESOURCE,
                                    l,
                                    crate::barriers::ACCESS_COPY_SOURCE,
                                )
                            })
                    } else {
                        None
                    };

                    if let Some([to, _]) = bracket {
                        crate::barriers::record_textures(&list.list, std::slice::from_ref(&to));
                    } else {
                        crate::barriers::wait(list, crate::barriers::Wait::CopyBefore);
                    }

                    let copied = record_readback_copy(&host.device, &list.list, hit_tex, 0);

                    if let Some([_, back]) = bracket {
                        crate::barriers::record_textures(&list.list, std::slice::from_ref(&back));
                    } else {
                        crate::barriers::wait(list, crate::barriers::Wait::CopyAfter);
                    }

                    if let Some((buffer, footprint, num_rows, row_size_bytes, total_bytes)) = copied
                    {
                        tracing::info!(
                            width = footprint.Footprint.Width,
                            height = footprint.Footprint.Height,
                            format = desc.Format.0,
                            format_name = dxgi_format_name(desc.Format.0 as u32),
                            title_ptr = format_args!("{title_ptr:#x}"),
                            "gbuffer: scheduled one-shot readback of RT reflection specular hit-distance"
                        );
                        list.hold(Box::new((held, copy)));
                        list.keep(hit_tex);
                        list.keep(&buffer);
                        entries.push(ReadbackEntry {
                            name: "gbuffer_hit_distance".to_owned(),
                            role: "gbuffer_hit_distance",
                            title_ptr,
                            host_ptr: hit_tex.as_raw() as usize,
                            subresource: 0,
                            resource_format: desc.Format.0 as u32,
                            footprint_format: footprint.Footprint.Format.0 as u32,
                            width: footprint.Footprint.Width,
                            height: footprint.Footprint.Height,
                            row_pitch: footprint.Footprint.RowPitch,
                            num_rows,
                            row_size_bytes,
                            total_bytes,
                            buffer,
                        });
                    } else {
                        tracing::warn!(
                            title_ptr = format_args!("{title_ptr:#x}"),
                            "gbuffer: record_readback_copy failed for gbuffer_hit_distance"
                        );
                    }
                }
            }
            (hit_tex, copy) => {
                tracing::warn!(
                    title_ptr = format_args!("{title_ptr:#x}"),
                    has_input_resource = hit_tex.is_some(),
                    has_host_copy = copy.is_some(),
                    "gbuffer: hit-distance texture missing host copy or input_resource; skipped"
                );
            }
        }
    } else {
        tracing::warn!(
            "gbuffer: take_hit_distance() returned None at dump time; gbuffer_hit_distance skipped"
        );
    }

    if entries.is_empty() {
        tracing::warn!("gbuffer: no textures could be copied for readback; nothing scheduled");
        return;
    }

    let manifest_passes: Vec<ManifestPass> = render_passes
        .iter()
        .map(|&(idx, p)| ManifestPass {
            index: idx,
            is_primary: idx == primary_idx,
            bind_count: p.bind_count,
            rtvs: p.rtvs.clone(),
            depth: p.depth.clone(),
        })
        .collect();

    let meta = DumpMeta {
        dispatch,
        render,
        primary_pass_index: primary_idx,
        total_mrt_passes_in_frame: passes.len(),
        render_passes: manifest_passes,
    };

    // `defer_host` fires at command-list submission time; `hold` drops only
    // after the GPU fence completes and the host list is retired (`clear`).
    // Pairing the two guarantees we never map readback memory before the GPU
    // finishes `CopyTextureRegion`, and lets us retry if the list is reset
    // without ever being submitted.
    let submitted = Arc::new(AtomicBool::new(false));
    {
        let submitted = Arc::clone(&submitted);
        list.defer_host(move || {
            submitted.store(true, Ordering::Release);
        });
    }
    let count = entries.len();
    list.hold(Box::new(PendingDump {
        submitted,
        out_dir: out_dir.clone(),
        meta,
        entries,
    }));
    tracing::info!(
        dispatch,
        textures = count,
        dir = %out_dir.display(),
        "gbuffer: scheduled one-shot readback of primary MRT pass + upscaler inputs"
    );
}

fn log_render_mrt_summary(
    dispatch: u64,
    render: [u32; 2],
    all_passes: &[MrtPass],
    render_passes: &[(usize, &MrtPass)],
    primary_idx: usize,
    out_dir: &Path,
) {
    tracing::info!(
        dispatch,
        render = format_args!("{}x{}", render[0], render[1]),
        matching_mrt_passes = render_passes.len(),
        total_mrt_passes = all_passes.len(),
        primary_pass = primary_idx,
        dump_dir = %out_dir.display(),
        "gbuffer: discovered render-resolution MRT passes"
    );
    for &(idx, pass) in render_passes {
        let mut rtv_summary = String::new();
        for (slot, rtv) in pass.rtvs.iter().enumerate() {
            if slot > 0 {
                rtv_summary.push_str(", ");
            }
            let _ = write!(
                rtv_summary,
                "rtv{slot}={:#x}:{}({}) {}x{}",
                rtv.title_ptr,
                rtv.format,
                dxgi_format_name(rtv.format),
                rtv.width,
                rtv.height,
            );
        }
        let dsv_summary = match &pass.depth {
            Some(d) => format!(
                "{:#x}:{}({}) {}x{}",
                d.title_ptr,
                d.format,
                dxgi_format_name(d.format),
                d.width,
                d.height,
            ),
            None => "none".to_owned(),
        };
        tracing::info!(
            pass = idx,
            primary = idx == primary_idx,
            rtv_count = pass.rtvs.len(),
            binds = pass.bind_count,
            rtvs = %rtv_summary,
            dsv = %dsv_summary,
            "gbuffer: MRT pass"
        );
    }
}

/// Copies subresource `subresource` of a title-managed `HostTexture` into a
/// fresh D3D12 readback buffer, bracketing with symmetric enhanced barriers.
fn copy_host_texture(
    device: &ID3D12Device,
    list: &HostList,
    copy: &Arc<HostTexture>,
    subresource: u32,
    name: String,
    role: &'static str,
    title_ptr: usize,
) -> Option<ReadbackEntry> {
    if copy.rest().is_some() {
        tracing::warn!(
            name,
            "gbuffer: skipping layer-owned legacy-state texture"
        );
        return None;
    }
    let texture = &copy.texture;
    // SAFETY: live host resource.
    let desc = unsafe { texture.GetDesc() };
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || desc.SampleDesc.Count != 1 {
        tracing::warn!(
            name,
            dim = desc.Dimension.0,
            samples = desc.SampleDesc.Count,
            "gbuffer: skipping non-2D or multisampled texture"
        );
        return None;
    }
    let Some(layout) = list.layout_of_now(copy, subresource) else {
        tracing::warn!(name, subresource, "gbuffer: could not resolve current layout; skipped");
        return None;
    };
    if layout == crate::barriers::LAYOUT_UNDEFINED {
        tracing::warn!(name, subresource, "gbuffer: texture is in UNDEFINED layout; skipped");
        return None;
    }

    let bracket = (!crate::barriers::holds(layout, crate::barriers::ACCESS_COPY_SOURCE)).then(|| {
        crate::barriers::around(
            texture,
            [subresource, 0, 0, 0, 0, 0],
            layout,
            crate::barriers::ACCESS_COPY_SOURCE,
        )
    });

    if let Some([to, _]) = bracket {
        crate::barriers::record_textures(&list.list, std::slice::from_ref(&to));
    } else {
        crate::barriers::wait(list, crate::barriers::Wait::CopyBefore);
    }

    let copied = record_readback_copy(device, &list.list, texture, subresource);

    if let Some([_, back]) = bracket {
        crate::barriers::record_textures(&list.list, std::slice::from_ref(&back));
    } else {
        crate::barriers::wait(list, crate::barriers::Wait::CopyAfter);
    }

    let (buffer, footprint, num_rows, row_size_bytes, total_bytes) = copied?;
    // Keep both the source HostTexture and readback buffer alive across GPU
    // execution.
    list.hold(Box::new(Arc::clone(copy)));
    list.keep(&buffer);

    Some(ReadbackEntry {
        name,
        role,
        title_ptr,
        host_ptr: texture.as_raw() as usize,
        subresource,
        resource_format: desc.Format.0 as u32,
        footprint_format: footprint.Footprint.Format.0 as u32,
        width: footprint.Footprint.Width,
        height: footprint.Footprint.Height,
        row_pitch: footprint.Footprint.RowPitch,
        num_rows,
        row_size_bytes,
        total_bytes,
        buffer,
    })
}

/// Allocates a D3D12 `READBACK` buffer for `subresource` of `texture` and
/// records `CopyTextureRegion` on `cmd`.
fn record_readback_copy(
    device: &ID3D12Device,
    cmd: &ID3D12GraphicsCommandList,
    texture: &ID3D12Resource,
    subresource: u32,
) -> Option<(ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT, u32, u64, u64)> {
    let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
    let mut num_rows = 0u32;
    let mut row_size_bytes = 0u64;
    let mut total_bytes = 0u64;
    // SAFETY: live device and texture; single-subresource footprint query.
    unsafe {
        let desc = texture.GetDesc();
        device.GetCopyableFootprints(
            &desc,
            subresource,
            1,
            0,
            Some(&mut footprint),
            Some(&mut num_rows),
            Some(&mut row_size_bytes),
            Some(&mut total_bytes),
        );
    }
    if total_bytes == 0 || num_rows == 0 {
        return None;
    }

    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_READBACK,
        ..Default::default()
    };
    let buf_desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: total_bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let mut buffer: Option<ID3D12Resource> = None;
    // SAFETY: valid readback buffer creation and copy on an open command list.
    unsafe {
        if let Err(e) = device.CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &buf_desc,
            D3D12_RESOURCE_STATE_COPY_DEST,
            None,
            &mut buffer,
        ) {
            tracing::warn!(error = %e, total_bytes, "gbuffer: failed to create readback buffer");
            return None;
        }
        let buffer = buffer?;
        crate::hostmem::committed(crate::hostmem::Pool::Diagnostics, &heap, &buffer);

        let to = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&buffer),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: footprint,
            },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(texture),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: subresource,
            },
        };
        cmd.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        Some((buffer, footprint, num_rows, row_size_bytes, total_bytes))
    }
}

struct ReadbackEntry {
    name: String,
    role: &'static str,
    title_ptr: usize,
    host_ptr: usize,
    subresource: u32,
    resource_format: u32,
    footprint_format: u32,
    width: u32,
    height: u32,
    row_pitch: u32,
    num_rows: u32,
    row_size_bytes: u64,
    total_bytes: u64,
    buffer: ID3D12Resource,
}

#[derive(Clone, Debug)]
struct ManifestPass {
    index: usize,
    is_primary: bool,
    bind_count: u32,
    rtvs: Vec<TargetInfo>,
    depth: Option<TargetInfo>,
}

#[derive(Clone, Debug)]
struct DumpMeta {
    dispatch: u64,
    render: [u32; 2],
    primary_pass_index: usize,
    total_mrt_passes_in_frame: usize,
    render_passes: Vec<ManifestPass>,
}

#[derive(Clone, Debug)]
struct ManifestFile {
    name: String,
    file: String,
    role: &'static str,
    title_ptr: usize,
    host_ptr: usize,
    subresource: u32,
    resource_format: u32,
    footprint_format: u32,
    width: u32,
    height: u32,
    row_pitch: u32,
    num_rows: u32,
    row_size_bytes: u64,
    total_bytes: u64,
    written: bool,
}

/// Held on `HostList` until after GPU completion (`HostList::clear`).
struct PendingDump {
    submitted: Arc<AtomicBool>,
    out_dir: PathBuf,
    meta: DumpMeta,
    entries: Vec<ReadbackEntry>,
}

impl Drop for PendingDump {
    fn drop(&mut self) {
        if !self.submitted.load(Ordering::Acquire) {
            tracing::warn!(
                "gbuffer: command list holding readbacks was reset without submission; re-arming one-shot dump"
            );
            DUMPED.store(false, Ordering::Release);
            return;
        }
        let entries = std::mem::take(&mut self.entries);
        let out_dir = self.out_dir.clone();
        let meta = self.meta.clone();
        let write = move || flush_dump_to_disk(&out_dir, &meta, entries);
        if let Err(e) = std::thread::Builder::new()
            .name("gbuffer-dump".into())
            .spawn(write)
        {
            tracing::warn!(error = %e, "gbuffer: failed to spawn dump writer thread");
        }
    }
}

fn flush_dump_to_disk(out_dir: &Path, meta: &DumpMeta, entries: Vec<ReadbackEntry>) {
    if let Err(e) = std::fs::create_dir_all(out_dir) {
        tracing::warn!(error = %e, dir = %out_dir.display(), "gbuffer: could not create dump directory");
        return;
    }

    let mut manifest_files = Vec::with_capacity(entries.len());
    let mut written_count = 0usize;

    for entry in entries {
        let filename = format!("{}.bin", entry.name);
        let path = out_dir.join(&filename);
        let padded_len = (entry.row_pitch as usize).saturating_mul(entry.num_rows as usize);
        let mapped_len = padded_len.min(entry.total_bytes as usize);

        let mut written = false;
        let mut ptr = std::ptr::null_mut();
        // SAFETY: the command list that recorded `CopyTextureRegion` into
        // `entry.buffer` has completed on the GPU before `PendingDump::drop`.
        unsafe {
            match entry.buffer.Map(0, None, Some(&mut ptr)) {
                Ok(()) if !ptr.is_null() => {
                    let bytes = std::slice::from_raw_parts(ptr.cast::<u8>(), mapped_len);
                    match write_padded_readback(&path, bytes, padded_len) {
                        Ok(()) => {
                            written = true;
                            written_count += 1;
                        }
                        Err(e) => {
                            tracing::warn!(
                                error = %e,
                                path = %path.display(),
                                "gbuffer: failed to write raw dump file"
                            );
                        }
                    }
                    entry.buffer.Unmap(0, None);
                }
                Ok(()) => {
                    tracing::warn!(name = %entry.name, "gbuffer: readback Map returned null");
                }
                Err(e) => {
                    tracing::warn!(error = %e, name = %entry.name, "gbuffer: readback Map failed");
                }
            }
        }

        manifest_files.push(ManifestFile {
            name: entry.name,
            file: filename,
            role: entry.role,
            title_ptr: entry.title_ptr,
            host_ptr: entry.host_ptr,
            subresource: entry.subresource,
            resource_format: entry.resource_format,
            footprint_format: entry.footprint_format,
            width: entry.width,
            height: entry.height,
            row_pitch: entry.row_pitch,
            num_rows: entry.num_rows,
            row_size_bytes: entry.row_size_bytes,
            total_bytes: entry.total_bytes,
            written,
        });
    }

    let manifest_json = format_manifest_json(meta, &manifest_files);
    let manifest_path = out_dir.join("manifest.json");
    match std::fs::write(&manifest_path, manifest_json) {
        Ok(()) => tracing::info!(
            dir = %out_dir.display(),
            manifest = %manifest_path.display(),
            files_written = written_count,
            files_total = manifest_files.len(),
            "gbuffer: one-shot dump written"
        ),
        Err(e) => tracing::warn!(
            error = %e,
            manifest = %manifest_path.display(),
            "gbuffer: failed to write manifest.json"
        ),
    }
}

/// Writes `bytes` to `path` and zero-pads the final row tail up to
/// `padded_len` (`row_pitch * num_rows`) so offline readers can reshape
/// directly as `(num_rows, row_pitch)` even when D3D12's `total_bytes` omits
/// padding after the last row.
fn write_padded_readback(path: &Path, bytes: &[u8], padded_len: usize) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut file = std::fs::File::create(path)?;
    file.write_all(bytes)?;
    let mut rem = padded_len.saturating_sub(bytes.len());
    if rem > 0 {
        const ZEROS: [u8; 4096] = [0; 4096];
        while rem > 0 {
            let chunk = rem.min(ZEROS.len());
            file.write_all(&ZEROS[..chunk])?;
            rem -= chunk;
        }
    }
    Ok(())
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn format_target_json(out: &mut String, t: &TargetInfo) {
    let _ = write!(
        out,
        "{{\"title_ptr\":\"{:#x}\",\"dxgi_format\":{},\"dxgi_format_name\":{},\"width\":{},\"height\":{},\"mip_levels\":{},\"array_size\":{},\"sample_count\":{}}}",
        t.title_ptr,
        t.format,
        json_escape(dxgi_format_name(t.format)),
        t.width,
        t.height,
        t.mip_levels,
        t.array_size,
        t.sample_count,
    );
}

fn format_manifest_json(meta: &DumpMeta, files: &[ManifestFile]) -> String {
    let mut out = String::with_capacity(2048);
    let _ = writeln!(out, "{{");
    let _ = writeln!(out, "  \"dispatch\": {},", meta.dispatch);
    let _ = writeln!(
        out,
        "  \"render\": [{}, {}],",
        meta.render[0], meta.render[1]
    );
    let _ = writeln!(out, "  \"primary_pass_index\": {},", meta.primary_pass_index);
    let _ = writeln!(
        out,
        "  \"total_mrt_passes_in_frame\": {},",
        meta.total_mrt_passes_in_frame
    );
    let _ = writeln!(out, "  \"render_passes\": [");
    for (pi, pass) in meta.render_passes.iter().enumerate() {
        let _ = writeln!(out, "    {{");
        let _ = writeln!(out, "      \"index\": {},", pass.index);
        let _ = writeln!(out, "      \"is_primary\": {},", pass.is_primary);
        let _ = writeln!(out, "      \"bind_count\": {},", pass.bind_count);
        let _ = writeln!(out, "      \"rtv_count\": {},", pass.rtvs.len());
        let _ = write!(out, "      \"rtvs\": [");
        for (ri, rtv) in pass.rtvs.iter().enumerate() {
            if ri > 0 {
                out.push_str(", ");
            }
            format_target_json(&mut out, rtv);
        }
        let _ = writeln!(out, "],");
        let _ = write!(out, "      \"depth\": ");
        match &pass.depth {
            Some(d) => format_target_json(&mut out, d),
            None => out.push_str("null"),
        }
        out.push('\n');
        let comma = if pi + 1 < meta.render_passes.len() { "," } else { "" };
        let _ = writeln!(out, "    }}{comma}");
    }
    let _ = writeln!(out, "  ],");
    let _ = writeln!(out, "  \"files\": [");
    for (fi, f) in files.iter().enumerate() {
        let _ = writeln!(out, "    {{");
        let _ = writeln!(out, "      \"name\": {},", json_escape(&f.name));
        let _ = writeln!(out, "      \"file\": {},", json_escape(&f.file));
        let _ = writeln!(out, "      \"role\": {},", json_escape(f.role));
        let _ = writeln!(out, "      \"title_ptr\": \"{:#x}\",", f.title_ptr);
        let _ = writeln!(out, "      \"host_ptr\": \"{:#x}\",", f.host_ptr);
        let _ = writeln!(out, "      \"subresource\": {},", f.subresource);
        let _ = writeln!(out, "      \"dxgi_format\": {},", f.footprint_format);
        let _ = writeln!(
            out,
            "      \"dxgi_format_name\": {},",
            json_escape(dxgi_format_name(f.footprint_format))
        );
        let _ = writeln!(out, "      \"resource_format\": {},", f.resource_format);
        let _ = writeln!(
            out,
            "      \"resource_format_name\": {},",
            json_escape(dxgi_format_name(f.resource_format))
        );
        let _ = writeln!(out, "      \"width\": {},", f.width);
        let _ = writeln!(out, "      \"height\": {},", f.height);
        let _ = writeln!(out, "      \"row_pitch\": {},", f.row_pitch);
        let _ = writeln!(out, "      \"num_rows\": {},", f.num_rows);
        let _ = writeln!(out, "      \"row_size_bytes\": {},", f.row_size_bytes);
        let _ = writeln!(out, "      \"total_bytes\": {},", f.total_bytes);
        let _ = writeln!(out, "      \"written\": {}", f.written);
        let comma = if fi + 1 < files.len() { "," } else { "" };
        let _ = writeln!(out, "    }}{comma}");
    }
    let _ = writeln!(out, "  ]");
    let _ = writeln!(out, "}}");
    out
}

/// Human-readable DXGI format name for common G-buffer, depth, motion vector,
/// and colour formats.
pub(crate) fn dxgi_format_name(fmt: u32) -> &'static str {
    match fmt {
        0 => "UNKNOWN",
        1 => "R32G32B32A32_TYPELESS",
        2 => "R32G32B32A32_FLOAT",
        3 => "R32G32B32A32_UINT",
        4 => "R32G32B32A32_SINT",
        9 => "R16G16B16A16_TYPELESS",
        10 => "R16G16B16A16_FLOAT",
        11 => "R16G16B16A16_UNORM",
        12 => "R16G16B16A16_UINT",
        13 => "R16G16B16A16_SNORM",
        14 => "R16G16B16A16_SINT",
        15 => "R32G32_TYPELESS",
        16 => "R32G32_FLOAT",
        19 => "R32G8X24_TYPELESS",
        20 => "D32_FLOAT_S8X24_UINT",
        21 => "R32_FLOAT_X8X24_TYPELESS",
        22 => "X32_TYPELESS_G8X24_UINT",
        23 => "R10G10B10A2_TYPELESS",
        24 => "R10G10B10A2_UNORM",
        25 => "R10G10B10A2_UINT",
        26 => "R11G11B10_FLOAT",
        27 => "R8G8B8A8_TYPELESS",
        28 => "R8G8B8A8_UNORM",
        29 => "R8G8B8A8_UNORM_SRGB",
        30 => "R8G8B8A8_UINT",
        31 => "R8G8B8A8_SNORM",
        32 => "R8G8B8A8_SINT",
        33 => "R16G16_TYPELESS",
        34 => "R16G16_FLOAT",
        35 => "R16G16_UNORM",
        36 => "R16G16_UINT",
        37 => "R16G16_SNORM",
        38 => "R16G16_SINT",
        39 => "R32_TYPELESS",
        40 => "D32_FLOAT",
        41 => "R32_FLOAT",
        42 => "R32_UINT",
        43 => "R32_SINT",
        44 => "R24G8_TYPELESS",
        45 => "D24_UNORM_S8_UINT",
        46 => "R24_UNORM_X8_TYPELESS",
        47 => "X24_TYPELESS_G8_UINT",
        48 => "R8G8_TYPELESS",
        49 => "R8G8_UNORM",
        50 => "R8G8_UINT",
        51 => "R8G8_SNORM",
        52 => "R8G8_SINT",
        53 => "R16_TYPELESS",
        54 => "R16_FLOAT",
        55 => "D16_UNORM",
        56 => "R16_UNORM",
        57 => "R16_UINT",
        58 => "R16_SNORM",
        59 => "R16_SINT",
        60 => "R8_TYPELESS",
        61 => "R8_UNORM",
        62 => "R8_UINT",
        63 => "R8_SNORM",
        64 => "R8_SINT",
        87 => "B8G8R8A8_UNORM",
        90 => "B8G8R8A8_TYPELESS",
        91 => "B8G8R8A8_UNORM_SRGB",
        _ => "OTHER",
    }
}

// ---------------------------------------------------------------------------
// Live G-buffer unpack compute pass (Phase 2 DLSS Ray Reconstruction)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Phase 3: Specular hit-distance & fallback camera view capture
// ---------------------------------------------------------------------------

/// Latest RT reflection specular hit-distance texture `(resource_addr, stamped_frame)`
/// observed from compute shader `63381c3250b287fa` (table 1, dword offset 56).
static HIT: Mutex<Option<(usize, u64)>> = Mutex::new(None);

/// Records the RT reflection specular hit-distance texture observed on a
/// compute dispatch of `63381c3250b287fa`.
pub(crate) fn note_hit_distance(resource: usize) {
    if resource == 0 {
        return;
    }
    let frame = crate::queue::presented().saturating_add(1);
    *HIT.lock().unwrap_or_else(|e| e.into_inner()) = Some((resource, frame));
    static LOGGED: AtomicBool = AtomicBool::new(false);
    if !LOGGED.swap(true, Ordering::Relaxed) {
        tracing::info!(
            resource = format_args!("{resource:#x}"),
            "gbuffer: captured RT reflection specular hit-distance texture (first time)"
        );
    }
}

/// Returns a strong [`crate::resource::Held`] reference to the latest specular
/// hit-distance texture if it is fresh (within 2 frames of present) and alive.
pub(crate) fn take_hit_distance() -> Option<crate::resource::Held> {
    let presented = crate::queue::presented();
    let res = {
        let mut guard = HIT.lock().unwrap_or_else(|e| e.into_inner());
        let (res, stamped) = (*guard)?;
        if presented > stamped.saturating_add(2) {
            *guard = None;
            return None;
        }
        res
    };
    crate::resource::held_texture(res)
}

/// Camera view state extracted from compute shader `71883e40620a567a`
/// constant buffer (table 1, dword offset 152) as a fallback when
/// `dlssfg::current_camera_for_rr` is unavailable.
#[derive(Clone, Copy, Debug)]
struct FallbackView {
    world_to_view: [[f32; 4]; 4],
    /// Rows 0..3 of `view_to_world` = `[right, up, back]` in world space.
    view_to_world_axes: [[f32; 3]; 3],
    /// Projection focal scales `[sx, sy]` from words 16 and 21 (fallback if
    /// dispatch `fov`/`aspect` are invalid).
    scale: [f32; 2],
    stamped: u64,
}

impl FallbackView {
    fn of_constants(words: &[u32]) -> Option<Self> {
        if words.len() < 51 {
            return None;
        }
        let f = |i: usize| f32::from_bits(words[i]);
        let mut rot = [[0.0f32; 4]; 4];
        let mut inv = [[0.0f32; 4]; 4];
        for r in 0..4 {
            for c in 0..4 {
                rot[r][c] = f(r * 4 + c);
                inv[r][c] = f(32 + r * 4 + c);
                if !rot[r][c].is_finite() || !inv[r][c].is_finite() {
                    return None;
                }
            }
        }
        // Validate affine bottom rows `[0, 0, 0, 1]` and zero translation col.
        for r in 0..3 {
            if rot[r][3].abs() > 1e-4 || inv[r][3].abs() > 1e-4 {
                return None;
            }
        }
        for c in 0..4 {
            let expected = if c == 3 { 1.0 } else { 0.0 };
            if (rot[3][c] - expected).abs() > 1e-4 || (inv[3][c] - expected).abs() > 1e-4 {
                return None;
            }
        }
        // Validate orthonormal 3x3 rows on `rot` (dot tolerance 1e-3) and
        // transpose relationship `inv == rot^T` (tolerance 1e-4).
        let dot3 = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        for r0 in 0..3 {
            let a = [rot[r0][0], rot[r0][1], rot[r0][2]];
            for r1 in 0..3 {
                let b = [rot[r1][0], rot[r1][1], rot[r1][2]];
                let expected = if r0 == r1 { 1.0 } else { 0.0 };
                if (dot3(a, b) - expected).abs() > 1e-3 {
                    return None;
                }
                if (rot[r0][r1] - inv[r1][r0]).abs() > 1e-4 {
                    return None;
                }
            }
        }
        let scale = [f(16), f(21)];
        let pos = [f(48), f(49), f(50)];
        if !scale.iter().all(|v| v.is_finite()) || !pos.iter().all(|v| v.is_finite()) {
            return None;
        }
        let mut world_to_view = [
            [rot[0][0], rot[0][1], rot[0][2], 0.0],
            [rot[1][0], rot[1][1], rot[1][2], 0.0],
            [rot[2][0], rot[2][1], rot[2][2], 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        for j in 0..3 {
            let col = [rot[0][j], rot[1][j], rot[2][j]];
            world_to_view[3][j] = -dot3(pos, col);
        }
        let view_to_world_axes = [
            [inv[0][0], inv[0][1], inv[0][2]],
            [inv[1][0], inv[1][1], inv[1][2]],
            [inv[2][0], inv[2][1], inv[2][2]],
        ];
        Some(Self {
            world_to_view,
            view_to_world_axes,
            scale,
            stamped: 0,
        })
    }

    fn to_rr_camera(
        &self,
        planes: [f32; 2],
        fov: f32,
        aspect: f32,
        depth_inverted: bool,
    ) -> Option<([[f32; 4]; 4], [[f32; 4]; 4], CameraBasis)> {
        let near = f64::from(planes[0].min(planes[1]));
        let far = f64::from(planes[0].max(planes[1]));
        if !(near > 0.0 && far > near && far.is_finite()) {
            return None;
        }
        let (sx, sy) = if fov.is_finite()
            && fov > 0.01
            && fov < 3.1
            && aspect.is_finite()
            && aspect > 0.1
            && aspect < 10.0
        {
            let sy = 1.0 / (f64::from(fov) * 0.5).tan();
            (sy / f64::from(aspect), sy)
        } else if self.scale[0] > 0.0 && self.scale[1] > 0.0 {
            (f64::from(self.scale[0]), f64::from(self.scale[1]))
        } else {
            return None;
        };
        let (a, b) = if depth_inverted {
            (near / (far - near), near * far / (far - near))
        } else {
            (far / (near - far), near * far / (near - far))
        };
        let view_to_clip = [
            [sx as f32, 0.0, 0.0, 0.0],
            [0.0, sy as f32, 0.0, 0.0],
            [0.0, 0.0, a as f32, -1.0],
            [0.0, 0.0, b as f32, 0.0],
        ];
        let basis = CameraBasis {
            right: self.view_to_world_axes[0],
            up: self.view_to_world_axes[1],
            back: self.view_to_world_axes[2],
            scale_x: sx as f32,
            scale_y: sy as f32,
        };
        Some((self.world_to_view, view_to_clip, basis))
    }
}

static FALLBACK_VIEW: Mutex<Option<FallbackView>> = Mutex::new(None);

/// Parses and stores fallback camera view constants probed from compute shader
/// `71883e40620a567a`.
pub(crate) fn note_view(words: &[u32]) {
    let Some(mut parsed) = FallbackView::of_constants(words) else {
        return;
    };
    parsed.stamped = crate::queue::presented().saturating_add(1);
    *FALLBACK_VIEW.lock().unwrap_or_else(|e| e.into_inner()) = Some(parsed);
    static LOGGED: AtomicBool = AtomicBool::new(false);
    if !LOGGED.swap(true, Ordering::Relaxed) {
        tracing::info!(
            scale_x = parsed.scale[0],
            scale_y = parsed.scale[1],
            "gbuffer: captured fallback camera view constants from 71883e40620a567a (first time)"
        );
    }
}

/// Returns `(WorldToViewMatrix, ViewToClipMatrix, CameraBasis)` from the
/// shader-probed fallback view if fresh (within 4 frames of present).
pub(crate) fn fallback_camera_for_rr(
    planes: [f32; 2],
    fov: f32,
    aspect: f32,
    depth_inverted: bool,
) -> Option<([[f32; 4]; 4], [[f32; 4]; 4], CameraBasis)> {
    let presented = crate::queue::presented();
    let view = {
        let mut guard = FALLBACK_VIEW.lock().unwrap_or_else(|e| e.into_inner());
        let v = (*guard)?;
        if presented > v.stamped.saturating_add(4) {
            *guard = None;
            return None;
        }
        v
    };
    view.to_rr_camera(planes, fov, aspect, depth_inverted)
}

/// `D3D12_BARRIER_SYNC_COMPUTE_SHADING` (`barriers.rs`).
const SYNC_COMPUTE_SHADING: u32 = 0x80;
/// `D3D12_BARRIER_LAYOUT_SHADER_RESOURCE` (`barriers.rs`).
const LAYOUT_SHADER_RESOURCE: u32 = 6;
/// Subresource 0 range for single-mip 2D textures.
const FIRST_SUBRESOURCE: [u32; 6] = [0; 6];

/// Ring slots in the shader-visible descriptor heap (10 descriptors per
/// dispatch: 5 SRVs `t0..t4` + 5 UAVs `u0..u4`).
const UNPACK_SLOTS: u32 = 32;
const UNPACK_DESCRIPTORS_PER_SLOT: u32 = 10;
const UNPACK_HEAP_SIZE: u32 = UNPACK_SLOTS * UNPACK_DESCRIPTORS_PER_SLOT;
const UNPACK_GROUP_SIZE: u32 = 8;

/// Root constants pushed at `b0` (16 × 32-bit values, 16-byte aligned).
#[repr(C)]
#[derive(Clone, Copy)]
struct UnpackConstants {
    width: u32,
    height: u32,
    diffuse_is_srgb: u32,
    /// Bit 0: `has_camera`, Bit 1: `has_reactive`, Bit 2: `has_hit_distance`.
    flags: u32,
    right: [f32; 3],
    scale_x: f32,
    up: [f32; 3],
    scale_y: f32,
    back: [f32; 3],
    _pad: f32,
}

const UNPACK_CONSTANTS_DWORDS: u32 = (size_of::<UnpackConstants>() / 4) as u32;
const _: () = assert!(UNPACK_CONSTANTS_DWORDS == 16);

#[inline]
fn unpack_flags(has_camera: bool, has_reactive: bool, has_hit_distance: bool) -> u32 {
    u32::from(has_camera)
        | (u32::from(has_reactive) << 1)
        | (u32::from(has_hit_distance) << 2)
}

/// Empirically verified GTA VI RAGE G-buffer unpack shader (`cs_5_1`):
/// - `t0` (`rtv0` / `t160`): sRGB diffuse albedo -> IEC `srgb_to_linear` (unless HW sRGB SRV)
/// - `t1` (`rtv1` / `t140`): `.x` smoothness (`roughness = 1 - x` packed into `uNormals.w`), `.yzw` 24-bit 12:12 octahedral Z-up world normal
/// - `t2` (`rtv2` / `te0`): double-sqrt perceptual specular F0 -> `y^2 * (2 - y^2)` -> NVIDIA `EnvBRDFApprox2`
/// - `t3` (optional HDR `color`): HDR luma reactive mask -> `u4` (`R8_UNORM`) when title FFX reactive mask is null
/// - `t4` (optional RT reflection hit distance): point-resampled to render-res `u3` (`R16_FLOAT`)
const UNPACK_HLSL: &str = r#"
cbuffer UnpackConfig : register(b0)
{
    uint Width;
    uint Height;
    uint DiffuseIsSrgb;
    uint Flags;
    float3 CamRight;
    float CamScaleX;
    float3 CamUp;
    float CamScaleY;
    float3 CamBack;
    float _Pad;
};

Texture2D<float4> gDiffuse : register(t0);
Texture2D<float4> gNormalRough : register(t1);
Texture2D<float4> gSpecular : register(t2);
Texture2D<float4> tColor : register(t3);
Texture2D<float4> tHitDist : register(t4);

RWTexture2D<float4> uDiffuse : register(u0);
RWTexture2D<float4> uSpec : register(u1);
RWTexture2D<float4> uNormals : register(u2);
RWTexture2D<float> uHitDist : register(u3);
RWTexture2D<unorm float> uReactive : register(u4);

float3 srgb_to_linear(float3 c)
{
    float3 x = saturate(c);
    float3 lo = x / 12.92;
    float3 hi = pow(abs((x + 0.055) / 1.055), 2.4);
    return (x <= 0.04045) ? lo : hi;
}

float3 decode_octahedral_12_12(float3 yzw)
{
    uint3 b = (uint3)round(saturate(yzw) * 255.0);
    uint u24 = (b.z << 16) | (b.y << 8) | b.x;
    float2 q = float2(
        (2.0 / 4095.0) * (float)(u24 & 0xFFFu) - 1.0,
        (2.0 / 4095.0) * (float)((u24 >> 12) & 0xFFFu) - 1.0
    );
    float qz = 1.0 - abs(q.x) - abs(q.y);
    float t = saturate(-qz);
    q.x += (q.x >= 0.0) ? -t : t;
    q.y += (q.y >= 0.0) ? -t : t;
    float3 n = float3(q.x, q.y, qz);
    float len2 = dot(n, n);
    return (len2 > 1e-8) ? (n * rsqrt(len2)) : float3(0.0, 0.0, 1.0);
}

float3 env_brdf_approx2(float3 f0, float alpha, float NoV)
{
    NoV = saturate(abs(NoV));
    float4 X = float4(1.0, NoV, NoV * NoV, NoV * NoV * NoV);
    float4 Y = float4(1.0, alpha, alpha * alpha, alpha * alpha * alpha);
    float2x2 M1 = float2x2(0.99044, -1.28514, 1.29678, -0.755907);
    float3x3 M2 = float3x3(1.0, 2.92338, 59.4188, 20.3225, -27.0302, 222.592, 121.563, 626.13, 316.627);
    float2x2 M3 = float2x2(0.0365463, 3.32707, 9.0632, -9.04756);
    float3x3 M4 = float3x3(1.0, 3.59685, -1.36772, 9.04401, -16.3174, 9.22949, 5.56589, 19.7886, -20.2123);
    float bias = dot(mul(M1, X.xy), Y.xy) / dot(mul(M2, X.xyw), Y.xyw);
    float scale = dot(mul(M3, X.xy), Y.xy) / dot(mul(M4, X.xzw), Y.xyw);
    bias *= saturate(f0.g * 50.0);
    return saturate(f0 * max(0.0, scale) + max(0.0, bias));
}

[numthreads(8, 8, 1)]
void main(uint3 dtid : SV_DispatchThreadID)
{
    if (dtid.x >= Width || dtid.y >= Height)
    {
        return;
    }
    int3 coord = int3(dtid.xy, 0);

    // Optional HDR luma reactive mask runs for both sky and geometry pixels.
    if ((Flags & 2u) != 0u)
    {
        float3 c = tColor.Load(coord).rgb;
        float luma = (any(isnan(c)) || any(isinf(c)))
            ? 0.0
            : dot(max(c, 0.0), float3(0.2126, 0.7152, 0.0722));
        uReactive[dtid.xy] = saturate((luma - 4.0) / 12.0) * 0.85;
    }

    // Optional specular hit-distance point-resample runs for both sky and geometry.
    // RAGE writes -1.0 on reflection miss; map negative / NaN / Inf to fp16 max
    // (65504.0 = far/sky miss per DLSS-RR convention) and clamp valid hits to fp16.
    if ((Flags & 4u) != 0u)
    {
        uint hit_w, hit_h;
        tHitDist.GetDimensions(hit_w, hit_h);
        if (hit_w > 0u && hit_h > 0u)
        {
            uint2 hc = min((dtid.xy * uint2(hit_w, hit_h)) / uint2(Width, Height), uint2(hit_w - 1u, hit_h - 1u));
            float t = tHitDist.Load(int3(hc, 0)).x;
            uHitDist[dtid.xy] = (t < 0.0 || isnan(t) || isinf(t)) ? 65504.0 : min(t, 65504.0);
        }
    }

    float4 g0 = gDiffuse.Load(coord);
    float4 g1 = gNormalRough.Load(coord);
    float4 g2 = gSpecular.Load(coord);

    // Unwritten / sky pixel guard.
    if (!any(g1.rgb) && !any(g0.rgb) && !any(g2.rgb))
    {
        uDiffuse[dtid.xy] = float4(0.5, 0.5, 0.5, 1.0);
        uSpec[dtid.xy] = float4(0.0, 0.0, 0.0, 1.0);
        uNormals[dtid.xy] = float4(0.0, 0.0, 0.0, 0.0);
        return;
    }

    float3 diffuse = (DiffuseIsSrgb != 0u) ? saturate(g0.rgb) : srgb_to_linear(g0.rgb);
    float3 y = saturate(g2.rgb);
    float3 y2 = y * y;
    float3 spec_f0 = y2 * (2.0 - y2);
    float3 nrm = decode_octahedral_12_12(g1.yzw);
    float rough = saturate(1.0 - g1.x);

    float NoV = 0.5;
    if ((Flags & 1u) != 0u)
    {
        float2 uv = (float2(dtid.xy) + 0.5) / float2((float)Width, (float)Height);
        float2 ndc = float2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
        float3 ray = normalize(CamRight * (ndc.x / CamScaleX) + CamUp * (ndc.y / CamScaleY) - CamBack);
        NoV = saturate(abs(dot(nrm, -ray)));
    }
    float3 spec = env_brdf_approx2(spec_f0, rough * rough, NoV);

    uDiffuse[dtid.xy] = float4(diffuse, 1.0);
    uSpec[dtid.xy] = float4(spec, 1.0);
    uNormals[dtid.xy] = float4(nrm, rough);
}
"#;

/// Maps typeless resource formats to concrete SRV formats so
/// `CreateShaderResourceView` succeeds on `R8G8B8A8_TYPELESS` (`rtv0`) and
/// typeless 1/2/4-channel float hit-distance textures.
fn srv_format_for(format: DXGI_FORMAT) -> DXGI_FORMAT {
    match format {
        DXGI_FORMAT_R8G8B8A8_TYPELESS => DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_B8G8R8A8_TYPELESS => DXGI_FORMAT_B8G8R8A8_UNORM,
        DXGI_FORMAT_R32_TYPELESS => DXGI_FORMAT_R32_FLOAT,
        DXGI_FORMAT_R16_TYPELESS => DXGI_FORMAT_R16_FLOAT,
        DXGI_FORMAT_R32G32_TYPELESS => DXGI_FORMAT_R32G32_FLOAT,
        DXGI_FORMAT_R16G16_TYPELESS => DXGI_FORMAT_R16G16_FLOAT,
        DXGI_FORMAT_R32G32B32A32_TYPELESS => DXGI_FORMAT_R32G32B32A32_FLOAT,
        DXGI_FORMAT_R16G16B16A16_TYPELESS => DXGI_FORMAT_R16G16B16A16_FLOAT,
        other => other,
    }
}

fn is_hit_distance_format(format: DXGI_FORMAT) -> bool {
    matches!(
        format,
        DXGI_FORMAT_R32_FLOAT
            | DXGI_FORMAT_R16_FLOAT
            | DXGI_FORMAT_R32_TYPELESS
            | DXGI_FORMAT_R16_TYPELESS
            | DXGI_FORMAT_R32G32_FLOAT
            | DXGI_FORMAT_R16G16_FLOAT
            | DXGI_FORMAT_R32G32_TYPELESS
            | DXGI_FORMAT_R16G16_TYPELESS
            | DXGI_FORMAT_R32G32B32A32_FLOAT
            | DXGI_FORMAT_R16G16B16A16_FLOAT
            | DXGI_FORMAT_R32G32B32A32_TYPELESS
            | DXGI_FORMAT_R16G16B16A16_TYPELESS
    )
}

/// Builds an enhanced `crate::barriers::Texture` barrier on subresource 0 of
/// `texture` with explicit `(sync, access, layout)` pairs.
fn tex_barrier(
    texture: &ID3D12Resource,
    sync: [u32; 2],
    access: [u32; 2],
    layout: [u32; 2],
) -> crate::barriers::Texture {
    let [mut barrier, _] = crate::barriers::around(
        texture,
        FIRST_SUBRESOURCE,
        layout[0],
        crate::barriers::ACCESS_COPY_SOURCE,
    );
    barrier.sync = sync;
    barrier.access = access;
    barrier.layout = layout;
    barrier
}

/// Cached output texture set allocated at `size`.
struct UnpackOutputs {
    size: [u32; 2],
    buffers: UnpackedBuffers,
}

/// Persistent D3D12 resources for the G-buffer unpack compute pass.
struct UnpackPass {
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    outputs: Mutex<Option<UnpackOutputs>>,
}

// SAFETY: D3D12 device-owned objects are free-threaded.
unsafe impl Send for UnpackPass {}
// SAFETY: as above.
unsafe impl Sync for UnpackPass {}

static UNPACK_FAILED: OnceLock<String> = OnceLock::new();

fn unpack_give_up(why: String) {
    if UNPACK_FAILED.set(why.clone()).is_ok() {
        tracing::warn!("gbuffer: unpack compute pass disabled for session: {why}");
    }
}

fn unpack_pass(device: &ID3D12Device) -> Option<&'static UnpackPass> {
    if UNPACK_FAILED.get().is_some() {
        return None;
    }
    static PASS: OnceLock<Option<UnpackPass>> = OnceLock::new();
    PASS.get_or_init(|| {
        UnpackPass::new(device)
            .map_err(|e| unpack_give_up(format!("init failed ({e})")))
            .ok()
    })
    .as_ref()
}

impl UnpackPass {
    fn new(device: &ID3D12Device) -> windows::core::Result<Self> {
        use windows::core::s;

        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let ranges = [
            D3D12_DESCRIPTOR_RANGE {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
                NumDescriptors: 5,
                BaseShaderRegister: 0,
                RegisterSpace: 0,
                OffsetInDescriptorsFromTableStart: 0,
            },
            D3D12_DESCRIPTOR_RANGE {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
                NumDescriptors: 5,
                BaseShaderRegister: 0,
                RegisterSpace: 0,
                OffsetInDescriptorsFromTableStart: 5,
            },
        ];
        let params = [
            crate::host::root_param_constants(0, UNPACK_CONSTANTS_DWORDS),
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                        NumDescriptorRanges: ranges.len() as u32,
                        pDescriptorRanges: ranges.as_ptr(),
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 0,
            pStaticSamplers: std::ptr::null(),
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        let code = crate::host::compile(UNPACK_HLSL, s!("main"), s!("cs_5_1"))?;

        // SAFETY: descriptions point to live stack slices; serialized blob bytes
        // are read before drop; root signature lives in `Self`.
        unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob = blob.ok_or_else(windows::core::Error::empty)?;
            let bytes = std::slice::from_raw_parts(
                blob.GetBufferPointer().cast::<u8>(),
                blob.GetBufferSize(),
            );
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let pipeline: ID3D12PipelineState =
                device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE {
                        pShaderBytecode: code.as_ptr().cast(),
                        BytecodeLength: code.len(),
                    },
                    ..Default::default()
                })?;
            let views: ID3D12DescriptorHeap =
                device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: kind,
                    NumDescriptors: UNPACK_HEAP_SIZE,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })?;
            Ok(Self {
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: device.GetDescriptorHandleIncrementSize(kind),
                views,
                next: AtomicU32::new(0),
                root,
                pipeline,
                outputs: Mutex::new(None),
            })
        }
    }

    fn make_output_tex(
        device: &ID3D12Device,
        render: [u32; 2],
        format: DXGI_FORMAT,
    ) -> Option<ID3D12Resource> {
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: u64::from(render[0]),
            Height: render[1],
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        };
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        let mut resource: Option<ID3D12Resource> = None;
        // SAFETY: valid 2D UAV-enabled texture in default heap, initial COMMON layout.
        let res = unsafe {
            device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut resource,
            )
        };
        let tex = match (res, resource) {
            (Ok(()), Some(t)) => t,
            (err, _) => {
                tracing::warn!(
                    width = render[0],
                    height = render[1],
                    format = format.0,
                    error = ?err,
                    "gbuffer: failed to allocate unpacked DLSS-RR texture"
                );
                return None;
            }
        };
        crate::hostmem::committed(crate::hostmem::Pool::RayTracing, &heap, &tex);
        crate::residency::set_resource(device, &tex, crate::residency::Priority::Critical);
        Some(tex)
    }

    fn outputs(
        &self,
        device: &ID3D12Device,
        render: [u32; 2],
        need_reactive: bool,
        need_hit_distance: bool,
    ) -> Option<UnpackedBuffers> {
        let mut slot = self.outputs.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = slot.as_mut()
            && existing.size == render
        {
            if need_reactive && existing.buffers.reactive_mask.is_none() {
                existing.buffers.reactive_mask =
                    Self::make_output_tex(device, render, DXGI_FORMAT_R8_UNORM);
            }
            if need_hit_distance && existing.buffers.specular_hit_distance.is_none() {
                existing.buffers.specular_hit_distance =
                    Self::make_output_tex(device, render, DXGI_FORMAT_R16_FLOAT);
            }
            let mut out = existing.buffers.clone();
            if !need_reactive {
                out.reactive_mask = None;
            }
            if !need_hit_distance {
                out.specular_hit_distance = None;
            }
            return Some(out);
        }

        let reactive_mask = if need_reactive {
            Self::make_output_tex(device, render, DXGI_FORMAT_R8_UNORM)
        } else {
            None
        };
        let specular_hit_distance = if need_hit_distance {
            Self::make_output_tex(device, render, DXGI_FORMAT_R16_FLOAT)
        } else {
            None
        };
        let buffers = UnpackedBuffers {
            diffuse_albedo: Self::make_output_tex(device, render, DXGI_FORMAT_R16G16B16A16_FLOAT)?,
            specular_albedo: Self::make_output_tex(device, render, DXGI_FORMAT_R16G16B16A16_FLOAT)?,
            normals: Self::make_output_tex(device, render, DXGI_FORMAT_R16G16B16A16_FLOAT)?,
            specular_hit_distance,
            reactive_mask,
        };
        tracing::info!(
            size = format_args!("{}x{}", render[0], render[1]),
            reactive = buffers.reactive_mask.is_some(),
            hit_distance = buffers.specular_hit_distance.is_some(),
            "gbuffer: allocated unpacked DLSS-RR G-buffer textures"
        );
        *slot = Some(UnpackOutputs {
            size: render,
            buffers: buffers.clone(),
        });
        Some(buffers)
    }
}

fn valid_camera_basis(cam: CameraBasis) -> Option<CameraBasis> {
    let finite_vec = |v: [f32; 3]| v.iter().all(|x| x.is_finite());
    (finite_vec(cam.right)
        && finite_vec(cam.up)
        && finite_vec(cam.back)
        && cam.scale_x.is_finite()
        && cam.scale_x.abs() > 1e-6
        && cam.scale_y.is_finite()
        && cam.scale_y.abs() > 1e-6)
        .then_some(cam)
}

fn warn_unpack_none_once(bit: u32, reason: &str) {
    static WARNED: AtomicU32 = AtomicU32::new(0);
    if WARNED.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
        tracing::warn!(reason, "gbuffer: unpack_frame returned None (said once per reason)");
    }
}

/// Runs the G-buffer unpack compute pass on `list`, converting RAGE's packed
/// `rtv0..2` into linear `diffuse_albedo`, `specular_albedo` (`EnvBRDFApprox2`),
/// `normals` (with roughness packed in `.w` for `PackedInNormalsW`), optional
/// resampled `specular_hit_distance`, and optional HDR luma `reactive_mask`
/// ready in `LAYOUT_SHADER_RESOURCE` for DLSS-RR.
///
/// Caller MUST invoke [`finish_unpack_barriers`] on the same `list` after
/// DLSS-RR evaluation (or on fallback) to return all outputs to `LAYOUT_COMMON`.
pub(crate) fn unpack_frame(
    list: &HostList,
    state: &mut crate::draw::State,
    render: [u32; 2],
    targets: FrameTargets,
    camera: Option<CameraBasis>,
    reactive_color_src: Option<&ID3D12Resource>,
    hit_src: Option<crate::resource::Held>,
) -> Option<UnpackedBuffers> {
    if render[0] == 0 || render[1] == 0 {
        warn_unpack_none_once(1 << 0, "zero render dimensions");
        return None;
    }
    let Some(host) = crate::host::host() else {
        warn_unpack_none_once(1 << 1, "host device unavailable");
        return None;
    };
    let pass = unpack_pass(&host.device)?;

    // Resolve through `dlss::input_resource` to honor alias-pool copies and
    // record `NON_PIXEL_SHADER_RESOURCE` usage on `list`.
    let (Some(diffuse_tex), Some(normal_rough_tex), Some(specular_tex)) = (
        crate::dlss::input_resource(list, targets.diffuse),
        crate::dlss::input_resource(list, targets.normal_roughness),
        crate::dlss::input_resource(list, targets.specular),
    ) else {
        warn_unpack_none_once(1 << 2, "dlss::input_resource missing for G-buffer target");
        return None;
    };

    let (Some(diffuse_copy), Some(normal_rough_copy), Some(specular_copy)) = (
        crate::resource::host_copy(targets.diffuse),
        crate::resource::host_copy(targets.normal_roughness),
        crate::resource::host_copy(targets.specular),
    ) else {
        warn_unpack_none_once(1 << 3, "resource::host_copy missing for G-buffer target");
        return None;
    };

    // Resolve optional specular hit-distance input (never aborts unpack on miss).
    let hit_resolved = hit_src.and_then(|held| {
        let tex = crate::dlss::input_resource(list, held.get())?;
        // SAFETY: live host resource owned by `held`.
        let d = unsafe { tex.GetDesc() };
        if d.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
            || d.SampleDesc.Count != 1
            || !is_hit_distance_format(d.Format)
        {
            static REJECTED: AtomicBool = AtomicBool::new(false);
            if !REJECTED.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    width = d.Width,
                    height = d.Height,
                    dim = d.Dimension.0,
                    samples = d.SampleDesc.Count,
                    format = d.Format.0,
                    format_name = dxgi_format_name(d.Format.0 as u32),
                    "gbuffer: captured hit-distance texture rejected by validation (said once)"
                );
            }
            return None;
        }
        let copy = crate::resource::host_copy(held.get())?;
        static ACCEPTED: AtomicBool = AtomicBool::new(false);
        if !ACCEPTED.swap(true, Ordering::Relaxed) {
            tracing::info!(
                width = d.Width,
                height = d.Height,
                format = d.Format.0,
                format_name = dxgi_format_name(d.Format.0 as u32),
                "gbuffer: accepted RT reflection specular hit-distance texture (first time)"
            );
        }
        Some((held, copy, tex, d.Format))
    });

    // Bracket any title-managed input whose known current layout does not hold
    // `ACCESS_SHADER_RESOURCE`. When `layout_of_now` is `None` or
    // `LAYOUT_UNDEFINED` (e.g. `xmem_aliaspool` textures transitioned on an
    // unsubmitted parallel worker list), skip the extra barrier and let
    // `dlss::input_resource`'s `list::uses` govern it rather than aborting.
    let mut input_to = Vec::with_capacity(4);
    let mut input_back = Vec::with_capacity(4);
    for (slot, copy) in [&diffuse_copy, &normal_rough_copy, &specular_copy]
        .into_iter()
        .enumerate()
    {
        if copy.rest().is_none()
            && let Some(layout) = list.layout_of_now(copy, 0)
            && layout != crate::barriers::LAYOUT_UNDEFINED
            && !crate::barriers::holds(layout, ACCESS_SHADER_RESOURCE)
        {
            static BRACKET_LOGGED: AtomicBool = AtomicBool::new(false);
            if !BRACKET_LOGGED.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    slot,
                    layout,
                    "gbuffer: unpack_frame bracketed title G-buffer input from non-shader-resource layout (said once)"
                );
            }
            let [to, back] = crate::barriers::around(
                &copy.texture,
                FIRST_SUBRESOURCE,
                layout,
                ACCESS_SHADER_RESOURCE,
            );
            input_to.push(to);
            input_back.push(back);
        }
    }
    if let Some((_, ref hit_copy, _, _)) = hit_resolved
        && hit_copy.rest().is_none()
        && let Some(layout) = list.layout_of_now(hit_copy, 0)
        && layout != crate::barriers::LAYOUT_UNDEFINED
        && !crate::barriers::holds(layout, ACCESS_SHADER_RESOURCE)
    {
        let [to, back] = crate::barriers::around(
            &hit_copy.texture,
            FIRST_SUBRESOURCE,
            layout,
            ACCESS_SHADER_RESOURCE,
        );
        input_to.push(to);
        input_back.push(back);
    }

    // SAFETY: live host resources.
    let (d0, d1, d2) = unsafe {
        (
            diffuse_tex.GetDesc(),
            normal_rough_tex.GetDesc(),
            specular_tex.GetDesc(),
        )
    };
    if d0.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
        || d1.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
        || d2.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
        || d0.SampleDesc.Count != 1
        || d1.SampleDesc.Count != 1
        || d2.SampleDesc.Count != 1
    {
        warn_unpack_none_once(1 << 4, "non-2D or multisampled G-buffer input descriptor");
        return None;
    }

    let reactive_src = reactive_color_src.and_then(|tex| {
        // SAFETY: live host resource passed from `dlss::dispatch`.
        let d = unsafe { tex.GetDesc() };
        (d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D && d.SampleDesc.Count == 1)
            .then_some((tex, d.Format))
    });

    let Some(unpacked) = pass.outputs(
        &host.device,
        render,
        reactive_src.is_some(),
        hit_resolved.is_some(),
    ) else {
        warn_unpack_none_once(1 << 5, "failed to allocate unpacked output textures");
        return None;
    };
    let reactive_active = reactive_src.is_some() && unpacked.reactive_mask.is_some();
    let hit_active = hit_resolved.is_some() && unpacked.specular_hit_distance.is_some();

    let slot_index = pass.next.fetch_add(1, Ordering::Relaxed) % UNPACK_SLOTS;
    let base = slot_index * UNPACK_DESCRIPTORS_PER_SLOT;
    let cpu = |offset: u32| D3D12_CPU_DESCRIPTOR_HANDLE {
        ptr: pass.cpu + ((base + offset) * pass.step) as usize,
    };

    let srv_desc = |format: DXGI_FORMAT| D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: srv_format_for(format),
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV {
                MostDetailedMip: 0,
                MipLevels: 1,
                ..Default::default()
            },
        },
    };
    let uav_desc = |format: DXGI_FORMAT| D3D12_UNORDERED_ACCESS_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
        Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_UAV {
                MipSlice: 0,
                PlaneSlice: 0,
            },
        },
    };

    let srv0 = srv_desc(d0.Format);
    let srv1 = srv_desc(d1.Format);
    let srv2 = srv_desc(d2.Format);
    let srv3 = srv_desc(
        reactive_src
            .map(|(_, fmt)| fmt)
            .unwrap_or(DXGI_FORMAT_R16G16B16A16_FLOAT),
    );
    let srv4 = srv_desc(
        hit_resolved
            .as_ref()
            .map(|(_, _, _, fmt)| *fmt)
            .unwrap_or(DXGI_FORMAT_R32_FLOAT),
    );
    let uav_rgba16f = uav_desc(DXGI_FORMAT_R16G16B16A16_FLOAT);
    let uav_r16f = uav_desc(DXGI_FORMAT_R16_FLOAT);
    let uav_r8unorm = uav_desc(DXGI_FORMAT_R8_UNORM);

    let mut out_to_uav = Vec::with_capacity(5);
    let mut out_to_srv = Vec::with_capacity(5);
    for tex in [
        &unpacked.diffuse_albedo,
        &unpacked.specular_albedo,
        &unpacked.normals,
    ] {
        out_to_uav.push(tex_barrier(
            tex,
            [SYNC_ALL, SYNC_COMPUTE_SHADING],
            [ACCESS_COMMON, ACCESS_UNORDERED_ACCESS],
            [LAYOUT_COMMON, LAYOUT_UNORDERED_ACCESS],
        ));
        out_to_srv.push(tex_barrier(
            tex,
            [SYNC_COMPUTE_SHADING, SYNC_COMPUTE_SHADING],
            [ACCESS_UNORDERED_ACCESS, ACCESS_SHADER_RESOURCE],
            [LAYOUT_UNORDERED_ACCESS, LAYOUT_SHADER_RESOURCE],
        ));
    }
    if let Some(hit) = &unpacked.specular_hit_distance {
        out_to_uav.push(tex_barrier(
            hit,
            [SYNC_ALL, SYNC_COMPUTE_SHADING],
            [ACCESS_COMMON, ACCESS_UNORDERED_ACCESS],
            [LAYOUT_COMMON, LAYOUT_UNORDERED_ACCESS],
        ));
        out_to_srv.push(tex_barrier(
            hit,
            [SYNC_COMPUTE_SHADING, SYNC_COMPUTE_SHADING],
            [ACCESS_UNORDERED_ACCESS, ACCESS_SHADER_RESOURCE],
            [LAYOUT_UNORDERED_ACCESS, LAYOUT_SHADER_RESOURCE],
        ));
    }
    if let Some(reactive) = &unpacked.reactive_mask {
        out_to_uav.push(tex_barrier(
            reactive,
            [SYNC_ALL, SYNC_COMPUTE_SHADING],
            [ACCESS_COMMON, ACCESS_UNORDERED_ACCESS],
            [LAYOUT_COMMON, LAYOUT_UNORDERED_ACCESS],
        ));
        out_to_srv.push(tex_barrier(
            reactive,
            [SYNC_COMPUTE_SHADING, SYNC_COMPUTE_SHADING],
            [ACCESS_UNORDERED_ACCESS, ACCESS_SHADER_RESOURCE],
            [LAYOUT_UNORDERED_ACCESS, LAYOUT_SHADER_RESOURCE],
        ));
    }

    let cam = camera.and_then(valid_camera_basis);
    let flags = unpack_flags(cam.is_some(), reactive_active, hit_active);
    let (right, up, back, scale_x, scale_y) = match cam {
        Some(c) => (c.right, c.up, c.back, c.scale_x, c.scale_y),
        None => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], 1.0, 1.0),
    };
    let constants = UnpackConstants {
        width: render[0],
        height: render[1],
        diffuse_is_srgb: u32::from(srv0.Format == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB),
        flags,
        right,
        scale_x,
        up,
        scale_y,
        back,
        _pad: 0.0,
    };

    crate::cardzones::own(list, "layer: G-buffer unpack for DLSS-RR");
    #[cfg(feature = "diagnostics")]
    list.note_op(|| "G-buffer unpack (ours): RAGE MRT rtv0..2 -> linear DLSS-RR inputs".to_owned());

    let cmd = &list.list;
    // SAFETY: open host command list; ring-buffered descriptor slots in our
    // process-lifetime shader-visible heap; inputs & outputs kept alive on
    // `list`; barriers match layouts before and after dispatch.
    unsafe {
        host.device.CreateShaderResourceView(diffuse_tex, Some(&srv0), cpu(0));
        crate::shows::wrote(cpu(0), Some(diffuse_tex), "gbuffer unpack SRV t0 (diffuse)");
        host.device.CreateShaderResourceView(normal_rough_tex, Some(&srv1), cpu(1));
        crate::shows::wrote(cpu(1), Some(normal_rough_tex), "gbuffer unpack SRV t1 (normal+roughness)");
        host.device.CreateShaderResourceView(specular_tex, Some(&srv2), cpu(2));
        crate::shows::wrote(cpu(2), Some(specular_tex), "gbuffer unpack SRV t2 (specular F0)");
        match (reactive_active, reactive_src) {
            (true, Some((color_tex, _))) => {
                host.device.CreateShaderResourceView(color_tex, Some(&srv3), cpu(3));
                crate::shows::wrote(cpu(3), Some(color_tex), "gbuffer unpack SRV t3 (HDR color)");
            }
            _ => {
                host.device.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&srv3), cpu(3));
                crate::shows::wrote(cpu(3), None, "gbuffer unpack SRV t3 (null)");
            }
        }
        match (hit_active, &hit_resolved) {
            (true, Some((_, _, hit_tex, _))) => {
                host.device.CreateShaderResourceView(*hit_tex, Some(&srv4), cpu(4));
                crate::shows::wrote(cpu(4), Some(*hit_tex), "gbuffer unpack SRV t4 (specular hit distance)");
            }
            _ => {
                host.device.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&srv4), cpu(4));
                crate::shows::wrote(cpu(4), None, "gbuffer unpack SRV t4 (null)");
            }
        }

        host.device.CreateUnorderedAccessView(
            &unpacked.diffuse_albedo,
            None::<&ID3D12Resource>,
            Some(&uav_rgba16f),
            cpu(5),
        );
        crate::shows::wrote(cpu(5), Some(&unpacked.diffuse_albedo), "gbuffer unpack UAV u0 (diffuse)");
        host.device.CreateUnorderedAccessView(
            &unpacked.specular_albedo,
            None::<&ID3D12Resource>,
            Some(&uav_rgba16f),
            cpu(6),
        );
        crate::shows::wrote(cpu(6), Some(&unpacked.specular_albedo), "gbuffer unpack UAV u1 (specular)");
        host.device.CreateUnorderedAccessView(
            &unpacked.normals,
            None::<&ID3D12Resource>,
            Some(&uav_rgba16f),
            cpu(7),
        );
        crate::shows::wrote(cpu(7), Some(&unpacked.normals), "gbuffer unpack UAV u2 (normals+roughness)");
        if let Some(hit) = &unpacked.specular_hit_distance
            && hit_active
        {
            host.device.CreateUnorderedAccessView(
                hit,
                None::<&ID3D12Resource>,
                Some(&uav_r16f),
                cpu(8),
            );
            crate::shows::wrote(cpu(8), Some(hit), "gbuffer unpack UAV u3 (specular hit distance)");
        } else {
            host.device.CreateUnorderedAccessView(
                None::<&ID3D12Resource>,
                None::<&ID3D12Resource>,
                Some(&uav_r16f),
                cpu(8),
            );
            crate::shows::wrote(cpu(8), None, "gbuffer unpack UAV u3 (null)");
        }
        if let Some(reactive) = &unpacked.reactive_mask
            && reactive_active
        {
            host.device.CreateUnorderedAccessView(
                reactive,
                None::<&ID3D12Resource>,
                Some(&uav_r8unorm),
                cpu(9),
            );
            crate::shows::wrote(cpu(9), Some(reactive), "gbuffer unpack UAV u4 (reactive mask)");
        } else {
            host.device.CreateUnorderedAccessView(
                None::<&ID3D12Resource>,
                None::<&ID3D12Resource>,
                Some(&uav_r8unorm),
                cpu(9),
            );
            crate::shows::wrote(cpu(9), None, "gbuffer unpack UAV u4 (null)");
        }

        if !input_to.is_empty() {
            crate::barriers::record_textures(cmd, &input_to);
        }
        crate::barriers::record_textures(cmd, &out_to_uav);

        cmd.SetDescriptorHeaps(&[Some(pass.views.clone())]);
        cmd.SetComputeRootSignature(&pass.root);
        cmd.SetPipelineState(&pass.pipeline);
        cmd.SetComputeRoot32BitConstants(
            0,
            UNPACK_CONSTANTS_DWORDS,
            (&raw const constants).cast(),
            0,
        );
        cmd.SetComputeRootDescriptorTable(
            1,
            D3D12_GPU_DESCRIPTOR_HANDLE {
                ptr: pass.gpu + u64::from(base * pass.step),
            },
        );
        cmd.Dispatch(
            render[0].div_ceil(UNPACK_GROUP_SIZE),
            render[1].div_ceil(UNPACK_GROUP_SIZE),
            1,
        );

        crate::barriers::record_textures(cmd, &out_to_srv);
        if !input_back.is_empty() {
            crate::barriers::record_textures(cmd, &input_back);
        }
    }

    list.hold(Box::new((diffuse_copy, normal_rough_copy, specular_copy)));
    if let Some((held, hit_copy, _, _)) = hit_resolved {
        list.hold(Box::new((held, hit_copy)));
    }
    list.keep(&unpacked.diffuse_albedo);
    list.keep(&unpacked.specular_albedo);
    list.keep(&unpacked.normals);
    if let Some(hit) = &unpacked.specular_hit_distance {
        list.keep(hit);
    }
    if let Some(reactive) = &unpacked.reactive_mask {
        list.keep(reactive);
    }
    if let Some((color_tex, _)) = reactive_src
        && reactive_active
    {
        list.keep(color_tex);
    }
    state.after_foreign(list);

    Some(unpacked)
}

/// Transitions all unpacked DLSS-RR textures (including optional
/// `specular_hit_distance` and `reactive_mask`) from `LAYOUT_SHADER_RESOURCE`
/// back to `LAYOUT_COMMON` once DLSS-RR evaluation has been recorded on `list`.
pub(crate) fn finish_unpack_barriers(list: &HostList, unpacked: &UnpackedBuffers) {
    let mut barriers = Vec::with_capacity(5);
    for tex in [
        &unpacked.diffuse_albedo,
        &unpacked.specular_albedo,
        &unpacked.normals,
    ] {
        barriers.push(tex_barrier(
            tex,
            [SYNC_COMPUTE_SHADING, SYNC_ALL],
            [ACCESS_SHADER_RESOURCE, ACCESS_COMMON],
            [LAYOUT_SHADER_RESOURCE, LAYOUT_COMMON],
        ));
    }
    if let Some(hit) = &unpacked.specular_hit_distance {
        barriers.push(tex_barrier(
            hit,
            [SYNC_COMPUTE_SHADING, SYNC_ALL],
            [ACCESS_SHADER_RESOURCE, ACCESS_COMMON],
            [LAYOUT_SHADER_RESOURCE, LAYOUT_COMMON],
        ));
    }
    if let Some(reactive) = &unpacked.reactive_mask {
        barriers.push(tex_barrier(
            reactive,
            [SYNC_COMPUTE_SHADING, SYNC_ALL],
            [ACCESS_SHADER_RESOURCE, ACCESS_COMMON],
            [LAYOUT_SHADER_RESOURCE, LAYOUT_COMMON],
        ));
    }
    crate::barriers::record_textures(&list.list, &barriers);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(ptr: usize, format: u32, width: u32, height: u32) -> TargetInfo {
        TargetInfo {
            title_ptr: ptr,
            format,
            width,
            height,
            mip_levels: 1,
            array_size: 1,
            sample_count: 1,
        }
    }

    #[test]
    fn disabled_fast_path_when_env_unset() {
        // Default test environment has CLANCY_GBUFFER_DUMP unset.
        if std::env::var_os("CLANCY_GBUFFER_DUMP").is_none() {
            assert!(!enabled());
            assert!(dump_dir().is_none());
        }
        assert_eq!(parse_dump_env(None, None), None);
        assert_eq!(parse_dump_env(Some(""), None), None);
        assert_eq!(parse_dump_env(Some("0"), None), None);
        assert_eq!(parse_dump_env(Some("false"), Some("C:\\cap")), None);
        assert_eq!(parse_dump_env(Some("OFF"), None), None);
    }

    #[test]
    fn parse_dump_env_supports_flag_and_explicit_folder() {
        assert_eq!(
            parse_dump_env(Some("1"), None),
            Some(PathBuf::from("gbuffer-dump"))
        );
        assert_eq!(
            parse_dump_env(Some("true"), Some("D:\\captures")),
            Some(PathBuf::from("D:\\captures").join("gbuffer"))
        );
        assert_eq!(
            parse_dump_env(Some("D:\\tmp\\my_gbuf"), Some("D:\\captures")),
            Some(PathBuf::from("D:\\tmp\\my_gbuf"))
        );
    }

    #[test]
    fn select_primary_ignores_smaller_shadow_half_res_and_few_rtv_passes() {
        let render = [1920, 1080];
        let passes = vec![
            // Half-res 4-RTV pass (should be ignored)
            MrtPass {
                rtvs: vec![
                    target(0x100, 28, 960, 540),
                    target(0x101, 24, 960, 540),
                    target(0x102, 28, 960, 540),
                    target(0x103, 10, 960, 540),
                ],
                depth: Some(target(0x1ff, 44, 960, 540)),
                bind_count: 200,
                first_seen: 0,
            },
            // Shadow atlas 4-RTV pass (should be ignored)
            MrtPass {
                rtvs: vec![
                    target(0x200, 28, 1024, 1024),
                    target(0x201, 28, 1024, 1024),
                    target(0x202, 28, 1024, 1024),
                    target(0x203, 28, 1024, 1024),
                ],
                depth: Some(target(0x2ff, 40, 1024, 1024)),
                bind_count: 500,
                first_seen: 1,
            },
            // Full-res 2-RTV pass (< MIN_GBUFFER_RTVS, should be ignored)
            MrtPass {
                rtvs: vec![
                    target(0x300, 10, 1920, 1080),
                    target(0x301, 34, 1920, 1080),
                ],
                depth: Some(target(0x3ff, 19, 1920, 1080)),
                bind_count: 900,
                first_seen: 2,
            },
            // Full-res 3-RTV decal pass
            MrtPass {
                rtvs: vec![
                    target(0x400, 28, 1920, 1080),
                    target(0x401, 24, 1920, 1080),
                    target(0x402, 28, 1920, 1080),
                ],
                depth: Some(target(0x4ff, 19, 1920, 1080)),
                bind_count: 40,
                first_seen: 3,
            },
            // Full-res 4-RTV main G-buffer pass (must win!)
            MrtPass {
                rtvs: vec![
                    target(0x500, 28, 1920, 1080),
                    target(0x501, 24, 1920, 1080),
                    target(0x502, 28, 1920, 1080),
                    target(0x503, 10, 1920, 1080),
                ],
                depth: Some(target(0x5ff, 19, 1920, 1080)),
                bind_count: 350,
                first_seen: 4,
            },
        ];

        assert_eq!(select_primary_pass(&passes, render), Some(4));
        // Below MIN_DISPATCHES, dump must not trigger.
        assert_eq!(should_trigger_dump(MIN_DISPATCHES - 1, &passes, render), None);
        // At MIN_DISPATCHES, dump triggers on pass 4.
        assert_eq!(should_trigger_dump(MIN_DISPATCHES, &passes, render), Some(4));
    }

    #[test]
    fn select_primary_tiebreaks_on_depth_then_bind_count_and_ignores_msaa() {
        let render = [1280, 720];
        let mut msaa_target = target(0x600, 28, 1280, 720);
        msaa_target.sample_count = 4;

        let passes = vec![
            // MSAA 5-RTV pass: must be ignored
            MrtPass {
                rtvs: vec![
                    msaa_target.clone(),
                    msaa_target.clone(),
                    msaa_target.clone(),
                    msaa_target.clone(),
                    msaa_target,
                ],
                depth: Some(target(0x6ff, 19, 1280, 720)),
                bind_count: 999,
                first_seen: 0,
            },
            // 4-RTV without depth, high bind count
            MrtPass {
                rtvs: vec![
                    target(0x700, 28, 1280, 720),
                    target(0x701, 24, 1280, 720),
                    target(0x702, 28, 1280, 720),
                    target(0x703, 10, 1280, 720),
                ],
                depth: None,
                bind_count: 800,
                first_seen: 1,
            },
            // 4-RTV with depth, lower bind count
            MrtPass {
                rtvs: vec![
                    target(0x800, 28, 1280, 720),
                    target(0x801, 24, 1280, 720),
                    target(0x802, 28, 1280, 720),
                    target(0x803, 10, 1280, 720),
                ],
                depth: Some(target(0x8ff, 19, 1280, 720)),
                bind_count: 15,
                first_seen: 2,
            },
            // 4-RTV with depth, higher bind count (must win!)
            MrtPass {
                rtvs: vec![
                    target(0x900, 28, 1280, 720),
                    target(0x901, 24, 1280, 720),
                    target(0x902, 28, 1280, 720),
                    target(0x903, 10, 1280, 720),
                ],
                depth: Some(target(0x9ff, 19, 1280, 720)),
                bind_count: 420,
                first_seen: 3,
            },
        ];

        assert_eq!(select_primary_pass(&passes, render), Some(3));
    }

    #[test]
    fn format_manifest_json_contains_exact_metadata() {
        let meta = DumpMeta {
            dispatch: 120,
            render: [1920, 1080],
            primary_pass_index: 0,
            total_mrt_passes_in_frame: 3,
            render_passes: vec![ManifestPass {
                index: 0,
                is_primary: true,
                bind_count: 256,
                rtvs: vec![
                    target(0x1000, 28, 1920, 1080),
                    target(0x2000, 24, 1920, 1080),
                    target(0x3000, 10, 1920, 1080),
                ],
                depth: Some(target(0x4000, 19, 1920, 1080)),
            }],
        };
        let files = vec![
            ManifestFile {
                name: "gbuffer_rtv0".to_owned(),
                file: "gbuffer_rtv0.bin".to_owned(),
                role: "gbuffer_rtv",
                title_ptr: 0x1000,
                host_ptr: 0xdeadbeef,
                subresource: 0,
                resource_format: 28,
                footprint_format: 28,
                width: 1920,
                height: 1080,
                row_pitch: 7680,
                num_rows: 1080,
                row_size_bytes: 7680,
                total_bytes: 7680 * 1080,
                written: true,
            },
            ManifestFile {
                name: "upscale_vectors".to_owned(),
                file: "upscale_vectors.bin".to_owned(),
                role: "upscale_vectors",
                title_ptr: 0,
                host_ptr: 0xcafebabe,
                subresource: 0,
                resource_format: 34,
                footprint_format: 34,
                width: 1920,
                height: 1080,
                row_pitch: 7680,
                num_rows: 1080,
                row_size_bytes: 7680,
                total_bytes: 7680 * 1080,
                written: true,
            },
        ];

        let json = format_manifest_json(&meta, &files);
        assert!(json.starts_with("{\n"));
        assert!(json.trim_end().ends_with('}'));
        assert!(json.contains("\"dispatch\": 120"));
        assert!(json.contains("\"render\": [1920, 1080]"));
        assert!(json.contains("\"dxgi_format_name\": \"R8G8B8A8_UNORM\""));
        assert!(json.contains("\"dxgi_format_name\": \"R16G16_FLOAT\""));
        assert!(json.contains("\"row_pitch\": 7680"));
        assert!(json.contains("\"file\": \"gbuffer_rtv0.bin\""));
        assert!(json.contains("\"file\": \"upscale_vectors.bin\""));
        assert!(json.contains("\"written\": true"));
    }

    #[test]
    fn write_padded_readback_zero_pads_final_row_to_full_pitch() {
        let dir = std::env::temp_dir().join(format!(
            "clancy_gbuffer_pad_test_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("padded.bin");
        // Simulate 2 rows with row_pitch=256, row_size_bytes=12 -> total_bytes=268.
        let mut src = vec![0xABu8; 268];
        src[256..268].fill(0xCD);
        write_padded_readback(&path, &src, 512).unwrap();
        let out = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);

        assert_eq!(out.len(), 512);
        assert_eq!(&out[..268], &src[..]);
        assert!(out[268..].iter().all(|&b| b == 0));
    }

    #[test]
    fn select_gbuffer_pass_prefers_pass3_over_pass5_and_pass2() {
        // Fixtures matching the live 2000x832 GTA VI Phase 0 manifest.
        let render = [2000, 832];
        let depth_ptr: usize = 0x15f96212410;
        let vectors_ptr: usize = 0x162b956ca20;

        let pass2 = MrtPass {
            rtvs: vec![
                target(0x15f962118b0, 10, 2000, 832),
                target(0x162c51cb080, 42, 2000, 832),
            ],
            depth: Some(target(0x1630833f3d0, 44, 2000, 832)),
            bind_count: 1,
            first_seen: 0,
        };
        let pass5 = MrtPass {
            rtvs: vec![
                target(0x16309aeeb30, 27, 2000, 832),
                target(0x16309aeea50, 28, 2000, 832),
                target(0x16309aee7b0, 28, 2000, 832),
                target(0x16309aeedd0, 28, 2000, 832),
                target(0x16309aee5f0, 28, 2000, 832),
                target(0x16309aef850, 28, 2000, 832),
            ],
            depth: Some(target(depth_ptr, 19, 2000, 832)),
            bind_count: 20, // even with higher bind_count, Pass 3 wins via rtv4 == vectors
            first_seen: 1,
        };
        let pass3 = MrtPass {
            rtvs: vec![
                target(0x16309aeeb30, 27, 2000, 832),
                target(0x16309aeea50, 28, 2000, 832),
                target(0x16309aee7b0, 28, 2000, 832),
                target(0x16309aeedd0, 28, 2000, 832),
                target(vectors_ptr, 34, 2000, 832),
                target(0x16309aee6d0, 28, 2000, 832),
            ],
            depth: Some(target(depth_ptr, 19, 2000, 832)),
            bind_count: 8,
            first_seen: 2,
        };
        let pass6 = MrtPass {
            rtvs: vec![
                target(0x162fd0b4c00, 41, 2000, 832),
                target(0x162fd0b54c0, 61, 2000, 832),
                target(0x162fd0b4ea0, 61, 2000, 832),
            ],
            depth: Some(target(depth_ptr, 19, 2000, 832)),
            bind_count: 50,
            first_seen: 3,
        };

        let passes = vec![pass2.clone(), pass5.clone(), pass3, pass6.clone()];
        assert_eq!(
            select_gbuffer_pass(&passes, render, depth_ptr as This, vectors_ptr as This),
            Some(2)
        );

        // When only Pass 5 is present (without Pass 3), Pass 5 still matches
        // via rtv0..2 RGBA8 + depth == dsv (beating Pass 6's non-RGBA8 formats).
        let passes_no_3 = vec![pass2.clone(), pass5, pass6.clone()];
        assert_eq!(
            select_gbuffer_pass(&passes_no_3, render, depth_ptr as This, vectors_ptr as This),
            Some(1)
        );

        // Non-RGBA8 passes (e.g. Pass 4 with R16G16F in slot 2, or Pass 6 with
        // R32F/R8/R8) MUST be rejected rather than falling back to invalid data.
        let pass4 = MrtPass {
            rtvs: vec![
                target(0x16309aeeb30, 27, 2000, 832),
                target(0x16309aeea50, 28, 2000, 832),
                target(vectors_ptr, 34, 2000, 832),
            ],
            depth: Some(target(depth_ptr, 19, 2000, 832)),
            bind_count: 2,
            first_seen: 4,
        };
        let non_gbuffer = vec![pass2, pass4, pass6];
        assert_eq!(
            select_gbuffer_pass(&non_gbuffer, render, depth_ptr as This, vectors_ptr as This),
            None
        );
    }

    #[test]
    fn srv_format_mapping_and_hlsl_compile_cs_5_1() {
        use windows::core::s;

        assert_eq!(
            srv_format_for(DXGI_FORMAT_R8G8B8A8_TYPELESS),
            DXGI_FORMAT_R8G8B8A8_UNORM
        );
        assert_eq!(
            srv_format_for(DXGI_FORMAT_R8G8B8A8_UNORM),
            DXGI_FORMAT_R8G8B8A8_UNORM
        );
        assert_eq!(
            srv_format_for(DXGI_FORMAT_R8G8B8A8_UNORM_SRGB),
            DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
        );
        assert_eq!(
            srv_format_for(DXGI_FORMAT_B8G8R8A8_TYPELESS),
            DXGI_FORMAT_B8G8R8A8_UNORM
        );
        assert_eq!(
            srv_format_for(DXGI_FORMAT_R32_TYPELESS),
            DXGI_FORMAT_R32_FLOAT
        );
        assert_eq!(
            srv_format_for(DXGI_FORMAT_R16_TYPELESS),
            DXGI_FORMAT_R16_FLOAT
        );
        assert_eq!(
            srv_format_for(DXGI_FORMAT_R32G32_TYPELESS),
            DXGI_FORMAT_R32G32_FLOAT
        );
        assert_eq!(
            srv_format_for(DXGI_FORMAT_R16G16_TYPELESS),
            DXGI_FORMAT_R16G16_FLOAT
        );
        assert_eq!(
            srv_format_for(DXGI_FORMAT_R32G32B32A32_TYPELESS),
            DXGI_FORMAT_R32G32B32A32_FLOAT
        );
        assert_eq!(
            srv_format_for(DXGI_FORMAT_R16G16B16A16_TYPELESS),
            DXGI_FORMAT_R16G16B16A16_FLOAT
        );
        for fmt in [
            DXGI_FORMAT_R32_FLOAT,
            DXGI_FORMAT_R16_FLOAT,
            DXGI_FORMAT_R32_TYPELESS,
            DXGI_FORMAT_R16_TYPELESS,
            DXGI_FORMAT_R32G32_FLOAT,
            DXGI_FORMAT_R16G16_FLOAT,
            DXGI_FORMAT_R32G32_TYPELESS,
            DXGI_FORMAT_R16G16_TYPELESS,
            DXGI_FORMAT_R32G32B32A32_FLOAT,
            DXGI_FORMAT_R16G16B16A16_FLOAT,
            DXGI_FORMAT_R32G32B32A32_TYPELESS,
            DXGI_FORMAT_R16G16B16A16_TYPELESS,
        ] {
            assert!(is_hit_distance_format(fmt), "expected hit-distance format {fmt:?}");
        }
        assert!(!is_hit_distance_format(DXGI_FORMAT_R8G8B8A8_UNORM));
        assert!(!is_hit_distance_format(DXGI_FORMAT_R32_UINT));

        let bytecode = crate::host::compile(UNPACK_HLSL, s!("main"), s!("cs_5_1"))
            .expect("G-buffer unpack HLSL must compile as cs_5_1");
        assert!(bytecode.len() > 64, "compiled DXBC bytecode unexpectedly small");
        assert_eq!(&bytecode[..4], b"DXBC");
    }

    #[test]
    fn unpack_flags_gates_camera_reactive_and_hit_distance() {
        assert_eq!(unpack_flags(false, false, false), 0);
        assert_eq!(unpack_flags(true, false, false), 1);
        assert_eq!(unpack_flags(false, true, false), 2);
        assert_eq!(unpack_flags(false, false, true), 4);
        assert_eq!(unpack_flags(true, true, true), 7);
        assert_ne!(unpack_flags(false, false, true) & 4u32, 0);
        assert_eq!(unpack_flags(true, true, false) & 4u32, 0);
    }

    #[test]
    fn fallback_view_of_constants_validates_and_builds_rh_matrices() {
        // Orthonormal Z-up camera: right=(1,0,0), up=(0,0,1), back=(0,-1,0)
        // world_to_view upper 3x3 has columns [right, up, back]:
        //   row0 = [1, 0,  0, 0]
        //   row1 = [0, 0, -1, 0]
        //   row2 = [0, 1,  0, 0]
        //   row3 = [0, 0,  0, 1]
        // view_to_world = rot^T:
        //   row0 = [1,  0, 0, 0]  (right)
        //   row1 = [0,  0, 1, 0]  (up)
        //   row2 = [0, -1, 0, 0]  (back)
        //   row3 = [0,  0, 0, 1]
        let rot: [f32; 16] = [
            1.0, 0.0, 0.0, 0.0,
            0.0, 0.0, -1.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ];
        let inv: [f32; 16] = [
            1.0, 0.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, -1.0, 0.0, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ];
        let mut words = vec![0u32; 51];
        for i in 0..16 {
            words[i] = rot[i].to_bits();
            words[32 + i] = inv[i].to_bits();
        }
        words[16] = 0.75f32.to_bits(); // scale_x
        words[21] = 1.80f32.to_bits(); // scale_y
        words[48] = 10.0f32.to_bits(); // pos.x
        words[49] = 20.0f32.to_bits(); // pos.y
        words[50] = 30.0f32.to_bits(); // pos.z

        let fv = FallbackView::of_constants(&words).expect("valid orthonormal constants");
        // row3 = [-dot(pos, right), -dot(pos, up), -dot(pos, back), 1]
        //      = [-10, -30, +20, 1]
        assert!((fv.world_to_view[3][0] - (-10.0)).abs() < 1e-5);
        assert!((fv.world_to_view[3][1] - (-30.0)).abs() < 1e-5);
        assert!((fv.world_to_view[3][2] - 20.0).abs() < 1e-5);
        assert_eq!(fv.world_to_view[3][3], 1.0);

        let (w2v, v2c, basis) = fv
            .to_rr_camera([10000.0, 0.15], 1.0, 16.0 / 9.0, true)
            .expect("valid RH reversed-Z projection");
        assert_eq!(w2v, fv.world_to_view);
        assert_eq!(v2c[2][3], -1.0); // RH
        assert!(v2c[2][2] > 0.0 && v2c[3][2] > 0.0); // reversed-Z
        assert_eq!(basis.right, [1.0, 0.0, 0.0]);
        assert_eq!(basis.up, [0.0, 0.0, 1.0]);
        assert_eq!(basis.back, [0.0, -1.0, 0.0]);
        assert!((basis.scale_x - v2c[0][0]).abs() < 1e-6);
        assert!((basis.scale_y - v2c[1][1]).abs() < 1e-6);

        // Short slice rejected.
        assert!(FallbackView::of_constants(&words[..50]).is_none());
        // Non-transposed inverse rejected.
        let mut bad_inv = words.clone();
        bad_inv[32 + 1] = 0.5f32.to_bits();
        assert!(FallbackView::of_constants(&bad_inv).is_none());
        // Non-orthonormal rotation rejected.
        let mut bad_rot = words.clone();
        bad_rot[0] = 2.0f32.to_bits();
        bad_rot[32] = 2.0f32.to_bits();
        assert!(FallbackView::of_constants(&bad_rot).is_none());
    }

    #[test]
    fn valid_camera_basis_rejects_zero_or_non_finite_scales() {
        let good = CameraBasis {
            right: [1.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
            back: [0.0, -1.0, 0.0],
            scale_x: 0.75,
            scale_y: 1.8,
        };
        assert!(valid_camera_basis(good).is_some());
        assert!(valid_camera_basis(CameraBasis { scale_x: 0.0, ..good }).is_none());
        assert!(valid_camera_basis(CameraBasis { scale_y: f32::NAN, ..good }).is_none());
        assert!(valid_camera_basis(CameraBasis { right: [f32::INFINITY, 0.0, 0.0], ..good }).is_none());
    }

    #[test]
    fn cached_targets_expire_after_max_miss_streak() {
        let render = [2000, 832];
        let ptrs = [0x1000, 0x2000, 0x3000];
        let mut state = FrameState::default();
        state.record_hit(render, ptrs);

        // Miss 1 and 2 bridge ordering jitter; miss 3 expires the cache.
        assert_eq!(state.take_cached_on_miss(render), Some(ptrs));
        assert_eq!(state.take_cached_on_miss(render), Some(ptrs));
        assert_eq!(state.take_cached_on_miss(render), None);
        assert!(state.last_targets.is_none());

        // A strict hit resets the streak cleanly.
        state.record_hit(render, ptrs);
        assert_eq!(state.cache_miss_streak, 0);
        assert_eq!(state.take_cached_on_miss(render), Some(ptrs));
        // Resolution mismatch returns None.
        assert_eq!(state.take_cached_on_miss([1920, 1080]), None);
    }
}
