//! What reached the screen, from DXGI's own frame statistics (`CLANCY_SCREEN_METER=1`): which of the swap chain's
//! presents was put up and at what time (`DXGI_FRAME_STATISTICS`: the present's count and the time of the screen
//! refresh it went up at), read by a thread of its own every half millisecond, and a line every 5 s: how many a second
//! went up, how evenly (the steps between them), how many were replaced before they went up, and, for frame
//! generation's pacer ([`crate::dlssfg`]), the steps into its generated pictures and into the title's apart.
//!
//! The pacer's own line (`frame generation shown`) times its Present calls; on one queue in order with the title's
//! work a picture goes up when the card reaches it, which can be long after. This line is the screen's.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Dxgi::{DXGI_FRAME_STATISTICS, IDXGISwapChain3};

/// What a present was, by its count ([`presented`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Generated,
    Title,
    Unknown,
}

struct Shared {
    /// The swap chain watched (the latest one presented to).
    swap_chain: Option<IDXGISwapChain3>,
    /// The kinds of recent presents by count.
    kinds: VecDeque<(u32, Kind)>,
}

// SAFETY: DXGI's swap chain methods used here are free-threaded (GetFrameStatistics, GetLastPresentCount).
unsafe impl Send for Shared {}

static SHARED: Mutex<Shared> = Mutex::new(Shared { swap_chain: None, kinds: VecDeque::new() });

fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| clancy_core::switch::on("CLANCY_SCREEN_METER"))
}

/// A present was just made to `swap_chain`, of `kind`.
pub(crate) fn presented(swap_chain: &IDXGISwapChain3, kind: Kind) {
    if !on() {
        return;
    }
    // SAFETY: a live swap chain.
    let counted = unsafe { swap_chain.GetLastPresentCount() };
    let mut s = SHARED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let first = s.swap_chain.is_none();
    if s.swap_chain.as_ref() != Some(swap_chain) {
        s.swap_chain = Some(swap_chain.clone());
        s.kinds.clear();
    }
    if let Ok(count) = counted {
        s.kinds.push_back((count, kind));
        while s.kinds.len() > 64 {
            s.kinds.pop_front();
        }
    }
    drop(s);
    if first {
        if let Err(e) = std::thread::Builder::new().name("screen meter".into()).spawn(watch) {
            tracing::warn!(error = %e, "screen meter: no thread for it");
        }
    }
}

fn ms(v: &mut [u32], share: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let at = ((v.len() - 1) as f64 * share).round() as usize;
    f64::from(*v.select_nth_unstable(at).1) / 1e3
}

fn watch() {
    let mut frequency = 0i64;
    // SAFETY: an out parameter.
    unsafe { windows_sys::Win32::System::Performance::QueryPerformanceFrequency(&mut frequency) };
    let frequency = frequency.max(1) as f64;
    let mut last: Option<(u32, i64)> = None;
    let mut since = Instant::now();
    let (mut up, mut replaced, mut failed) = (0u32, 0u32, 0u32);
    let (mut into_generated, mut into_title, mut all): (Vec<u32>, Vec<u32>, Vec<u32>) = Default::default();
    let mut said_failing = false;
    loop {
        std::thread::sleep(Duration::from_micros(500));
        let (swap_chain, kinds) = {
            let s = SHARED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            (s.swap_chain.clone(), s.kinds.clone())
        };
        let Some(swap_chain) = swap_chain else { continue };
        let mut stats = DXGI_FRAME_STATISTICS::default();
        // SAFETY: a live swap chain; an out parameter.
        match unsafe { swap_chain.GetFrameStatistics(&mut stats) } {
            Ok(()) => {
                let (count, at) = (stats.PresentCount, stats.SyncQPCTime);
                if count != 0 && last.is_none_or(|(c, _)| c != count) {
                    if let Some((before, before_at)) = last {
                        if count > before {
                            replaced += count - before - 1;
                            let us = ((at - before_at) as f64 / frequency * 1e6).clamp(0.0, u32::MAX as f64) as u32;
                            all.push(us);
                            match kinds.iter().find(|(c, _)| *c == count).map_or(Kind::Unknown, |(_, k)| *k) {
                                Kind::Generated => into_generated.push(us),
                                Kind::Title => into_title.push(us),
                                Kind::Unknown => {}
                            }
                        }
                    }
                    up += 1;
                    last = Some((count, at));
                }
            }
            Err(e) => {
                failed += 1;
                if !said_failing && failed > 200 {
                    said_failing = true;
                    tracing::warn!(error = %e, "screen meter: the swap chain gives no frame statistics");
                }
            }
        }
        let over = since.elapsed();
        if over >= Duration::from_secs(5) {
            if up > 0 {
                tracing::info!(
                    "screen meter: {:.1} presents went up a second ({replaced} replaced before going up); between them median \
                     {:.1} ms, 95th percentile {:.1}, 99th {:.1}, longest {:.1}; median into a generated picture {:.1} ms ({}), \
                     into the title's {:.1} ms ({})",
                    f64::from(up) / over.as_secs_f64(),
                    ms(&mut all, 0.5),
                    ms(&mut all, 0.95),
                    ms(&mut all, 0.99),
                    ms(&mut all, 1.0),
                    ms(&mut into_generated, 0.5),
                    into_generated.len(),
                    ms(&mut into_title, 0.5),
                    into_title.len(),
                );
            }
            since = Instant::now();
            (up, replaced, failed) = (0, 0, 0);
            all.clear();
            into_generated.clear();
            into_title.clear();
        }
    }
}
