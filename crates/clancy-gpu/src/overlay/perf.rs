//! The performance panel, in a corner of the output: the title's frame rate and frame time over
//! the last second (with the rate frame generation presents at, while it runs, in brackets after
//! the title's) and a graph of the last frames' times, the same pair for the slowest hundredth and
//! thousandth of the last minute's frames and for its longest frame, how busy the card is and what
//! a frame copies, the process's and the card's memory (the card's as use / the limit of the kept
//! textures / budget), what of the card's memory each of the layer's pools holds
//! (`crate::hostmem`), and the host pipelines made and being made; and what the picture is: the
//! size the game renders at with the upscaler's share of the output ([`note_upscale`]), the output's
//! size and dynamic range ([`note_output`]), the upscaler and its version with frame generation, and
//! the game's and the PC's memory; and as a hardware monitor shows them, the processor's and the
//! card's load and clocks, the card's temperature, fan and power draw ([`crate::overlay::sensors`]). F9 (`clancy_hle`'s gameinput)
//! goes through its sizes: small (a small card painted by [`super::painted`]: the rate, the frame
//! time, the 1 % low and a line of the last frames' times), medium (this panel) and off. Shown from the start with
//! `CLANCY_PERF_OVERLAY` (`mini`, or `1` or `medium`). The settings menu, in the middle, shows
//! beside it. The medium panel is a card painted with Windows' own fonts on a thread of its own
//! (`painted::medium`); `CLANCY_PERF_OVERLAY_STYLE=classic` shows it as the text panel it was
//! before ([`classic`]). Both are drawn from the same figures ([`Figures`]).
//!
//! Hidden, a present reads one atomic here (and, at most every 50 ms, F9: [`poll_key`]). Shown, each of the title's frames at the host's present
//! notes its time ([`frame`]), and four times a second the panel's figures are taken anew from
//! counts kept elsewhere: atomics, the frame line's per-second figures ([`second`]) and the
//! system's memory queries; no lock of the submission path is taken. The card is painted from
//! them on its own thread; the text panel is laid out here.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Storage requests served so far (`clancy_hle`'s DirectStorage): BCPack textures from the
/// decoded-result store, BCPack decoded on the processor, zlib alone inflated, and plain.
static STREAMED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// A storage request was served as [`STREAMED`]'s `kind`; every 5,000 the counts are logged.
pub fn note_streamed(kind: usize) {
    let Some(n) = STREAMED.get(kind) else { return };
    n.fetch_add(1, Ordering::Relaxed);
    let [stored, bcpack, zlib, plain] = streamed();
    if (stored + bcpack + zlib + plain) % 5000 == 0 {
        tracing::info!(stored, bcpack_decoded = bcpack, zlib, plain, "storage requests so far");
    }
}

/// [`STREAMED`]'s counts.
pub fn streamed() -> [u64; 4] {
    STREAMED.each_ref().map(|n| n.load(Ordering::Relaxed))
}

/// The panel's size: off, small or medium.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    Off = 0,
    Small = 1,
    Medium = 2,
}

impl Size {
    pub fn of(n: u32) -> Size {
        match n % 3 {
            1 => Size::Small,
            2 => Size::Medium,
            _ => Size::Off,
        }
    }
}

/// Presses of F9 so far (the size is this modulo 3, [`Size::of`]), with the environment's start
/// size; [`UNREAD`] until the environment was read.
static TOGGLES: AtomicU32 = AtomicU32::new(UNREAD);
const UNREAD: u32 = u32::MAX;

/// [`TOGGLES`], read from the environment the first time.
fn toggles() -> u32 {
    let t = TOGGLES.load(Ordering::Acquire);
    if t != UNREAD {
        return t;
    }
    let start = match std::env::var("CLANCY_PERF_OVERLAY").unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "" | "0" | "off" => Size::Off,
        "mini" | "small" => Size::Small,
        _ => Size::Medium,
    };
    let _ = TOGGLES.compare_exchange(UNREAD, start as u32, Ordering::AcqRel, Ordering::Acquire);
    TOGGLES.load(Ordering::Acquire)
}

/// The panel's size now.
pub fn size() -> Size {
    Size::of(toggles())
}

/// Whether F9 is held, as last seen.
static HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// F9 seen held or not (by the title's input or by [`poll_key`]): a press shows the next size.
pub fn key(held: bool) {
    if HELD.swap(held, Ordering::AcqRel) != held && held {
        toggle();
    }
}

/// F9 read while the game's window has the focus, at most every [`POLL_EVERY_MS`]: the title does not
/// poll its input at every moment (at the start, while it loads), and a press then was lost. (A
/// press is held for longer than that, and the queries are system calls: not made at each present.)
fn poll_key() {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1;
    let last = LAST.load(Ordering::Relaxed);
    if last != 0 && now - last < POLL_EVERY_MS {
        return;
    }
    LAST.store(now, Ordering::Relaxed);
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0u32;
    // SAFETY: plain queries of the foreground window and the key's state.
    let ours = unsafe {
        let window = GetForegroundWindow();
        !window.is_invalid() && GetWindowThreadProcessId(window, Some(&mut pid)) != 0 && pid == std::process::id()
    };
    if ours {
        // SAFETY: as above.
        key(unsafe { GetAsyncKeyState(0x78) } as u16 & 0x8000 != 0);
    }
}

/// The time between two readings of F9 by [`poll_key`].
const POLL_EVERY_MS: u64 = 50;

/// The next size: small, medium, off, and small again.
pub fn toggle() {
    toggles();
    // Under the sampler's lock, so that a panel being made as it is hidden
    // is not shown after.
    let _sampler = sampler::lock();
    let now = Size::of(TOGGLES.fetch_add(1, Ordering::AcqRel).wrapping_add(1));
    if now == Size::Off {
        super::hide_corner();
    }
    super::painted::sized(now);
}

/// Shows the panel at `size` from now on (the settings menu): as F9 would after enough presses.
pub fn set_size(size: Size) {
    let t = toggles();
    let _sampler = sampler::lock();
    let ahead = (size as u32 + 3 - t % 3) % 3;
    if ahead == 0 {
        return;
    }
    TOGGLES.store(t + ahead, Ordering::Release);
    if size == Size::Off {
        super::hide_corner();
    }
    super::painted::sized(size);
}

/// Sessions of the panel so far: one more each time it shows after being off, so that its history
/// starts anew then but not from size to size.
fn session(t: u32) -> u32 {
    // Each round of three presses is one session; the start size counts as the first round's.
    t / 3
}

/// Frame generation now: frames shown for each of the title's (0: off), its name, whether it is
/// AMD's (one added to each), and whether Streamline presents the generated frames (our presents
/// then count only the title's).
pub(super) fn generation() -> (u32, &'static str, bool, bool) {
    // Intel's swap chain (`crate::xefg`) shows this many pictures for each the layer presents.
    if let Some((_, shown)) = crate::xefg::status() {
        return (shown, "XeSS", false, true);
    }
    if crate::slfg::live() {
        let n = crate::slfg::shown_per_frame();
        return if n > 1 { (n, "DLSS", false, true) } else { (0, "", false, true) };
    }
    match crate::dlssfg::running() {
        Some(g) => (
            crate::dlssfg::generated_each() + 1,
            g.name(),
            matches!(g, crate::dlssfg::Generator::Fsr | crate::dlssfg::Generator::Ditto),
            false,
        ),
        None => (0, "", false, false),
    }
}

/// A size as 16 bits of width over 16 of height (a side of up to 65,535).
fn pack([width, height]: [u32; 2]) -> u64 {
    (u64::from(width.min(0xFFFF)) << 16) | u64::from(height.min(0xFFFF))
}

fn unpack(packed: u64) -> [u32; 2] {
    [((packed >> 16) & 0xFFFF) as u32, (packed & 0xFFFF) as u32]
}

/// The upscaler's last dispatch: its render size over its output's (each
/// [`pack`]ed, the output 0 where the upscaler does not say), and the frame
/// it was in.
static UPSCALE: AtomicU64 = AtomicU64::new(0);
static UPSCALE_FRAME: AtomicU64 = AtomicU64::new(0);

/// The swap chain's size, [`pack`]ed: made and resized.
static OUTPUT: AtomicU64 = AtomicU64::new(0);

/// DLSS or FSR upscaled from `render` to `output` (`[0, 0]`: not said) in
/// this frame. Two stores, at each dispatch.
pub(crate) fn note_upscale(render: [u32; 2], output: [u32; 2]) {
    UPSCALE.store((pack(render) << 32) | pack(output), Ordering::Relaxed);
    UPSCALE_FRAME.store(crate::frame::current().max(1), Ordering::Relaxed);
}

/// The swap chain was made or resized to `width` x `height`.
pub(crate) fn note_output(width: u32, height: u32) {
    OUTPUT.store(pack([width, height]), Ordering::Relaxed);
}

/// The game's working set and the PC's memory in use and in all: three
/// counters the system keeps (no walk of the working set, which
/// [`crate::host::private_resident`] is).
fn ram() -> Option<[u64; 3]> {
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut c = PROCESS_MEMORY_COUNTERS { cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: our own process and sized structures.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) != 0 && GlobalMemoryStatusEx(&mut m) != 0 };
    ok.then(|| [c.WorkingSetSize as u64, m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys])
}

/// Swap chain presents so far, on either path (the title's frames, and
/// frame generation's own with them).
static PRESENTS: AtomicU64 = AtomicU64::new(0);

/// A swap chain present was made.
pub(crate) fn presented() {
    PRESENTS.fetch_add(1, Ordering::Relaxed);
}

/// The presents counted so far.
#[cfg(test)]
pub(crate) fn presents() -> u64 {
    PRESENTS.load(Ordering::Relaxed)
}

/// The frame line's figures of its last second, as f32 bits (NaN before
/// the first): the card's busy share in percent (NaN too while it is not
/// known), and the megabytes of title memory a frame copied.
static BUSY: AtomicU32 = AtomicU32::new(u32::MAX);
static COPIED: AtomicU32 = AtomicU32::new(u32::MAX);

/// The frame line's figures of the second just counted (`host`'s meter).
pub(crate) fn second(busy_percent: Option<f64>, copied_mb: f64) {
    BUSY.store(
        (busy_percent.unwrap_or(f64::NAN) as f32).to_bits(),
        Ordering::Relaxed,
    );
    COPIED.store((copied_mb as f32).to_bits(), Ordering::Relaxed);
}

pub(crate) use sampler::frame;

/// Whether the medium panel is the text panel it was before the card
/// (`CLANCY_PERF_OVERLAY_STYLE=classic`), read once.
pub(super) fn classic() -> bool {
    static CLASSIC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CLASSIC.get_or_init(|| {
        std::env::var("CLANCY_PERF_OVERLAY_STYLE").is_ok_and(|v| v.trim().eq_ignore_ascii_case("classic"))
    })
}

/// What the medium panel shows, taken at a refresh on the frame thread: the
/// card is painted from it on a thread of its own, the text panel laid out
/// from it here. A figure the system did not give is `None` (or NaN).
#[derive(Clone, Default)]
pub(super) struct Figures {
    /// The title's rate and frame time over the last second (none before a
    /// frame counts).
    pub rate: Option<(f32, f32)>,
    /// The frames a second the swap chain shows while frame generation runs.
    pub shown: Option<f64>,
    /// The last frames' times, oldest first, and how many the graph has room for.
    pub times: Vec<f32>,
    pub frames: usize,
    /// The last minute's 1 % low, 0.1 % low and longest frame, as times.
    pub lows: Option<[f32; 3]>,
    /// The processor's and the card's names, short.
    pub hardware: (String, String),
    pub reading: super::sensors::Reading,
    /// The frame line's busy share of the card in percent and the megabytes
    /// of title memory a frame copied (NaN: not known).
    pub busy: f32,
    pub copied: f32,
    /// Storage requests served ([`streamed`]): BCPack from the store, BCPack decoded, zlib, plain.
    pub streamed: [u64; 4],
    /// The size the game renders at while an upscaler runs, and its share
    /// of the output's width in percent.
    pub render: Option<([u32; 2], Option<u32>)>,
    /// The output's size (0 before the swap chain is made) and whether it is HDR.
    pub output: [u32; 2],
    pub hdr: bool,
    /// The upscaler and its version, with frame generation.
    pub upscaler: String,
    /// The game's working set and the PC's memory in use and in all.
    pub ram: Option<[u64; 3]>,
    /// The process's committed private memory.
    pub commit: u64,
    pub vram: Option<Vram>,
    /// Host pipelines made, loaded, being made and waiting ([`crate::pipeline::host_counts`]).
    pub pipelines: [u64; 4],
    pub warp: Option<crate::latewarp::PanelStatus>,
    /// Anti-Lag 2: whether it runs (else paused) and the frames it paced.
    pub antilag: Option<(bool, u64)>,
}

/// The card's memory: its own and the shared groups (budget, use and two
/// figures the panel does not show), the limit of the kept textures, and
/// the pools.
#[derive(Clone, Default)]
pub(super) struct Vram {
    pub groups: [[u64; 4]; 2],
    pub target: u64,
    pub pools: Pools,
}

/// The card's memory by the layer's pools: the stacked bar's parts (the
/// pools and the heaps' free space, largest first, then the memory no pool
/// names), and the rows (each of [`ROW_LEAST`] or more, the smaller ones
/// together), each a name, its bytes and its colour; and the bytes the
/// bar's whole width is (the larger of the budget and the use, or of what
/// the pools hold).
#[derive(Clone, Default)]
pub(super) struct Pools {
    pub stacked: Vec<(u64, [u8; 3])>,
    pub rows: Vec<(&'static str, u64, [u8; 3])>,
    pub scale: u64,
}

/// A pool with less than this on the card has no row of its own.
const ROW_LEAST: u64 = 64 << 20;

/// The free space of the layer's heaps, what is under [`ROW_LEAST`]
/// together, and the card's memory no pool names.
const FREE: [u8; 3] = [112, 132, 162];
const OTHER: [u8; 3] = [136, 140, 150];
pub(super) const UNNAMED: [u8; 3] = [84, 92, 110];

/// A pool's colour, distinct from the others' on the panel's dark ground.
fn colour(pool: crate::hostmem::Pool) -> [u8; 3] {
    use crate::hostmem::Pool;
    match pool {
        Pool::Streamed => [86, 156, 255],
        Pool::Textures => [255, 146, 72],
        Pool::Copies => [96, 206, 124],
        Pool::FedHeap => [236, 206, 76],
        Pool::Geometry => [184, 124, 255],
        Pool::RayTracing => [255, 98, 124],
        Pool::Bind => [80, 214, 214],
        Pool::FrameGen => [244, 124, 206],
        Pool::Sharpen => [140, 232, 176],
        Pool::Upload => [168, 196, 92],
        Pool::ReadBack => [204, 164, 126],
        Pool::Diagnostics => [164, 164, 196],
        Pool::AliasPool => [226, 232, 120],
    }
}

/// The card's memory by the layer's pools ([`Pools`]), for a card whose
/// budget is `budget` with `used` in use.
fn pools(budget: u64, used: u64) -> Pools {
    use crate::hostmem::Place;
    let a = crate::hostmem::now();
    let mut parts: Vec<(&'static str, u64, [u8; 3])> =
        a.largest(Place::Card).into_iter().map(|(p, bytes)| (p.name(), bytes, colour(p))).collect();
    if a.free[Place::Card as usize] > 0 {
        parts.push((clancy_core::i18n::text("perf.heaps_free"), a.free[Place::Card as usize], FREE));
    }
    parts.sort_by_key(|&(_, bytes, _)| std::cmp::Reverse(bytes));
    let named = a.total(Place::Card);
    let unnamed = used.saturating_sub(named);
    let scale = budget.max(used).max(named).max(1);
    let stacked = parts.iter().map(|&(_, bytes, c)| (bytes, c)).chain([(unnamed, UNNAMED)]).collect();
    if unnamed > 0 {
        let at = parts.iter().position(|p| p.1 < unnamed).unwrap_or(parts.len());
        parts.insert(at, (clancy_core::i18n::text("perf.unnamed_vram"), unnamed, UNNAMED));
    }
    let small: u64 = parts.iter().filter(|p| p.1 < ROW_LEAST).map(|p| p.1).sum();
    parts.retain(|p| p.1 >= ROW_LEAST);
    if small > 0 {
        parts.push((clancy_core::i18n::text("perf.smaller_pools"), small, OTHER));
    }
    Pools { stacked, rows: parts, scale }
}

/// Frame times (ms) for the 1% low, 0.1% low, and longest frame. Both F9
/// panels use the mean duration of the slowest fraction of title frames.
pub(super) fn frame_lows(times: impl ExactSizeIterator<Item = f32>) -> Option<[f32; 3]> {
    let count = times.len();
    if count < 100 {
        return None;
    }
    let mut samples: Vec<_> = times.collect();
    let one = count.div_ceil(100);
    let tenth = count.div_ceil(1000);
    let descending = |a: &f32, b: &f32| b.total_cmp(a);
    samples.select_nth_unstable_by(one - 1, descending);
    let tail = &mut samples[..one];
    tail.sort_unstable_by(descending);
    Some([tail.iter().sum::<f32>() / one as f32, tail[..tenth].iter().sum::<f32>() / tenth as f32, tail[0]])
}

#[cfg(test)]
#[test]
fn frame_lows_match_the_sorted_tail_across_cutoffs_and_ties() {
    for n in [0usize, 99, 100, 101, 200, 999, 1000, 1001, 3600] {
        let mut times: Vec<_> = (0..n).map(|i| (i * 37 % 53 + 5) as f32).collect();
        let got = frame_lows(times.iter().copied());
        if n < 100 {
            assert_eq!(got, None);
            continue;
        }
        times.sort_by(|a, b| b.total_cmp(a));
        let mean = |k: usize| times[..k].iter().sum::<f32>() / k as f32;
        assert_eq!(got, Some([mean(n.div_ceil(100)), mean(n.div_ceil(1000)), times[0]]));
    }
}

mod sampler {
    use std::collections::VecDeque;
    use std::sync::{Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    use super::super::{Band, Panel, Row, Span, Tone};
    use super::{BUSY, COPIED, Figures, Ordering, PRESENTS, Pools, Size, TOGGLES, UNNAMED, session, toggles, unpack};

    /// The panel's width in characters with English labels: its values are
    /// laid against it, and [`Panel::fit`] widens the panel when a
    /// translated label needs more. The graph has a bar for each three
    /// pixels of the width before scaling ([`graph`] frames).
    const COLUMNS: u16 = 30;
    /// The frames the graph has bars for at a panel `columns` wide.
    fn graph(columns: u16) -> usize {
        usize::from(columns) * 4
    }
    /// How often the panel is made anew.
    const REFRESH: Duration = Duration::from_millis(250);
    /// The frames the rate and the time are of: the last second's.
    const RATE_OVER_MS: f32 = 1000.0;
    /// The frames the lows and the longest frame are of: the last minute's.
    const LOWS_OVER_MS: f32 = 60_000.0;
    /// The samples of the presents' count the presented rate is over (the
    /// last second's, at [`REFRESH`]).
    const PRESENT_SAMPLES: usize = 5;

    /// What the panel is made from, kept while it shows.
    pub(super) struct Sampler {
        /// The [`session`] it was started in: shown again, it starts anew.
        session: u32,
        last: Instant,
        /// The last frames' times, milliseconds, oldest first.
        times: VecDeque<f32>,
        /// The times of the last [`LOWS_OVER_MS`] of frames, oldest first,
        /// and their sum.
        minute: VecDeque<f32>,
        minute_ms: f32,
        refreshed: Option<Instant>,
        /// The presents' count at the last refreshes, oldest first.
        presents: VecDeque<(Instant, u64)>,
        /// The widest the text panel was made while it shows: it does not
        /// narrow again as a row comes and goes or a figure loses a digit,
        /// which would move every value at the refresh.
        columns: u16,
    }

    static SAMPLER: Mutex<Option<Sampler>> = Mutex::new(None);

    pub(super) fn lock() -> MutexGuard<'static, Option<Sampler>> {
        SAMPLER.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One of the title's frames reached the host's present (on either
    /// path).
    pub(crate) fn frame() {
        super::poll_key();
        let size = Size::of(toggles());
        if size == Size::Off {
            return;
        }
        if size == Size::Small {
            // (The small panel is painted: its record is `painted`'s.)
            super::super::painted::frame(PRESENTS.load(Ordering::Relaxed));
            return;
        }
        let mut held = lock();
        let t = TOGGLES.load(Ordering::Acquire);
        if Size::of(t) != Size::Medium {
            return;
        }
        let now = Instant::now();
        if held.as_ref().is_none_or(|s| s.session != session(t)) {
            *held = Some(Sampler {
                session: session(t),
                last: now,
                times: VecDeque::with_capacity(graph(COLUMNS) + 1),
                minute: VecDeque::new(),
                minute_ms: 0.0,
                refreshed: None,
                presents: VecDeque::with_capacity(PRESENT_SAMPLES + 1),
                columns: COLUMNS,
            });
        }
        let s = held.as_mut().expect("made above");
        if s.refreshed.is_some() {
            let ms = now.duration_since(s.last).as_secs_f32() * 1000.0;
            s.times.push_back(ms);
            while s.times.len() > graph(s.columns) {
                s.times.pop_front();
            }
            s.minute.push_back(ms);
            s.minute_ms += ms;
            while s.minute.len() > 1 && s.minute_ms - s.minute[0] >= LOWS_OVER_MS {
                s.minute_ms -= s.minute.pop_front().unwrap_or(0.0);
            }
        }
        s.last = now;
        if s.refreshed.is_some_and(|at| now.duration_since(at) < REFRESH) {
            return;
        }
        s.refreshed = Some(now);
        s.presents.push_back((now, PRESENTS.load(Ordering::Relaxed)));
        if s.presents.len() > PRESENT_SAMPLES {
            s.presents.pop_front();
        }
        let figures = s.figures();
        if super::classic() {
            let panel = text_panel(&figures).fit(s.columns);
            s.columns = panel.columns;
            super::super::show_in_corner(panel);
        } else {
            // Painted on the card's own thread; under the sampler's lock, as F9 takes it.
            super::super::painted::medium(figures);
        }
    }

    fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
        Span {
            column,
            text: text.into(),
            tone,
        }
    }

    /// A span that ends at the panel's right edge.
    fn right(text: impl Into<String>, tone: Tone) -> Span {
        let text = text.into();
        span(COLUMNS.saturating_sub(clancy_core::i18n::display_width(&text) as u16), text, tone)
    }

    /// A row of a label at the left and its value at the right.
    fn line(label: &str, value: impl Into<String>, tone: Tone) -> Row {
        Row {
            band: Band::Plain,
            spans: vec![span(0, label, Tone::Dim), right(value, tone)],
        }
    }

    /// A frame time as the rate it makes and itself, in the columns every
    /// such row shares: "<rate> fps  <time> ms", the time with a decimal
    /// under 100 ms.
    fn rate_and_time(ms: f32) -> String {
        let time = if ms < 99.95 { format!("{ms:.1}") } else { format!("{ms:.0}") };
        format!("{:>3.0} fps {time:>6} ms", 1000.0 / ms.max(0.001))
    }

    fn gb(bytes: u64) -> f64 {
        bytes as f64 / f64::from(1u32 << 30)
    }

    /// A size as the pools' rows give it: GB with a decimal from 1 GB on,
    /// else MB.
    fn size(bytes: u64) -> String {
        if bytes >= 1 << 30 { format!("{:.1} GB", gb(bytes)) } else { format!("{} MB", bytes >> 20) }
    }

    /// The rate frame generation presents at, in the head.
    const GENERATED: [u8; 3] = [132, 204, 148];

    /// The card's memory by the layer's pools, under the `VRAM` row: a bar
    /// of the pools and the free space of the layer's heaps stacked,
    /// largest first, and the memory no pool names after them, on the
    /// pools' scale, with a mark at `budget`; then, largest first, a row for
    /// each pool with one, its name in its colour and its size, with a bar
    /// of its share of the same scale under it.
    fn memory(rows: &mut Vec<Row>, budget: u64, pools: &Pools) {
        let share = |bytes: u64| (u128::from(bytes) * u128::from(u16::MAX) / u128::from(pools.scale.max(1))) as u16;
        let meter = |parts: Vec<(u16, [u8; 3])>, mark: Option<u16>, thick: u8| Row {
            band: Band::Meter { parts, mark, thick },
            spans: Vec::new(),
        };
        let stacked = pools.stacked.iter().map(|&(bytes, c)| (share(bytes), c)).collect();
        rows.push(meter(stacked, Some(share(budget)), 4));
        for &(name, bytes, c) in &pools.rows {
            // The remainder's name in the panel's dim tone: its colour is
            // dimmer, as its bar's place is.
            let tone = if c == UNNAMED { Tone::Dim } else { Tone::Rgb(c) };
            let spans = vec![span(0, name, tone), right(size(bytes), Tone::Text)];
            rows.push(Row { band: Band::Plain, spans });
            rows.push(meter(vec![(share(bytes), c)], None, 2));
        }
    }

    impl Sampler {
        /// The panel's figures now.
        fn figures(&self) -> Figures {
            // The title's frames: the last second's rate and its frame time;
            // what the swap chain was given while frame generation runs.
            let (mut n, mut sum) = (0u32, 0.0f32);
            for &ms in self.times.iter().rev() {
                if sum >= RATE_OVER_MS {
                    break;
                }
                (n, sum) = (n + 1, sum + ms);
            }
            let (each, generator, _, streamline) = super::generation();
            let shown = if streamline {
                // (Streamline presents the generated frames itself: the title's rate times them.)
                (each > 1 && n > 0).then(|| f64::from(n) * 1000.0 / f64::from(sum) * f64::from(each))
            } else {
                match (self.presents.front(), self.presents.back()) {
                    (Some(&(t0, c0)), Some(&(t1, c1))) if each > 0 && t1 > t0 => {
                        let rate = (c1 - c0) as f64 / t1.duration_since(t0).as_secs_f64();
                        // Under AMD's swap chain only the title's own pictures are presented by
                        // the layer; the swap chain shows the generated ones besides
                        // (`crate::fsrfg::proxy`).
                        let amd = crate::fsrfg::proxy() && crate::dlssfg::running() == Some(crate::dlssfg::Generator::Fsr);
                        Some(if amd { rate * f64::from(each) } else { rate })
                    }
                    _ => None,
                }
            };
            let text = clancy_core::i18n::text;
            let [busy, copied] = [&BUSY, &COPIED].map(|v| f32::from_bits(v.load(Ordering::Relaxed)));
            // What the picture is: the size the game renders at (while DLSS
            // or FSR upscaled in the last 2 s, with its share of the
            // output's width), the output's size, and the upscaler with
            // frame generation.
            let output = unpack(super::OUTPUT.load(Ordering::Relaxed));
            let at = super::UPSCALE_FRAME.load(Ordering::Relaxed);
            let render = (at != 0 && crate::frame::current().saturating_sub(at) < 120).then(|| {
                let both = super::UPSCALE.load(Ordering::Relaxed);
                let (render, mut to) = (unpack(both >> 32), unpack(both & 0xFFFF_FFFF));
                if to[0] == 0 {
                    to = output;
                }
                (render, (render[0] * 100).checked_div(to[0]))
            });
            let mut upscaler = crate::dlss::panel_name().unwrap_or_else(|| text("perf.game_own").to_owned());
            if each > 1 {
                upscaler = format!("{upscaler} + {generator} {} x{each}", text("perf.frame_gen"));
            }
            // The card's memory in use, the target the layer aims to stay
            // under (`crate::cardmem`) and the budget, and that memory by the
            // layer's pools.
            let vram = crate::host::host().and_then(|h| h.video_memory_groups()).map(|g| super::Vram {
                groups: g,
                target: crate::cardmem::figures().map_or(g[0][0], |f| f.target()),
                pools: super::pools(g[0][0], g[0][1]),
            });
            Figures {
                rate: (n > 0).then(|| (n as f32 * 1000.0 / sum, sum / n as f32)),
                shown,
                times: self.times.iter().copied().collect(),
                frames: graph(self.columns),
                lows: super::frame_lows(self.minute.iter().copied()),
                hardware: crate::overlay::sensors::hardware(),
                reading: crate::overlay::sensors::latest().unwrap_or_default(),
                busy,
                copied,
                streamed: super::streamed(),
                render,
                output,
                hdr: crate::hdr::hdr_active(),
                upscaler,
                ram: super::ram(),
                // The process's committed private memory, one counter
                // (`crate::host::private_bytes`: no walk of the working set
                // on the present thread).
                commit: crate::host::private_bytes(),
                vram,
                pipelines: crate::pipeline::host_counts(),
                warp: crate::latewarp::panel_status(),
                antilag: crate::antilag::panel_status(),
            }
        }
    }

    /// The medium panel as text (`CLANCY_PERF_OVERLAY_STYLE=classic`).
    fn text_panel(f: &Figures) -> Panel {
        // The title's frames: the last second's rate, large, and its frame
        // time; after the rate, in brackets, what the swap chain was given
        // while frame generation runs.
        let longest = f.times.iter().copied().fold(0.0f32, f32::max);
        let mut head = Vec::new();
        if let Some((fps, ms)) = f.rate {
            let rate = format!("{fps:.0}");
            let mut after = rate.chars().count() as u16 * 2 + 1;
            head.push(span(0, rate, Tone::Heading));
            if let Some(shown) = f.shown {
                let shown = format!("({shown:.0})");
                let width = shown.chars().count() as u16;
                head.push(span(after, shown, Tone::Rgb(GENERATED)));
                after += width + 1;
            }
            head.push(span(after, "fps", Tone::Dim));
            head.push(right(format!("{ms:.1} ms"), Tone::Value));
        } else {
            head.push(span(0, "-", Tone::Dim));
            head.push(span(3, "fps", Tone::Dim));
        }
        let mut rows = vec![Row { band: Band::Head, spans: head }];
        // The build, so a screenshot of the panel says which version a player runs.
        rows.push(Row { band: Band::Plain, spans: vec![span(0, concat!("Clancy ", env!("CARGO_PKG_VERSION")), Tone::Dim)] });
        // The processor and the card, short, so a screenshot says what it was taken on.
        let (cpu, gpu) = f.hardware.clone();
        if !cpu.is_empty() || !gpu.is_empty() {
            let fit = |s: String, n: usize| if s.chars().count() > n { s.chars().take(n).collect() } else { s };
            let room = usize::from(COLUMNS) - 1;
            let gpu = fit(gpu, room.saturating_sub(cpu.chars().count().min(room / 2)));
            let cpu = fit(cpu, room - gpu.chars().count());
            rows.push(Row { band: Band::Plain, spans: vec![span(0, cpu, Tone::Dim), right(gpu, Tone::Dim)] });
        }
        // The frames' times, a bar each, the top of the graph the longest
        // (at least 33.3 ms, a frame at 30 fps); one more than half again as
        // long as the median is a hitch.
        let mut sorted: Vec<f32> = f.times.clone();
        sorted.sort_by(f32::total_cmp);
        let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
        let top = longest.max(1000.0 / 30.0);
        let bars = f
            .times
            .iter()
            .map(|&ms| {
                let tone = if ms > 1.5 * median { Tone::Fixed } else { Tone::Value };
                ((ms / top * 255.0).clamp(0.0, 255.0) as u8, tone)
            })
            .collect();
        rows.push(Row {
            band: Band::Bars(bars),
            spans: Vec::new(),
        });
        // The last minute's frames: the slowest hundredth and the slowest
        // thousandth of them, each as the mean of those frames' times (at
        // least one frame), and the longest.
        if let Some([one, tenth, longest]) = f.lows {
            rows.push(line(clancy_core::i18n::text("perf.1pct_low"), rate_and_time(one), Tone::Value));
            rows.push(line(clancy_core::i18n::text("perf.01pct_low"), rate_and_time(tenth), Tone::Value));
            rows.push(line(clancy_core::i18n::text("perf.longest"), rate_and_time(longest), Tone::Dim));
        } else {
            for key in ["perf.1pct_low", "perf.01pct_low", "perf.longest"] {
                rows.push(line(clancy_core::i18n::text(key), "-", Tone::Dim));
            }
        }
        // The processor and the card, as a hardware monitor shows them (`crate::overlay::sensors`):
        // the processor's load and clock, its busiest logical processor, the game's share;
        // the card's load (from the counters, else the frame line's busy share), clock and
        // temperature, its memory clock, fan and power draw. A figure the system does not
        // give is left out, a row with none of its figures too.
        let text = clancy_core::i18n::text;
        let reading = f.reading;
        let joined = |parts: &[Option<String>]| {
            let parts: Vec<&str> = parts.iter().flatten().map(String::as_str).collect();
            (!parts.is_empty()).then(|| parts.join("  "))
        };
        let pct = |v: Option<f32>| v.map(|v| format!("{v:.0}%"));
        let mhz = |v: Option<f32>| v.map(|v| if v >= 1000.0 { format!("{:.2} GHz", v / 1000.0) } else { format!("{v:.0} MHz") });
        if let Some(cpu) = joined(&[pct(reading.cpu), mhz(reading.cpu_mhz)]) {
            rows.push(line("CPU", cpu, Tone::Value));
        }
        if let Some(core) = reading.cpu_core {
            rows.push(line(text("perf.cpu_core"), format!("{core:.0}%"), if core >= 95.0 { Tone::Fixed } else { Tone::Value }));
        }
        if let Some(game) = reading.cpu_game {
            rows.push(line(text("perf.cpu_game"), format!("{game:.0}%"), Tone::Value));
        }
        let (busy, copied) = (f.busy, f.copied);
        let load = reading.gpu.or((!busy.is_nan()).then_some(busy));
        let celsius = reading.gpu_celsius.map(|c| format!("{c:.0} \u{b0}C"));
        if let Some(gpu) = joined(&[pct(load), mhz(reading.gpu_mhz), celsius]) {
            rows.push(line("GPU", gpu, if reading.gpu_hot { Tone::Fixed } else { Tone::Value }));
        }
        if let Some(clock) = mhz(reading.vram_mhz) {
            rows.push(line(text("perf.vram_clock"), clock, Tone::Value));
        }
        if let Some(rpm) = reading.fan_rpm {
            rows.push(line(text("perf.fan"), format!("{rpm} rpm"), Tone::Value));
        }
        if let Some(power) = pct(reading.power) {
            rows.push(line(text("perf.power"), power, Tone::Value));
        }
        if !copied.is_nan() {
            rows.push(line(text("perf.copies"), format!("{copied:.0} MB/frame"), Tone::Value));
        }
        // What the picture is: the size the game renders at with the
        // upscaler's share, the output's size and range, the upscaler with
        // frame generation, and the memory in the PC.
        if let Some((render, share)) = f.render {
            let share = share.map_or_else(String::new, |p| format!(" ({p}%)"));
            rows.push(line(text("perf.render"), format!("{}x{}{share}", render[0], render[1]), Tone::Value));
        }
        let output = f.output;
        if output[0] > 0 {
            let range = if f.hdr { "HDR10" } else { "SDR" };
            rows.push(line(text("perf.output"), format!("{}x{} {range}", output[0], output[1]), Tone::Value));
        }
        rows.push(line(text("perf.upscaler"), f.upscaler.clone(), Tone::Value));
        if let Some([game, used, total]) = f.ram {
            let detail = clancy_core::i18n::format(
                "perf.ram_detail",
                &[&format!("{:.1}", gb(game)), &format!("{:.1}", gb(used)), &format!("{:.0}", gb(total))],
            );
            let tone = if used * 10 > total * 9 { Tone::Fixed } else { Tone::Value };
            rows.push(line(text("perf.ram"), detail, tone));
        }
        // Memory: the process's committed private memory, labelled Commit,
        // not RAM: it counts pages committed whether in the PC's physical
        // memory or not, so it reads above the resident figure; the card's
        // own memory in use, the target the layer aims to stay under and the
        // budget, then that memory by the layer's pools ([`memory`]); and the
        // PC's memory shared with the card once it is used.
        rows.push(line("Commit", format!("{:.1} GB", gb(f.commit)), Tone::Value));
        if let Some(v) = &f.vram {
            let g = v.groups;
            let over = |group: [u64; 4]| if group[1] > group[0] { Tone::Fixed } else { Tone::Value };
            rows.push(line("VRAM", format!("{:.1} / {:.1} / {:.1} GB", gb(g[0][1]), gb(v.target), gb(g[0][0])), over(g[0])));
            memory(&mut rows, g[0][0], &v.pools);
            if g[1][1] >= 1 << 29 {
                rows.push(line(
                    clancy_core::i18n::text("perf.shared"),
                    format!("{:.1} / {:.1} GB", gb(g[1][1]), gb(g[1][0])),
                    over(g[1]),
                ));
            }
        }
        // Host pipelines made and loaded so far; and, while any is being
        // made, those being made now and those queued behind them (the
        // queue's count holds both).
        let [made, loaded, making, waiting] = f.pipelines;
        rows.push(line(clancy_core::i18n::text("perf.pipelines"), format!("{}", made + loaded), Tone::Value));
        if waiting > 0 {
            let queued = waiting.saturating_sub(making);
            rows.push(line(
                clancy_core::i18n::text("perf.compiling"),
                clancy_core::i18n::format("perf.compiling_detail", &[&making, &queued]),
                Tone::Fixed,
            ));
        }
        // NVIDIA Reflex 2 Frame Warp (Latewarp): live warp angle + sub-frame input boost.
        if let Some(lw) = f.warp {
            let (val, tone) = if lw.paused_fg {
                ("paused (frame gen)".to_owned(), Tone::Dim)
            } else if lw.active {
                let sub = match lw.subframe_kind {
                    crate::latewarp::SubframeKind::Mouse => format!(" (+{:.2} deg m)", lw.subframe_deg),
                    crate::latewarp::SubframeKind::Stick => format!(" (+{:.2} deg pad)", lw.subframe_deg),
                    crate::latewarp::SubframeKind::None => String::new(),
                };
                (format!("{}  {:.2} deg{sub}", clancy_core::i18n::text("menu.choice.on"), lw.angle_deg), Tone::Value)
            } else {
                (clancy_core::i18n::text("menu.choice.off").to_owned(), Tone::Dim)
            };
            rows.push(line("REFLEX WARP", val, tone));
        }
        // AMD Anti-Lag 2: on with the frames it paced, paused while frame generation runs.
        match f.antilag {
            Some((true, paced)) => {
                rows.push(line("ANTI-LAG 2", format!("{} ({paced})", clancy_core::i18n::text("menu.choice.on")), Tone::Value))
            }
            Some((false, _)) => rows.push(line("ANTI-LAG 2", "paused (frame gen)", Tone::Dim)),
            None => rows.push(line("ANTI-LAG 2", clancy_core::i18n::text("menu.choice.off"), Tone::Dim)),
        }
        Panel { columns: COLUMNS, rows }
    }
}
