//! Hardware counters for each pass of live frames, through AMD's GPU Performance API (GPA): what limits a pass
//! (bytes to and from memory, unit busy shares, cache hits, threads launched), where the card's times say only
//! how long it took ([`crate::cardzones`]).
//!
//! `CLANCY_GPA=FetchSize,WriteSize,...` (GPA counter names) turns it on, with `CLANCY_GPA_DLL` naming
//! GPUPerfAPIDX12-x64.dll. GPA prepares the driver before the device is made ([`start`]) and opens its context on
//! the device ([`open`]). Nothing is sampled until the file `CLANCY_GPA_TRIGGER` exists at a present: it is then
//! removed and for the next `CLANCY_GPA_FRAMES` frames (default 3) every host list that takes a card-time mark
//! becomes a GPA command list at that mark, however it was made, and each stretch between two marks a sample
//! named as the mark ([`mark`]), up to the list's close ([`end_list`]). Each sample keeps the frame it was
//! recorded in (presents since the trigger), so the frames sampled whole (not the first, whose lists began before
//! the trigger) can be told apart. When the last list begun in the session has closed the session ends; its
//! results are read at a later present once GPA has them, and appended to `CLANCY_GPA_OUT` (CSV: trigger, frame,
//! sample, what ran, then each counter). The trigger file may be made again for another sample. Each trigger
//! takes the counters of `CLANCY_GPA` from where the last one stopped, as many as GPA takes in one pass (on RDNA3
//! a derived counter such as FetchSize can fill the hardware alone), wrapping round; its file is
//! `CLANCY_GPA_OUT` with `-<trigger>` before the extension.
//!
//! Only counters GPA takes in one pass are sampled: a live frame cannot be run again. GPA serialises its samples
//! (each one alone on the card), so a sampled frame runs slower and its times are per pass, not overlapped.
//! `CLANCY_GPA_CLOCKS` is GPA's open-context flags (default 8, `kGpaOpenContextClockModeNoneBit`: the card keeps
//! its own clocks; 0 would pin them to GPA's profiling clocks).
use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use windows::Win32::Graphics::Direct3D12::{ID3D12Device, ID3D12GraphicsCommandList};
use windows::core::Interface;

type Status = i32;
type Handle = *mut c_void;

struct Api {
    initialize: unsafe extern "C" fn(u32) -> Status,
    open_context: unsafe extern "C" fn(*mut c_void, u32, *mut Handle) -> Status,
    create_session: unsafe extern "C" fn(Handle, u32, *mut Handle) -> Status,
    delete_session: unsafe extern "C" fn(Handle) -> Status,
    enable_by_name: unsafe extern "C" fn(Handle, *const c_char) -> Status,
    disable_by_name: unsafe extern "C" fn(Handle, *const c_char) -> Status,
    begin_session: unsafe extern "C" fn(Handle) -> Status,
    pass_count: unsafe extern "C" fn(Handle, *mut u32) -> Status,
    begin_list: unsafe extern "C" fn(Handle, u32, *mut c_void, u32, *mut Handle) -> Status,
    end_list: unsafe extern "C" fn(Handle) -> Status,
    begin_sample: unsafe extern "C" fn(u32, Handle) -> Status,
    end_sample: unsafe extern "C" fn(Handle) -> Status,
    end_session: unsafe extern "C" fn(Handle) -> Status,
    session_complete: unsafe extern "C" fn(Handle) -> Status,
    result_size: unsafe extern "C" fn(Handle, u32, *mut usize) -> Status,
    result: unsafe extern "C" fn(Handle, u32, usize, *mut c_void) -> Status,
    enabled_count: unsafe extern "C" fn(Handle, *mut u32) -> Status,
    enabled_index: unsafe extern "C" fn(Handle, u32, *mut u32) -> Status,
    counter_name: unsafe extern "C" fn(Handle, u32, *mut *const c_char) -> Status,
    counter_type: unsafe extern "C" fn(Handle, u32, *mut u32) -> Status,
    status_text: unsafe extern "C" fn(Status) -> *const c_char,
}

// SAFETY: plain function pointers into the loaded DLL, which stays loaded.
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

impl Api {
    fn load(path: &str) -> Option<Api> {
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        use windows::core::{HSTRING, PCSTR};
        // SAFETY: loading a DLL the user named and taking its exported functions by their documented names.
        unsafe {
            let lib = LoadLibraryW(&HSTRING::from(path)).ok()?;
            macro_rules! f {
                ($name:literal) => {
                    std::mem::transmute(GetProcAddress(lib, PCSTR(concat!($name, "\0").as_ptr()))?)
                };
            }
            Some(Api {
                initialize: f!("GpaInitialize"),
                open_context: f!("GpaOpenContext"),
                create_session: f!("GpaCreateSession"),
                delete_session: f!("GpaDeleteSession"),
                enable_by_name: f!("GpaEnableCounterByName"),
                disable_by_name: f!("GpaDisableCounterByName"),
                begin_session: f!("GpaBeginSession"),
                pass_count: f!("GpaGetPassCount"),
                begin_list: f!("GpaBeginCommandList"),
                end_list: f!("GpaEndCommandList"),
                begin_sample: f!("GpaBeginSample"),
                end_sample: f!("GpaEndSample"),
                end_session: f!("GpaEndSession"),
                session_complete: f!("GpaIsSessionComplete"),
                result_size: f!("GpaGetSampleResultSize"),
                result: f!("GpaGetSampleResult"),
                enabled_count: f!("GpaGetNumEnabledCounters"),
                enabled_index: f!("GpaGetEnabledIndex"),
                counter_name: f!("GpaGetCounterName"),
                counter_type: f!("GpaGetCounterDataType"),
                status_text: f!("GpaGetStatusAsStr"),
            })
        }
    }

    fn check(&self, what: &str, status: Status) -> bool {
        if status == 0 {
            return true;
        }
        // SAFETY: GPA's own static text for its status.
        let text = unsafe { CStr::from_ptr((self.status_text)(status)) }.to_string_lossy().into_owned();
        tracing::warn!("GPA: {what}: status {status} ({text})");
        false
    }
}

static API: std::sync::OnceLock<Option<Api>> = std::sync::OnceLock::new();
/// GPA's context on the device, once opened.
static CONTEXT: Mutex<usize> = Mutex::new(0);
/// A session takes new lists ([`begin_list`]).
static TAKING: AtomicBool = AtomicBool::new(false);
/// Lists of the session opened and not yet closed.
static OPEN: AtomicU32 = AtomicU32::new(0);
static STATE: Mutex<State> = Mutex::new(State::Idle);
/// GPA's calls are made one at a time.
static CALLS: Mutex<()> = Mutex::new(());
static TRIGGERS: AtomicU32 = AtomicU32::new(0);

enum State {
    Idle,
    /// Sampling: frames still to take new lists, the samples by id (frame recorded in, name).
    Taking { session: usize, frames: u32, names: Vec<(u32, String)> },
    /// No new lists; ends once the open ones have closed (frames waited so far).
    Ending { session: usize, names: Vec<(u32, String)>, waited: u32 },
    /// Ended; results read once GPA has them.
    Waiting { session: usize, names: Vec<(u32, String)>, since: std::time::Instant },
}

/// A host list's part: its GPA command list while it is one, and whether a sample is open in it.
#[derive(Default)]
pub(crate) struct OnList {
    list: Mutex<(usize, bool)>,
}

fn api() -> Option<&'static Api> {
    API.get_or_init(|| {
        std::env::var("CLANCY_GPA").ok().filter(|v| !v.trim().is_empty())?;
        let Ok(path) = std::env::var("CLANCY_GPA_DLL") else {
            tracing::warn!("GPA: CLANCY_GPA needs CLANCY_GPA_DLL (GPUPerfAPIDX12-x64.dll)");
            return None;
        };
        let api = Api::load(&path);
        if api.is_none() {
            tracing::warn!(path, "GPA: not loaded");
        }
        api
    })
    .as_ref()
}

/// The counters of `CLANCY_GPA`.
fn counters() -> Vec<String> {
    std::env::var("CLANCY_GPA")
        .unwrap_or_default()
        .split(',')
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .collect()
}

/// The counter the next trigger starts from.
static NEXT: AtomicU32 = AtomicU32::new(0);

/// Presents since the session's trigger.
static FRAME: AtomicU32 = AtomicU32::new(0);

/// Before the device is made: GPA prepares the driver for its counters.
pub(crate) fn start() {
    let Some(api) = api() else { return };
    let _one = CALLS.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: GPA's documented first call.
    if api.check("GpaInitialize", unsafe { (api.initialize)(0) }) {
        tracing::info!(counters = ?counters(), "GPA: hardware counters on; touch CLANCY_GPA_TRIGGER to sample frames");
    }
}

/// Once the device is made: GPA's context on it.
pub(crate) fn open(device: &ID3D12Device) {
    let Some(api) = api() else { return };
    let flags = std::env::var("CLANCY_GPA_CLOCKS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(8);
    let _one = CALLS.lock().unwrap_or_else(|e| e.into_inner());
    let mut context: Handle = std::ptr::null_mut();
    // SAFETY: a live device; GPA keeps no reference past the context's life (the process's).
    if api.check("GpaOpenContext", unsafe { (api.open_context)(device.as_raw(), flags, &mut context) }) {
        *CONTEXT.lock().unwrap_or_else(|e| e.into_inner()) = context as usize;
        tracing::info!(flags, "GPA: context open");
    }
}

/// Whether passes are being sampled: card-time marks are then taken for GPA's samples.
#[inline]
pub(crate) fn active() -> bool {
    TAKING.load(Ordering::Relaxed) || OPEN.load(Ordering::Relaxed) > 0
}

/// A card-time mark in `list` (open, recording): while frames are sampled the list becomes a GPA command list
/// if it is not one, and the open sample ends and one named `name` begins.
pub(crate) fn mark(on: &OnList, list: &ID3D12GraphicsCommandList, name: &str) {
    let Some(api) = api() else { return };
    let mut l = on.list.lock().unwrap_or_else(|e| e.into_inner());
    if l.0 == 0 && !TAKING.load(Ordering::Relaxed) {
        return;
    }
    let id = {
        let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        match &mut *state {
            State::Taking { session, names, .. } => {
                if l.0 == 0 {
                    let _one = CALLS.lock().unwrap_or_else(|e| e.into_inner());
                    let mut handle: Handle = std::ptr::null_mut();
                    // SAFETY: an open list and a begun session; 1 is GPA's primary command list.
                    let begun = unsafe { (api.begin_list)(*session as Handle, 0, list.as_raw(), 1, &mut handle) };
                    if !api.check("GpaBeginCommandList", begun) {
                        return;
                    }
                    *l = (handle as usize, false);
                    OPEN.fetch_add(1, Ordering::Relaxed);
                }
                names.push((FRAME.load(Ordering::Relaxed), name.to_owned()));
                names.len() as u32 - 1
            }
            State::Ending { names, .. } if l.0 != 0 => {
                names.push((FRAME.load(Ordering::Relaxed), name.to_owned()));
                names.len() as u32 - 1
            }
            _ => return,
        }
    };
    let _one = CALLS.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: the list's GPA handle, open.
    unsafe {
        if l.1 {
            api.check("GpaEndSample", (api.end_sample)(l.0 as Handle));
        }
        l.1 = api.check("GpaBeginSample", (api.begin_sample)(id, l.0 as Handle));
    }
}

/// Before a host list closes: its open sample ends and its GPA command list with it.
pub(crate) fn end_list(on: &OnList) {
    let Some(api) = api() else { return };
    let mut l = on.list.lock().unwrap_or_else(|e| e.into_inner());
    if l.0 == 0 {
        return;
    }
    let _one = CALLS.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: the list's GPA handle, open.
    unsafe {
        if l.1 {
            api.check("GpaEndSample", (api.end_sample)(l.0 as Handle));
        }
        api.check("GpaEndCommandList", (api.end_list)(l.0 as Handle));
    }
    *l = (0, false);
    OPEN.fetch_sub(1, Ordering::Relaxed);
}

/// At each present: a trigger starts a session; a session's frames run out; an ended one's results are read.
pub(crate) fn frame() {
    let Some(api) = api() else { return };
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let next = match std::mem::replace(&mut *state, State::Idle) {
        State::Idle => match std::env::var("CLANCY_GPA_TRIGGER") {
            Ok(t) if std::fs::remove_file(&t).is_ok() => begin(api).unwrap_or(State::Idle),
            _ => State::Idle,
        },
        State::Taking { session, frames, names } if frames > 1 => {
            FRAME.fetch_add(1, Ordering::Relaxed);
            State::Taking { session, frames: frames - 1, names }
        }
        State::Taking { session, names, .. } => {
            FRAME.fetch_add(1, Ordering::Relaxed);
            TAKING.store(false, Ordering::Relaxed);
            State::Ending { session, names, waited: 0 }
        }
        State::Ending { session, names, .. } if OPEN.load(Ordering::Relaxed) == 0 => {
            let _one = CALLS.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: a begun session whose lists have all ended.
            api.check("GpaEndSession", unsafe { (api.end_session)(session as Handle) });
            State::Waiting { session, names, since: std::time::Instant::now() }
        }
        State::Ending { names, waited, .. } if waited > 600 => {
            tracing::warn!(open = OPEN.load(Ordering::Relaxed), samples = names.len(), "GPA: lists of the session still open after 600 frames; left");
            State::Idle
        }
        State::Ending { session, names, waited } => State::Ending { session, names, waited: waited + 1 },
        State::Waiting { session, names, since } => {
            let _one = CALLS.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: an ended session.
            if unsafe { (api.session_complete)(session as Handle) } == 0 {
                write(api, session as Handle, &names);
                // SAFETY: a complete session, read.
                unsafe { (api.delete_session)(session as Handle) };
                State::Idle
            } else if since.elapsed().as_secs() > 30 {
                tracing::warn!(samples = names.len(), "GPA: the session's results not ready after 30 s; left");
                State::Idle
            } else {
                State::Waiting { session, names, since }
            }
        }
    };
    *state = next;
}

fn begin(api: &Api) -> Option<State> {
    let context = *CONTEXT.lock().unwrap_or_else(|e| e.into_inner());
    if context == 0 {
        return None;
    }
    let _one = CALLS.lock().unwrap_or_else(|e| e.into_inner());
    let mut session: Handle = std::ptr::null_mut();
    // SAFETY: an open context; 0 is GPA's discrete-counter sampling.
    if !api.check("GpaCreateSession", unsafe { (api.create_session)(context as Handle, 0, &mut session) }) {
        return None;
    }
    // The counters from where the last trigger stopped, while they still take one pass: a live frame runs once.
    let all = counters();
    let (mut kept, mut unknown) = (Vec::new(), Vec::new());
    let start = NEXT.load(Ordering::Relaxed) as usize;
    let mut taken = 0;
    while taken < all.len() {
        let name = &all[(start + taken) % all.len()];
        let Ok(c) = CString::new(name.as_str()) else { break };
        // SAFETY: a session not begun.
        if unsafe { (api.enable_by_name)(session, c.as_ptr()) } != 0 {
            unknown.push(name.clone());
            taken += 1;
            continue;
        }
        let mut passes = 0;
        // SAFETY: a session not begun.
        api.check("GpaGetPassCount", unsafe { (api.pass_count)(session, &mut passes) });
        if passes > 1 {
            // SAFETY: a session not begun; the counter just enabled.
            unsafe { (api.disable_by_name)(session, c.as_ptr()) };
            break;
        }
        kept.push(name.clone());
        taken += 1;
    }
    NEXT.store(((start + taken.max(1)) % all.len().max(1)) as u32, Ordering::Relaxed);
    tracing::info!(?kept, ?unknown, "GPA: counters taken in one pass");
    let mut passes = 0;
    // SAFETY: a session not begun.
    api.check("GpaGetPassCount", unsafe { (api.pass_count)(session, &mut passes) });
    if passes != 1 || kept.is_empty() {
        tracing::warn!(passes, "GPA: no counter set of one pass; not sampled");
        // SAFETY: a session not begun.
        unsafe { (api.delete_session)(session) };
        return None;
    }
    // SAFETY: a session with its counters enabled.
    if !api.check("GpaBeginSession", unsafe { (api.begin_session)(session) }) {
        // SAFETY: a session not begun.
        unsafe { (api.delete_session)(session) };
        return None;
    }
    let frames = std::env::var("CLANCY_GPA_FRAMES").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(3u32).max(1);
    let trigger = TRIGGERS.fetch_add(1, Ordering::Relaxed);
    FRAME.store(0, Ordering::Relaxed);
    tracing::info!(trigger, frames, "GPA: sampling frames");
    TAKING.store(true, Ordering::Relaxed);
    Some(State::Taking { session: session as usize, frames, names: Vec::new() })
}

fn write(api: &Api, session: Handle, names: &[(u32, String)]) {
    let mut n = 0;
    // SAFETY: a complete session.
    api.check("GpaGetNumEnabledCounters", unsafe { (api.enabled_count)(session, &mut n) });
    let mut columns = Vec::new();
    for i in 0..n {
        let (mut index, mut name, mut kind) = (0, std::ptr::null(), 0);
        // SAFETY: GPA's own indices and static names.
        unsafe {
            (api.enabled_index)(session, i, &mut index);
            (api.counter_name)(session, index, &mut name);
            (api.counter_type)(session, index, &mut kind);
            columns.push((CStr::from_ptr(name).to_string_lossy().into_owned(), kind));
        }
    }
    let trigger = TRIGGERS.load(Ordering::Relaxed).saturating_sub(1);
    let path = std::env::var("CLANCY_GPA_OUT").unwrap_or_else(|_| "clancy-gpa.csv".to_owned());
    let path = match path.rsplit_once('.') {
        Some((stem, ext)) => format!("{stem}-{trigger}.{ext}"),
        None => format!("{path}-{trigger}"),
    };
    let mut out = String::new();
    {
        out.push_str("trigger,frame,sample,what");
        for (name, _) in &columns {
            out.push(',');
            out.push_str(name);
        }
        out.push('\n');
    }
    let mut missing = 0;
    for (id, (frame, what)) in names.iter().enumerate() {
        let mut size = 0usize;
        // SAFETY: a complete session; the buffer is the size GPA asks.
        let ok = unsafe { (api.result_size)(session, id as u32, &mut size) } == 0 && size >= columns.len() * 8;
        if !ok {
            missing += 1;
            continue;
        }
        let mut values = vec![0u64; size / 8];
        // SAFETY: as above.
        if unsafe { (api.result)(session, id as u32, size, values.as_mut_ptr().cast()) } != 0 {
            missing += 1;
            continue;
        }
        out.push_str(&format!("{trigger},{frame},{id},\"{}\"", what.replace('"', "'")));
        for ((_, k), raw) in columns.iter().zip(&values) {
            let v = if *k == 0 { f64::from_bits(*raw) } else { *raw as f64 };
            out.push_str(&format!(",{v}"));
        }
        out.push('\n');
    }
    use std::io::Write;
    let written = std::fs::OpenOptions::new().create(true).append(true).open(&path).and_then(|mut f| f.write_all(out.as_bytes()));
    tracing::info!(path, samples = names.len(), missing, ok = written.is_ok(), "GPA: a session's counters written");
}

#[cfg(test)]
mod tests {
    /// The counters GPA offers on this card with its hardware counters shown (`CLANCY_GPA_DLL`; names matching
    /// `CLANCY_GPA_LIST`, a regex-free substring list split by `,`; all when unset).
    #[test]
    #[ignore = "lists the hardware D3D12 adapter's GPA counters"]
    fn list_hardware_counters() {
        use std::ffi::{CStr, c_char, c_void};
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        use windows::Win32::Graphics::Direct3D12::{D3D12CreateDevice, ID3D12Device};
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        use windows::core::{HSTRING, Interface, PCSTR};
        let path = std::env::var("CLANCY_GPA_DLL").expect("CLANCY_GPA_DLL");
        let filter: Vec<String> =
            std::env::var("CLANCY_GPA_LIST").unwrap_or_default().split(',').filter(|s| !s.is_empty()).map(str::to_owned).collect();
        // SAFETY: GPA's documented calls in order on a fresh device; names are GPA's own static text.
        unsafe {
            let lib = LoadLibraryW(&HSTRING::from(path)).unwrap();
            let init: unsafe extern "C" fn(u32) -> i32 = std::mem::transmute(GetProcAddress(lib, PCSTR(c"GpaInitialize".as_ptr().cast())).unwrap());
            let open: unsafe extern "C" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
                std::mem::transmute(GetProcAddress(lib, PCSTR(c"GpaOpenContext".as_ptr().cast())).unwrap());
            let count: unsafe extern "C" fn(*mut c_void, *mut u32) -> i32 =
                std::mem::transmute(GetProcAddress(lib, PCSTR(c"GpaGetNumCounters".as_ptr().cast())).unwrap());
            let name: unsafe extern "C" fn(*mut c_void, u32, *mut *const c_char) -> i32 =
                std::mem::transmute(GetProcAddress(lib, PCSTR(c"GpaGetCounterName".as_ptr().cast())).unwrap());
            assert_eq!(init(0), 0);
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
            let device = device.unwrap();
            let mut ctx = std::ptr::null_mut();
            let flags = std::env::var("CLANCY_GPA_CLOCKS").ok().and_then(|v| v.parse().ok()).unwrap_or(0x88u32);
            let opened = open(device.as_raw(), flags, &mut ctx);
            eprintln!("open flags {flags:#x}: status {opened}");
            let create: unsafe extern "C" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
                std::mem::transmute(GetProcAddress(lib, PCSTR(c"GpaCreateSession".as_ptr().cast())).unwrap());
            let mut session = std::ptr::null_mut();
            assert_eq!(create(ctx, 0, &mut session), 0);
            let ctx = session;
            let mut n = 0;
            assert_eq!(count(ctx, &mut n), 0);
            eprintln!("{n} counters");
            for i in 0..n {
                let mut p = std::ptr::null();
                if name(ctx, i, &mut p) == 0 {
                    let s = CStr::from_ptr(p).to_string_lossy();
                    if filter.is_empty() || filter.iter().any(|f| s.contains(f.as_str())) {
                        eprintln!("{i} {s}");
                    }
                }
            }
        }
    }

    /// `CLANCY_GPA_TRY` (counter names, `,`-separated; `{a-b}` expands to a..=b) sampled around two kernels of
    /// known work at 3840x2160: 16 texture loads a thread, and 128 multiply-adds a thread with no memory work.
    /// Prints each counter that GPA took, per kernel: which hardware counters read live values, in what units.
    #[test]
    #[ignore = "samples GPA counters on the hardware D3D12 adapter"]
    fn sample_known_kernels() {
        use crate::texel_path_bench::{Rig, buffer_desc, committed, kernel, raw_uav, uav_barrier};
        use std::ffi::{CStr, CString};
        use windows::core::Interface;
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::*;
        let path = std::env::var("CLANCY_GPA_DLL").expect("CLANCY_GPA_DLL");
        let api = super::Api::load(&path).expect("GPA loads");
        let mut names = Vec::new();
        for n in std::env::var("CLANCY_GPA_TRY").unwrap_or_default().split(',').filter(|n| !n.is_empty()) {
            if let (Some(a), Some(b)) = (n.find('{'), n.find('}')) {
                let (lo, hi) = n[a + 1..b].split_once('-').unwrap();
                for i in lo.parse::<u32>().unwrap()..=hi.parse::<u32>().unwrap() {
                    names.push(format!("{}{i}{}", &n[..a], &n[b + 1..]));
                }
            } else {
                names.push(n.to_owned());
            }
        }
        // SAFETY: GPA's documented calls in order (initialize before the device); live device, lists and resources.
        unsafe {
            assert_eq!((api.initialize)(0), 0);
            let mut rig = Rig::new();
            let mut ctx = std::ptr::null_mut();
            assert!(api.check("GpaOpenContext", (api.open_context)(rig.device.as_raw(), std::env::var("CLANCY_GPA_CLOCKS").ok().and_then(|v| v.parse().ok()).unwrap_or(0x88), &mut ctx)));
            // GPA's driver extension takes queues made after its context.
            rig.queue = rig
                .device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .unwrap();
            let mut session = std::ptr::null_mut();
            assert!(api.check("GpaCreateSession", (api.create_session)(ctx, 0, &mut session)));
            for n in &names {
                let c = CString::new(n.as_str()).unwrap();
                if (api.enable_by_name)(session, c.as_ptr()) != 0 {
                    eprintln!("not taken: {n}");
                }
            }
            assert!(api.check("GpaBeginSession", (api.begin_session)(session)));
            let mut passes = 0;
            (api.pass_count)(session, &mut passes);
            eprintln!("{} counters asked, {passes} passes", names.len());
            let heap: ID3D12DescriptorHeap = rig
                .device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: 5,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    ..Default::default()
                })
                .unwrap();
            let step = rig.device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
            let start = heap.GetCPUDescriptorHandleForHeapStart();
            let slot = |i: usize| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: start.ptr + i * step };
            let out = committed(&rig.device, &buffer_desc(256));
            rig.device.CreateUnorderedAccessView(&out, None, Some(&raw_uav(256)), slot(2));
            let mut td = buffer_desc(0);
            td.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D;
            (td.Width, td.Height, td.Format, td.Layout) = (3840, 2160, DXGI_FORMAT_R32_UINT, D3D12_TEXTURE_LAYOUT_UNKNOWN);
            let tex = committed(&rig.device, &td);
            rig.device.CreateUnorderedAccessView(&tex, None, None, slot(3));
            rig.device.CreateShaderResourceView(&tex, None, slot(0));
            let kinds = [(1u32, "16 texture loads a thread (UAV)"), (5, "128 FMAs a thread")];
            let pipes: Vec<_> = kinds
                .iter()
                .map(|&(k, _)| {
                    let code = kernel(0, k);
                    let rs: ID3D12RootSignature = rig.device.CreateRootSignature(0, &code).unwrap();
                    let pso: ID3D12PipelineState = rig
                        .device
                        .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                            pRootSignature: std::mem::ManuallyDrop::new(Some(rs.clone())),
                            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                            ..Default::default()
                        })
                        .unwrap();
                    (rs, pso)
                })
                .collect();
            for pass in 0..passes {
                let (_a, l) = rig.list();
                let mut h = std::ptr::null_mut();
                assert!(api.check("GpaBeginCommandList", (api.begin_list)(session, pass, l.as_raw(), 1, &mut h)));
                for (i, (rs, pso)) in pipes.iter().enumerate() {
                    assert!(api.check("GpaBeginSample", (api.begin_sample)(i as u32, h)));
                    l.SetDescriptorHeaps(&[Some(heap.clone())]);
                    l.SetComputeRootSignature(rs);
                    l.SetComputeRoot32BitConstants(0, 4, [3840u32, 2160, 0x1234_5679, 0].as_ptr().cast(), 0);
                    l.SetPipelineState(pso);
                    l.Dispatch(480, 270, 1);
                    l.ResourceBarrier(&[uav_barrier()]);
                    api.check("GpaEndSample", (api.end_sample)(h));
                }
                api.check("GpaEndCommandList", (api.end_list)(h));
                l.Close().unwrap();
                rig.run(&l);
            }
            api.check("GpaEndSession", (api.end_session)(session));
            let began = std::time::Instant::now();
            while (api.session_complete)(session) != 0 {
                assert!(began.elapsed().as_secs() < 20, "GPA session completes");
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let mut n = 0;
            (api.enabled_count)(session, &mut n);
            let mut cols = Vec::new();
            for i in 0..n {
                let (mut idx, mut kind, mut p) = (0, 0, std::ptr::null());
                (api.enabled_index)(session, i, &mut idx);
                (api.counter_type)(session, idx, &mut kind);
                (api.counter_name)(session, idx, &mut p);
                cols.push((CStr::from_ptr(p).to_string_lossy().into_owned(), kind));
            }
            for (i, &(_, what)) in kinds.iter().enumerate() {
                let mut size = 0usize;
                (api.result_size)(session, i as u32, &mut size);
                let mut values = vec![0u64; size / 8];
                api.check("GpaGetSampleResult", (api.result)(session, i as u32, size, values.as_mut_ptr().cast()));
                eprintln!("{what}:");
                for ((name, k), raw) in cols.iter().zip(&values) {
                    let v = if *k == 0 { f64::from_bits(*raw) } else { *raw as f64 };
                    if v != 0.0 || std::env::var_os("CLANCY_GPA_ZEROS").is_some() {
                        eprintln!("  {name} {v}");
                    }
                }
            }
        }
    }
}
