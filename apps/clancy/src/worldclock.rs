//! A world that holds still, for measurements: `CLANCY_TIME_OF_DAY=HH:MM` sets the game's clock to that time once the
//! player is in the world and sets it again every second after, so the light stays where it is through a run;
//! `CLANCY_WEATHER=<index>` sets that weather at once and locks it (the title's own flag). Both run as the title's own
//! calls on its task queue 4, the phase its cheats use. Build 1.0.2.1 only (BLAKE3 b99f876b...): every place is
//! compared with the bytes it was written for before anything is written, and another build is left alone and said so.
//!
//! How: the title's task-queue function `+0x2e5b80(phase, closure)` (about 2,300 callers, from the game's update and its
//! workers, so a thread that calls it has the queues) is detoured; while a set is due, our hook hands the queue a closure
//! of ours for phase 4 through the original function, and that closure calls `CLOCK_SetTimeOfDayExact(hour, minute, 0)`
//! (`+0x1ab9b20`) and `WEATHER_SetWeatherTypeImmediate(index, 1)` (`+0x2371e60`). Adapted from Zelbrad/VIda
//! (`crates/victory-hle/src/bench.rs`, `crates/victory-loader/src/queue_hook.rs`), GPL-3.0-or-later.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*};
use std::time::Instant;

/// The task-queue function: `(phase, closure)`.
const QUEUE: usize = 0x2e_5b80;
/// Its first instructions, displaced by the detour: `push r14 ; push rsi ; push rdi ; push rbx`.
const PROLOGUE: [u8; 5] = [0x41, 0x56, 0x56, 0x57, 0x53];
/// Task queue 4.
const PHASE: i32 = 4;
/// The phase another phase's queue stands in for, by phase (`[+0xab56e40 + 4 phase]`).
const PHASE_FALLBACK: usize = 0xab5_6e40;
/// A closure's capture copy for a `u32` (`manage`), and a function that does nothing (`finish`).
const COPY_U32: usize = 0x13b_41f0;
const NOTHING: usize = 0x4380;
/// `CLOCK_SetTimeOfDayExact(hour, minute, second)`.
const SET_CLOCK: usize = 0x1ab_9b20;
/// `WEATHER_SetWeatherTypeImmediate(index, flags)`; flags 1 locks it.
const SET_WEATHER: usize = 0x237_1e60;
/// `g_pLocalPlayerPed`: not null once the player is in the world.
const PLAYER_PED: usize = 0xab5_6e38;

/// The places used and their bytes in build 1.0.2.1 (VIda's checks).
const CHECKS: [(&str, usize, &str); 5] = [
    (
        "task queue",
        QUEUE,
        "41565657534883ec484889d78b059a2fb20665488b14255800000089ce488b04c280b808000000007505e8e55d2f0565488b042558000000488b08488b810014",
    ),
    ("closure copy", COPY_U32, "4885c974048b028901c3"),
    ("empty function", NOTHING, "c3"),
    (
        "set clock",
        SET_CLOCK,
        "5657534883ec50c5fc100591320a094589c14189d089ca488d742430488d0d8d320a09488d3d76320a09c5fc1106c744242000000000c5f877e8c21b4003c605",
    ),
    (
        "set weather",
        SET_WEATHER,
        "56574883ec28390d14407d08764f89d689cfe8c9eaffff89f289f9c70543437d080000000083e202d1eae851e8a1ffc5f057c9b9ffffffff41b001893def427d",
    ),
];

/// Whether `live` is the code `expected` gives, counting each `mov r64, gs:[0x58]` of `expected` (the title's reads
/// of its thread's TLS array, `65 48/4c 8b ModRM 25 58 00 00 00`) as the same when the loader has rewritten it to
/// `call` its thunk and `nop4` (`clancy_loader` tls.rs: `e8 rel32 0f 1f 40 00`).
fn same_code(expected: &[u8], live: &[u8]) -> bool {
    if expected.len() != live.len() {
        return false;
    }
    let mut i = 0;
    while i < expected.len() {
        let e = &expected[i..];
        if e.len() >= 9
            && e[0] == 0x65
            && (e[1] == 0x48 || e[1] == 0x4c)
            && e[2] == 0x8b
            && e[3] & 0xc7 == 0x04
            && e[4..9] == [0x25, 0x58, 0, 0, 0]
        {
            let l = &live[i..i + 9];
            if l != &e[..9] && !(l[0] == 0xe8 && l[5..9] == [0x0f, 0x1f, 0x40, 0x00]) {
                return false;
            }
            i += 9;
        } else {
            if e[0] != live[i] {
                return false;
            }
            i += 1;
        }
    }
    true
}

/// The build these places are for.
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

struct Wanted {
    /// Hour and minute.
    clock: Option<(u32, u32)>,
    weather: Option<u32>,
}

static WANTED: OnceLock<Wanted> = OnceLock::new();
static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// A closure of ours is in a queue and has not run.
static POSTED: AtomicBool = AtomicBool::new(false);
/// The weather was set.
static WEATHER_SET: AtomicBool = AtomicBool::new(false);
/// Milliseconds since [`START`] at the last set; `u64::MAX` before the first.
static LAST_MS: AtomicU64 = AtomicU64::new(u64::MAX);
static START: OnceLock<Instant> = OnceLock::new();
/// How often the clock is set again.
const EVERY_MS: u64 = 1000;
/// The capture our closure carries.
const MAGIC: u32 = 0xC10C_0004;

fn parse_clock(v: &str) -> Option<(u32, u32)> {
    let (h, m) = v.trim().split_once(':')?;
    let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).filter_map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()).collect()
}

/// Installs the hook when either switch is set, on build 1.0.2.1 with every place as expected.
pub fn install(blake3_hex: &str, base: usize) {
    let clock = std::env::var("CLANCY_TIME_OF_DAY").ok().filter(|v| !v.trim().is_empty());
    let weather = std::env::var("CLANCY_WEATHER").ok().filter(|v| !v.trim().is_empty());
    if clock.is_none() && weather.is_none() {
        return;
    }
    let wanted = Wanted {
        clock: clock.as_deref().and_then(parse_clock),
        weather: weather.as_deref().and_then(|w| w.trim().parse().ok()),
    };
    if clock.is_some() && wanted.clock.is_none() || weather.is_some() && wanted.weather.is_none() {
        tracing::warn!(?clock, ?weather, "world clock: CLANCY_TIME_OF_DAY is HH:MM and CLANCY_WEATHER an index: not installed");
        return;
    }
    if blake3_hex != BUILD {
        tracing::warn!("world clock: written for build 1.0.2.1 only: not installed");
        return;
    }
    for (what, at, bytes) in CHECKS {
        let expected = hex(bytes);
        // SAFETY: the image is mapped; these offsets lie in its code.
        let live = unsafe { std::slice::from_raw_parts((base + at) as *const u8, expected.len()) };
        if !same_code(&expected, live) {
            tracing::warn!(what, at = format_args!("{at:#x}"), "world clock: the title's code is not the expected: not installed");
            return;
        }
    }
    let _ = WANTED.set(wanted);
    let _ = START.set(Instant::now());
    BASE.store(base, Relaxed);
    // SAFETY: the function's first five bytes are whole instructions with no relative operand (compared above), the
    // hook has its signature (`ecx` phase, `rdx` closure: `r8`/`r9` are not its arguments) and lives as long as the
    // process, and the title has not started.
    match unsafe { clancy_loader::detour(base + QUEUE, &PROLOGUE, &[], queue_hook as *const () as usize, &ORIGINAL) } {
        Ok(()) => tracing::info!(clock = ?WANTED.get().and_then(|w| w.clock), weather = ?WANTED.get().and_then(|w| w.weather),
            "world clock: installed (CLANCY_TIME_OF_DAY, CLANCY_WEATHER)"),
        Err(error) => tracing::warn!(%error, "world clock: the hook could not be installed"),
    }
}

type Queue = unsafe extern "system" fn(i32, *const Closure);

#[repr(C)]
struct Closure {
    data: *const u32,
    invoke: extern "system" fn(*const u32),
    manage: usize,
    finish: usize,
}

extern "system" fn queue_hook(phase: i32, closure: *const Closure) {
    if !POSTED.load(Relaxed) {
        let _ = std::panic::catch_unwind(maybe_post);
    }
    // SAFETY: the detour stored the original with this signature before the first call.
    let original: Queue = unsafe { std::mem::transmute(ORIGINAL.load(Acquire)) };
    // SAFETY: the title's own call, passed on unchanged.
    unsafe { original(phase, closure) }
}

/// Hands queue 4 our closure when a set is due, the player is in the world and this thread has the queues.
fn maybe_post() {
    thread_local! {
        static INSIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        static CALLS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    // The queue is called thousands of times a frame: the clock is looked at on one call in 64 of each thread.
    if CALLS.with(|c| {
        let n = c.get().wrapping_add(1);
        c.set(n);
        n & 63 != 0
    }) {
        return;
    }
    let Some(start) = START.get() else { return };
    let now = start.elapsed().as_millis() as u64;
    let last = LAST_MS.load(Relaxed);
    if last != u64::MAX && now.saturating_sub(last) < EVERY_MS {
        return;
    }
    let base = BASE.load(Relaxed);
    // SAFETY: a pointer-sized static of the mapped image.
    let ped = unsafe { ((base + PLAYER_PED) as *const usize).read_volatile() };
    if ped == 0 || !has_queues(base) || INSIDE.with(|i| i.replace(true)) {
        return;
    }
    if POSTED.compare_exchange(false, true, AcqRel, Relaxed).is_ok() {
        LAST_MS.store(now, Relaxed);
        let code = MAGIC;
        let closure = Closure { data: &code, invoke: run, manage: base + COPY_U32, finish: base + NOTHING };
        // SAFETY: the original queue function (compared at install), on a thread with the queues; the queue copies the
        // capture through `manage` before this returns.
        unsafe {
            let original: Queue = std::mem::transmute(ORIGINAL.load(Acquire));
            original(PHASE, &closure);
        }
    }
    INSIDE.with(|i| i.set(false));
}

/// Whether this thread has the title's task queues, with one for [`PHASE`] or the phase it falls back to.
fn has_queues(base: usize) -> bool {
    let Some(index) = clancy_loader::title_tls_index() else { return false };
    let tls: usize;
    // SAFETY: the TEB's TLS array pointer (gs:[0x58] on Windows x64).
    unsafe { std::arch::asm!("mov {}, qword ptr gs:[0x58]", out(reg) tls, options(nostack, readonly, preserves_flags)) };
    if tls == 0 {
        return false;
    }
    // SAFETY: the title's TLS block and its queue table, read only where each pointer is not null.
    unsafe {
        let block = ((tls + index as usize * 8) as *const usize).read();
        if block == 0 || ((block + 8) as *const u8).read() == 0 {
            return false;
        }
        let queues = ((block + 0x1400) as *const usize).read();
        if queues == 0 {
            return false;
        }
        let mut queue = ((queues + PHASE as usize * 8) as *const usize).read();
        if queue == 0 {
            let other = ((base + PHASE_FALLBACK + PHASE as usize * 4) as *const i32).read();
            if (0..32).contains(&other) {
                queue = ((queues + other as usize * 8) as *const usize).read();
            }
        }
        queue != 0
    }
}

/// Our closure, run by queue 4: the clock, and the weather the first time.
extern "system" fn run(code: *const u32) {
    // SAFETY: the queue's copy of our capture.
    if unsafe { code.read() } != MAGIC {
        return;
    }
    let _ = std::panic::catch_unwind(|| {
        let base = BASE.load(Relaxed);
        let Some(w) = WANTED.get() else { return };
        if let Some((hour, minute)) = w.clock {
            // SAFETY: `CLOCK_SetTimeOfDayExact`, compared at install, on the title's update phase.
            unsafe {
                let set: unsafe extern "system" fn(u32, u32, u32) = std::mem::transmute(base + SET_CLOCK);
                set(hour, minute, 0);
            }
        }
        if let Some(index) = w.weather
            && !WEATHER_SET.swap(true, Relaxed)
        {
            // SAFETY: `WEATHER_SetWeatherTypeImmediate`, compared at install, on the title's update phase.
            unsafe {
                let set: unsafe extern "system" fn(u32, u32) = std::mem::transmute(base + SET_WEATHER);
                set(index, 1);
            }
            tracing::info!(index, "world clock: weather set and locked");
        }
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::info!(clock = ?w.clock, "world clock: the clock set (again every second)"));
    });
    POSTED.store(false, Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tls_reads_count_as_rewritten() {
        let expected = hex(CHECKS[0].2);
        assert!(same_code(&expected, &expected));
        let mut live = expected.clone();
        // The queue's two TLS reads (`mov rdx, gs:[0x58]` at 0x12 and `mov rax, gs:[0x58]` at 0x2f) rewritten.
        for at in [0x12, 0x2f] {
            assert_eq!(live[at], 0x65);
            live[at..at + 9].copy_from_slice(&[0xe8, 1, 2, 3, 4, 0x0f, 0x1f, 0x40, 0x00]);
        }
        assert!(same_code(&expected, &live));
        live[0] = 0xcc;
        assert!(!same_code(&expected, &live));
    }
}
