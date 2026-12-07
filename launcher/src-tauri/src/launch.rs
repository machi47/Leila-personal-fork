use crate::config::{Config, GAME_EXE};
use crate::launch_log::RotatingLog;
use crate::{diagnostics, download, engine, evidence, game_settings, prereqs, runtime_control, system};
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::Read;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[path = "capture_transport.rs"]
mod capture_transport;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub stage: String,
    pub label: String,
    pub detail: String,
    pub current: u64,
    pub total: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: String,
    pub message: String,
}

#[derive(Default)]
pub struct Shared {
    pub child: Mutex<Option<Child>>,
    pub busy: Mutex<bool>,
    pub diagnostics: Mutex<DiagnosticsView>,
    pub diagnostics_gate: Mutex<()>,
    stop_requested: AtomicBool,
    stop_generation: AtomicU64,
    capture_writers: Arc<AtomicUsize>,
    active_streams: Arc<Mutex<BTreeSet<PathBuf>>>,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsView {
    pub revision: u64,
    pub recording: bool,
    pub finalizing: bool,
    pub archive_path: Option<String>,
    pub error: Option<String>,
    pub recovery_pending: bool,
}

fn diagnostics_root(cfg: &Config) -> PathBuf {
    cfg.install_dir.join("diagnostics")
}

fn installed_runtime_processes(cfg: &Config) -> Result<Vec<u32>, String> {
    runtime_control::processes_for_images(
        &[engine::exe(&cfg.install_dir), engine::analysis_exe(&cfg.install_dir)],
        runtime_control::engine_processes,
    )
}

fn installed_runtime_running(cfg: &Config) -> Result<bool, String> {
    installed_runtime_processes(cfg).map(|pids| !pids.is_empty())
}

fn redactions(cfg: &Config) -> Vec<(String, String)> {
    let mut replacements = vec![(cfg.install_dir.to_string_lossy().into_owned(), "<LEILA>".into())];
    if let Some(game) = &cfg.game_dir {
        replacements.push((game.to_string_lossy().into_owned(), "<GAME>".into()));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        replacements.push((profile.to_string_lossy().into_owned(), "<USER>".into()));
    }
    replacements.retain(|(path, _)| !path.is_empty());
    replacements.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
    replacements
}

fn emit_diagnostics(app: &AppHandle, shared: &Shared) {
    let mut state = shared.diagnostics.lock().unwrap_or_else(|e| e.into_inner());
    state.revision = state.revision.saturating_add(1);
    let view = state.clone();
    drop(state);
    let _ = app.emit("diagnostics", view);
}

fn capture_error(app: &AppHandle, shared: &Shared, error: impl Into<String>) {
    let error = error.into();
    eprintln!("diagnostics: {error}");
    shared.diagnostics.lock().unwrap_or_else(|e| e.into_inner()).error = Some(error);
    emit_diagnostics(app, shared);
}

fn checkpoint(app: &AppHandle, shared: &Shared, capture: Option<&diagnostics::DiagnosticsSession>, stage: &str, detail: Value) {
    if let Some(capture) = capture {
        if let Err(error) = capture.checkpoint(stage, detail) {
            capture_error(app, shared, error);
        }
    }
}

fn capture_metadata(app: &AppHandle, shared: &Shared, capture: Option<&diagnostics::DiagnosticsSession>, value: Value) {
    if let Some(capture) = capture {
        if let Err(error) = capture.merge_metadata(value) { capture_error(app, shared, error); }
    }
}

pub fn recover_diagnostics(app: &AppHandle, shared: &Shared) {
    // Startup recovery and creation of a new session cannot race. Unknown/live
    // processes are preserved by the recovery module, never treated as exited.
    let _gate = shared.diagnostics_gate.lock().unwrap_or_else(|e| e.into_inner());
    // Recovery after an explicit Stop can race a new Play request. Hold the
    // launch slot idle through recovery, and never inspect an active run as final.
    let idle = shared.busy.lock().unwrap_or_else(|e| e.into_inner());
    if *idle { return; }
    {
        let view = shared.diagnostics.lock().unwrap_or_else(|e| e.into_inner());
        if view.recording || view.finalizing { return; }
    }
    // Holding the launch gate and idle lock prevents any new owner or writer
    // from starting while same-launcher deferred sessions are recovered.
    let child = shared.child.lock().unwrap_or_else(|e| e.into_inner());
    if child.is_some() || shared.capture_writers.load(Ordering::Acquire) != 0 { return; }
    let cfg = Config::load();
    let root = diagnostics_root(&cfg);
    let runtime = installed_runtime_running(&cfg);
    let safe_to_recover = matches!(runtime, Ok(false));
    let recovered = if safe_to_recover {
        shared.diagnostics.lock().unwrap_or_else(|e| e.into_inner()).finalizing = true;
        emit_diagnostics(app, shared);
        diagnostics::recover_from_idle_launcher(&root, &redactions(&cfg))
    } else { Vec::new() };
    let recent = diagnostics::recent(&root);
    let mut view = shared.diagnostics.lock().unwrap_or_else(|e| e.into_inner());
    view.finalizing = false;
    view.archive_path = recent.iter().find_map(|entry| entry.archive_path.clone());
    view.recovery_pending = (!safe_to_recover && recent.iter().any(|entry| entry.state != "ready"))
        || recovered.iter().any(|entry| matches!(entry.state.as_str(), "preserved_live" | "preserved_uncertain"));
    view.error = recovered.iter().find_map(|entry| entry.error.clone()).or_else(|| runtime.err().map(|error| format!("Previous diagnostics are preserved: {error}")));
    drop(view);
    emit_diagnostics(app, shared);
}

pub fn show_diagnostics(shared: &Shared) -> Result<(), String> {
    let cfg = Config::load();
    let archive = shared.diagnostics.lock().unwrap_or_else(|e| e.into_inner()).archive_path.clone();
    if let Some(archive) = archive.filter(|path| Path::new(path).is_file()) {
        // The stored path is published only after the ZIP has been finalized.
        if tauri_plugin_opener::reveal_item_in_dir(&archive).is_ok() {
            return Ok(());
        }
    }
    let root = diagnostics_root(&cfg);
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    tauri_plugin_opener::open_path(root, None::<&str>).map_err(|e| e.to_string())
}

fn executable_identity(path: &Path) -> Value {
    // Only the launcher/runtime binaries are hashed, never title archives.
    // Bound even a damaged or accidentally replaced executable before reading it.
    let result = (|| -> Result<(u64, String), String> {
        let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let length = file.metadata().map_err(|e| e.to_string())?.len();
        if length > 512 * 1024 * 1024 {
            return Err("binary exceeds the 512 MiB diagnostic hash limit".into());
        }
        let mut hash = Sha256::new();
        let mut buffer = [0u8; 128 * 1024];
        let mut read = 0u64;
        loop {
            let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
            if n == 0 { break; }
            read += n as u64;
            if read > 512 * 1024 * 1024 { return Err("binary grew beyond the hash limit".into()); }
            hash.update(&buffer[..n]);
        }
        if read != length { return Err("binary changed size while hashing".into()); }
        Ok((length, format!("{:x}", hash.finalize())))
    })();
    match result {
        Ok((bytes, sha256)) => json!({"file": path.file_name().map(|n| n.to_string_lossy()), "bytes": bytes, "sha256": sha256}),
        Err(error) => json!({"file": path.file_name().map(|n| n.to_string_lossy()), "error": error}),
    }
}

fn build_manifest(cfg: &Config) -> Value {
    let path = engine::dir(&cfg.install_dir).join("performance-build.json");
    let result = (|| -> Result<Value, String> {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        file.take(256 * 1024 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes.len() > 256 * 1024 { return Err("build manifest exceeds 256 KiB".into()); }
        serde_json::from_slice(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes)).map_err(|e| e.to_string())
    })();
    result.unwrap_or_else(|error| json!({"unavailable": error}))
}

pub fn emit_progress(app: &AppHandle, stage: &str, label: &str, detail: String, current: u64, total: u64) {
    let _ = app.emit(
        "progress",
        Progress { stage: stage.into(), label: label.into(), detail, current, total },
    );
}

pub fn emit_status(app: &AppHandle, state: &str, message: impl Into<String>) {
    let _ = app.emit("status", Status { state: state.into(), message: message.into() });
}

fn mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

pub fn streamline_dir(cfg: &Config) -> std::path::PathBuf {
    cfg.nvidia_dir()
}

pub fn wants_dlss(cfg: &Config, specs: &system::Specs) -> bool {
    cfg.options.dlss != "off" && specs.gpu.as_ref().is_some_and(|g| g.vendor == "NVIDIA")
}

fn rtx_series(specs: &system::Specs) -> Option<u32> {
    specs.gpu.as_ref().and_then(system::rtx_series)
}

pub fn wants_mfg_unlocker(cfg: &Config, specs: &system::Specs) -> bool {
    wants_dlss(cfg, specs) && cfg.options.frame_gen == "dlss" && rtx_series(specs) == Some(3)
}

pub fn mfg_unlocker_dir(cfg: &Config) -> std::path::PathBuf {
    cfg.home_dir().join("mfg-unlocker")
}

fn dlss_card(specs: &system::Specs) -> bool {
    rtx_series(specs).is_some()
}

fn amd_switches(specs: &system::Specs) -> &'static [(&'static str, &'static str)] {
    if specs.gpu.as_ref().is_some_and(|g| g.vendor == "AMD") {
        &[("LEILA_VIEW_START_REMAINDER", "0"), ("LEILA_SIZE_FROM_TABLE", "1"), ("LEILA_RELAY_COPY", "0")]
    } else {
        &[]
    }
}

pub fn environment(cfg: &Config, specs: &system::Specs) -> Vec<(String, String)> {
    let mut env = vec![
        ("LEILA_HOME".to_string(), cfg.home_dir().to_string_lossy().into_owned()),
        ("LEILA_CACHE_DIR".to_string(), cfg.cache_dir().to_string_lossy().into_owned()),
        ("LEILA_CACHE_DIR_PICKED".to_string(), "1".to_string()),
        ("LEILA_DATA_DIR".to_string(), cfg.data_dir().to_string_lossy().into_owned()),
        ("LEILA_FIDELITYFX_DIR".to_string(), engine::fsr_dir(&cfg.install_dir).to_string_lossy().into_owned()),
    ];
    for (k, v) in amd_switches(specs) {
        env.push((k.to_string(), v.to_string()));
    }
    let sl = streamline_dir(cfg);
    if wants_dlss(cfg, specs) && download::streamline_ready(&sl) {
        env.push(("LEILA_STREAMLINE_DIR".to_string(), sl.to_string_lossy().into_owned()));
    }
    env
}

pub fn switches(cfg: &Config, specs: &system::Specs) -> Vec<(String, String)> {
    let mut effective = cfg.options.clone();
    crate::fork_profile::manage_engine(&mut effective, system::personal_target(specs));
    let o = &effective;
    let mut out: Vec<(String, String)> = Vec::new();
    let mut set = |k: &str, v: String| out.push((k.to_string(), v));
    set("LEILA_LAUNCHER", "1".into());
    set("LEILA_FIRST_START_PRELOAD", "0".into());
    set("LEILA_FILL_TITLE", "1".into());
    // This controls the title's slow-load watchdog, not Windows GPU recovery.
    set("LEILA_TITLE_WATCHDOG", if o.watchdog_off { "0".into() } else { "1".into() });
    set("LEILA_TEXTURE_DIRTY_MIPS", if o.texture_dirty_mips { "1".into() } else { "0".into() });
    for key in ["LEILA_TEXTURE_DIRTY_PARTS", "LEILA_TEXTURE_SOURCE_SPANS", "LEILA_TEXTURE_LOCAL_MAPPING", "LEILA_TEXTURE_SELECTIVE_UPLOADS", "LEILA_TEXTURE_ROW_BANDS"] {
        set(key, if o.texture_dirty_mips { "1".into() } else { "0".into() });
    }
    if o.texture_dirty_mips {
        set("LEILA_RANGE_LOCK", "1".into());
        set("LEILA_PRELUDE_UPLOADS", "1".into());
    }
    set("LEILA_FSR_ASYNC", if o.fsr_async { "1".into() } else { "0".into() });
    set("LEILA_READBACK_JOIN", if o.readback_join { "1".into() } else { "0".into() });
    set("LEILA_DSTORAGE_LIVE_STAGING", if o.dstorage_live_staging { "1".into() } else { "0".into() });
    set("LEILA_DSTORAGE_REPLAY", if o.dstorage_replay { "1".into() } else { "0".into() });
    if let Some(path) = &o.mod_manifest { set("LEILA_MOD_MANIFEST", path.to_string_lossy().into_owned()); }
    set("LEILA_AMBIENT", format!("{:.2}", o.ambient.clamp(0.0, 2.0)));
    set("LEILA_WATER_LIGHT", if o.water_light { "1".into() } else { "0".into() });
    if !matches!(o.preset.as_str(), "medium" | "high") {
        set("LEILA_LOD_SCALE", format!("{:.3}", o.graphics.detail_distance.clamp(0.05, 1.0)));
        set("LEILA_SMALL_CULL", format!("{:.3}", o.graphics.small_objects.clamp(0.25, 16.0)));
    }
    set("LEILA_MOD_MENU", if o.mod_menu { "1".into() } else { "0".into() });
    set("LEILA_RT_HARDWARE", "0".into());
    set("LEILA_HW_RT", "0".into());
    set("LEILA_MENU_RT", if o.ray_tracing { "software".into() } else { "off".into() });
    set("LEILA_BVH_BUILDER", if o.ray_tracing { "1".into() } else { "0".into() });
    for (k, v) in amd_switches(specs) {
        set(k, (*v).into());
    }
    if o.fullscreen {
        set("LEILA_FULLSCREEN", "1".into());
    }
    if o.mouse_keyboard {
        set("LEILA_MNK", "1".into());
        set("LEILA_MNK_BINDINGS", cfg.install_dir.join("bindings.ini").to_string_lossy().into_owned());
        set("LEILA_MOUSE_CAPTURE", "1".into());
    }
    if o.english_keyboard {
        set("LEILA_IME_ENGLISH", "1".into());
    }
    set("LEILA_SAVE_CAPTURE", cfg.install_dir.join("saves-json").to_string_lossy().into_owned());
    let dlss = wants_dlss(cfg, specs) && download::streamline_ready(&streamline_dir(cfg));
    if dlss && wants_mfg_unlocker(cfg, specs) && download::mfg_unlocker_ready(&mfg_unlocker_dir(cfg)).is_some() {
        set("LEILA_MFG_UNLOCKER", "1".into());
    }
    out
}

pub fn play_args(cfg: &Config, specs: &system::Specs, game_exe: &Path) -> Vec<String> {
    let mut effective = cfg.options.clone();
    crate::fork_profile::manage_engine(&mut effective, system::personal_target(specs));
    let o = &effective;
    let mut args = vec!["play".to_string(), game_exe.to_string_lossy().into_owned()];
    if o.console == "series-s" {
        args.push("--series-s".into());
    }
    let res = match o.resolution.as_str() {
        r @ ("1440" | "1080to1440") => r,
        _ => "4k",
    };
    args.extend(["--res".into(), res.into()]);
    let dlss = wants_dlss(cfg, specs) && download::streamline_ready(&streamline_dir(cfg));
    let mode = if dlss && ["dlaa", "quality", "balanced", "performance", "ultraperformance"].contains(&o.dlss.as_str()) { o.dlss.as_str() } else { "off" };
    args.extend(["--dlss".into(), mode.into()]);
    let wants_fg = o.frame_gen != "off";
    let times = o.frame_gen_x.clamp(2, 4).to_string();
    let mfg = dlss && wants_mfg_unlocker(cfg, specs) && download::mfg_unlocker_ready(&mfg_unlocker_dir(cfg)).is_some();
    let dlss_framegen = rtx_series(specs).is_some_and(|s| s >= 4) || mfg;
    let (kind, framegen) = if !dlss_card(specs) {
        ("fsr4", wants_fg.then(|| "2".to_string()))
    } else if mode != "off" && o.frame_gen == "dlss" && dlss_framegen {
        ("dlss", Some(times))
    } else if mode != "off" && mode != "dlaa" && wants_fg {
        ("fsr", Some("2".to_string()))
    } else {
        ("auto", None)
    };
    args.extend(["--fg-type".into(), kind.into()]);
    if let Some(n) = framegen {
        args.extend(["--framegen".into(), n]);
    }
    let fps = if o.fps_cap == 0 { 1000 } else { o.fps_cap.clamp(20, 240) };
    args.extend(["--fps".into(), fps.to_string()]);
    for (k, v) in switches(cfg, specs) {
        args.extend(["--set".into(), format!("{k}={v}")]);
    }
    args
}

fn command(cfg: &Config, specs: &system::Specs, exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.current_dir(engine::dir(&cfg.install_dir));
    for (k, _) in std::env::vars_os() {
        let k_text = k.to_string_lossy().to_ascii_uppercase();
        if k_text.starts_with("VICTORY_") || k_text.starts_with("LEILA_") {
            cmd.env_remove(k);
        }
    }
    for (k, v) in environment(cfg, specs) {
        cmd.env(k, v);
    }
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

const LOGS_KEPT: usize = 8;
const PRELOAD_ROOM_MB: u64 = 2048;
const PRELOAD_TRIES: u32 = 15;
const STOPPED: &str = "the shader preload was stopped";

fn log_kind(name: &str) -> Option<&str> {
    let (kind, rest) = name.split_once('-')?;
    let digits = rest.strip_suffix(".log")?.trim_end_matches(".err");
    (!digits.is_empty() && digits.split('-').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))).then_some(kind)
}

fn old_logs(names: &[String]) -> Vec<String> {
    let mut by_kind: std::collections::BTreeMap<&str, Vec<&String>> = std::collections::BTreeMap::new();
    for name in names {
        if let Some(kind) = log_kind(name) {
            by_kind.entry(kind).or_default().push(name);
        }
    }
    let mut out = Vec::new();
    for (_, mut list) in by_kind {
        list.sort_by_key(|n| std::cmp::Reverse(n.split(['-', '.']).nth(1).and_then(|d| d.parse::<u64>().ok()).unwrap_or(0)));
        let mut stamps = Vec::new();
        for name in list {
            let stamp = name.split(['-', '.']).nth(1).unwrap_or("").to_string();
            if !stamps.contains(&stamp) {
                stamps.push(stamp.clone());
            }
            if stamps.len() > LOGS_KEPT {
                out.push(name.clone());
            }
        }
    }
    out
}

fn prune_logs(cfg: &Config) {
    let dir = cfg.logs_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let names: Vec<String> = entries.flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
    for name in old_logs(&names) {
        let _ = std::fs::remove_file(dir.join(name));
    }
}

fn preload_failed(cfg: &Config, error: String) -> String {
    let free = prereqs::free_space_mb(&cfg.cache_dir());
    match free {
        Some(mb) if mb < PRELOAD_ROOM_MB => {
            let drive = cfg.cache_dir().components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
            format!(
                "Your {drive} drive is almost full ({mb} MB free). Leila needs about 2 GB free there to save its shaders. Free up some space, then press Play again."
            )
        }
        _ => error,
    }
}

const STREAM_SEGMENT_BYTES: usize = 1024 * 1024;
const PROGRESS_LINE_BYTES: usize = 16 * 1024;

fn process_sample(child: &Child) -> Value {
    use windows::Win32::Foundation::{FILETIME, HANDLE};
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::{GetProcessIoCounters, GetProcessTimes, IO_COUNTERS};
    let handle = HANDLE(child.as_raw_handle());
    let ticks = |time: FILETIME| ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64;
    let (mut creation, mut exit, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    let cpu = match unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) } {
        Ok(()) => json!({"kernel100ns": ticks(kernel), "user100ns": ticks(user), "creationFiletime100ns": ticks(creation).to_string(), "error": null}),
        Err(error) => json!({"kernel100ns": null, "user100ns": null, "creationFiletime100ns": null, "error": error.to_string()}),
    };
    let mut memory = PROCESS_MEMORY_COUNTERS_EX { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
    let memory = match unsafe { GetProcessMemoryInfo(handle, &mut memory as *mut _ as *mut PROCESS_MEMORY_COUNTERS, std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32) } {
        Ok(()) => json!({"workingSetBytes": memory.WorkingSetSize, "privateCommitBytes": memory.PrivateUsage, "pageFaultCount": memory.PageFaultCount, "error": null}),
        Err(error) => json!({"workingSetBytes": null, "privateCommitBytes": null, "pageFaultCount": null, "error": error.to_string()}),
    };
    let mut counters = IO_COUNTERS::default();
    let io = match unsafe { GetProcessIoCounters(handle, &mut counters) } {
        Ok(()) => json!({"readBytes": counters.ReadTransferCount, "writeBytes": counters.WriteTransferCount, "otherBytes": counters.OtherTransferCount, "readOperations": counters.ReadOperationCount, "writeOperations": counters.WriteOperationCount, "error": null}),
        Err(error) => json!({"readBytes": null, "writeBytes": null, "otherBytes": null, "readOperations": null, "writeOperations": null, "error": error.to_string()}),
    };
    json!({"pid": child.id(), "cpu": cpu, "memory": memory, "io": io})
}

struct ProcessCapture {
    log: Option<RotatingLog>,
    last_sample: Instant,
    sequence: u64,
    started: Instant,
    error: Option<String>,
}

impl ProcessCapture {
    fn new(app: &AppHandle, shared: &Shared, capture: Option<&diagnostics::DiagnosticsSession>) -> Self {
        let log = capture.and_then(|capture| match RotatingLog::new(capture.directory(), "process", None, 128 * 1024) {
            Ok(log) => Some(log),
            Err(error) => { capture_error(app, shared, error); None }
        });
        Self { log, last_sample: Instant::now(), sequence: 0, started: Instant::now(), error: None }
    }

    fn sample(&mut self, app: &AppHandle, shared: &Shared, capture: Option<&diagnostics::DiagnosticsSession>, stage: &str) {
        let Some(capture) = capture else { return };
        if self.last_sample.elapsed() < Duration::from_secs(2) { return; }
        self.last_sample = Instant::now();
        self.sequence += 1;
        // Observe our owned handle independently of the render/present callback.
        // These cumulative OS counters do not pretend to measure GPU utilization.
        let process = shared.child.lock().unwrap().as_ref().map(process_sample);
        let sample = json!({
            "schema": 1, "sequence": self.sequence, "stage": stage,
            "unixMs": SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis(),
            "elapsedMs": self.started.elapsed().as_millis(), "process": process,
        });
        if self.error.is_none() {
            if let Some(log) = self.log.as_mut() {
                let result = serde_json::to_vec(&sample).map_err(|e| e.to_string()).and_then(|mut line| {
                    line.push(b'\n');
                    log.write_record(&line).map_err(|e| e.to_string())
                });
                if let Err(error) = result {
                    capture_error(app, shared, format!("process capture: {error}"));
                    self.error = Some(error);
                }
            }
        }
        if let Err(error) = capture.heartbeat() { capture_error(app, shared, error); }
    }

    fn finish(mut self, app: &AppHandle, shared: &Shared) {
        if let Some(log) = self.log.as_mut() {
            if let Err(error) = log.flush().and_then(|_| log.summary(true, self.error.as_deref())) {
                capture_error(app, shared, error.to_string());
            }
        }
    }
}

trait PipeReader: Read + AsRawHandle + Send {}
impl<T: Read + AsRawHandle + Send> PipeReader for T {}
type ProgressLine = Box<dyn FnMut(&str) + Send>;

struct PipeSink {
    input: Option<mpsc::SyncSender<Box<dyn PipeReader>>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<Result<(), String>>>,
}

impl PipeSink {
    fn new(directory: &Path, prefix: &str, attempt: Option<u32>, mut line: Option<ProgressLine>, writers: Arc<AtomicUsize>, active: Arc<Mutex<BTreeSet<PathBuf>>>) -> Result<Self, String> {
        let stream = directory.join(prefix);
        if !active.lock().unwrap_or_else(|e| e.into_inner()).insert(stream.clone()) {
            return Err(format!("Previous {prefix} capture is still draining; this output stream is skipped so its files remain intact."));
        }
        let mut log = match RotatingLog::new(directory, prefix, attempt, STREAM_SEGMENT_BYTES) {
            Ok(log) => log,
            Err(error) => { active.lock().unwrap_or_else(|e| e.into_inner()).remove(&stream); return Err(error); }
        };
        let (input, received) = mpsc::sync_channel::<Box<dyn PipeReader>>(1);
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        // Start both consumers before spawning the engine: reader creation failure
        // falls back to a null stream, never an undrained child pipe.
        writers.fetch_add(1, Ordering::AcqRel);
        let worker_count = writers.clone();
        let worker_streams = active.clone();
        let worker_stream = stream.clone();
        let thread = std::thread::Builder::new().name(format!("diagnostics-{prefix}")).spawn(move || {
            struct WriterGuard(Arc<AtomicUsize>, Arc<Mutex<BTreeSet<PathBuf>>>, PathBuf);
            impl Drop for WriterGuard {
                fn drop(&mut self) {
                    self.1.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.2);
                    self.0.fetch_sub(1, Ordering::AcqRel);
                }
            }
            let _guard = WriterGuard(worker_count, worker_streams, worker_stream);
            let Ok(mut pipe) = received.recv() else { return Ok(()) };
            let mut buffer = [0u8; 8192];
            let mut pending = Vec::with_capacity(PROGRESS_LINE_BYTES);
            let mut oversized = false;
            let mut error = None;
            let mut final_bytes = 0usize;
            loop {
                let mut available = 0u32;
                let peek = unsafe {
                    windows::Win32::System::Pipes::PeekNamedPipe(
                        windows::Win32::Foundation::HANDLE(pipe.as_raw_handle()),
                        None, 0, None, Some(&mut available), None,
                    )
                };
                if let Err(e) = peek {
                    if e.code() != windows::core::HRESULT::from_win32(windows::Win32::Foundation::ERROR_BROKEN_PIPE.0) {
                        error.get_or_insert_with(|| format!("could not read engine output: {e}"));
                    }
                    break;
                }
                if available == 0 {
                    if stopping.load(Ordering::Acquire) { break; }
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                }
                let count = (available as usize).min(buffer.len());
                match pipe.read(&mut buffer[..count]) {
                    Ok(0) => break,
                    Ok(n) => {
                        if error.is_none() {
                            if let Err(e) = log.write(&buffer[..n]) {
                                // Continue draining even if the disk is full, so
                                // a diagnostics failure cannot stall the engine.
                                error = Some(format!("could not save engine output: {e}"));
                            }
                        }
                        if let Some(callback) = line.as_mut() {
                            for &byte in &buffer[..n] {
                                if byte == b'\n' {
                                    if !oversized { callback(String::from_utf8_lossy(&pending).trim()); }
                                    pending.clear();
                                    oversized = false;
                                } else if !oversized {
                                    if pending.len() < PROGRESS_LINE_BYTES { pending.push(byte); }
                                    else { pending.clear(); oversized = true; }
                                }
                            }
                        }
                        if stopping.load(Ordering::Acquire) {
                            final_bytes += n;
                            if final_bytes >= 256 * 1024 {
                                error.get_or_insert_with(|| "engine output remained open after exit; final drain capped at 256 KiB".into());
                                break;
                            }
                        }
                    }
                    Err(e) => { error.get_or_insert_with(|| format!("could not read engine output: {e}")); break; }
                }
            }
            if !oversized && !pending.is_empty() {
                if let Some(callback) = line.as_mut() { callback(String::from_utf8_lossy(&pending).trim()); }
            }
            if let Err(e) = log.flush() { error.get_or_insert_with(|| format!("could not flush engine output: {e}")); }
            if let Err(e) = log.summary(true, error.as_deref()) { error.get_or_insert_with(|| format!("could not save stream summary: {e}")); }
            error.map_or(Ok(()), Err)
        }).map_err(|e| {
            writers.fetch_sub(1, Ordering::AcqRel);
            active.lock().unwrap_or_else(|e| e.into_inner()).remove(&stream);
            format!("could not start diagnostics reader: {e}")
        })?;
        Ok(Self { input: Some(input), stop, thread: Some(thread) })
    }

    fn attach(&mut self, pipe: Option<impl PipeReader + 'static>) -> Result<(), String> {
        if let Some(pipe) = pipe {
            self.input.take().ok_or("diagnostics pipe already attached")?.send(Box::new(pipe)).map_err(|_| "diagnostics reader stopped before attachment".to_string())
        } else {
            self.input.take();
            Err("engine did not provide its diagnostics pipe".into())
        }
    }

    fn stop(&mut self) {
        self.input.take();
        self.stop.store(true, Ordering::Release);
    }

    fn finish(mut self) -> Result<(), String> {
        self.stop();
        let Some(thread) = self.thread.take() else { return Ok(()) };
        let deadline = Instant::now() + Duration::from_secs(3);
        while !thread.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        if !thread.is_finished() { return Err("diagnostics writer is still flushing; session preserved for recovery".into()); }
        thread.join().map_err(|_| "diagnostics reader stopped unexpectedly".to_string())?
    }
}

impl Drop for PipeSink { fn drop(&mut self) { self.stop(); } }

struct OutputCapture {
    stdout: Option<PipeSink>,
    stderr: Option<PipeSink>,
    directory: PathBuf,
}

impl OutputCapture {
    fn evidence(app: &AppHandle, shared: &Shared, directory: &Path, stage: &str) -> Self {
        let create = |stream: &str| {
            let prefix = format!("{stage}-{stream}");
            match PipeSink::new(directory, &prefix, None, None, shared.capture_writers.clone(), shared.active_streams.clone()) {
                Ok(sink) => Some(sink),
                Err(error) => { capture_error(app, shared, error); None }
            }
        };
        Self { stdout: create("stdout"), stderr: create("stderr"), directory: directory.to_path_buf() }
    }

    fn new(app: &AppHandle, shared: &Shared, cfg: &Config, capture: Option<&diagnostics::DiagnosticsSession>, attempt: Option<u32>, line: Option<ProgressLine>) -> Self {
        let preload = attempt.is_some();
        let directory = capture.map(|c| c.directory().to_path_buf()).unwrap_or_else(|| cfg.logs_dir());
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
        let (out, err) = if capture.is_some() {
            if preload { ("preload-stdout".into(), "preload-stderr".into()) } else { ("stdout".into(), "stderr".into()) }
        } else {
            (format!("{}-{stamp}", if preload { "preload" } else { "game" }), format!("{}-{stamp}", if preload { "preloaderr" } else { "gameerr" }))
        };
        let create = |prefix: &str, callback| match PipeSink::new(&directory, prefix, attempt, callback, shared.capture_writers.clone(), shared.active_streams.clone()) {
            Ok(sink) => Some(sink),
            Err(error) => { capture_error(app, shared, error); None }
        };
        Self { stdout: create(&out, line), stderr: create(&err, None), directory }
    }

    fn configure(&self, command: &mut Command) {
        command.stdout(if self.stdout.is_some() { Stdio::piped() } else { Stdio::null() });
        command.stderr(if self.stderr.is_some() { Stdio::piped() } else { Stdio::null() });
    }

    fn attach(&mut self, child: &mut Child, app: &AppHandle, shared: &Shared) {
        if let Some(sink) = self.stdout.as_mut() {
            if let Err(error) = sink.attach(child.stdout.take()) { capture_error(app, shared, error); }
        }
        if let Some(sink) = self.stderr.as_mut() {
            if let Err(error) = sink.attach(child.stderr.take()) { capture_error(app, shared, error); }
        }
    }

    fn finish(mut self, app: &AppHandle, shared: &Shared) {
        // Signal both readers before waiting for either of them.
        for sink in [&mut self.stdout, &mut self.stderr].into_iter().flatten() { sink.stop(); }
        for sink in [self.stdout.take(), self.stderr.take()].into_iter().flatten() {
            if let Err(error) = sink.finish() { capture_error(app, shared, error); }
        }
    }
}

fn preload(app: &AppHandle, shared: &Shared, cfg: &Config, specs: &system::Specs, game_dir: &Path, capture: Option<&diagnostics::DiagnosticsSession>, process: &mut ProcessCapture, attempt: u32) -> Result<bool, String> {
    if shared.stop_requested.load(Ordering::Acquire) { return Err(STOPPED.into()); }
    let exe = engine::exe(&cfg.install_dir);
    let mut cmd = command(cfg, specs, &exe);
    cmd.arg("preload").arg(game_dir).env("NO_COLOR", "1").stdin(Stdio::null());
    let starter = engine::dir(&cfg.install_dir).join("starter-pipelines.bin");
    let use_starter = cfg.options.starter_pipelines == Some(true) && starter.is_file();
    if use_starter {
        cmd.env("LEILA_STARTER", &starter);
    }
    let shaders = Regex::new(r"^(\d+) shaders in the cache").unwrap();
    let to_make = Regex::new(r"; (\d+) to make, \d+ processes").unwrap();
    let made = Regex::new(r"^(\d+) of (\d+), \d+ s$").unwrap();
    let library_total = Regex::new(r"^into the pipeline library: (\d+) pipelines").unwrap();
    let library = Regex::new(r"^(\d+) of (\d+) in the library").unwrap();
    let mut pipelines_total = 0u64;
    if use_starter {
        emit_progress(app, "preload", "Adding starter pipelines", "Finding their shaders in your game files".into(), 0, 0);
    } else {
        emit_progress(app, "preload", "Translating shaders", "Starting".into(), 0, 0);
    }
    let progress_app = app.clone();
    let on_line: ProgressLine = Box::new(move |line| {
        let app = &progress_app;
        if line.starts_with("starter pipelines:") {
            emit_progress(app, "preload", "Translating shaders", "Starting".into(), 0, 0);
        } else if let Some(c) = shaders.captures(line) {
            let n: u64 = c[1].parse().unwrap_or(0);
            emit_progress(app, "preload", "Translating shaders", format!("{n} shaders translated so far (about 25,800 in all)"), n, 0);
        } else if let Some(c) = to_make.captures(line) {
            pipelines_total = c[1].parse().unwrap_or(0);
            emit_progress(app, "preload", "Building pipelines", format!("0 of {pipelines_total}"), 0, pipelines_total);
        } else if let Some(c) = made.captures(line) {
            let (n, t): (u64, u64) = (c[1].parse().unwrap_or(0), c[2].parse().unwrap_or(pipelines_total));
            emit_progress(app, "preload", "Building pipelines", format!("{n} of {t}"), n, t);
        } else if let Some(c) = library_total.captures(line) {
            let t: u64 = c[1].parse().unwrap_or(0);
            emit_progress(app, "preload", "Storing loading pipelines", format!("0 of {t}"), 0, t);
        } else if let Some(c) = library.captures(line) {
            let (n, t): (u64, u64) = (c[1].parse().unwrap_or(0), c[2].parse().unwrap_or(0));
            emit_progress(app, "preload", "Storing loading pipelines", format!("{n} of {t}"), n, t);
        }
    });
    let mut output = OutputCapture::new(app, shared, cfg, capture, Some(attempt), Some(on_line));
    output.configure(&mut cmd);
    checkpoint(app, shared, capture, "preload_start", json!({"starter": use_starter, "attempt": attempt, "logPolicy": "latest attempt only; four 1 MiB segments per stream"}));
    let mut slot = shared.child.lock().unwrap();
    if shared.stop_requested.load(Ordering::Acquire) {
        drop(slot);
        output.finish(app, shared);
        return Err(STOPPED.into());
    }
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(error) => {
            drop(slot);
            output.finish(app, shared);
            return Err(format!("could not start the engine: {error}"));
        }
    };
    if let Some(capture) = capture {
        if let Err(error) = capture.set_pid(child.id()) { capture_error(app, shared, error); }
    }
    output.attach(&mut child, app, shared);
    *slot = Some(child);
    drop(slot);
    // stdout can close before the process exits. Keep the child registered so
    // Stop can terminate it, and do not turn a failed status query into a retry.
    let mut query_warned = false;
    let result = loop {
        process.sample(app, shared, capture, "preload");
        let poll = runtime_control::poll_child(&mut shared.child.lock().unwrap(), Child::try_wait);
        match poll {
            runtime_control::ChildPoll::Exited(status) if status.success() => break Ok(use_starter),
            runtime_control::ChildPoll::Exited(status) => break Err(format!("the shader preload stopped ({status})")),
            runtime_control::ChildPoll::Absent => break Err(STOPPED.into()),
            runtime_control::ChildPoll::Failed(error) => {
                if !query_warned {
                    let message = format!("could not read shader preload status: {error}; still monitoring the owned process. Stop remains available.");
                    checkpoint(app, shared, capture, "process_query_error", json!({"stage": "preload", "error": message}));
                    emit_status(app, "preparing", message);
                    query_warned = true;
                }
            }
            runtime_control::ChildPoll::Running => {}
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    };
    output.finish(app, shared);
    checkpoint(app, shared, capture, "preload_exit", json!({"success": result.is_ok(), "error": result.as_ref().err()}));
    result
}

struct Hidden<'a>(&'a AppHandle);

impl<'a> Hidden<'a> {
    fn new(app: &'a AppHandle) -> Self {
        if let Some(w) = app.get_webview_window("main") {
            // Keep the taskbar route to Stop reachable even when the engine is
            // alive but hung. The launcher already suspends its backdrop while playing.
            let _ = w.minimize();
        }
        Hidden(app)
    }
}

impl Drop for Hidden<'_> {
    fn drop(&mut self) {
        if let Some(w) = self.0.get_webview_window("main") {
            let _ = w.show();
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
    }
}

const OURS: [&str; 7] = ["LEILA_MENU_CONSOLE", "LEILA_MENU_DLSS", "LEILA_MENU_FG_TYPE", "LEILA_MENU_FPS", "LEILA_MENU_FRAMEGEN", "LEILA_MENU_RES", "LEILA_MENU_RT"];

fn without_ours(text: &str) -> String {
    text.split_inclusive('\n')
        .filter(|line| {
            let name = line.split('=').next().unwrap_or("").trim();
            !OURS.iter().any(|o| name.eq_ignore_ascii_case(o))
        })
        .collect()
}

fn leave_ours_to_us(cfg: &Config) {
    let file = cfg.home_dir().join("leila-settings.txt");
    if let Ok(text) = std::fs::read_to_string(&file) {
        let kept = without_ours(&text);
        if kept != text {
            let _ = std::fs::write(&file, kept);
        }
    }
}

/// Packaging runs separately from child polling and never owns the game/Stop
/// locks. At most one worker is active, and it participates in the same writer
/// accounting that prevents unsafe finalization and recovery.
struct LiveSnapshots {
    started: Instant,
    schedule: diagnostics::LiveSnapshotSchedule,
    worker: Option<std::thread::JoinHandle<Result<PathBuf, String>>>,
    cancellation: Option<Arc<AtomicBool>>,
}

impl LiveSnapshots {
    fn new() -> Self {
        Self {
            started: Instant::now(), schedule: diagnostics::LiveSnapshotSchedule::new(),
            worker: None, cancellation: None,
        }
    }

    fn reap(&mut self, app: &AppHandle, shared: &Shared) {
        if !self.worker.as_ref().is_some_and(|worker| worker.is_finished()) { return; }
        let cancelled = self.cancellation.take().is_some_and(|flag| flag.load(Ordering::Acquire));
        let Some(worker) = self.worker.take() else { return; };
        match worker.join() {
            Ok(Ok(archive)) => {
                // Keep recording and the game status unchanged. The existing
                // Show diagnostics button remains available during gameplay.
                shared.diagnostics.lock().unwrap_or_else(|e| e.into_inner()).archive_path = Some(archive.to_string_lossy().into_owned());
                emit_diagnostics(app, shared);
            }
            Ok(Err(_)) if cancelled => {},
            Ok(Err(error)) => capture_error(app, shared, format!("Live report could not be saved; the last published report is still available: {error}")),
            Err(_) => capture_error(app, shared, "Live report worker stopped unexpectedly; capture continues and the last published report is preserved."),
        }
    }

    fn tick(&mut self, app: &AppHandle, shared: &Shared, capture: &diagnostics::DiagnosticsSession) {
        self.reap(app, shared);
        if !self.schedule.take_due(self.started.elapsed(), self.worker.is_some()) { return; }
        let request = match capture.snapshot() {
            Ok(request) => request,
            Err(error) => { capture_error(app, shared, error); return; }
        };
        let cancellation = request.cancellation();
        let writers = shared.capture_writers.clone();
        writers.fetch_add(1, Ordering::AcqRel);
        let worker_count = writers.clone();
        match std::thread::Builder::new().name("diagnostics-live-report".into()).spawn(move || {
            struct WriterGuard(Arc<AtomicUsize>);
            impl Drop for WriterGuard {
                fn drop(&mut self) { self.0.fetch_sub(1, Ordering::AcqRel); }
            }
            let _writer = WriterGuard(worker_count);
            request.publish()
        }) {
            Ok(worker) => { self.worker = Some(worker); self.cancellation = Some(cancellation); }
            Err(error) => {
                writers.fetch_sub(1, Ordering::AcqRel);
                capture_error(app, shared, format!("Could not start live report worker; capture continues: {error}"));
            }
        }
    }

    fn finish(mut self, app: &AppHandle, shared: &Shared) {
        if let Some(cancel) = &self.cancellation { cancel.store(true, Ordering::Release); }
        let deadline = Instant::now() + Duration::from_secs(3);
        while self.worker.as_ref().is_some_and(|worker| !worker.is_finished()) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        self.reap(app, shared);
        if self.worker.is_some() {
            // The guard remains counted until the detached worker exits. Normal
            // run finalization will preserve this session for safe recovery.
            capture_error(app, shared, "Live report writer is still stopping; the session is preserved until its writer exits.");
        }
    }
}

impl Drop for LiveSnapshots {
    fn drop(&mut self) {
        if let Some(cancel) = &self.cancellation { cancel.store(true, Ordering::Release); }
    }
}

fn play(app: &AppHandle, shared: &Shared, cfg: &Config, specs: &system::Specs, game_dir: &Path, capture: Option<&diagnostics::DiagnosticsSession>, process: &mut ProcessCapture) -> Result<(), String> {
    if shared.stop_requested.load(Ordering::Acquire) { return Err("Launch cancelled.".into()); }
    let exe = engine::exe(&cfg.install_dir);
    leave_ours_to_us(cfg);
    let mut cmd = command(cfg, specs, &exe);
    let mut args = play_args(cfg, specs, &game_dir.join(GAME_EXE));
    let mut effective_environment = environment(cfg, specs);
    effective_environment.push(("NO_COLOR".into(), "1".into()));
    let mut capture_controls = Vec::new();
    if let Some(capture) = capture {
        capture_controls.push(("LEILA_DIAGNOSTICS".into(), "1".into()));
        capture_controls.push(("LEILA_BENCH_CSV".into(), capture.frame_csv().to_string_lossy().into_owned()));
        // Release builds support breadcrumb-only DRED. This does not enable the
        // heavyweight D3D debug layer or alter the shader translator identity.
        capture_controls.push(("LEILA_D3D12_DRED".into(), "crumbs".into()));
        match evidence::prepare(capture.directory(), prereqs::free_space_mb(capture.directory())) {
            Ok(prepared) => {
                capture_controls.extend(prepared.environment);
                capture_metadata(app, shared, Some(capture), json!({"evidenceRequest": prepared.report}));
            }
            Err(error) => capture_error(app, shared, format!("Detailed evidence could not start: {error}")),
        }
    }
    // play::prepare intentionally scrubs ambient LEILA_* variables before
    // restoring settings and --set overrides. Session controls must use that
    // explicit control plane as well as the early process environment.
    let capture_controls = capture_transport::append(&mut args, &capture_controls)?;
    effective_environment.extend(capture_controls.iter().cloned());
    // Capture only explicit launcher-owned flags, never the inherited environment.
    cmd.args(&args).envs(effective_environment.iter().map(|(k, v)| (k, v))).stdin(Stdio::null());
    capture_metadata(app, shared, capture, json!({
        "engine": executable_identity(&exe), "engineVersion": engine::installed_version(&cfg.install_dir),
        "translator": engine::translator(), "buildManifest": build_manifest(cfg),
        "settings": cfg.options, "arguments": args, "environment": effective_environment,
        "diagnostics_transport": {
            "schema": 1,
            "requested": capture.is_some(),
            "transport": "process_environment_and_explicit_set",
            "controls": capture_controls,
            "activation": "unconfirmed",
            "note": "These are requested session controls. Engine output and capture artifacts, not the request metadata, establish which collectors started.",
        },
        "hardware": specs, "displayDrivers": system::driver_metadata(),
        "installed_files": [
            executable_identity(&engine::fsr_dir(&cfg.install_dir).join("amd_fidelityfx_loader_dx12.dll")),
            executable_identity(&engine::fsr_dir(&cfg.install_dir).join("amd_fidelityfx_framegeneration_dx12.dll")),
            executable_identity(&engine::fsr_dir(&cfg.install_dir).join("amd_fidelityfx_upscaler_dx12.dll")),
        ],
        "installed_files_note": "Files present before launch; actual loaded FidelityFX provider must be identified from runtime logs.",
    }));
    checkpoint(app, shared, capture, "game_launch", json!({"capture": capture.is_some()}));
    let mut output = OutputCapture::new(app, shared, cfg, capture, None, None);
    let log_path = output.directory.clone();
    output.configure(&mut cmd);
    let mut slot = shared.child.lock().unwrap();
    if shared.stop_requested.load(Ordering::Acquire) {
        drop(slot);
        output.finish(app, shared);
        return Err("Launch cancelled.".into());
    }
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(error) => {
            drop(slot);
            output.finish(app, shared);
            checkpoint(app, shared, capture, "spawn_error", json!({"error": error.to_string()}));
            return Err(format!("could not start the game: {error}"));
        }
    };
    if let Some(capture) = capture {
        if let Err(error) = capture.set_pid(child.id()) { capture_error(app, shared, error); }
    }
    output.attach(&mut child, app, shared);
    *slot = Some(child);
    drop(slot);
    let mut hidden = Some(Hidden::new(app));
    let mut query_warned = false;
    let mut live_snapshots = capture.map(|_| LiveSnapshots::new());
    emit_status(app, "running", "Playing");
    let status = loop {
        std::thread::sleep(std::time::Duration::from_millis(500));
        process.sample(app, shared, capture, "game");
        if let (Some(snapshots), Some(capture)) = (live_snapshots.as_mut(), capture) {
            snapshots.tick(app, shared, capture);
        }
        let poll = runtime_control::poll_child(&mut shared.child.lock().unwrap(), Child::try_wait);
        match poll {
            runtime_control::ChildPoll::Exited(status) => break Some(status),
            runtime_control::ChildPoll::Failed(error) => {
                if !query_warned {
                    let message = format!("could not read the game process status: {error}. Still monitoring; use Stop to close it. Log: {}", log_path.display());
                    checkpoint(app, shared, capture, "process_query_error", json!({"stage": "game", "error": message}));
                    // Make Stop reachable while preserving the live child and busy
                    // state. A failed query must never allow a second engine launch.
                    drop(hidden.take());
                    emit_status(app, "running", message);
                    query_warned = true;
                }
            }
            runtime_control::ChildPoll::Running => {}
            runtime_control::ChildPoll::Absent => break None,
        }
    };
    // Do not bundle streams while a runtime descendant may still be writing them.
    // A process enumeration error is uncertainty, not evidence of a completed run.
    let mut descendants_warned = false;
    loop {
        process.sample(app, shared, capture, "waiting_for_runtime_exit");
        if let (Some(snapshots), Some(capture)) = (live_snapshots.as_mut(), capture) {
            snapshots.tick(app, shared, capture);
        }
        match installed_runtime_running(cfg) {
            Ok(false) => break,
            Ok(true) => {},
            Err(error) => {
                if !descendants_warned {
                    drop(hidden.take());
                    emit_status(app, "running", format!("Could not confirm the engine finished: {error}. Stop remains available."));
                    checkpoint(app, shared, capture, "process_query_error", json!({"stage": "descendants", "error": error}));
                    descendants_warned = true;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if let Some(snapshots) = live_snapshots.take() { snapshots.finish(app, shared); }
    output.finish(app, shared);
    let exit = json!({
        "exitCode": status.as_ref().and_then(|s| s.code()),
        "success": status.as_ref().map(|s| s.success()),
        "stopped": shared.stop_requested.load(Ordering::Acquire),
    });
    capture_metadata(app, shared, capture, json!({"gameExit": exit}));
    checkpoint(app, shared, capture, "game_exit", exit);
    if let Some(status) = status.filter(|status| !status.success()) {
        let code = status.code().map(|code| format!("0x{:08X}", code as u32)).unwrap_or_else(|| status.to_string());
        let message = format!("The game stopped unexpectedly ({code}). Log: {}", log_path.display());
        return Err(message);
    }
    Ok(())
}

pub fn run(app: AppHandle, shared: Arc<Shared>, start_game: bool) {
    {
        let mut busy = shared.busy.lock().unwrap();
        if *busy {
            return;
        }
        *busy = true;
        shared.stop_requested.store(false, Ordering::Release);
    }
    let started = SystemTime::now();
    let cfg = Config::load();
    let capture = if start_game {
        let _gate = shared.diagnostics_gate.lock().unwrap_or_else(|e| e.into_inner());
        let launcher = std::env::current_exe().map(|path| executable_identity(&path)).unwrap_or_else(|e| json!({"error": e.to_string()}));
        let metadata = json!({
            "launcherVersion": crate::update::current(), "launcher": launcher,
            "requestedSettings": cfg.options, "captureVersion": 1,
            "automatic": true, "networkUpload": false,
            "periodicReportIntervalSeconds":diagnostics::LIVE_SNAPSHOT_INTERVAL_SECONDS,
            "periodicReportPolicy":"Background live ZIPs during gameplay; latest two per session plus a separate final report. No automatic upload.",
        });
        match diagnostics::DiagnosticsSession::start(&diagnostics_root(&cfg), metadata, redactions(&cfg)) {
            Ok(capture) => {
                let mut view = shared.diagnostics.lock().unwrap_or_else(|e| e.into_inner());
                view.recording = true;
                view.finalizing = false;
                view.error = None;
                drop(view);
                emit_diagnostics(&app, &shared);
                Some(capture)
            }
            Err(error) => { capture_error(&app, &shared, error); None }
        }
    } else { None };
    let mut process = ProcessCapture::new(&app, &shared, capture.as_ref());
    let result = steps(&app, &shared, start_game, capture.as_ref(), &mut process);
    process.finish(&app, &shared);
    if let Some(capture) = capture {
        let mut view = shared.diagnostics.lock().unwrap_or_else(|e| e.into_inner());
        view.recording = false;
        view.finalizing = true;
        drop(view);
        emit_diagnostics(&app, &shared);
        copy_current_crash_log(&app, &shared, &capture, &cfg, started);
        if shared.capture_writers.load(Ordering::Acquire) == 0 && shared.child.lock().unwrap().is_none() {
            finish_evidence(&app, &shared, &cfg, &capture);
        }
        let capture_issue = shared.diagnostics.lock().unwrap_or_else(|e| e.into_inner()).error.clone();
        let outcome = json!({
            "success": result.is_ok(), "error": result.as_ref().err(),
            "stopped": shared.stop_requested.load(Ordering::Acquire), "captureError": capture_issue,
        });
        if shared.capture_writers.load(Ordering::Acquire) == 0 && shared.child.lock().unwrap().is_none() {
            match capture.finish(outcome) {
                Ok(archive) => shared.diagnostics.lock().unwrap_or_else(|e| e.into_inner()).archive_path = Some(archive.to_string_lossy().into_owned()),
                Err(error) => capture_error(&app, &shared, error),
            }
        } else {
            let _ = capture.checkpoint("recovery_pending", outcome);
            shared.diagnostics.lock().unwrap_or_else(|e| e.into_inner()).recovery_pending = true;
            capture_error(&app, &shared, "Diagnostics are still being written; the session will be recovered on the next launcher start.");
        }
        shared.diagnostics.lock().unwrap_or_else(|e| e.into_inner()).finalizing = false;
        emit_diagnostics(&app, &shared);
    }
    *shared.busy.lock().unwrap() = false;
    match result {
        Ok(()) => emit_status(&app, "idle", if start_game { "Ready" } else { "Shaders ready" }),
        Err(e) => emit_status(&app, "error", e),
    }
}

fn finish_evidence(app: &AppHandle, shared: &Shared, cfg: &Config, capture: &diagnostics::DiagnosticsSession) {
    let root = capture.directory().join("evidence");
    if !root.is_dir() { return; }
    let mut report = evidence::load(&root);
    // A Stop that ended gameplay must still produce its decoded evidence. Only
    // a new Cancel after this phase begins cancels the separate helper jobs.
    let stop_generation = shared.stop_generation.load(Ordering::Acquire);
    let helper = engine::analysis_exe(&cfg.install_dir);
    report["analysis_helper"] = executable_identity(&helper);
    report["shader_index_present"] = json!(evidence::plain_file(&root.join("shaders/index.json")));
    let captures = match evidence::captures(&root) {
        Ok(captures) => captures,
        Err(error) => {
            report["state"] = json!("capture_inventory_failed");
            report["error"] = json!(error);
            if let Err(error) = evidence::save(&root, &report) { capture_error(app, shared, error); }
            return;
        }
    };
    let mut results = Vec::new();
    let helper_available = evidence::plain_file(&helper);
    for folder in &captures {
        let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut jobs = Vec::new();
        for job in [evidence::Job::Export, evidence::Job::Replay] {
            if !helper_available {
                jobs.push(json!({"job":job.label(),"state":"helper_missing"}));
                continue;
            }
            if shared.stop_generation.load(Ordering::Acquire) != stop_generation {
                jobs.push(json!({"job":job.label(),"state":"cancelled","note":"Captured files remain in the report; post-run analysis was not executed."}));
                continue;
            }
            emit_progress(app, "evidence", "Preparing evidence", job.label().into(), 0, 0);
            emit_status(app, "preparing", "Preparing this session's evidence. Cancel remains available.");
            let outcome = evidence_job(app, shared, cfg, capture, &helper, folder, job, stop_generation);
            let continue_jobs = outcome["state"].as_str() == Some("completed");
            jobs.push(outcome);
            if !continue_jobs {
                // Do not attempt a GPU replay after an export/parser failure or
                // while the prior helper's exit is uncertain.
                break;
            }
        }
        results.push(json!({"capture":name,"jobs":jobs}));
    }
    report["captures"] = json!(results);
    report["state"] = json!(if captures.is_empty() { "no_completed_frame_manifest" } else { "collection_finished" });
    report["note"] = json!("This archive includes actual captured payloads and decoded evidence when available. See each capture's coverage.json and analysis.json; file presence, successful metadata export, or collection_finished does not establish replay completeness, correct rendering, or a performance improvement.");
    if let Err(error) = evidence::save(&root, &report) { capture_error(app, shared, error); }
}

fn evidence_job(app: &AppHandle, shared: &Shared, cfg: &Config, capture: &diagnostics::DiagnosticsSession, helper: &Path, folder: &Path, job: evidence::Job, stop_generation: u64) -> Value {
    let root = capture.directory().join("evidence");
    let mut output = OutputCapture::evidence(app, shared, &root, job.label());
    let mut cmd = command(cfg, crate::specs(), helper);
    cmd.args(job.arguments(folder)).stdin(Stdio::null());
    output.configure(&mut cmd);
    let started = Instant::now();
    // Match Stop's busy -> child lock order. A gameplay Stop must finish its
    // installed-process sweep before a new post-run helper can be registered.
    let launch_gate = shared.busy.lock().unwrap_or_else(|e| e.into_inner());
    let mut slot = shared.child.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() || shared.stop_generation.load(Ordering::Acquire) != stop_generation {
        drop(slot);
        drop(launch_gate);
        output.finish(app, shared);
        return json!({"job":job.label(),"state":"cancelled_or_process_active"});
    }
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(error) => {
            drop(slot);
            drop(launch_gate);
            output.finish(app, shared);
            return json!({"job":job.label(),"state":"spawn_failed","error":error.to_string()});
        }
    };
    let registration_error = capture.set_pid(child.id()).err();
    if let Some(error) = &registration_error { capture_error(app, shared, error.clone()); }
    output.attach(&mut child, app, shared);
    *slot = Some(child);
    drop(slot);
    drop(launch_gate);
    let mut kill_at = None;
    let mut timed_out = false;
    let mut query_error = None;
    let outcome = loop {
        let cancelled = shared.stop_generation.load(Ordering::Acquire) != stop_generation;
        if kill_at.is_none() && (registration_error.is_some() || cancelled || started.elapsed() >= job.timeout()) {
            timed_out = !cancelled && registration_error.is_none();
            kill_at = Some(Instant::now());
            let mut slot = shared.child.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(child) = slot.as_mut() {
                if let Err(error) = child.kill() { query_error = Some(error.to_string()); }
            }
        }
        match runtime_control::poll_child(&mut shared.child.lock().unwrap_or_else(|e| e.into_inner()), Child::try_wait) {
            runtime_control::ChildPoll::Exited(status) => {
                let expected = match job { evidence::Job::Export => "coverage.json", evidence::Job::Replay => "analysis.json" };
                let present = evidence::plain_file(&folder.join(expected));
                let state = if registration_error.is_some() { "process_registration_failed" }
                    else if timed_out { "timed_out" } else if cancelled { "cancelled" }
                    else if !status.success() { "failed_or_ineligible" }
                    else if !present { "missing_output" } else { "completed" };
                break json!({"job":job.label(),"state":state,"exit_code":status.code(),"output_present":present});
            }
            runtime_control::ChildPoll::Absent => break json!({"job":job.label(),"state":if timed_out {"timed_out"} else {"cancelled"}}),
            runtime_control::ChildPoll::Failed(error) => query_error = Some(error.to_string()),
            runtime_control::ChildPoll::Running => {},
        }
        if kill_at.is_some_and(|at| at.elapsed() >= Duration::from_secs(5)) {
            // Keep the owned process registered. Archive finalization/recovery
            // must not read files while an unconfirmed helper may still write.
            break json!({"job":job.label(),"state":"termination_unconfirmed","error":query_error});
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    output.finish(app, shared);
    let mut outcome = outcome;
    if let Some(error) = registration_error { outcome["process_registration_error"] = json!(error); }
    outcome["elapsed_ms"] = json!(started.elapsed().as_millis() as u64);
    checkpoint(app, shared, Some(capture), "evidence_job", outcome.clone());
    outcome
}

fn copy_current_crash_log(app: &AppHandle, shared: &Shared, capture: &diagnostics::DiagnosticsSession, cfg: &Config, since: SystemTime) {
    let root = cfg.data_dir();
    let newest = std::fs::read_dir(&root).ok().into_iter().flatten().take(64).filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.len() == 8 && name.bytes().all(|b| b.is_ascii_hexdigit())
                && entry.file_type().is_ok_and(|kind| kind.is_dir() && !kind.is_symlink())
        })
        .filter_map(|entry| {
            let relative = PathBuf::from(entry.file_name()).join("crashes.log");
            let modified = std::fs::metadata(root.join(&relative)).ok()?.modified().ok()?;
            (modified >= since).then_some((modified, relative))
        }).max_by_key(|(modified, _)| *modified);
    if let Some((_, relative)) = newest {
        if let Err(error) = capture.copy_crash_log(&root, &relative) { capture_error(app, shared, error); }
    } else {
        checkpoint(app, shared, Some(capture), "crash_log", json!({"available": false, "reason": "no new title crash log for this session"}));
    }
}

pub(crate) fn starter_mark(cfg: &Config, translator: &str) -> Option<String> {
    let metadata = std::fs::metadata(engine::dir(&cfg.install_dir).join("starter-pipelines.bin")).ok()?;
    (metadata.is_file() && metadata.len() > 0).then(|| format!("{translator}+{}", metadata.len()))
}

fn steps(app: &AppHandle, shared: &Shared, start_game: bool, capture: Option<&diagnostics::DiagnosticsSession>, process: &mut ProcessCapture) -> Result<(), String> {
    let mut cfg = Config::load();
    if shared.child.lock().unwrap().is_some() || installed_runtime_running(&cfg)? {
        return Err("The engine or evidence helper is still running. Stop it before starting another run.".into());
    }
    let game_dir = cfg.game_dir.clone().ok_or("Add your build first.")?;
    if !game_dir.join(GAME_EXE).is_file() {
        return Err(format!("{GAME_EXE} is no longer in the build folder."));
    }
    let specs = system::specs();
    let managed = system::personal_target(&specs);
    crate::fork_profile::manage_engine(&mut cfg.options, managed);
    capture_metadata(app, shared, capture, json!({
        "managedPerformancePolicy": if managed { Some(crate::fork_profile::MANAGED_POLICY) } else { None },
        "effectivePreparationSettings": cfg.options,
    }));
    emit_status(app, "preparing", "Getting ready");
    prune_logs(&cfg);

    emit_progress(app, "engine", "Unpacking the engine", String::new(), 0, 0);
    engine::unpack(&cfg.install_dir)?;

    let sl = streamline_dir(&cfg);
    if wants_dlss(&cfg, &specs) && !download::streamline_ready(&sl) {
        emit_progress(app, "download", "Downloading NVIDIA DLSS files", "Connecting".into(), 0, 0);
        let mut report = |got: u64, total: u64| {
            emit_progress(app, "download", "Downloading NVIDIA DLSS files", format!("{} of {}", mb(got), mb(total)), got, total);
        };
        if let Err(e) = download::streamline(&sl, &mut report) {
            emit_progress(app, "download", "DLSS files could not be downloaded", e, 0, 0);
        }
    }
    if wants_mfg_unlocker(&cfg, &specs) && download::streamline_ready(&sl) {
        let dir = mfg_unlocker_dir(&cfg);
        if download::mfg_unlocker_ready(&dir).is_none() {
            emit_progress(app, "download", "Downloading MFG Unlocker", "Connecting".into(), 0, 0);
            let mut report = |got: u64, total: u64| {
                emit_progress(app, "download", "Downloading MFG Unlocker", format!("{} of {}", mb(got), mb(total)), got, total);
            };
            if let Err(e) = download::mfg_unlocker(&dir, &mut report) {
                emit_progress(app, "download", "MFG Unlocker could not be downloaded: no DLSS frame generation this time", e, 0, 0);
            }
        }
    }

    let core = engine::dir(&cfg.install_dir).join("D3D12").join("D3D12Core.dll");
    if specs.os_build < 22000 && !core.is_file() {
        emit_progress(app, "download", "Downloading Microsoft's Direct3D 12 runtime (Windows 10)", "About 22 MB, once".into(), 0, 0);
        let exe = engine::exe(&cfg.install_dir);
        let status = command(&cfg, &specs, &exe)
            .arg("get-d3d12")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("could not start the engine: {e}"))?;
        if !status.success() || !core.is_file() {
            return Err("Windows 10 needs Microsoft's Direct3D 12 runtime beside the engine, and it could not be downloaded. Check the internet connection and try again.".into());
        }
    }

    emit_progress(app, "settings", "Applying your settings", String::new(), 0, 0);
    let applied = game_settings::apply(&cfg.data_dir(), &cfg.options);
    checkpoint(app, shared, capture, "game_settings_apply", match &applied {
        Ok(count) => json!({"phase":"before_launch", "matchedValues":count,
            "note":"Counts existing XML values updated; zero can mean the title has not created its settings file. This does not prove the game consumed every requested setting."}),
        Err(error) => json!({"phase":"before_launch", "error":error}),
    });
    applied.map_err(|error| format!("The game settings file could not be updated: {error}"))?;

    let translator = engine::translator().ok_or("Bundled engine translator identity is missing.")?;
    let driver = system::pipeline_driver_key(&specs);
    let starter = starter_mark(&cfg, &translator);
    let done = crate::fork_profile::preparation_ready(&cfg, Some(&translator), driver.as_deref(), starter.as_deref());
    checkpoint(app, shared, capture, "pipeline_preparation", json!({
        "readyReceipt": done, "driverIdentityKnown": driver.is_some(),
        "driverMatchesReceipt": driver.is_some() && cfg.preloaded_driver == driver,
        "translatorMatchesReceipt": cfg.preloaded.as_deref() == Some(translator.as_str()),
        "starterRequested": cfg.options.starter_pipelines == Some(true),
        "starterMatchesReceipt": starter.is_some() && cfg.starter_done == starter,
        "note": "Preparation receipt is advisory. The native driver still decides whether its pipeline library is compatible."
    }));
    if !done {
        emit_status(app, "preparing", "Preparing shaders and pipelines for the current graphics driver.");
        let mut attempt = 0;
        let outcome = runtime_control::preload_with_retries(
            PRELOAD_TRIES,
            start_game,
            || { attempt += 1; preload(app, shared, &cfg, &specs, &game_dir, capture, process, attempt) },
            |error| error != STOPPED && prereqs::free_space_mb(&cfg.cache_dir()).is_none_or(|mb| mb >= PRELOAD_ROOM_MB),
            |next, total, _| emit_status(app, "preparing", &format!("Preloading shaders, picking up where it stopped (try {next} of {total}).")),
        ).map_err(|error| preload_failed(&cfg, error))?;
        let reloaded = Config::load();
        if reloaded.install_dir != cfg.install_dir || reloaded.game_dir != cfg.game_dir {
            return Err("The engine or game folder changed during shader preparation. Start again using the new folder.".into());
        }
        cfg = reloaded;
        crate::fork_profile::manage_engine(&mut cfg.options, managed);
        match outcome {
            runtime_control::PreloadOutcome::Complete(starter_used) => {
                // The receipt describes the successful process, even if the UI
                // changed the starter option while that process was running.
                if starter_used {
                    cfg.starter_done = starter;
                }
                cfg.preloaded = Some(translator);
                // A driver change during preparation must not bless the new driver.
                cfg.preloaded_driver = if system::pipeline_driver_key(&specs) == driver { driver } else { None };
                cfg.save()?;
            }
            runtime_control::PreloadOutcome::Deferred(error) => {
                eprintln!("shader preload incomplete after {PRELOAD_TRIES} attempts: {error}");
                emit_status(app, "preparing", "Shader preparation is incomplete. Continuing with the saved cache; unfinished shaders will compile during play and be retried next launch.");
            }
        }
    }

    if !start_game {
        return Ok(());
    }
    emit_progress(app, "game", "Starting the game", String::new(), 0, 0);
    play(app, shared, &cfg, &specs, &game_dir, capture, process)?;
    match game_settings::apply(&cfg.data_dir(), &cfg.options) {
        Ok(count) => checkpoint(app, shared, capture, "game_settings_apply", json!({"phase":"after_exit", "matchedValues":count})),
        Err(error) => {
            checkpoint(app, shared, capture, "game_settings_apply", json!({"phase":"after_exit", "error":error}));
            capture_error(app, shared, format!("The game closed, but its settings file could not be updated: {error}"));
        }
    }
    Ok(())
}

pub fn stop(shared: &Shared) -> Result<(), String> {
    // Prevent a new run/folder change while terminating this installation.
    let _busy = shared.busy.lock().unwrap();
    shared.stop_generation.fetch_add(1, Ordering::AcqRel);
    shared.stop_requested.store(true, Ordering::Release);
    let terminate = |pid: u32| -> Result<(), String> {
        let status = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|error| format!("could not stop engine process {pid}: {error}"))?;
        if status.success() { Ok(()) } else { Err(format!("could not stop engine process {pid} ({status})")) }
    };
    {
        let mut slot = shared.child.lock().unwrap();
        if let Some(child) = slot.as_mut() {
            if child.try_wait().ok().flatten().is_none() {
                if let Err(error) = terminate(child.id()) {
                    // It may have exited between the query and taskkill. Otherwise
                    // keep its handle registered; failed Stop must not lose ownership.
                    if child.try_wait().ok().flatten().is_none() {
                        return Err(error);
                    }
                }
            }
            child.wait().map_err(|error| format!("could not confirm the stopped engine exited: {error}"))?;
            *slot = None;
        }
    }
    let cfg = Config::load();
    for pid in installed_runtime_processes(&cfg)? {
        terminate(pid)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_logs_of_each_kind_stay() {
        let mut names: Vec<String> = (1..=12).map(|i| format!("game-{}.log", 1000 + i)).collect();
        names.extend((1..=10).map(|i| format!("preload-{}.log", 2000 + i)));
        names.push("preload-2001.err.log".into());
        names.push("preload-2010.err.log".into());
        names.push("notes.txt".into());
        let old = old_logs(&names);
        assert_eq!(old.iter().filter(|n| n.starts_with("game-")).count(), 4);
        assert!(old.contains(&"game-1001.log".to_string()) && !old.contains(&"game-1012.log".to_string()));
        assert!(old.contains(&"preload-2001.log".to_string()) && old.contains(&"preload-2001.err.log".to_string()));
        assert!(!old.contains(&"preload-2010.err.log".to_string()));
        assert!(!old.iter().any(|n| n == "notes.txt"));
    }

    fn specs(card: &str) -> system::Specs {
        system::Specs {
            cpu: "test".into(),
            threads: 8,
            ram_mb: 16_000,
            gpu: Some(system::Gpu { name: card.into(), vram_mb: 8_000, vendor: "NVIDIA".into() }),
            os: "Windows 11".into(),
            os_build: 26_200,
        }
    }

    #[test]
    fn mfg_unlocker_is_wanted_for_dlss_frame_generation_on_rtx_30_only() {
        let mut cfg = Config::default();
        cfg.options.frame_gen = "dlss".into();
        assert!(!wants_mfg_unlocker(&cfg, &specs("NVIDIA GeForce RTX 2060 SUPER")));
        assert!(wants_mfg_unlocker(&cfg, &specs("NVIDIA GeForce RTX 3080")));
        assert!(!wants_mfg_unlocker(&cfg, &specs("NVIDIA GeForce RTX 4070")));
        cfg.options.frame_gen = "fsr".into();
        assert!(!wants_mfg_unlocker(&cfg, &specs("NVIDIA GeForce RTX 3080")));
        cfg.options.frame_gen = "dlss".into();
        cfg.options.dlss = "off".into();
        assert!(!wants_mfg_unlocker(&cfg, &specs("NVIDIA GeForce RTX 3080")));
    }

    #[test]
    fn without_the_mod_an_rtx_30_gets_no_dlss_frame_generation() {
        let mut cfg = Config::default();
        cfg.install_dir = std::env::temp_dir().join(format!("leila-test-{}", std::process::id()));
        cfg.options.frame_gen = "dlss".into();
        let args = play_args(&cfg, &specs("NVIDIA GeForce RTX 3080"), Path::new("game.exe"));
        assert!(!args.iter().any(|a| a.starts_with("LEILA_MFG_UNLOCKER")));
        assert!(!args.iter().any(|a| a == "--framegen"));
    }

    #[test]
    fn the_launcher_keeps_its_own_choices_out_of_the_engine_menu_file() {
        let text = "LEILA_MENU_DLSS=quality\r\nLEILA_MNK=1\r\nLEILA_MENU_RES=4k\r\nLEILA_MENU_RT=hardware\r\nLEILA_MENU_PRESET=low\r\n";
        assert_eq!(without_ours(text), "LEILA_MNK=1\r\nLEILA_MENU_PRESET=low\r\n");
    }

    #[test]
    fn ray_tracing_selection_is_explicit_and_agrees_with_menu_state() {
        let mut cfg = Config::default();
        let mut amd = specs("AMD Radeon RX 7900 XT");
        amd.gpu.as_mut().unwrap().vendor = "AMD".into();
        for (on, menu, builder) in [(false, "off", "0"), (true, "software", "1")] {
            cfg.options.ray_tracing = on;
            let values: std::collections::HashMap<_, _> = switches(&cfg, &amd).into_iter().collect();
            assert_eq!(values["LEILA_MENU_RT"], menu);
            assert_eq!(values["LEILA_BVH_BUILDER"], builder);
            assert_eq!(values["LEILA_HW_RT"], "0");
            assert_eq!(values["LEILA_RT_HARDWARE"], "0");
        }
    }

    #[test]
    fn slow_load_watchdog_choice_reaches_the_engine_explicitly() {
        let mut cfg = Config::default();
        for (off, value) in [(true, "0"), (false, "1")] {
            cfg.options.watchdog_off = off;
            let args = play_args(&cfg, &specs("NVIDIA GeForce RTX 4070"), Path::new("game.exe"));
            assert!(args.windows(2).any(|pair| pair[0] == "--set" && pair[1] == format!("LEILA_TITLE_WATCHDOG={value}")));
        }
    }


    #[test]
    fn personal_hardware_launch_enforces_managed_switches_even_for_legacy_saved_options() {
        let mut cfg = Config::default();
        cfg.options.texture_dirty_mips = true;
        cfg.options.fsr_async = true;
        cfg.options.fps_cap = 0;
        let mut amd = specs("AMD Radeon RX 7900 XT");
        amd.cpu = "AMD Ryzen 7 7800X3D 8-Core Processor".into();
        amd.ram_mb = 61088;
        amd.gpu.as_mut().unwrap().vendor = "AMD".into();
        amd.gpu.as_mut().unwrap().vram_mb = 20420;
        let args = play_args(&cfg, &amd, Path::new("game.exe"));
        assert!(args.windows(2).any(|w| w[0] == "--fps" && w[1] == "60"));
        let values: std::collections::HashMap<_, _> = switches(&cfg, &amd).into_iter().collect();
        assert_eq!(values["LEILA_READBACK_JOIN"], "1");
        for key in ["LEILA_TEXTURE_DIRTY_MIPS", "LEILA_TEXTURE_DIRTY_PARTS", "LEILA_TEXTURE_SOURCE_SPANS",
                    "LEILA_TEXTURE_LOCAL_MAPPING", "LEILA_TEXTURE_SELECTIVE_UPLOADS", "LEILA_TEXTURE_ROW_BANDS",
                    "LEILA_DSTORAGE_LIVE_STAGING", "LEILA_DSTORAGE_REPLAY", "LEILA_FSR_ASYNC"] {
            assert_eq!(values[key], "0", "{key}");
        }
    }

    #[test]
    fn a_card_without_dlss_gets_the_pc_fsr_upscaler_and_its_frame_generation() {
        let mut cfg = Config::default();
        cfg.install_dir = std::env::temp_dir().join(format!("leila-test-amd-{}", std::process::id()));
        let mut amd = specs("AMD Radeon RX 7800 XT");
        amd.gpu.as_mut().unwrap().vendor = "AMD".into();
        let args = play_args(&cfg, &amd, Path::new("game.exe"));
        let at = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
        assert_eq!(at("--fg-type").as_deref(), Some("fsr4"));
        assert_eq!(at("--dlss").as_deref(), Some("off"));
        assert_eq!(at("--framegen"), None);
        cfg.options.frame_gen = "fsr".into();
        let args = play_args(&cfg, &amd, Path::new("game.exe"));
        assert!(args.windows(2).any(|w| w[0] == "--framegen" && w[1] == "2"));
    }
}
