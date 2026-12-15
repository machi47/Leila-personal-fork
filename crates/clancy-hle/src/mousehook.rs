//! Direct 1:1 mouse camera (`CLANCY_MOUSE_CAMERA=direct`, default on when MnK is
//! active), for build 1.0.2.1 (RVAs from the preferred base `0x140000000`). Set
//! `CLANCY_MOUSE_CAMERA=stick` (or `0`/`off`) to restore emulated right-stick
//! camera control (`gameinput::mouse`).
//!
//! Ported from Darner (`crates/darner-hle/src/mousehook.rs`, GPL-3.0,
//! TrustNo1, git.gtahub.st/trustno1/Darner): the look hook and the radial
//! wheel check.
//!
//! Hooks `look_pull` (`0x140e4e3d0`), the one consumer that fills the
//! `LookInputBlock` `(dHeading, dPitch)` radian deltas for both of the
//! title's look cameras. When it returns, the raw mouse motion since the last
//! call, times the sensitivity and the title's own zoom scale (`[block +
//! 0x30]`, `[block + 0x34]`), is added to the deltas `[block + 0x00]`
//! (heading) and `[block + 0x04]` (pitch): no stick, no dead zone, no
//! smoothing, no acceleration. While the weapon / radio wheel is open, or
//! the title has not asked for the camera lately (menus, the map), the mouse
//! goes to the right stick as before. Nothing is hooked unless the hook's
//! prologue matches that build's bytes.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use clancy_loader::callhook::{self, Regs};

use crate::modules::gameinput::{self, mouse};

const PREFERRED: usize = 0x1_4000_0000;
const LOOK_PULL: usize = 0x00e4_e3d0;
const LOOK_PULL_PROLOGUE: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53];

const ENGINE_TIME_MS: usize = 0x0abb_ef40;
const UI_FRONTEND_ACTIVE: usize = 0x0984_8c01;
const USER_PAUSE: usize = 0x0abb_e2e0;
const MENU_PAUSE: usize = 0x0abb_e2e1;
const SYS_PAUSE: usize = 0x0744_6278;
const LOCAL_PLAYER: usize = 0x0ab5_6e38;
const UI_HUD_MGR: usize = 0x0999_abd8;
const HUD_STD_STATE_VFN: usize = 0x04df_8430;

/// The weapon / equipment / radio wheel.
const HUD_QUICK_SELECT: u32 = crate::namehash::joaat("hud_quick_select");
const HUD_PAUSE_MENU: u32 = crate::namehash::joaat("pause_menu");
const HUD_SHOP_MENU: u32 = crate::namehash::joaat("shop_menu");

/// Radians per mouse count at `sensitivity = 1.0` (Darner's default).
const DEFAULT_CAMERA_SENS: f32 = 0.0015;
/// The camera counts as live while the title asked for it this recently.
const LIVE_US: u64 = 100_000;
/// A second look camera that asks within this time gets the same motion.
const BLEND_US: u64 = 1_500;
/// Maximum age of the cached radial-wheel hint before falling back to a live HUD check.
const RADIAL_HINT_MAX_AGE_US: u64 = 50_000;

/// The image, once the look hook is in (0: not hooked).
static BASE: AtomicUsize = AtomicUsize::new(0);
static AFTER: AtomicUsize = AtomicUsize::new(0);
/// Cached radial-wheel flag refreshed on the 8 ms poll so `look_returned` avoids
/// walking the HUD table on the camera thread.
static RADIAL_WHEEL_CACHED: AtomicBool = AtomicBool::new(false);
static RADIAL_WHEEL_CACHED_US: AtomicU64 = AtomicU64::new(0);
/// Mouse counts not yet given to the camera.
static CAM_DX: AtomicI32 = AtomicI32::new(0);
static CAM_DY: AtomicI32 = AtomicI32::new(0);
/// When the title last asked for the camera (µs since [`START`]; 0: never).
static LAST_LOOK_US: AtomicU64 = AtomicU64::new(0);
/// `(block, when, dx, dy)` of the last hand-out, for the second camera.
static BLEND_LATCH: Mutex<(usize, u64, i32, i32)> = Mutex::new((0, 0, 0, 0));
static START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Sub-frame input kind tag shared with `clancy_gpu::latewarp`.
pub const SUBFRAME_MOUSE: u8 = 1;
pub const SUBFRAME_STICK: u8 = 2;

/// Last `look_pull` timestamp across both mouse and gamepad input (µs since [`START`]).
static LAST_ANY_LOOK_US: AtomicU64 = AtomicU64::new(0);
/// Last zoom multipliers observed in `LookInputBlock` (`+0x30`, `+0x34`), `f32::to_bits`.
static LAST_ZOOM_X: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
static LAST_ZOOM_Y: AtomicU32 = AtomicU32::new(1.0f32.to_bits());

/// Gamepad look-rate snapshot observed from RAGE's own `LookInputBlock` output
/// (`+0x00` dHeading, `+0x04` dPitch) before mouse injection, paired with the
/// live host right-stick deflection at that tick.
#[derive(Clone, Copy, Default)]
struct PadLookSample {
    at_us: u64,
    omega_h: f32,
    omega_p: f32,
    tick_rx: f32,
    tick_ry: f32,
}

static PAD_LOOK: Mutex<PadLookSample> = Mutex::new(PadLookSample {
    at_us: 0,
    omega_h: 0.0,
    omega_p: 0.0,
    tick_rx: 0.0,
    tick_ry: 0.0,
});

/// Raw mouse counts consumed by `look_pull` during the current simulation tick,
/// bridged until `note_tick_camera_published()` runs at `tick_end` so
/// `SIM_LATEST_CAMERA + SUBFRAME_BRIDGE + CAM_DX` stays mathematically continuous
/// with zero 1-frame drop/jump across the `look_pull` -> `tick_end` boundary.
static SUBFRAME_BRIDGE: Mutex<(i32, i32)> = Mutex::new((0, 0));

/// Max single sub-frame mouse prediction (radians, ~5°).
const MAX_SUBFRAME_MOUSE_RAD: f32 = 0.08726646;
/// Max single sub-frame gamepad extrapolation (radians, ~2°).
const MAX_SUBFRAME_STICK_RAD: f32 = 0.034906585;
/// Conservative damping on gamepad velocity extrapolation so stick acceleration
/// curves never overshoot.
const STICK_EXTRAP_DAMPING: f32 = 0.65;
/// Max age of a gamepad look sample for sub-frame extrapolation (µs).
const MAX_STICK_EXTRAP_US: u64 = 30_000;
/// Minimum live/tick stick deflection to extrapolate (clears drift/release).
const STICK_DEADZONE: f32 = 0.15;

fn parse_direct_camera(value: Option<&str>) -> bool {
    match value.map(|v| v.trim().to_ascii_lowercase()) {
        None => true,
        Some(v) if v.is_empty() => true,
        Some(v) => !matches!(v.as_str(), "0" | "off" | "false" | "no" | "stick" | "emulated"),
    }
}

/// Direct 1:1 mouse camera is on by default when mouse and keyboard are active,
/// unless opted out via `CLANCY_MOUSE_CAMERA=stick|0|off|false|emulated`.
static WANTED: LazyLock<bool> = LazyLock::new(|| {
    mouse::mnk_enabled() && parse_direct_camera(std::env::var("CLANCY_MOUSE_CAMERA").ok().as_deref())
});
/// Radians per count at `sensitivity = 1.0` (`CLANCY_MOUSE_CAMERA_SENS`).
static CAMERA_SENS: LazyLock<f32> = LazyLock::new(|| {
    std::env::var("CLANCY_MOUSE_CAMERA_SENS")
        .ok()
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite() && (0.00005..=0.05).contains(v))
        .unwrap_or(DEFAULT_CAMERA_SENS)
});

thread_local! {
    /// Calls of `look_pull` under way on this thread: `(real_ret, block)`.
    static LOOK_CALLS: RefCell<Vec<(u64, u64)>> = const { RefCell::new(Vec::new()) };
}

fn now_us() -> u64 {
    START.elapsed().as_micros() as u64 + 1
}

fn ptr_ok(at: u64) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 3) == 0
}

/// The mapped image's size, from its headers.
fn image_size(base: usize) -> usize {
    // SAFETY: a mapped image keeps its headers: `e_lfanew` at 0x3c, and the
    // 64-bit optional header's `SizeOfImage` at NT headers + 0x50.
    unsafe {
        let nt = base + ((base + 0x3c) as *const u32).read_unaligned() as usize;
        ((nt + 0x50) as *const u32).read_unaligned() as usize
    }
}

fn bytes(base: usize, rva: usize, n: usize) -> Vec<u8> {
    if rva.saturating_add(n) > image_size(base) {
        return Vec::new();
    }
    // SAFETY: inside the mapped image, whose headers gave its size.
    unsafe { std::slice::from_raw_parts((base + rva) as *const u8, n) }.to_vec()
}

/// Whether the direct 1:1 mouse camera hook is installed (`CLANCY_MOUSE_CAMERA=direct`).
pub fn active() -> bool {
    BASE.load(Ordering::Acquire) != 0
}

/// Refreshes the cached radial-wheel state from the 8 ms input poll thread.
pub fn refresh_radial_wheel_cache() -> bool {
    let open = is_radial_wheel_active();
    RADIAL_WHEEL_CACHED.store(open, Ordering::Relaxed);
    RADIAL_WHEEL_CACHED_US.store(now_us(), Ordering::Release);
    open
}

fn cached_radial_wheel_active() -> bool {
    let last = RADIAL_WHEEL_CACHED_US.load(Ordering::Acquire);
    if last != 0 && now_us().saturating_sub(last) <= RADIAL_HINT_MAX_AGE_US {
        RADIAL_WHEEL_CACHED.load(Ordering::Relaxed)
    } else {
        is_radial_wheel_active()
    }
}

/// Raw mouse motion (counts), from `WM_INPUT` while the mouse is captured.
pub fn add_motion(dx: i32, dy: i32) {
    if BASE.load(Ordering::Relaxed) != 0 {
        CAM_DX.fetch_add(dx, Ordering::Relaxed);
        CAM_DY.fetch_add(dy, Ordering::Relaxed);
    }
}

/// Drops motion not yet given to the camera (the mouse was let go).
pub fn clear_motion() {
    if clancy_gpu::latewarp::active() {
        let mut bridge = SUBFRAME_BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
        CAM_DX.store(0, Ordering::Relaxed);
        CAM_DY.store(0, Ordering::Relaxed);
        *bridge = (0, 0);
    } else {
        CAM_DX.store(0, Ordering::Relaxed);
        CAM_DY.store(0, Ordering::Relaxed);
    }
}

/// Clears the bridged in-tick mouse counts once `ingame_ticking` has published
/// the updated simulation camera snapshot at `tick_end`.
pub fn note_tick_camera_published() {
    let mut bridge = SUBFRAME_BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
    *bridge = (0, 0);
}

/// Whether the mouse turns the camera directly now: the hook is in, the
/// title asked for the camera lately, and no weapon / radio wheel is open.
/// Otherwise the mouse goes to the right stick.
pub fn camera_live() -> bool {
    if BASE.load(Ordering::Relaxed) == 0 || mouse::right_stick_mouse_active() {
        return false;
    }
    let last = LAST_LOOK_US.load(Ordering::Relaxed);
    last != 0 && now_us().saturating_sub(last) < LIVE_US && !cached_radial_wheel_active()
}

/// The motion since the last hand-out; repeated for the second camera that
/// asks within [`BLEND_US`]. Motion gathered while the camera was not asked
/// for (menus, the map) is dropped, so the view does not jump afterwards.
fn take_motion(block: usize) -> (i32, i32) {
    let now = now_us();
    let last = LAST_LOOK_US.swap(now, Ordering::Relaxed);
    let mut latch = BLEND_LATCH.lock().unwrap_or_else(|e| e.into_inner());
    let (last_block, last_us, last_dx, last_dy) = *latch;
    if block != last_block && last_block != 0 && now.saturating_sub(last_us) < BLEND_US {
        return (last_dx, last_dy);
    }
    let (dx, dy) = if clancy_gpu::latewarp::active() {
        let mut bridge = SUBFRAME_BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
        let dx = CAM_DX.swap(0, Ordering::AcqRel);
        let dy = CAM_DY.swap(0, Ordering::AcqRel);
        let (dx, dy) = if last == 0 || now.saturating_sub(last) >= LIVE_US { (0, 0) } else { (dx, dy) };
        bridge.0 = bridge.0.saturating_add(dx);
        bridge.1 = bridge.1.saturating_add(dy);
        (dx, dy)
    } else {
        let dx = CAM_DX.swap(0, Ordering::AcqRel);
        let dy = CAM_DY.swap(0, Ordering::AcqRel);
        if last == 0 || now.saturating_sub(last) >= LIVE_US { (0, 0) } else { (dx, dy) }
    };
    *latch = (block, now, dx, dy);
    (dx, dy)
}

unsafe extern "C" fn look_entered(regs: *mut Regs) {
    // SAFETY: `callhook`'s saved volatile registers and stack return slot.
    let regs = unsafe { &mut *regs };
    let block = regs.rcx;
    if !ptr_ok(block) {
        return;
    }
    LOOK_CALLS.with(|c| c.borrow_mut().push((regs.ret, block)));
    regs.ret = AFTER.load(Ordering::Relaxed) as u64;
}

/// Computes live-gated gamepad right-stick sub-frame `(dHeading, dPitch)` in
/// radians from the last observed RAGE `LookInputBlock` angular rate and the
/// asynchronously polled live right-stick vector.
fn compute_stick_subframe(
    sample: PadLookSample,
    now_us: u64,
    live_rx: f32,
    live_ry: f32,
) -> Option<(f32, f32)> {
    if sample.at_us == 0 {
        return None;
    }
    let elapsed_us = now_us.saturating_sub(sample.at_us);
    if elapsed_us == 0 || elapsed_us > MAX_STICK_EXTRAP_US {
        return None;
    }
    let dt = elapsed_us as f32 * 1e-6;
    let axis_delta = |omega: f32, tick_axis: f32, live_axis: f32| -> f32 {
        if !omega.is_finite()
            || live_axis.abs() < STICK_DEADZONE
            || tick_axis.abs() < STICK_DEADZONE
            || live_axis * tick_axis <= 0.0
        {
            return 0.0;
        }
        let scale = (live_axis / tick_axis).clamp(0.0, 1.25);
        (omega * dt * scale * STICK_EXTRAP_DAMPING).clamp(-MAX_SUBFRAME_STICK_RAD, MAX_SUBFRAME_STICK_RAD)
    };
    let dh = axis_delta(sample.omega_h, sample.tick_rx, live_rx);
    let dp = axis_delta(sample.omega_p, sample.tick_ry, live_ry);
    if dh.abs() > 1e-5 || dp.abs() > 1e-5 {
        Some((dh, dp))
    } else {
        None
    }
}

/// Peeks unconsumed sub-frame look input `(dHeading_rad, dPitch_rad, kind)`
/// accumulated since the title's last `look_pull` simulation tick, for Reflex 2
/// Frame Warp (`clancy_gpu::latewarp`).
///
/// - For mouse (Direct 1:1 camera): reads `CAM_DX`/`CAM_DY` without clearing
///   them so RAGE still consumes the exact counts on its next tick.
/// - For gamepad: extrapolates RAGE's measured tick turn rate over elapsed
///   sub-frame time, gated against the live host right stick so release or
///   reversal zeroes immediately with no overshoot.
pub fn subframe_look_delta() -> Option<(f32, f32, u8)> {
    if BASE.load(Ordering::Acquire) == 0 {
        return None;
    }
    let now = now_us();
    let last_any = LAST_ANY_LOOK_US.load(Ordering::Relaxed);
    if last_any == 0 || now.saturating_sub(last_any) >= LIVE_US || cached_radial_wheel_active() {
        return None;
    }

    // 1. Direct 1:1 mouse counts arrived since last published sim camera (exact,
    //    bridged continuously across the `look_pull` -> `tick_end` window).
    if mouse::mouse_captured() && !mouse::right_stick_mouse_active() {
        let (dx, dy) = {
            let bridge = SUBFRAME_BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
            (
                bridge.0.saturating_add(CAM_DX.load(Ordering::Acquire)),
                bridge.1.saturating_add(CAM_DY.load(Ordering::Acquire)),
            )
        };
        if dx != 0 || dy != 0 {
            let sens = *CAMERA_SENS * mouse::camera_look_sensitivity();
            let sx = f32::from_bits(LAST_ZOOM_X.load(Ordering::Relaxed));
            let sy = f32::from_bits(LAST_ZOOM_Y.load(Ordering::Relaxed));
            let sx = if sx.is_finite() && (0.02..=2.0).contains(&sx) { sx } else { 1.0 };
            let sy = if sy.is_finite() && (0.02..=2.0).contains(&sy) { sy } else { 1.0 };
            let dh = (-(dx as f32) * sens * sx).clamp(-MAX_SUBFRAME_MOUSE_RAD, MAX_SUBFRAME_MOUSE_RAD);
            let dp = (if mouse::look_invert_y() { dy as f32 } else { -(dy as f32) } * sens * sy)
                .clamp(-MAX_SUBFRAME_MOUSE_RAD, MAX_SUBFRAME_MOUSE_RAD);
            if dh.abs() > 1e-5 || dp.abs() > 1e-5 {
                return Some((dh, dp, SUBFRAME_MOUSE));
            }
        }
    }

    // 2. Gamepad right-stick live-gated sub-frame extrapolation.
    let (live_rx, live_ry) = gameinput::live_right_stick();
    if live_rx.abs() >= STICK_DEADZONE || live_ry.abs() >= STICK_DEADZONE {
        let sample = *PAD_LOOK.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((dh, dp)) = compute_stick_subframe(sample, now, live_rx, live_ry) {
            return Some((dh, dp, SUBFRAME_STICK));
        }
    }

    None
}

/// Records zoom scales and RAGE's native gamepad look rate from `block`
/// before any mouse delta is added, so sub-frame Latewarp prediction works for
/// both mouse and controller players.
fn observe_look_block(block: u64) {
    let now = now_us();
    LAST_ANY_LOOK_US.store(now, Ordering::Relaxed);
    if !ptr_ok(block) {
        return;
    }
    let _ = std::panic::catch_unwind(|| {
        // SAFETY: `block` is the live `LookInputBlock` just filled by `look_pull`.
        let (cur_h, cur_p, zoom_x, zoom_y) = unsafe {
            let p = block as *const u8;
            (
                p.cast::<f32>().read_unaligned(),
                p.add(0x04).cast::<f32>().read_unaligned(),
                p.add(0x30).cast::<f32>().read_unaligned(),
                p.add(0x34).cast::<f32>().read_unaligned(),
            )
        };
        if zoom_x.is_finite() && (0.02..=2.0).contains(&zoom_x) {
            LAST_ZOOM_X.store(zoom_x.to_bits(), Ordering::Relaxed);
        }
        if zoom_y.is_finite() && (0.02..=2.0).contains(&zoom_y) {
            LAST_ZOOM_Y.store(zoom_y.to_bits(), Ordering::Relaxed);
        }
        let (rx, ry) = gameinput::live_right_stick();
        let mut pad = PAD_LOOK.lock().unwrap_or_else(|e| e.into_inner());
        let dt_us = now.saturating_sub(pad.at_us);
        // Skip the second blended look camera call within `BLEND_US` so `dt_us`
        // reflects the real inter-tick interval.
        if pad.at_us != 0 && dt_us < BLEND_US {
            return;
        }
        if pad.at_us != 0 && (4_000..=100_000).contains(&dt_us) {
            let inv_dt = 1e6 / dt_us as f32;
            let clamp_rate = |delta: f32| -> f32 {
                if delta.is_finite() { (delta * inv_dt).clamp(-12.0, 12.0) } else { 0.0 }
            };
            pad.omega_h = clamp_rate(cur_h);
            pad.omega_p = clamp_rate(cur_p);
            pad.tick_rx = rx;
            pad.tick_ry = ry;
        } else {
            pad.omega_h = 0.0;
            pad.omega_p = 0.0;
            pad.tick_rx = rx;
            pad.tick_ry = ry;
        }
        pad.at_us = now;
    });
}

unsafe extern "C" fn look_returned(_rax: u64, slot: *mut u64) {
    let Some((ret, block)) = LOOK_CALLS.with(|c| c.borrow_mut().pop()) else {
        crate::hook_return_lost("the mouse look hook (mousehook)");
    };
    // SAFETY: `after_code`'s return-address slot on the stack.
    unsafe { *slot = ret };

    if clancy_gpu::latewarp::active() && !cached_radial_wheel_active() {
        observe_look_block(block);
    }

    if !mouse::mouse_captured() {
        clear_motion();
        LAST_LOOK_US.store(now_us(), Ordering::Relaxed);
        return;
    }
    if cached_radial_wheel_active() || mouse::right_stick_mouse_active() {
        clear_motion();
        return;
    }
    let (dx, dy) = take_motion(block as usize);
    if dx == 0 && dy == 0 {
        return;
    }
    let _ = std::panic::catch_unwind(|| {
        let base = BASE.load(Ordering::Relaxed);
        let sens = *CAMERA_SENS * mouse::camera_look_sensitivity();
        let invert_y = mouse::look_invert_y();
        // SAFETY: `block` is the live `LookInputBlock` whose callee just
        // filled `+0x00..+0x38`; `base + ENGINE_TIME_MS` lies inside mapped `.data`.
        unsafe {
            let zoom_x = (block as *const u8).add(0x30).cast::<f32>().read_unaligned();
            let zoom_y = (block as *const u8).add(0x34).cast::<f32>().read_unaligned();
            let sx = if zoom_x.is_finite() && (0.02..=2.0).contains(&zoom_x) { zoom_x } else { 1.0 };
            let sy = if zoom_y.is_finite() && (0.02..=2.0).contains(&zoom_y) { zoom_y } else { 1.0 };
            // Z up, right handed: the mouse right (+dx) turns clockwise
            // (-heading), the mouse up (-dy) raises the pitch.
            let dh = -(dx as f32) * sens * sx;
            let dp = if invert_y { dy as f32 } else { -(dy as f32) } * sens * sy;
            let heading_ptr = (block as *mut u8).cast::<f32>();
            let pitch_ptr = (block as *mut u8).add(0x04).cast::<f32>();
            let cur_h = heading_ptr.read_unaligned();
            let cur_p = pitch_ptr.read_unaligned();
            heading_ptr.write_unaligned(if cur_h.is_finite() { cur_h + dh } else { dh });
            pitch_ptr.write_unaligned(if cur_p.is_finite() { cur_p + dp } else { dp });
            // The block's "looked lately" fields, as a stick that moved.
            let now_ms = ((base + ENGINE_TIME_MS) as *const u32).read_unaligned();
            (block as *mut u8).add(0x8c).cast::<f32>().write_unaligned(1.0);
            (block as *mut u8).add(0x90).cast::<u32>().write_unaligned(now_ms);
            (block as *mut u8).add(0x94).write(1);
        }
    });
}

/// Whether the HUD component `hash` is shown, from the HUD manager's sorted
/// table (`count` entries at `entries`).
unsafe fn hud_comp_visible(base: usize, entries: u64, count: usize, hash: u32) -> bool {
    let (mut lo, mut hi) = (0usize, count);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let entry = entries + (mid * 16) as u64;
        // SAFETY: the caller checked `entries` points at a table of `count` entries.
        let entry_hash = unsafe { (entry as *const u32).read_unaligned() };
        match entry_hash.cmp(&hash) {
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
            std::cmp::Ordering::Equal => {
                // SAFETY: each pointer is checked before it is read through.
                unsafe {
                    let comp = ((entry + 8) as *const u64).read_unaligned();
                    if !ptr_ok(comp) {
                        return false;
                    }
                    let vtbl = (comp as *const u64).read_unaligned();
                    if !ptr_ok(vtbl)
                        || ((vtbl + 0x28) as *const u64).read_unaligned()
                            != (base + HUD_STD_STATE_VFN) as u64
                    {
                        return false;
                    }
                    if ((comp + 0x3a) as *const u8).read() != 2
                        || ((comp + 0x38) as *const u16).read_unaligned() != 0
                    {
                        return false;
                    }
                    let vis = ((comp + 0x34) as *const u32).read_unaligned();
                    return (vis & 2) != 0 || (vis & 1) == 0;
                }
            }
        }
    }
    false
}

/// The HUD table, when it is there: `(entries, count)`.
unsafe fn hud_table(base: usize) -> Option<(u64, usize)> {
    // SAFETY: `base + UI_HUD_MGR` lies in the known build's `.data`; the
    // manager is checked before it is read through.
    unsafe {
        let mgr = ((base + UI_HUD_MGR) as *const u64).read_unaligned();
        if !ptr_ok(mgr) {
            return None;
        }
        let entries = ((mgr + 0x20) as *const u64).read_unaligned();
        let count = ((mgr + 0x28) as *const u16).read_unaligned() as usize;
        ((1..=4096).contains(&count) && ptr_ok(entries)).then_some((entries, count))
    }
}

/// Whether the title shows its weapon / equipment / radio wheel
/// (`hud_quick_select`), and no pause or shop menu.
pub fn is_radial_wheel_active() -> bool {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return false;
    }
    // SAFETY: `BASE` is set only for the known build; the RVAs lie in its `.data`.
    unsafe {
        if *((base + UI_FRONTEND_ACTIVE) as *const u8) != 0
            || *((base + USER_PAUSE) as *const u8) != 0
            || *((base + MENU_PAUSE) as *const u8) != 0
            || *((base + SYS_PAUSE) as *const u8) != 0
            || ((base + LOCAL_PLAYER) as *const u64).read_unaligned() == 0
        {
            return false;
        }
        if let Some((entries, count)) = hud_table(base) {
            if hud_comp_visible(base, entries, count, HUD_PAUSE_MENU)
                || hud_comp_visible(base, entries, count, HUD_SHOP_MENU)
            {
                return false;
            }
            return hud_comp_visible(base, entries, count, HUD_QUICK_SELECT);
        }
    }
    false
}

/// Places the look hook when `CLANCY_MOUSE_CAMERA=direct` and the image is
/// build 1.0.2.1 (its hook's prologue matches).
///
/// # Safety
/// `base` is the mapped title image and no title thread runs yet.
pub unsafe fn install(base: usize) {
    if !*WANTED {
        return;
    }
    let found = bytes(base, LOOK_PULL, LOOK_PULL_PROLOGUE.len());
    if found != LOOK_PULL_PROLOGUE {
        tracing::warn!(
            ?found,
            "mouse camera: the title's look function differs (another build?): the mouse stays on the right stick"
        );
        return;
    }
    let stub = match callhook::after_stub(look_returned) {
        Ok(stub) => stub,
        Err(e) => {
            tracing::warn!(error = %e, "mouse camera: no direct camera (after_stub failed)");
            return;
        }
    };
    AFTER.store(stub, Ordering::Relaxed);
    BASE.store(base, Ordering::Release);
    // SAFETY: the caller's promise; `hook_entry` checks the 8-byte prologue again.
    match unsafe { callhook::hook_entry(base + LOOK_PULL, &LOOK_PULL_PROLOGUE, look_entered) } {
        Ok(()) => tracing::info!(
            at = format_args!("{:#x}", PREFERRED + LOOK_PULL),
            radians_per_count = *CAMERA_SENS,
            "mouse camera: direct 1:1 camera hook installed (CLANCY_MOUSE_CAMERA=direct)"
        ),
        Err(e) => {
            BASE.store(0, Ordering::Release);
            tracing::warn!(error = %e, "mouse camera: hook not placed; the mouse stays on the right stick");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PadLookSample, compute_stick_subframe, parse_direct_camera};

    /// The HUD names hash to the values the title's HUD manager keys by.
    #[test]
    fn hud_names_hash_to_the_titles_keys() {
        assert_eq!(super::HUD_QUICK_SELECT, 0x2c79_0e9c);
        assert_eq!(super::HUD_PAUSE_MENU, 0x01c4_6ad2);
        assert_eq!(super::HUD_SHOP_MENU, 0x4ce0_2008);
    }

    #[test]
    fn direct_camera_defaults_on_with_stick_opt_out() {
        assert!(parse_direct_camera(None));
        assert!(parse_direct_camera(Some("")));
        assert!(parse_direct_camera(Some("direct")));
        assert!(parse_direct_camera(Some("1")));
        assert!(parse_direct_camera(Some("native")));
        assert!(!parse_direct_camera(Some("stick")));
        assert!(!parse_direct_camera(Some("emulated")));
        assert!(!parse_direct_camera(Some("0")));
        assert!(!parse_direct_camera(Some("off")));
        assert!(!parse_direct_camera(Some("false")));
        assert!(!parse_direct_camera(Some(" OFF ")));
    }

    #[test]
    fn stick_subframe_extrapolates_proportionally_and_zeros_on_release_or_reversal() {
        let sample = PadLookSample {
            at_us: 1_000_000,
            omega_h: -2.0, // turning right at 2 rad/s
            omega_p: 1.0,  // tilting up at 1 rad/s
            tick_rx: 0.8,
            tick_ry: 0.5,
        };
        // 10 ms later with identical stick deflection -> damped omega * 0.01s * 0.65
        let (dh, dp) = compute_stick_subframe(sample, 1_010_000, 0.8, 0.5).expect("active stick");
        assert!((dh - (-0.013)).abs() < 1e-5, "dh={dh}");
        assert!((dp - 0.0065).abs() < 1e-5, "dp={dp}");

        // Half stick deflection -> tapers smoothly to half rate
        let (dh_half, dp_half) = compute_stick_subframe(sample, 1_010_000, 0.4, 0.25).expect("tapered");
        assert!((dh_half - (-0.0065)).abs() < 1e-5, "dh_half={dh_half}");
        assert!((dp_half - 0.00325).abs() < 1e-5, "dp_half={dp_half}");

        // Released stick -> instant None (zero overshoot)
        assert_eq!(compute_stick_subframe(sample, 1_010_000, 0.05, 0.0), None);

        // Reversed stick -> instant None
        assert_eq!(compute_stick_subframe(sample, 1_010_000, -0.8, -0.5), None);

        // Stale sample (>30 ms) -> None
        assert_eq!(compute_stick_subframe(sample, 1_050_000, 0.8, 0.5), None);
    }
}
