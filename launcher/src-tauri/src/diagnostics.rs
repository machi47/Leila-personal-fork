//! Local, bounded diagnostics capture. No network access and no arbitrary-file collection.
//!
//! A session contains launcher-owned logs and explicitly allowlisted engine evidence. A finished
//! archive is exposed only after ZIP finalization, fsync, size verification and atomic rename.
//! Public methods return errors so a diagnostics failure never has to terminate the game.

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use zip::write::SimpleFileOptions;

const KIB: usize = 1024;
const MIB: usize = 1024 * KIB;
pub const MAX_ARCHIVE_BYTES: u64 = 448 * MIB as u64;
const MAX_PAYLOAD_BYTES: usize = 440 * MIB;
// Log history remains deliberately bounded. The additional room is for complete shader and
// resource evidence, not hundreds of megabytes of repeated text or an in-memory ZIP.
const MAX_TEXT_PAYLOAD_BYTES: usize = 14 * MIB;
const MAX_MANIFEST_BYTES: usize = 4 * MIB;
// The producer admits 4,096 binary shader files. Leave room for its index, reports and
// sixteen bounded replay groups without dropping the index at the exact producer limit.
const MAX_EVIDENCE_ENTRIES: usize = 4096 + 256;
const MAX_ARCHIVE_ENTRIES: usize = MAX_EVIDENCE_ENTRIES + 128;
const EVIDENCE_STREAM_BYTES: usize = 128 * KIB;
const MAX_METADATA_BYTES: usize = 128 * KIB;
const MAX_SESSION_BYTES: usize = 256 * KIB;
const MAX_EVENT_BYTES: u64 = 256 * KIB as u64;
const MAX_COMPLETED: usize = 8;
const MAX_LIVE_SNAPSHOTS: usize = 2;
pub const LIVE_SNAPSHOT_INTERVAL_SECONDS: u64 = 15 * 60;
static UNIQUE: AtomicU64 = AtomicU64::new(0);

/// Missed intervals coalesce into one request; a slow writer never creates a
/// backlog or concurrent packaging jobs. Time is elapsed from actual game spawn.
pub struct LiveSnapshotSchedule {
    next_due: Duration,
}

impl LiveSnapshotSchedule {
    pub fn new() -> Self {
        Self { next_due: Duration::from_secs(LIVE_SNAPSHOT_INTERVAL_SECONDS) }
    }
    pub fn take_due(&mut self, elapsed: Duration, worker_active: bool) -> bool {
        if worker_active || elapsed < self.next_due { return false; }
        self.next_due = elapsed.saturating_add(Duration::from_secs(LIVE_SNAPSHOT_INTERVAL_SECONDS));
        true
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiagnosticsStatus {
    pub session_id: String,
    pub state: String,
    pub archive_path: Option<String>,
    pub error: Option<String>,
    pub last_heartbeat_unix_ms: u64,
    pub completeness: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ProcessIdentity {
    pid: u32,
    birth: Option<String>,
    executable_hash: Option<String>,
}

enum ProcessObservation {
    Running(ProcessIdentity),
    Gone,
    Unknown,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct SessionRecord {
    version: u32,
    session_id: String,
    created_unix_ms: u64,
    heartbeat_unix_ms: u64,
    stage: String,
    state: String,
    completeness: String,
    metadata: Value,
    last_checkpoint: Value,
    termination: Option<Value>,
    launcher: ProcessIdentity,
    children: Vec<ProcessIdentity>,
    dropped_events: u64,
    error: Option<String>,
    recovered: bool,
}

pub struct DiagnosticsSession {
    root: PathBuf,
    directory: PathBuf,
    record: Mutex<SessionRecord>,
    redactor: Redactor,
    finishing: AtomicBool,
    snapshot_sequence: AtomicU64,
    snapshot_closing: Arc<AtomicBool>,
    publication_gate: Arc<Mutex<()>>,
}

#[derive(Clone)]
struct SnapshotCancellation {
    requested: Arc<AtomicBool>,
    closing: Arc<AtomicBool>,
}

impl SnapshotCancellation {
    fn cancelled(&self) -> bool {
        self.requested.load(Ordering::Acquire) || self.closing.load(Ordering::Acquire)
    }
    fn check(&self) -> Result<(), String> {
        if self.cancelled() { Err("Live diagnostics snapshot cancelled".into()) } else { Ok(()) }
    }
}

#[derive(Clone)]
struct LiveArchive {
    sequence: u64,
    requested_unix_ms: u64,
    cancellation: SnapshotCancellation,
}

/// An immutable metadata checkpoint that may be packaged on a background thread.
/// It owns no game process, log drain, or mutable session record.
pub struct DiagnosticsSnapshot {
    root: PathBuf,
    directory: PathBuf,
    record: SessionRecord,
    redactor: Redactor,
    live: LiveArchive,
    publication_gate: Arc<Mutex<()>>,
}

impl DiagnosticsSnapshot {
    pub fn cancellation(&self) -> Arc<AtomicBool> { self.live.cancellation.requested.clone() }

    pub fn publish(self) -> Result<PathBuf, String> {
        let _publishing = self.publication_gate.lock().map_err(|_| "Diagnostics publication lock poisoned")?;
        self.live.cancellation.check()?;
        retain_live_snapshots(&self.root, &self.record.session_id, MAX_LIVE_SNAPSHOTS);
        retain_live_reports_globally(&self.root);
        let existing = live_archives(&self.root);
        if existing.iter().filter(|(id, _, _)| id == &self.record.session_id).count() > MAX_LIVE_SNAPSHOTS
            || existing.len() > MAX_COMPLETED * MAX_LIVE_SNAPSHOTS
        {
            return Err("Older live reports could not be retired; preserving them instead of growing snapshot storage".into());
        }
        let (archive, _) = build_archive_with_live(
            &self.root, &self.directory, &self.record, &self.redactor, Some(&self.live),
        )?;
        retain_live_snapshots(&self.root, &self.record.session_id, MAX_LIVE_SNAPSHOTS);
        retain_live_reports_globally(&self.root);
        Ok(archive)
    }
}

impl DiagnosticsSession {
    pub fn start(
        root: &Path,
        metadata: Value,
        redactions: Vec<(String, String)>,
    ) -> Result<Self, String> {
        fs::create_dir_all(root).map_err(err)?;
        let root = fs::canonicalize(root).map_err(err)?;
        if !root.is_dir() {
            return Err("Diagnostics root is not a directory".into());
        }
        let now = now_ms();
        let mut directory = None;
        for _ in 0..32 {
            let name = format!(
                "session-{now:016x}-{:08x}-{:08x}",
                std::process::id(),
                UNIQUE.fetch_add(1, Ordering::Relaxed)
            );
            let candidate = root.join(name);
            match fs::create_dir(&candidate) {
                Ok(()) => {
                    directory = Some(candidate);
                    break;
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(err(e)),
            }
        }
        let directory = directory.ok_or("Could not allocate a diagnostics session")?;
        let redactor = Redactor::new(&redactions);
        let metadata = bounded_value(redactor.value(metadata), MAX_METADATA_BYTES);
        let record = SessionRecord {
            version: 1,
            session_id: directory
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            created_unix_ms: now,
            heartbeat_unix_ms: now,
            stage: "starting".into(),
            state: "capturing".into(),
            completeness: "in_progress".into(),
            metadata,
            last_checkpoint: Value::Null,
            termination: None,
            launcher: process_identity(std::process::id()),
            children: Vec::new(),
            dropped_events: 0,
            error: None,
            recovered: false,
        };
        let session = Self {
            root,
            directory,
            record: Mutex::new(record),
            redactor,
            finishing: AtomicBool::new(false),
            snapshot_sequence: AtomicU64::new(0),
            snapshot_closing: Arc::new(AtomicBool::new(false)),
            publication_gate: Arc::new(Mutex::new(())),
        };
        session.checkpoint("starting", json!({}))?;
        Ok(session)
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// The engine treats this as a stem and writes frames-000.csv through frames-003.csv.
    pub fn frame_csv(&self) -> PathBuf {
        self.directory.join("frames.csv")
    }

    pub fn events_path(&self) -> PathBuf {
        self.directory.join("events.jsonl")
    }

    /// Takes only a brief metadata lock. Publishing this request never changes
    /// the live session state, its process identities, heartbeat, or termination.
    pub fn snapshot(&self) -> Result<DiagnosticsSnapshot, String> {
        let record = self.record.lock().map_err(|_| "Diagnostics lock poisoned")?;
        if record.state != "capturing" || self.snapshot_closing.load(Ordering::Acquire) {
            return Err("Diagnostics session is no longer available for live snapshots".into());
        }
        let sequence = self.snapshot_sequence.fetch_update(Ordering::AcqRel, Ordering::Acquire,
            |n| n.checked_add(1)).map_err(|_| "Diagnostics snapshot sequence exhausted")? + 1;
        Ok(DiagnosticsSnapshot {
            root: self.root.clone(), directory: self.directory.clone(), record: record.clone(),
            redactor: self.redactor.clone(), publication_gate: self.publication_gate.clone(),
            live: LiveArchive {
                sequence, requested_unix_ms: now_ms(),
                cancellation: SnapshotCancellation {
                    requested: Arc::new(AtomicBool::new(false)), closing: self.snapshot_closing.clone(),
                },
            },
        })
    }

    /// Persist full launch/build/hardware evidence independently of the smaller event record.
    /// Objects merge recursively; scalar/array values replace the corresponding previous value.
    pub fn merge_metadata(&self, update: Value) -> Result<(), String> {
        let mut record = self
            .record
            .lock()
            .map_err(|_| "Diagnostics lock poisoned")?;
        if record.state != "capturing" {
            return Err("Diagnostics session is no longer capturing".into());
        }
        merge_value(&mut record.metadata, self.redactor.value(update));
        record.metadata = bounded_value(std::mem::take(&mut record.metadata), MAX_METADATA_BYTES);
        record.heartbeat_unix_ms = now_ms();
        self.persist(&record)
    }

    /// A launcher liveness checkpoint, deliberately separate from the bounded lifecycle event log.
    /// Call freely from the process sampler; disk writes are coalesced to at most once per 10 seconds.
    pub fn heartbeat(&self) -> Result<(), String> {
        let mut record = self
            .record
            .lock()
            .map_err(|_| "Diagnostics lock poisoned")?;
        if record.state != "capturing" {
            return Err("Diagnostics session is no longer capturing".into());
        }
        let now = now_ms();
        if now.saturating_sub(record.heartbeat_unix_ms) < 10_000 {
            return Ok(());
        }
        record.heartbeat_unix_ms = now;
        self.persist(&record)
    }

    pub fn set_pid(&self, pid: u32) -> Result<(), String> {
        let identity = process_identity(pid);
        let mut record = self
            .record
            .lock()
            .map_err(|_| "Diagnostics lock poisoned")?;
        if record.state != "capturing" {
            return Err("Diagnostics session is no longer capturing".into());
        }
        if record.children.len() >= 32 {
            return Err("Diagnostics child identity limit reached".into());
        }
        record.children.push(identity);
        record.heartbeat_unix_ms = now_ms();
        self.persist(&record)
    }

    pub fn checkpoint(&self, stage: &str, detail: Value) -> Result<(), String> {
        let mut record = self
            .record
            .lock()
            .map_err(|_| "Diagnostics lock poisoned")?;
        if record.state != "capturing" {
            return Err("Diagnostics session is no longer capturing".into());
        }
        record.stage = clip(&self.redactor.text(stage), 128);
        record.heartbeat_unix_ms = now_ms();
        record.last_checkpoint = bounded_value(self.redactor.value(detail), 8 * KIB);
        let event = json!({
            "unix_ms": record.heartbeat_unix_ms,
            "stage": record.stage,
            "detail": record.last_checkpoint,
        });
        let mut line = serde_json::to_vec(&event).map_err(err)?;
        line.push(b'\n');
        match append_bounded(&self.directory, "events.jsonl", &line, MAX_EVENT_BYTES) {
            Ok(true) => {}
            Ok(false) => record.dropped_events += 1,
            Err(e) => {
                record.dropped_events += 1;
                record.error = Some(self.redactor.text(&e));
            }
        }
        self.persist(&record)
    }

    /// Copies only the known title crash log, never a path taken from recovery metadata.
    /// `approved_root` is the launcher's independently established engine data directory.
    pub fn copy_crash_log(&self, approved_root: &Path, relative: &Path) -> Result<(), String> {
        let pieces: Vec<_> = relative.components().collect();
        let safe = pieces.len() == 2
            && matches!(&pieces[0], Component::Normal(name) if name.to_string_lossy().len() == 8
                && name.to_string_lossy().bytes().all(|b| b.is_ascii_hexdigit()))
            && matches!(&pieces[1], Component::Normal(name) if *name == "crashes.log");
        if !safe {
            return Err("Crash log must be <8-hex-title-id>/crashes.log".into());
        }
        let root = fs::canonicalize(approved_root).map_err(err)?;
        let (bytes, original, truncated) = read_bounded(&root, relative, 512 * KIB)?;
        let text = self.redactor.text(&String::from_utf8_lossy(&bytes));
        let text = clip(&text, 512 * KIB);
        atomic_write(&self.directory, "crashes.log", text.as_bytes())?;
        self.checkpoint(
            "crash_log_copied",
            json!({"source_bytes":original,"copied_bytes":text.len(),"truncated":truncated}),
        )
    }

    /// Call only after the launcher has stopped/reaped every child and joined log-drain workers.
    pub fn finish(&self, outcome: Value) -> Result<PathBuf, String> {
        if self.finishing.swap(true, Ordering::AcqRel) {
            return Err("Diagnostics finalization already running".into());
        }
        self.snapshot_closing.store(true, Ordering::Release);
        let result = (|| {
            let _publishing = self.publication_gate.lock().map_err(|_| "Diagnostics publication lock poisoned")?;
            self.finish_inner(outcome)
        })();
        self.finishing.store(false, Ordering::Release);
        if let Err(ref error) = result {
            if let Ok(mut record) = self.record.lock() {
                record.state = "error".into();
                record.completeness = "partial".into();
                record.error = Some(clip(&self.redactor.text(error), 2048));
                let _ = self.persist(&record);
            }
        }
        result
    }

    fn finish_inner(&self, outcome: Value) -> Result<PathBuf, String> {
        let mut record = self
            .record
            .lock()
            .map_err(|_| "Diagnostics lock poisoned")?;
        let archive = self.root.join(format!("{}.zip", record.session_id));
        if record.state == "ready" && safe_archive(&self.root, &archive) {
            return Ok(archive);
        }
        record.state = "finalizing".into();
        record.termination = Some(bounded_value(self.redactor.value(outcome), 8 * KIB));
        // Preserve the last actual capture heartbeat. Finalization time is a separate manifest field.
        self.persist(&record)?;
        let (archive, completeness) =
            build_archive(&self.root, &self.directory, &record, &self.redactor)?;
        record.state = "ready".into();
        record.completeness = completeness;
        record.error = None;
        self.persist(&record)?;
        remove_live_partials(&self.root, &record.session_id);
        retain_completed(&self.root);
        Ok(archive)
    }

    fn persist(&self, record: &SessionRecord) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(record).map_err(err)?;
        if bytes.len() > MAX_SESSION_BYTES {
            return Err("Diagnostics metadata limit reached".into());
        }
        atomic_write(&self.directory, "session.json", &bytes)
    }
}

/// Recovery never opens a path stored in session JSON. Names, children and final archive paths
/// are derived from the approved root; live or unidentifiable processes preserve the session.
pub fn recover(root: &Path, redactions: &[(String, String)]) -> Vec<DiagnosticsStatus> {
    recover_with(root, redactions, &observe_process)
}

/// Explicitly recover this launcher's deferred sessions only after its caller
/// holds the launch/recovery gates and has verified that no owned child, capture
/// writer, recording, or finalization remains. Other owners and every recorded
/// child retain the ordinary full process-identity and uncertainty checks.
pub fn recover_from_idle_launcher(root: &Path, redactions: &[(String, String)]) -> Vec<DiagnosticsStatus> {
    let current = process_identity(std::process::id());
    recover_with_idle_owner(root, redactions, Some(&current), &observe_process)
}

fn recover_with(
    root: &Path,
    redactions: &[(String, String)],
    observe: &impl Fn(u32) -> ProcessObservation,
) -> Vec<DiagnosticsStatus> {
    recover_with_idle_owner(root, redactions, None, observe)
}

fn verified_same_process(left: &ProcessIdentity, right: &ProcessIdentity) -> bool {
    left.pid == right.pid
        && matches!((&left.birth, &right.birth), (Some(a), Some(b)) if a == b)
        && matches!((&left.executable_hash, &right.executable_hash), (Some(a), Some(b)) if a == b)
}

fn recover_with_idle_owner(
    root: &Path,
    redactions: &[(String, String)],
    idle_owner: Option<&ProcessIdentity>,
    observe: &impl Fn(u32) -> ProcessObservation,
) -> Vec<DiagnosticsStatus> {
    let Ok(root) = fs::canonicalize(root) else {
        return Vec::new();
    };
    let mut statuses = Vec::new();
    for directory in session_directories(&root) {
        let Ok(mut record) = read_record(&root, &directory) else {
            continue;
        };
        if record.state == "ready"
            && safe_archive(&root, &root.join(format!("{}.zip", record.session_id)))
        {
            continue;
        }
        let mut uncertain = false;
        let mut live = false;
        let mut owned_idle_recovery = false;
        for (index, identity) in std::iter::once(&record.launcher).chain(&record.children).enumerate() {
            match observe(identity.pid) {
                ProcessObservation::Gone => {}
                ProcessObservation::Unknown => uncertain = true,
                ProcessObservation::Running(actual) => {
                    if index == 0 && idle_owner.is_some_and(|owner|
                        verified_same_process(identity, owner) && verified_same_process(identity, &actual))
                    {
                        owned_idle_recovery = true;
                        continue;
                    }
                    match (
                        &identity.birth,
                        &identity.executable_hash,
                        &actual.birth,
                        &actual.executable_hash,
                    ) {
                        (Some(a), Some(b), Some(c), Some(d)) if a == c && b == d => live = true,
                        (Some(a), Some(_), Some(c), Some(_)) if a != c => {} // PID was reused.
                        _ => uncertain = true,
                    }
                }
            }
        }
        if live || uncertain {
            let mut status = status_for(&root, &record);
            status.state = if live {
                "preserved_live"
            } else {
                "preserved_uncertain"
            }
            .into();
            status.error = Some(if live {
                "Capture owner or game process is still running; recovery left its files untouched"
            } else {
                "A process identity could not be verified; recovery left its files untouched"
            }.into());
            statuses.push(status);
            continue;
        }
        record.recovered = true;
        record.completeness = "partial".into();
        let previous_stage = record.stage.clone();
        let evidence_recovery = recovery_evidence_status(&directory);
        let session = DiagnosticsSession {
            root: root.clone(),
            directory,
            record: Mutex::new(record),
            redactor: Redactor::new(redactions),
            finishing: AtomicBool::new(false),
            snapshot_sequence: AtomicU64::new(0),
            snapshot_closing: Arc::new(AtomicBool::new(false)),
            publication_gate: Arc::new(Mutex::new(())),
        };
        let result = session.finish(json!({
            "kind":if owned_idle_recovery {"recovered_after_deferred_finalization"} else {"recovered_after_abrupt_exit"},
            "last_stage":previous_stage,"exit_code":null,
            "current_launcher_verified_idle":owned_idle_recovery,
            "note":if owned_idle_recovery {
                "The current launcher verified its run and output writers had stopped before recovering deferred finalization. Existing game-exit and analysis records remain authoritative; recovery does not recreate missing rows or rerun analysis."
            } else {
                "No finalization callback was recorded; final CSV/log rows may be incomplete."
            },
            "evidence_analysis":evidence_recovery,
        }));
        if let Ok(record) = session.record.lock() {
            let mut status = status_for(&root, &record);
            if let Err(error) = result {
                status.error = Some(error);
            }
            statuses.push(status);
        };
    }
    retain_completed(&root);
    statuses
}

fn recovery_evidence_status(directory: &Path) -> Value {
    let mut reports = Vec::new();
    for n in 1..=16 {
        let name = format!("evidence/replay/capture-{n}/analysis.json");
        let Ok((bytes, size, truncated)) = read_bounded(directory, Path::new(&name), 64 * KIB) else {
            continue;
        };
        let saved = (!truncated).then(|| serde_json::from_slice::<Value>(&bytes).ok()).flatten();
        let reported_state = saved.as_ref().and_then(|v| v.get("status").or_else(|| v.get("state")))
            .and_then(Value::as_str).map(|s| clip(s, 128));
        reports.push(json!({"path":name,"source_bytes":size,"reported_state":reported_state,
            "status_read":"saved report only; no analysis was re-executed during recovery"}));
    }
    json!({
        "post_run_helpers_resumed":false,
        "state":if reports.is_empty() {"not_recorded_or_pending"} else {"saved_analysis_reports_present"},
        "saved_analysis_reports":reports,
        "note":"Recovery packages existing captured payloads and reports after verifying process exit. It does not resume post-run export or GPU analysis; absent results may be pending or may never have run. Existing results retain their own coverage and outcome, which recovery does not certify."
    })
}

pub fn latest(root: &Path) -> Option<DiagnosticsStatus> {
    recent(root).into_iter().next()
}

pub fn recent(root: &Path) -> Vec<DiagnosticsStatus> {
    let Ok(root) = fs::canonicalize(root) else {
        return Vec::new();
    };
    let mut records: Vec<_> = session_directories(&root)
        .iter()
        .filter_map(|directory| read_record(&root, directory).ok())
        .collect();
    records.sort_by(|a, b| {
        b.created_unix_ms
            .cmp(&a.created_unix_ms)
            .then(b.session_id.cmp(&a.session_id))
    });
    records
        .into_iter()
        .map(|record| status_for(&root, &record))
        .collect()
}

fn status_for(root: &Path, record: &SessionRecord) -> DiagnosticsStatus {
    let archive = root.join(format!("{}.zip", record.session_id));
    let ready = safe_archive(root, &archive);
    let available = if ready { Some(archive) } else {
        live_archives(root).into_iter().filter(|(id, _, _)| id == &record.session_id)
            .max_by_key(|(_, sequence, _)| *sequence).map(|(_, _, path)| path)
    };
    DiagnosticsStatus {
        session_id: record.session_id.clone(),
        state: if ready {
            "ready".into()
        } else {
            record.state.clone()
        },
        archive_path: available.map(|path| path.to_string_lossy().into_owned()),
        error: record.error.clone(),
        last_heartbeat_unix_ms: record.heartbeat_unix_ms,
        completeness: record.completeness.clone(),
    }
}

#[derive(Serialize)]
struct EntryReport {
    name: String,
    priority: u8,
    state: String,
    source_bytes: u64,
    included_bytes: usize,
    sha256: Option<String>,
    detail: Option<String>,
}

struct SourceSpec {
    name: String,
    limit: usize,
    priority: u8,
    required: bool,
}

const REPLAY_BINARY_FILES: [&str; 5] = [
    "frame.bin", "shaders.bin", "contents.bin", "deltas.bin", "present.bin",
];
const MAX_EVIDENCE_TEXT_BYTES: usize = 64 * MIB;
const MAX_EVIDENCE_TEXT_FILE_BYTES: usize = 16 * MIB;

struct EvidenceSource {
    name: String,
    bytes: u64,
}

struct BinarySource {
    name: String,
    bytes: u64,
    report: usize,
}

#[derive(Default)]
struct EvidenceInventory {
    sources: Vec<EvidenceSource>,
    problems: Vec<EntryReport>,
    ignored: u64,
    limited: bool,
}

fn evidence_directory(name: &str) -> bool {
    matches!(name, "evidence" | "evidence/shaders" | "evidence/replay")
        || name.strip_prefix("evidence/replay/").is_some_and(capture_name)
}

fn capture_name(name: &str) -> bool {
    name.strip_prefix("capture-").is_some_and(|n| {
        !n.is_empty() && n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit())
            && n.parse::<u32>().is_ok_and(|n| (1..=16).contains(&n))
    })
}

/// A data manifest cannot expand this allowlist or point at a game archive or arbitrary file.
fn evidence_file(name: &str) -> bool {
    let parts: Vec<_> = name.split('/').collect();
    match parts.as_slice() {
        ["evidence", leaf] => matches!(*leaf,
            "manifest.json" | "summary.json" | "analysis.json" | "coverage.json" |
            "metadata.json" | "status.json" | "collection.json" |
            "analysis.stdout.log" | "analysis.stderr.log") || evidence_job_log(leaf),
        ["evidence", "shaders", "index.json"] => true,
        ["evidence", "shaders", leaf] => leaf.rsplit_once('.').is_some_and(|(id, ext)| {
            id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
                && matches!(ext, "cdxil" | "dxil")
        }),
        ["evidence", "replay", leaf] => matches!(*leaf,
            "analysis.json" | "coverage.json" | "metadata.json" | "status.json"),
        ["evidence", "replay", capture, leaf] if capture_name(capture) => {
            REPLAY_BINARY_FILES.contains(leaf)
                || matches!(*leaf, "notes.txt" | "failed.txt" | "coverage.json" |
                    "metadata.json" | "resources.json" | "analysis.json" | "commands.jsonl" |
                    "replay.png" | "replay-unchanged.png")
                || leaf.strip_prefix("frame-").and_then(|n| n.strip_suffix(".png"))
                    .is_some_and(|n| !n.is_empty() && n.len() <= 8
                        && n.bytes().all(|b| b.is_ascii_digit()))
        }
        _ => false,
    }
}

fn evidence_job_log(name: &str) -> bool {
    ["export-stdout", "export-stderr", "analysis-stdout", "analysis-stderr"].iter().any(|prefix| {
        name == format!("{prefix}-summary.json")
            || (0..4).any(|i| name == format!("{prefix}-{i:03}.log"))
    })
}

fn evidence_text(name: &str) -> bool {
    name.ends_with(".json") || name.ends_with(".jsonl") || name.ends_with(".txt")
        || name.ends_with(".log")
}

fn evidence_report(name: String, state: &str, bytes: u64, detail: Option<String>) -> EntryReport {
    EntryReport {
        name, priority: 1, state: state.into(), source_bytes: bytes,
        included_bytes: 0, sha256: None, detail,
    }
}

fn discover_evidence(directory: &Path) -> EvidenceInventory {
    let mut inventory = EvidenceInventory::default();
    let mut pending = vec!["evidence".to_owned()];
    let mut seen = 0usize;
    while let Some(relative) = pending.pop() {
        let path = directory.join(&relative);
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound && relative == "evidence" => continue,
            Err(e) => {
                inventory.problems.push(evidence_report(relative, "rejected", 0, Some(err(e))));
                continue;
            }
        };
        if is_link(&meta) || !meta.is_dir() {
            inventory.problems.push(evidence_report(relative, "rejected", 0,
                Some("Evidence directory is not an ordinary directory".into())));
            continue;
        }
        // Verify every ancestor before reading directory names. Files are verified again by
        // their opened handles immediately before streaming, guarding path replacement races.
        let canonical = match fs::canonicalize(&path) {
            Ok(path) if path.starts_with(directory) => path,
            _ => {
                inventory.problems.push(evidence_report(relative, "rejected", 0,
                    Some("Evidence directory escaped the session".into())));
                continue;
            }
        };
        let children = match fs::read_dir(&canonical) {
            Ok(children) => children,
            Err(e) => {
                inventory.problems.push(evidence_report(relative, "rejected", 0, Some(err(e))));
                continue;
            }
        };
        for child in children {
            seen += 1;
            if seen > MAX_EVIDENCE_ENTRIES * 2 || inventory.sources.len() + inventory.problems.len() >= MAX_EVIDENCE_ENTRIES {
                inventory.limited = true;
                break;
            }
            let child = match child {
                Ok(child) => child,
                Err(_) => { inventory.ignored += 1; continue; }
            };
            let Some(leaf) = child.file_name().to_str().map(str::to_owned) else {
                inventory.ignored += 1;
                continue;
            };
            let name = format!("{relative}/{leaf}");
            if evidence_directory(&name) {
                pending.push(name);
            } else if evidence_file(&name) {
                match fs::symlink_metadata(child.path()) {
                    Ok(m) if m.is_file() && !is_link(&m) => {
                        inventory.sources.push(EvidenceSource { name, bytes: m.len() });
                    }
                    Ok(_) => inventory.problems.push(evidence_report(name, "rejected", 0,
                        Some("Symlink/reparse or non-file evidence is excluded".into()))),
                    Err(e) => inventory.problems.push(evidence_report(name, "rejected", 0, Some(err(e)))),
                }
            } else {
                // Incomplete atomic writes and unrelated files are never included or traversed.
                inventory.ignored += 1;
            }
        }
        if inventory.limited { break; }
    }
    inventory.sources.sort_by(|a, b| a.name.cmp(&b.name));
    inventory
}

#[cfg(test)]
fn plan_evidence(
    directory: &Path,
    redactor: &Redactor,
    files: &mut Vec<(String, Vec<u8>)>,
    entries: &mut Vec<EntryReport>,
    remaining: &mut usize,
    partial: &mut bool,
) -> (Vec<BinarySource>, Value) {
    plan_evidence_with_live(directory, redactor, files, entries, remaining, partial, None)
}

fn finished_replay_group(directory: &Path, group: &str, sources: &[EvidenceSource]) -> bool {
    let read_json = |leaf: &str, limit| -> Option<Value> {
        let name = format!("{group}/{leaf}");
        let (bytes, _, truncated, changed) = read_archive_source(directory, &name, limit, true).ok()?;
        if truncated || changed { return None; }
        serde_json::from_slice(&bytes).ok()
    };
    let Some(metadata) = read_json("metadata.json", 64 * KIB) else { return false; };
    if metadata.get("schema").and_then(Value::as_u64) != Some(1)
        || !metadata.get("finishedUnixMillis").and_then(Value::as_u64).is_some_and(|time| time > 0)
    { return false; }
    let Some(coverage) = read_json("coverage.json", 2 * MIB) else { return false; };
    if coverage.get("schema").and_then(Value::as_u64) != Some(1) { return false; }
    let Some(files) = coverage.get("files").and_then(Value::as_array) else { return false; };
    REPLAY_BINARY_FILES.iter().all(|leaf| {
        let Some(source) = sources.iter().find(|source| source.name == format!("{group}/{leaf}")) else { return false; };
        files.iter().any(|file| file.get("name").and_then(Value::as_str) == Some(*leaf)
            && file.get("bytes").and_then(Value::as_u64) == Some(source.bytes))
    })
}

fn plan_evidence_with_live(
    directory: &Path,
    redactor: &Redactor,
    files: &mut Vec<(String, Vec<u8>)>,
    entries: &mut Vec<EntryReport>,
    remaining: &mut usize,
    partial: &mut bool,
    live: Option<&LiveArchive>,
) -> (Vec<BinarySource>, Value) {
    let inventory = discover_evidence(directory);
    let observed = inventory.sources.len();
    *partial |= inventory.limited || !inventory.problems.is_empty();
    entries.extend(inventory.problems);
    let mut text_remaining = MAX_EVIDENCE_TEXT_BYTES.min(*remaining);
    let mut binaries = Vec::new();
    let mut groups: BTreeMap<String, Vec<EvidenceSource>> = BTreeMap::new();
    let mut independent = Vec::new();
    for source in inventory.sources {
        if check_snapshot(live).is_err() { break; }
        if source.name.starts_with("evidence/replay/capture-") {
            groups.entry(source.name.rsplit_once('/').unwrap().0.to_owned()).or_default();
        }
        if evidence_text(&source.name) {
            let limit = MAX_EVIDENCE_TEXT_FILE_BYTES.min(text_remaining).min(*remaining);
            if limit < 1024 {
                *partial = true;
                entries.push(evidence_report(source.name, "omitted_budget", source.bytes,
                    Some("Structured evidence exceeded its bounded text allowance".into())));
                continue;
            }
            match read_archive_source(directory, &source.name, limit, live.is_some()) {
                Ok((bytes, original, truncated, changed)) => {
                    let (text, invalid) = sanitize_source(&source.name, &bytes, redactor);
                    let (text, clipped) = fit_source(&source.name, &text, limit);
                    let incomplete = truncated || clipped || invalid;
                    *partial |= incomplete;
                    let live_stream = live.is_some() && line_stream(&source.name);
                    let mut report = evidence_report(source.name.clone(),
                        if live_stream { "live_partial" } else if incomplete { "truncated" } else { "included" }, original,
                        if live_stream { Some(format!("Bounded live stream excerpt; trailing partial line omitted. Changed during read: {changed}. No terminal or cross-file atomic checkpoint is claimed.")) }
                        else { incomplete.then(|| "Structured evidence is incomplete; consult original size and marked excerpts".into()) });
                    report.included_bytes = text.len();
                    report.sha256 = Some(hex_hash(text.as_bytes()));
                    *remaining -= text.len();
                    text_remaining -= text.len();
                    files.push((source.name, text.into_bytes()));
                    entries.push(report);
                }
                Err(e) => {
                    *partial = true;
                    entries.push(evidence_report(source.name, "rejected", source.bytes, Some(redactor.text(&e))));
                }
            }
        } else if source.name.starts_with("evidence/replay/") && source.name.ends_with(".bin") {
            groups.entry(source.name.rsplit_once('/').unwrap().0.to_owned()).or_default().push(source);
        } else {
            independent.push(source);
        }
    }
    // Original/translated code and whole raw replay groups precede optional PNG previews.
    let (images, independent): (Vec<_>, Vec<_>) = independent.into_iter()
        .partition(|source| source.name.ends_with(".png"));
    for source in independent {
        plan_binary(source, entries, &mut binaries, remaining, partial, None);
    }
    let mut finished_groups = std::collections::BTreeSet::new();
    for (group, sources) in groups {
        let missing: Vec<_> = REPLAY_BINARY_FILES.iter().filter(|leaf| {
            !sources.iter().any(|s| s.name == format!("{group}/{leaf}"))
        }).collect();
        let bytes = sources.iter().try_fold(0u64, |sum, s| sum.checked_add(s.bytes));
        let finished = live.is_none() || finished_replay_group(directory, &group, &sources);
        if finished { finished_groups.insert(group.clone()); }
        let reason = if !missing.is_empty() {
            Some("Required raw replay files are missing; raw binary group was not included")
        } else if !finished {
            Some("Recorder group is not finished or its atomic completion metadata/coverage sizes do not match; live archive defers the entire raw group")
        } else if bytes.is_none_or(|bytes| bytes > *remaining as u64) {
            Some("Complete raw replay group exceeds the remaining payload allowance; none of its binary files were truncated or included")
        } else { None };
        *partial |= reason.is_some();
        for leaf in missing {
            entries.push(evidence_report(format!("{group}/{leaf}"), "unavailable", 0,
                Some("Required member of this raw replay group is missing".into())));
        }
        for source in sources {
            plan_binary(source, entries, &mut binaries, remaining, partial, reason);
        }
    }
    for source in images {
        let group = source.name.rsplit_once('/').map(|(group, _)| group);
        let pending = live.is_some() && group.is_some_and(|group| !finished_groups.contains(group));
        plan_binary(source, entries, &mut binaries, remaining, partial,
            pending.then_some("Recorder group is not finished; image preview deferred until a completed capture is available"));
    }
    (binaries, json!({
        "schema_version":1, "observed_allowlisted_files":observed,
        "discovery_limited":inventory.limited,"unknown_or_incomplete_files_excluded":inventory.ignored,
        "binary_stream_buffer_bytes":EVIDENCE_STREAM_BYTES,
        "binary_policy":"Whole files only; required raw replay binaries admitted as a group. File completeness is not GPU replay validation.",
        "live_requires_recorder_completion":live.is_some(),
        "raw_replay_required_files":REPLAY_BINARY_FILES,
        "gpu_replay_validation":"Not inferred by the archive writer; consult captured coverage and analysis results."
    }))
}

fn plan_binary(
    source: EvidenceSource,
    entries: &mut Vec<EntryReport>,
    binaries: &mut Vec<BinarySource>,
    remaining: &mut usize,
    partial: &mut bool,
    group_refusal: Option<&str>,
) {
    let refusal = group_refusal.or_else(|| (source.bytes > *remaining as u64).then_some(
        "Complete binary exceeds the remaining payload allowance; it was not truncated"));
    let mut report = evidence_report(source.name.clone(), "pending", source.bytes, None);
    if let Some(reason) = refusal {
        report.state = if group_refusal.is_some_and(|reason| reason.contains("not finished")) {
            "omitted_pending_completion"
        } else if group_refusal.is_some_and(|reason| reason.contains("missing")) {
            "omitted_incomplete_group"
        } else {
            "omitted_budget"
        }.into();
        report.detail = Some(reason.into());
        *partial = true;
    } else {
        *remaining -= source.bytes as usize;
        binaries.push(BinarySource { name: source.name, bytes: source.bytes, report: entries.len() });
    }
    entries.push(report);
}

fn replay_export_coverage(entries: &[EntryReport]) -> Vec<Value> {
    let mut groups: BTreeMap<&str, Vec<&EntryReport>> = BTreeMap::new();
    for entry in entries {
        if entry.name.starts_with("evidence/replay/capture-") {
            if let Some((group, _)) = entry.name.rsplit_once('/') {
                groups.entry(group).or_default().push(entry);
            }
        }
    }
    groups.into_iter().map(|(group, entries)| {
        let missing: Vec<_> = REPLAY_BINARY_FILES.iter().filter(|leaf| {
            !entries.iter().any(|entry| entry.name == format!("{group}/{leaf}")
                && entry.state == "included" && entry.included_bytes as u64 == entry.source_bytes)
        }).copied().collect();
        json!({"directory":group,"required_members":REPLAY_BINARY_FILES,
            "all_required_binary_files_included":missing.is_empty(),
            "missing_or_incomplete_members":missing,
            "gpu_replay_validated":null,
            "meaning":"Complete bytes are necessary but do not certify supported API coverage, output parity or equivalent performance."})
    }).collect()
}

/// Streams directly into ZIP with bounded memory. A changing/failed source is removed using
/// ZIP's rollback operation; the manifest retains the error without an unusable partial binary.
fn stream_binary<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>, directory: &Path, source: &BinarySource,
    report: &mut EntryReport, redactor: &Redactor,
) -> Result<bool, String> {
    let mut file = match safe_open(directory, Path::new(&source.name)) {
        Ok(file) => file,
        Err(e) => {
            report.state = "rejected".into();
            report.detail = Some(redactor.text(&e));
            return Ok(false);
        }
    };
    let before = file.metadata().map_err(err)?;
    if before.len() != source.bytes {
        report.state = "source_changed".into();
        report.detail = Some("Evidence changed after collection ended; no payload was included".into());
        return Ok(false);
    }
    zip.start_file(&source.name, SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(1)).unix_permissions(0o600)).map_err(err)?;
    let mut buffer = vec![0u8; EVIDENCE_STREAM_BYTES];
    let mut hash = Sha256::new();
    let mut left = source.bytes;
    let mut failure = None;
    while left != 0 {
        let wanted = (left.min(buffer.len() as u64)) as usize;
        match file.read(&mut buffer[..wanted]) {
            Ok(0) => { failure = Some("Evidence ended before its declared size".to_owned()); break; }
            Ok(n) => {
                zip.write_all(&buffer[..n]).map_err(err)?;
                hash.update(&buffer[..n]);
                report.included_bytes += n;
                left -= n as u64;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => { failure = Some(redactor.text(&err(e))); break; }
        }
    }
    let unchanged = file.metadata().is_ok_and(|after| {
        after.len() == before.len() && after.modified().ok() == before.modified().ok()
    });
    if !unchanged && failure.is_none() {
        failure = Some("Evidence changed while the archive was being written".into());
    }
    if let Some(failure) = failure {
        zip.abort_file().map_err(err)?;
        report.state = "incomplete_source".into();
        report.included_bytes = 0;
        report.sha256 = None;
        report.detail = Some(failure);
        Ok(false)
    } else {
        report.sha256 = Some(format!("{:x}", hash.finalize()));
        report.state = "included".into();
        Ok(true)
    }
}

fn stream_binary_groups<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>, directory: &Path, sources: &[BinarySource],
    entries: &mut [EntryReport], redactor: &Redactor,
) -> Result<bool, String> {
    let group_of = |name: &str| -> Option<String> {
        (name.starts_with("evidence/replay/capture-") && name.ends_with(".bin"))
            .then(|| name.rsplit_once('/').unwrap().0.to_owned())
    };
    let mut all_complete = true;
    let mut cursor = 0;
    while cursor < sources.len() {
        let group = group_of(&sources[cursor].name);
        let end = if group.is_some() {
            cursor + sources[cursor..].iter().take_while(|source| group_of(&source.name) == group).count()
        } else { cursor + 1 };
        let mut written = 0;
        let mut complete = true;
        for source in &sources[cursor..end] {
            if !complete { continue; }
            complete = stream_binary(zip, directory, source, &mut entries[source.report], redactor)?;
            written += usize::from(complete);
        }
        if !complete {
            all_complete = false;
            if group.is_some() {
                for _ in 0..written { zip.abort_file().map_err(err)?; }
                for source in &sources[cursor..end] {
                    let report = &mut entries[source.report];
                    if report.state == "included" || report.state == "pending" {
                        report.state = "omitted_incomplete_group".into();
                        report.detail = Some("A required member changed or could not be read; the entire raw binary group was removed".into());
                    }
                    report.included_bytes = 0;
                    report.sha256 = None;
                }
            }
        }
        cursor = end;
    }
    Ok(all_complete)
}

fn source_specs() -> Vec<SourceSpec> {
    let mut specs = Vec::new();
    for (name, limit, required) in [
        ("frame-summary.json", 256 * KIB, true),
        ("events.jsonl", 256 * KIB, true),
        ("crashes.log", 512 * KIB, false),
        ("frames-worst.csv", 256 * KIB, false),
        ("frames-first.csv", 256 * KIB, false),
        ("process-summary.json", 64 * KIB, false),
        ("modifications.toml", 16 * KIB, false),
        ("phase-state.json", 64 * KIB, false),
    ] {
        specs.push(SourceSpec {
            name: name.into(),
            limit,
            priority: 0,
            required,
        });
    }
    for i in 0..4 {
        specs.push(SourceSpec {
            name: format!("process-{i:03}.log"),
            limit: 128 * KIB,
            priority: 0,
            required: false,
        });
    }
    for i in 0..4 {
        specs.push(SourceSpec {
            name: format!("frames-{i:03}.csv"),
            limit: MIB,
            priority: 1,
            required: i == 0,
        });
    }
    for prefix in ["stdout", "stderr", "preload-stdout", "preload-stderr"] {
        specs.push(SourceSpec {
            name: format!("{prefix}-summary.json"),
            limit: 64 * KIB,
            priority: 1,
            required: false,
        });
    }
    for (priority, prefixes) in [
        (2, ["stdout", "stderr"]),
        (3, ["preload-stdout", "preload-stderr"]),
    ] {
        for prefix in prefixes {
            for i in 0..4 {
                specs.push(SourceSpec {
                    name: format!("{prefix}-{i:03}.log"),
                    // OutputCapture already rotates at one MiB. Preserve a whole
                    // retained segment when the shared text budget permits it;
                    // clipping each segment to half its size hid crash context
                    // even in reports far below the archive budget.
                    limit: MIB,
                    priority,
                    required: false,
                });
            }
        }
    }
    specs
}

fn build_archive(
    root: &Path,
    directory: &Path,
    record: &SessionRecord,
    redactor: &Redactor,
) -> Result<(PathBuf, String), String> {
    build_archive_with_live(root, directory, record, redactor, None)
}

fn check_snapshot(live: Option<&LiveArchive>) -> Result<(), String> {
    live.map_or(Ok(()), |live| live.cancellation.check())
}

fn build_archive_with_live(
    root: &Path,
    directory: &Path,
    record: &SessionRecord,
    redactor: &Redactor,
    live: Option<&LiveArchive>,
) -> Result<(PathBuf, String), String> {
    check_snapshot(live)?;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut entries = Vec::new();
    let mut remaining = MAX_TEXT_PAYLOAD_BYTES;
    let capture_error = record
        .termination
        .as_ref()
        .and_then(|v| v.get("captureError"))
        .is_some_and(|v| !v.is_null() && v.as_str() != Some(""));
    let metadata_truncated =
        record.metadata.get("truncated").and_then(Value::as_bool) == Some(true);
    let mut partial = live.is_some() || record.recovered
        || record.dropped_events != 0
        || record.error.is_some()
        || capture_error
        || metadata_truncated;
    let metadata =
        serde_json::to_vec_pretty(&redactor.value(record.metadata.clone())).map_err(err)?;
    remaining = remaining.saturating_sub(metadata.len());
    files.push(("metadata.json".into(), metadata));
    for spec in source_specs() {
        check_snapshot(live)?;
        let mut report = EntryReport {
            name: spec.name.clone(),
            priority: spec.priority,
            state: "missing".into(),
            source_bytes: 0,
            included_bytes: 0,
            sha256: None,
            detail: None,
        };
        match read_archive_source(directory, &spec.name, spec.limit, live.is_some()) {
            Ok((bytes, original, mut truncated, changed)) => {
                report.source_bytes = original;
                if remaining < 1024 {
                    report.state = "omitted_budget".into();
                    report.detail = Some(
                        "Higher-priority capture data exhausted the archive input budget".into(),
                    );
                    partial = true;
                } else {
                    let (text, invalid_json) = sanitize_source(&spec.name, &bytes, redactor);
                    let limit = remaining.min(spec.limit);
                    let (included, output_truncated) = fit_source(&spec.name, &text, limit);
                    truncated |= output_truncated || invalid_json;
                    let live_stream = live.is_some() && line_stream(&spec.name);
                    report.state = if live_stream { "live_partial" } else if truncated { "truncated" } else { "included" }.into();
                    report.included_bytes = included.len();
                    report.sha256 = Some(hex_hash(included.as_bytes()));
                    if live_stream {
                        report.detail = Some(format!("Live bounded stream excerpt; no terminal checkpoint or cross-file atomicity is claimed. Trailing incomplete line removed when present. Source changed during read: {changed}; size/output limits or incomplete records: {truncated}."));
                    } else if invalid_json {
                        report.detail = Some("Invalid or incomplete JSON was retained as escaped diagnostic fragments; context and records may be missing".into());
                    } else if truncated {
                        report.detail = Some(
                            "Bounded head/tail excerpt; omitted bytes are marked inside the entry"
                                .into(),
                        );
                    }
                    partial |= truncated;
                    remaining -= included.len();
                    files.push((spec.name, included.into_bytes()));
                }
            }
            Err(error) => {
                let not_found = !directory.join(&spec.name).exists()
                    && fs::symlink_metadata(directory.join(&spec.name)).is_err();
                report.state = if not_found { "unavailable" } else { "rejected" }.into();
                report.detail = Some(redactor.text(&error));
                partial |= spec.required || !not_found;
            }
        }
        entries.push(report);
    }
    let text_used = MAX_TEXT_PAYLOAD_BYTES - remaining;
    remaining = MAX_PAYLOAD_BYTES.saturating_sub(text_used);
    let (binaries, evidence_summary) = plan_evidence_with_live(
        directory, redactor, &mut files, &mut entries, &mut remaining, &mut partial, live,
    );
    check_snapshot(live)?;
    let (frame_coverage, coverage_has_loss) = frame_coverage(&files);
    partial |= coverage_has_loss;
    let mut completeness = if partial { "partial" } else { "complete" };
    let name = live.map_or_else(|| format!("{}.zip", record.session_id),
        |live| live_archive_name(&record.session_id, live.sequence));
    let partial_name = format!("{name}.partial");
    let final_path = root.join(&name);
    let partial_path = root.join(&partial_name);
    if safe_archive(root, &final_path) {
        return Ok((final_path, completeness.into()));
    }
    remove_regular_if_exists(root, Path::new(&partial_name))?;
    let archive_file = safe_create(root, Path::new(&partial_name), false)?;
    let result = (|| -> Result<(), String> {
        let mut writer = CappedWriter::new(archive_file, MAX_ARCHIVE_BYTES);
        writer.cancellation = live.map(|live| live.cancellation.clone());
        let mut zip = zip::ZipWriter::new(writer);
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o600);
        for (entry, bytes) in &files {
            check_snapshot(live)?;
            if !safe_archive_entry_name(entry) {
                return Err("Unsafe ZIP entry name".into());
            }
            zip.start_file(entry, options).map_err(err)?;
            zip.write_all(bytes).map_err(err)?;
        }
        partial |= !stream_binary_groups(&mut zip, directory, &binaries, &mut entries, redactor)?;
        completeness = if partial { "partial" } else { "complete" };
        let final_ms = now_ms();
        let manifest = json!({
            "schema_version":2,"session_id":record.session_id,"created_unix_ms":record.created_unix_ms,
            "report_kind":if live.is_some() {"live_snapshot"} else {"final_session"},
            "session_state_at_snapshot":record.state,"session_still_running":live.is_some(),
            "live_snapshot":live.map(|live| json!({
                "sequence":live.sequence,"requested_unix_ms":live.requested_unix_ms,
                "published_unix_ms":final_ms,"interval_seconds":LIVE_SNAPSHOT_INTERVAL_SECONDS,
                "terminal":false,"session_ownership_unchanged":true,
                "cross_file_atomic":false,"logs_are_live_partial_excerpts":true,
                "replay_policy":"Only finished recorder groups with matching coverage sizes; binary source changes remove the affected group. No GPU replay helper is run while gameplay is active.",
                "retention":"Newest two live reports per session, plus its separate final report."
            })),
            "last_heartbeat_unix_ms":record.heartbeat_unix_ms,"finalized_unix_ms":final_ms,
            "last_stage":record.stage,"termination":record.termination,"last_checkpoint":record.last_checkpoint,
            "completeness":completeness,
            "recovered_after_abrupt_exit":record.recovered && record.termination.as_ref().and_then(|v| v.get("current_launcher_verified_idle")).and_then(Value::as_bool) != Some(true),
            "recovered_after_deferred_finalization":record.recovered && record.termination.as_ref().and_then(|v| v.get("current_launcher_verified_idle")).and_then(Value::as_bool) == Some(true),
            "capture_scope":"bounded_snapshot","archive_completeness":completeness,
            "completeness_semantics":"Completeness of the requested bounded archive sources, not proof of full-session frame coverage.",
            "frame_coverage":frame_coverage,
            "event_records_dropped":record.dropped_events,"hard_archive_byte_limit":MAX_ARCHIVE_BYTES,
            "capture_error":record.error,
            "metadata_truncated":metadata_truncated,
            "uncompressed_payload_budget":MAX_PAYLOAD_BYTES,"text_payload_budget":MAX_TEXT_PAYLOAD_BYTES,
            "evidence":evidence_summary,"raw_replay_groups":replay_export_coverage(&entries),"entries":entries,
            "privacy":{"scope":"Allowlisted launcher/engine diagnostics, shader code and captured replay resources",
                "redaction":"Known paths plus common credential/token patterns. Review before sharing; redaction is not a guarantee of anonymity.",
                "redaction_limitations":["Raw log rotation boundaries and truncated excerpts can remove context needed to recognize a path or credential.","Unknown sensitive values and unrecognized credential formats may remain."],
                "binary_evidence":"Shader and replay binaries preserve exact bytes and are not text-redacted. Captured resources may contain title data.",
                "excluded":["uncaptured game archives","save files","full process memory dumps","environment variables","unknown files"],
                "network_upload":false},
            "measurement_notes":["GPU busy in existing overlays may be a queue-duration estimate, not GPU timestamp duration.",
                "CPU GPU-wait time overlaps queued GPU work; do not add it to GPU duration.",
                "Shared GPU memory allocation is not evidence of PCIe transfer rate or paging by itself.",
                "CSV files may end with a partial row after an abrupt exit. Use summary generation/sequence fields when ordering rotations."]
        });
        let manifest = redactor.value(manifest);
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(err)?;
        if manifest_bytes.len() > MAX_MANIFEST_BYTES {
            return Err("Diagnostics manifest limit reached".into());
        }
        zip.start_file("manifest.json", options).map_err(err)?;
        zip.write_all(&manifest_bytes).map_err(err)?;
        let termination = clip(
            &record
                .termination
                .as_ref()
                .map(Value::to_string)
                .unwrap_or_else(|| "unknown".into()),
            4096,
        );
        let driver = find_driver(&record.metadata)
            .map(|v| clip(&v.to_string(), 2048))
            .unwrap_or_else(|| {
                "Not reported by the launcher; do not infer a version from the GPU name.".into()
            });
        let readme = format!(
            "LEILA LOCAL DIAGNOSTICS\n\nReport: {}\nSession: {}\nArchive completeness (bounded snapshot): {}\nLast launcher capture heartbeat (Unix ms): {}\nZIP published (Unix ms): {}\nLast stage: {}\nTermination: {}\nRecovered session: {}\nDriver metadata: {}\nFrame coverage: {}\n\n\
             Read manifest.json for every included, missing, rejected, truncated or budget-omitted entry.\n\
             Read frame-summary.json for frame counts, rotation order, timestamp coverage and lost samples.\n\
             This is a bounded record, not a full execution trace. CSV/log endings may be partial after a crash.\n\
             Archive completeness does not mean that the entire game session or its final frames were captured.\n\
             A recording engine summary is a periodic checkpoint; only stopped confirms a terminal checkpoint.\n\
             A live report leaves the game and capture running. Its stream excerpts are partial and are not one atomic instant.\n\
             Live reports package completed evidence already available; post-run GPU analysis waits until gameplay ends.\n\
             Frame files retain engine-selected first/worst samples and a bounded rotating history.\n\
             Logs may contain only their beginning and end; truncation is explicit.\n\
             Known shader and replay evidence may include original title code and captured GPU resource bytes.\n\
             No uncaptured game archives, save files, full process memory dump or automatic upload are included.\n\
             Binary payloads preserve exact bytes and are not text-redacted.\n\
             Known path and common credential patterns are redacted. Review this archive before sharing.\n\
             Raw log rotation and truncation can remove context needed to recognize a path or credential.\n\
             A 448 MiB hard ZIP limit includes the central directory; 440 MiB is available for payloads.\n\
             Binary files are streamed, never truncated to fit; raw replay binaries are admitted together.\n\
             Presence of every raw file does not establish replay correctness. Consult evidence coverage and analysis.\n\
             GPU queue estimates and CPU wait intervals overlap; never add them as independent costs.\n",
            if live.is_some() {"LIVE SNAPSHOT — game/capture continue; separate exit ZIP follows"} else {"FINAL SESSION REPORT"},
            record.session_id,completeness,record.heartbeat_unix_ms,final_ms,record.stage,termination,record.recovered,driver,frame_coverage,
        );
        zip.start_file("README.txt", options).map_err(err)?;
        zip.write_all(redactor.text(&readme).as_bytes()).map_err(err)?;
        let mut writer = zip.finish().map_err(err)?;
        // abort_file rewinds the output but a File retains its previous tail. Remove any
        // discarded member bytes beyond the final central directory before publication.
        let finished_len = writer.inner.stream_position().map_err(err)?;
        writer.inner.set_len(finished_len).map_err(err)?;
        writer.flush().map_err(err)?;
        writer.inner.sync_all().map_err(err)?;
        if writer.inner.metadata().map_err(err)?.len() > MAX_ARCHIVE_BYTES {
            return Err("ZIP exceeds its hard byte limit".into());
        }
        drop(writer);
        check_snapshot(live)?;
        // All paths are internally generated. Never replace an existing non-archive/reparse file.
        if fs::symlink_metadata(&final_path).is_ok() {
            return Err("Archive destination already exists".into());
        }
        fs::rename(&partial_path, &final_path).map_err(err)?;
        sync_directory(root);
        Ok(())
    })();
    if let Err(error) = result {
        let _ = remove_regular_if_exists(root, Path::new(&partial_name));
        return Err(error);
    }
    Ok((final_path, completeness.into()))
}

fn frame_coverage(files: &[(String, Vec<u8>)]) -> (Value, bool) {
    let summary = files
        .iter()
        .find(|(name, _)| name == "frame-summary.json")
        .and_then(|(_, bytes)| serde_json::from_slice::<Value>(bytes).ok());
    let Some(summary) = summary else {
        return (
            json!({"status":"unknown","reason":"Engine summary is unavailable, truncated or not valid JSON.",
            "recorder_activation_confirmed":false,
            "activation_note":"Launcher capture requests do not confirm that the engine recorder started.",
            "terminal_checkpoint_confirmed":false,"full_execution_trace":false}),
            true,
        );
    };
    let state = summary.get("writer_state").and_then(Value::as_str);
    let counters = [
        "rows_observed",
        "producer_rows_attempted_at_checkpoint",
        "producer_rows_lost_at_checkpoint",
        "producer_rows_pending_approx",
        "checkpoint_failures",
    ];
    let counters_known = counters
        .iter()
        .all(|name| summary.get(name).and_then(Value::as_u64).is_some());
    let known = summary.get("schema").and_then(Value::as_u64) == Some(1)
        && counters_known
        && matches!(state, Some("recording" | "stopped" | "failed"));
    let loss = [
        "producer_rows_lost_at_checkpoint",
        "producer_rows_pending_approx",
        "checkpoint_failures",
    ]
    .iter()
    .any(|name| {
        summary
            .get(name)
            .and_then(Value::as_u64)
            .is_some_and(|value| value > 0)
    }) || state == Some("failed")
        || summary
            .pointer("/samples/first_checkpoint_pending")
            .and_then(Value::as_bool)
            == Some(true)
        || summary
            .pointer("/samples/worst_checkpoint_pending")
            .and_then(Value::as_bool)
            == Some(true);
    let status = if !known {
        "unknown"
    } else if loss {
        "loss_or_pending_work_observed"
    } else if state == Some("stopped") {
        "bounded_terminal_checkpoint"
    } else {
        "bounded_periodic_checkpoint"
    };
    (
        json!({
            "status":status,"writer_state":state,"summary_schema":summary.get("schema"),
            "recorder_activation_confirmed":known,
            "activation_note":"A recognized engine-produced checkpoint confirms recorder startup, not complete session coverage.",
            "checkpoint_unix_us":summary.get("checkpoint_unix_us"),
            "rows_observed":summary.get("rows_observed"),
            "rows_attempted_at_checkpoint":summary.get("producer_rows_attempted_at_checkpoint"),
            "rows_lost_at_checkpoint":summary.get("producer_rows_lost_at_checkpoint"),
            "rows_pending_approx":summary.get("producer_rows_pending_approx"),
            "checkpoint_failures":summary.get("checkpoint_failures"),
            "ring_rows_discarded_by_retention":summary.pointer("/recent_ring/discarded_old_rows"),
            "terminal_checkpoint_confirmed":known && state==Some("stopped"),
            "loss_counters_known":counters_known,"full_execution_trace":false,
            "note":"Counters cover delivered engine rows through the named checkpoint. Ring retention, queued samples, process exit and storage failures can leave uncaptured intervals; periodic checkpoint time is not the final frame time."
        }),
        !known || loss,
    )
}

fn is_json_lines(name: &str) -> bool {
    name.ends_with(".jsonl") || (name.starts_with("process-") && name.ends_with(".log"))
}

// Never replace patterns in serialized JSON: a match can consume an escape, corrupt
// a quoted value or turn a numeric credential into invalid unquoted text. The existing
// arbitrary_precision serde_json feature also preserves u128 engine counter lexemes.
fn sanitize_source(name: &str, bytes: &[u8], redactor: &Redactor) -> (String, bool) {
    let text = String::from_utf8_lossy(bytes);
    if name.ends_with(".json") {
        return match serde_json::from_str::<Value>(&text) {
            Ok(value) => {
                let redacted = redactor.value(value.clone());
                if redacted == value {
                    (text.into_owned(), false)
                } else {
                    (
                        serde_json::to_string_pretty(&redacted)
                            .expect("Value serialization cannot fail"),
                        false,
                    )
                }
            }
            Err(_) => (
                serde_json::to_string_pretty(&json!({
                    "_diagnostics_invalid_or_incomplete_json":true,
                    "escaped_source_excerpt":redactor.text(&text)
                }))
                .expect("Value serialization cannot fail"),
                true,
            ),
        };
    }
    if is_json_lines(name) {
        let mut output = String::new();
        let mut invalid = false;
        for line in text.split_inclusive('\n') {
            if line.trim().is_empty() {
                output.push_str(line);
                continue;
            }
            match serde_json::from_str::<Value>(line) {
                Ok(value) => {
                    let redacted = redactor.value(value.clone());
                    if redacted == value {
                        output.push_str(line);
                    } else {
                        output.push_str(
                            &serde_json::to_string(&redacted)
                                .expect("Value serialization cannot fail"),
                        );
                        output.push('\n');
                    }
                }
                Err(_) => {
                    invalid = true;
                    output.push_str(
                        &serde_json::to_string(&json!({
                            "_diagnostics_invalid_or_partial_record":true,
                            "escaped_source_excerpt":redactor.text(line)
                        }))
                        .expect("Value serialization cannot fail"),
                    );
                    output.push('\n');
                }
            }
        }
        return (output, invalid);
    }
    (redactor.text(&text), false)
}

fn json_excerpt(text: &str, limit: usize) -> String {
    // Input is already encoded JSON; escaping it again can at most double its size.
    serde_json::to_string(&json!({"_diagnostics_truncated":true,
        "escaped_source_excerpt":clip(text,limit.saturating_sub(256)/2)}))
    .expect("Value serialization cannot fail")
}

fn fit_source(name: &str, text: &str, limit: usize) -> (String, bool) {
    if text.len() <= limit {
        return (text.to_owned(), false);
    }
    if name.ends_with(".json") {
        return (json_excerpt(text, limit), true);
    }
    if is_json_lines(name) {
        let marker = "{\"_diagnostics_truncated\":true,\"note\":\"middle records omitted by archive limit\"}\n";
        let head_limit = limit.saturating_sub(marker.len()) / 4;
        let mut head = String::new();
        for line in text.lines() {
            if head.len() + line.len() + 1 > head_limit {
                break;
            }
            head.push_str(line);
            head.push('\n');
        }
        let tail_limit = limit.saturating_sub(head.len() + marker.len());
        let mut tails = Vec::new();
        let mut size = 0;
        for line in text.lines().rev() {
            if size + line.len() + 1 > tail_limit {
                break;
            }
            tails.push(line);
            size += line.len() + 1;
        }
        head.push_str(marker);
        if tails.is_empty() {
            head.push_str(&json_excerpt(
                text.lines().next_back().unwrap_or(""),
                tail_limit.saturating_sub(1),
            ));
            head.push('\n');
        } else {
            for line in tails.into_iter().rev() {
                head.push_str(line);
                head.push('\n');
            }
        }
        return (head, true);
    }
    (bounded_text(text, limit), true)
}

struct CappedWriter<W> {
    inner: W,
    cap: u64,
    cancellation: Option<SnapshotCancellation>,
}
impl<W> CappedWriter<W> {
    fn new(inner: W, cap: u64) -> Self {
        Self { inner, cap, cancellation: None }
    }
    fn check_cancelled(&self) -> io::Result<()> {
        if self.cancellation.as_ref().is_some_and(SnapshotCancellation::cancelled) {
            Err(io::Error::other("Live diagnostics snapshot cancelled"))
        } else { Ok(()) }
    }
}
impl<W: Write + Seek> Write for CappedWriter<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.check_cancelled()?;
        let pos = self.inner.stream_position()?;
        if pos
            .checked_add(bytes.len() as u64)
            .filter(|end| *end <= self.cap)
            .is_none()
        {
            return Err(io::Error::other("Diagnostics ZIP hard byte limit reached"));
        }
        self.inner.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.check_cancelled()?;
        self.inner.flush()
    }
}
impl<W: Write + Seek> Seek for CappedWriter<W> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.check_cancelled()?;
        let old = self.inner.stream_position()?;
        let new = self.inner.seek(pos)?;
        if new > self.cap {
            self.inner.seek(SeekFrom::Start(old))?;
            return Err(io::Error::other(
                "Diagnostics ZIP seek exceeds hard byte limit",
            ));
        }
        Ok(new)
    }
}

#[derive(Clone)]
struct Redactor {
    roots: Vec<(Regex, String)>,
    credential: Regex,
    bearer: Regex,
    url_credentials: Regex,
}
impl Redactor {
    fn new(roots: &[(String, String)]) -> Self {
        let mut values: Vec<_> = roots.iter().filter(|(from, _)| from.len() > 3).collect();
        values.sort_by_key(|(from, _)| std::cmp::Reverse(from.len()));
        let mut patterns = Vec::new();
        for (from, to) in values {
            // Matching either slash also covers Windows paths serialized into ordinary log text.
            let normalized = from.trim_end_matches(['\\', '/']);
            if normalized.len() < 3 {
                continue;
            }
            let pattern = normalized
                .split(['\\', '/'])
                .map(regex::escape)
                .collect::<Vec<_>>()
                .join(r"[\\/]+");
            if let Ok(regex) = Regex::new(&format!("(?i){pattern}")) {
                patterns.push((regex, to.clone()));
            }
        }
        Self {
            roots:patterns,
            credential:Regex::new(r#"(?i)(\b(?:(?:access[_-]?|refresh[_-]?)?token|api[_-]?key|authorization|password|passwd|secret)[\"']?\s*[=:]\s*[\"']?)[^\s\"'&,;}]+"#).unwrap(),
            bearer:Regex::new(r"(?i)\b(?:Bearer|Basic)\s+[A-Za-z0-9._~+/-]+=*").unwrap(),
            url_credentials:Regex::new(r"(?i)(https?://)[^/\s:@]+:[^/\s@]+@").unwrap(),
        }
    }
    fn text(&self, text: &str) -> String {
        let mut output = text.to_string();
        for (pattern, replacement) in &self.roots {
            output = pattern
                .replace_all(&output, regex::NoExpand(replacement))
                .into_owned();
        }
        output = self
            .url_credentials
            .replace_all(&output, "${1}[redacted]@")
            .into_owned();
        output = self
            .bearer
            .replace_all(&output, "Bearer [redacted]")
            .into_owned();
        self.credential
            .replace_all(&output, "${1}[redacted]")
            .into_owned()
    }
    fn value(&self, value: Value) -> Value {
        match value {
            Value::String(s) => Value::String(self.text(&s)),
            Value::Array(v) => Value::Array(v.into_iter().map(|v| self.value(v)).collect()),
            Value::Object(map) => Value::Object(
                map.into_iter()
                    .map(|(key, value)| {
                        let lowered = key.to_ascii_lowercase();
                        let value = if [
                            "token",
                            "password",
                            "passwd",
                            "secret",
                            "api_key",
                            "apikey",
                            "authorization",
                        ]
                        .iter()
                        .any(|needle| lowered.contains(needle))
                        {
                            Value::String("[redacted]".into())
                        } else {
                            self.value(value)
                        };
                        (self.text(&key), value)
                    })
                    .collect(),
            ),
            other => other,
        }
    }
}

fn bounded_value(value: Value, limit: usize) -> Value {
    let text = value.to_string();
    if text.len() <= limit {
        value
    } else {
        json!({"truncated":true,"excerpt":clip(&text,limit.saturating_sub(128)/2)})
    }
}
fn merge_value(target: &mut Value, update: Value) {
    match (target, update) {
        (Value::Object(target), Value::Object(update)) => {
            for (key, value) in update {
                if let Some(existing) = target.get_mut(&key) {
                    merge_value(existing, value);
                } else {
                    target.insert(key, value);
                }
            }
        }
        (target, update) => *target = update,
    }
}
fn clip(text: &str, limit: usize) -> String {
    let mut end = limit.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}
fn bounded_text(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.into();
    }
    let marker = "\n# diagnostics: middle bytes omitted by capture limit\n";
    if limit <= marker.len() + 16 {
        return clip(marker, limit);
    }
    let body = limit - marker.len();
    let head = clip(text, body / 4);
    let mut tail_start = text.len() - (body - head.len());
    while !text.is_char_boundary(tail_start) {
        tail_start += 1;
    }
    format!("{head}{marker}{}", &text[tail_start..])
}
fn find_driver(value: &Value) -> Option<&Value> {
    if let Value::Object(map) = value {
        for (key, value) in map {
            if key.to_ascii_lowercase().contains("driver") && !value.is_null() {
                return Some(value);
            }
        }
        for value in map.values() {
            if let Some(found) = find_driver(value) {
                return Some(found);
            }
        }
    }
    None
}
fn hex_hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u64::MAX as u128) as u64
}

fn safe_zip_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        && !name.starts_with('.')
        && !name.contains("..")
}
fn safe_archive_entry_name(name: &str) -> bool {
    safe_zip_name(name) || (name.len() <= 160 && evidence_file(name))
}
fn session_name(name: &str) -> bool {
    let parts: Vec<_> = name.split('-').collect();
    parts.len() == 4
        && parts[0] == "session"
        && parts[1].len() == 16
        && parts[2].len() == 8
        && parts[3].len() == 8
        && parts[1..]
            .iter()
            .all(|p| p.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn is_link(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    false
}
fn checked_path(root: &Path, relative: &Path, allow_missing: bool) -> Result<PathBuf, String> {
    if relative.as_os_str().is_empty()
        || relative
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err("Diagnostics path must be a plain relative path".into());
    }
    let root_meta = fs::symlink_metadata(root).map_err(err)?;
    if is_link(&root_meta) || !root_meta.is_dir() {
        return Err("Diagnostics root is not an ordinary directory".into());
    }
    let mut current = root.to_path_buf();
    let count = relative.components().count();
    for (index, component) in relative.components().enumerate() {
        current.push(component.as_os_str());
        match fs::symlink_metadata(&current) {
            Ok(meta) if is_link(&meta) => {
                return Err("Symlink/reparse diagnostics sources are excluded".into())
            }
            Ok(meta) if index + 1 < count && !meta.is_dir() => {
                return Err("Diagnostics path component is not a directory".into())
            }
            Ok(meta) if index + 1 == count && !meta.is_file() => {
                return Err("Diagnostics source is not an ordinary file".into())
            }
            Ok(_) => {}
            Err(e)
                if allow_missing && index + 1 == count && e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(err(e)),
        }
    }
    Ok(current)
}
fn verify_open_file(root: &Path, file: &File) -> Result<(), String> {
    if !file.metadata().map_err(err)?.is_file() || is_link(&file.metadata().map_err(err)?) {
        return Err("Diagnostics source is not an ordinary file".into());
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;
        let actual = fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).map_err(err)?;
        if !actual.starts_with(root) {
            return Err("Opened diagnostics file escaped its approved root".into());
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
        use windows::Win32::{
            Foundation::HANDLE,
            Storage::FileSystem::{GetFinalPathNameByHandleW, FILE_NAME_NORMALIZED},
        };
        let mut buffer = vec![0u16; 32768];
        let len = unsafe {
            GetFinalPathNameByHandleW(
                HANDLE(file.as_raw_handle()),
                &mut buffer,
                FILE_NAME_NORMALIZED,
            )
        } as usize;
        if len == 0 || len >= buffer.len() {
            return Err("Cannot verify opened diagnostics file path".into());
        }
        let actual = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..len]));
        let approved = fs::canonicalize(root).map_err(err)?;
        if !actual.starts_with(&approved) {
            return Err("Opened diagnostics file escaped its approved root".into());
        }
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = root;
        return Err("Safe diagnostics handle verification is unavailable on this platform".into());
    }
    Ok(())
}
fn safe_open(root: &Path, relative: &Path) -> Result<File, String> {
    let path = checked_path(root, relative, false)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NOFOLLOW | O_NONBLOCK: a raced FIFO/device must not block capture before handle validation.
        options.custom_flags(0x20000 | 0x800);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x00200000);
    }
    let file = options.open(path).map_err(err)?;
    verify_open_file(root, &file)?;
    Ok(file)
}
fn safe_create(root: &Path, relative: &Path, append: bool) -> Result<File, String> {
    let path = checked_path(root, relative, true)?;
    let mut options = OpenOptions::new();
    options.write(true);
    if append {
        options.create(true).append(true);
    } else {
        options.create_new(true);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(0x20000 | 0x800).mode(0o600);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x00200000);
    }
    let file = options.open(path).map_err(err)?;
    verify_open_file(root, &file)?;
    Ok(file)
}
fn read_bounded(
    root: &Path,
    relative: &Path,
    limit: usize,
) -> Result<(Vec<u8>, u64, bool), String> {
    let mut file = safe_open(root, relative)?;
    let size = file.metadata().map_err(err)?.len();
    read_bounded_file(&mut file, size, limit)
}

fn line_stream(name: &str) -> bool {
    name.ends_with(".csv") || name.ends_with(".jsonl") || name.ends_with(".log")
}

fn read_archive_source(root: &Path, name: &str, limit: usize, live: bool)
    -> Result<(Vec<u8>, u64, bool, bool), String>
{
    if !live {
        return read_bounded(root, Path::new(name), limit).map(|(bytes, size, clipped)| (bytes, size, clipped, false));
    }
    let mut file = safe_open(root, Path::new(name))?;
    let before = file.metadata().map_err(err)?;
    let (mut bytes, original, mut truncated) = read_bounded_file(&mut file, before.len(), limit)?;
    let after = file.metadata().map_err(err)?;
    let changed = before.len() != after.len() || before.modified().ok() != after.modified().ok();
    if !line_stream(name) && changed {
        return Err("Published structured evidence changed during live snapshot; deferred to a later report".into());
    }
    if line_stream(name) && !bytes.is_empty() && bytes.last() != Some(&b'\n') {
        let complete = bytes.iter().rposition(|&byte| byte == b'\n').map_or(0, |at| at + 1);
        bytes.truncate(complete);
        truncated = true;
    }
    Ok((bytes, original, truncated, changed))
}

fn read_bounded_file(file: &mut File, size: u64, limit: usize) -> Result<(Vec<u8>, u64, bool), String> {
    if size <= limit as u64 {
        let mut bytes = Vec::with_capacity(size as usize);
        (&mut *file)
            .take(size)
            .read_to_end(&mut bytes)
            .map_err(err)?;
        return Ok((bytes, size, false));
    }
    let marker = format!("\n# diagnostics: omitted middle bytes (original size {size})\n");
    let body = limit.saturating_sub(marker.len());
    let head_len = body / 4;
    let tail_len = body - head_len;
    let mut bytes = vec![0; head_len];
    file.read_exact(&mut bytes).map_err(err)?;
    bytes.extend_from_slice(marker.as_bytes());
    file.seek(SeekFrom::Start(size - tail_len as u64))
        .map_err(err)?;
    (&mut *file)
        .take(tail_len as u64)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    bytes.truncate(limit);
    Ok((bytes, size, true))
}
fn append_bounded(root: &Path, name: &str, bytes: &[u8], limit: u64) -> Result<bool, String> {
    let mut file = safe_create(root, Path::new(name), true)?;
    let len = file.metadata().map_err(err)?.len();
    if len.saturating_add(bytes.len() as u64) > limit {
        return Ok(false);
    }
    file.write_all(bytes).map_err(err)?;
    file.sync_data().map_err(err)?;
    Ok(true)
}
fn remove_regular_if_exists(root: &Path, relative: &Path) -> Result<(), String> {
    let path = root.join(relative);
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(err(e)),
        Ok(meta) if is_link(&meta) || !meta.is_file() => {
            Err("Refusing to remove non-regular diagnostics file".into())
        }
        Ok(_) => {
            checked_path(root, relative, false)?;
            fs::remove_file(path).map_err(err)
        }
    }
}
fn atomic_write(root: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    if !safe_zip_name(name) {
        return Err("Unsafe diagnostics metadata filename".into());
    }
    let temp = format!("{name}.partial");
    remove_regular_if_exists(root, Path::new(&temp))?;
    let mut file = safe_create(root, Path::new(&temp), false)?;
    file.write_all(bytes).map_err(err)?;
    file.sync_all().map_err(err)?;
    drop(file);
    checked_path(root, Path::new(name), true)?;
    fs::rename(root.join(temp), root.join(name)).map_err(err)?;
    sync_directory(root);
    Ok(())
}
fn sync_directory(root: &Path) {
    #[cfg(unix)]
    {
        if let Ok(file) = File::open(root) {
            let _ = file.sync_all();
        }
    }
    #[cfg(not(unix))]
    {
        let _ = root;
    }
}
fn session_directories(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut dirs: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            if !session_name(&name.to_string_lossy()) {
                return None;
            }
            let meta = fs::symlink_metadata(entry.path()).ok()?;
            (meta.is_dir() && !is_link(&meta)).then(|| entry.path())
        })
        .collect();
    dirs.sort();
    dirs
}
fn read_record(root: &Path, directory: &Path) -> Result<SessionRecord, String> {
    let relative = directory
        .strip_prefix(root)
        .map_err(err)?
        .join("session.json");
    let (bytes, _, truncated) = read_bounded(root, &relative, MAX_SESSION_BYTES)?;
    if truncated {
        return Err("Oversized session metadata".into());
    }
    let record: SessionRecord = serde_json::from_slice(&bytes).map_err(err)?;
    if record.version != 1
        || !session_name(&record.session_id)
        || directory.file_name() != Some(std::ffi::OsStr::new(&record.session_id))
    {
        return Err("Invalid diagnostics session identity".into());
    }
    if record.children.len() > 32 {
        return Err("Too many process identities".into());
    }
    Ok(record)
}

fn live_archive_name(id: &str, sequence: u64) -> String {
    format!("{id}-live-{sequence:016x}.zip")
}

fn live_archive_identity(name: &str) -> Option<(&str, u64)> {
    let (id, sequence) = name.strip_suffix(".zip")?.rsplit_once("-live-")?;
    if !session_name(id) || sequence.len() != 16 || !sequence.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let sequence = u64::from_str_radix(sequence, 16).ok()?;
    (sequence != 0).then_some((id, sequence))
}

fn live_archives(root: &Path) -> Vec<(String, u64, PathBuf)> {
    let Ok(entries) = fs::read_dir(root) else { return Vec::new(); };
    entries.flatten().filter_map(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        let (id, sequence) = live_archive_identity(&name)?;
        safe_archive(root, &entry.path()).then(|| (id.to_owned(), sequence, entry.path()))
    }).collect()
}

fn retain_live_snapshots(root: &Path, id: &str, keep: usize) {
    let mut snapshots: Vec<_> = live_archives(root).into_iter().filter(|(owner, _, _)| owner == id).collect();
    snapshots.sort_by_key(|(_, sequence, _)| std::cmp::Reverse(*sequence));
    for (_, _, path) in snapshots.into_iter().skip(keep) {
        if let Ok(relative) = path.strip_prefix(root) { let _ = remove_regular_if_exists(root, relative); }
    }
}

fn retain_live_reports_globally(root: &Path) {
    let mut snapshots = live_archives(root);
    snapshots.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    for (_, _, path) in snapshots.into_iter().skip(MAX_COMPLETED * MAX_LIVE_SNAPSHOTS) {
        if let Ok(relative) = path.strip_prefix(root) { let _ = remove_regular_if_exists(root, relative); }
    }
}

fn remove_live_partials(root: &Path, id: &str) {
    let Ok(entries) = fs::read_dir(root) else { return; };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.strip_suffix(".partial").and_then(live_archive_identity).is_some_and(|(owner, _)| owner == id) {
            let _ = remove_regular_if_exists(root, Path::new(&name));
        }
    }
}

fn safe_archive(root: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(root) else {
        return false;
    };
    let Ok(file) = safe_open(root, relative) else {
        return false;
    };
    if !file
        .metadata()
        .map(|m| m.len() > 22 && m.len() <= MAX_ARCHIVE_BYTES)
        .unwrap_or(false)
    {
        return false;
    }
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return false;
    };
    if archive.len() > MAX_ARCHIVE_ENTRIES || !archive.file_names().all(safe_archive_entry_name) {
        return false;
    }
    let Ok(manifest) = archive.by_name("manifest.json") else {
        return false;
    };
    if manifest.size() > MAX_MANIFEST_BYTES as u64 {
        return false;
    }
    let mut bytes = Vec::new();
    if manifest
        .take((MAX_MANIFEST_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() > MAX_MANIFEST_BYTES
    {
        return false;
    }
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return false;
    };
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    if let Some((id, sequence)) = live_archive_identity(name) {
        value.get("session_id").and_then(Value::as_str) == Some(id)
            && value.get("report_kind").and_then(Value::as_str) == Some("live_snapshot")
            && value.pointer("/live_snapshot/sequence").and_then(Value::as_u64) == Some(sequence)
    } else {
        let Some(id) = name.strip_suffix(".zip").filter(|id| session_name(id)) else { return false; };
        value.get("session_id").and_then(Value::as_str) == Some(id)
            && value.get("report_kind").and_then(Value::as_str) != Some("live_snapshot")
    }
}
fn retain_completed(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut archives: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let id = name.strip_suffix(".zip")?;
            if !session_name(id) || !safe_archive(root, &entry.path()) {
                return None;
            }
            Some((id.to_owned(), entry.path()))
        })
        .collect();
    archives.sort_by(|a, b| b.0.cmp(&a.0));
    for (id, path) in archives.into_iter().skip(MAX_COMPLETED) {
        if fs::remove_file(path).is_err() {
            continue;
        }
        retain_live_snapshots(root, &id, 0);
        remove_live_partials(root, &id);
        let directory = root.join(id);
        if fs::symlink_metadata(&directory)
            .map(|m| m.is_dir() && !is_link(&m))
            .unwrap_or(false)
        {
            let mut names: Vec<_> = source_specs().into_iter().map(|s| s.name).collect();
            names.extend([
                "session.json".into(),
                "session.json.partial".into(),
                "crashes.log.partial".into(),
            ]);
            for name in names {
                let _ = remove_regular_if_exists(&directory, Path::new(&name));
            }
            // The same closed allowlist governs collection and retirement. Never recursively
            // remove an evidence directory containing unknown, active or reparse entries.
            let inventory = discover_evidence(&directory);
            let mut folders = std::collections::BTreeSet::new();
            for source in inventory.sources {
                let relative = Path::new(&source.name);
                if safe_open(&directory, relative).is_ok() {
                    let _ = remove_regular_if_exists(&directory, relative);
                }
                let mut parent = relative.parent();
                while let Some(path) = parent.filter(|p| !p.as_os_str().is_empty()) {
                    folders.insert(path.to_path_buf());
                    parent = path.parent();
                }
            }
            let mut folders: Vec<_> = folders.into_iter().collect();
            folders.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
            for relative in folders {
                let path = directory.join(relative);
                if fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir() && !is_link(&m)) {
                    let _ = fs::remove_dir(path);
                }
            }
            // Unknown files and subdirectories are never traversed or removed.
            let _ = fs::remove_dir(directory);
        }
    }
}

fn process_identity(pid: u32) -> ProcessIdentity {
    match observe_process(pid) {
        ProcessObservation::Running(identity) => identity,
        _ => ProcessIdentity {
            pid,
            birth: None,
            executable_hash: None,
        },
    }
}

#[cfg(target_os = "linux")]
fn observe_process(pid: u32) -> ProcessObservation {
    let path = PathBuf::from(format!("/proc/{pid}"));
    let stat = match fs::read_to_string(path.join("stat")) {
        Ok(stat) => stat,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return ProcessObservation::Gone,
        Err(_) => return ProcessObservation::Unknown,
    };
    let Some((_, tail)) = stat.rsplit_once(')') else {
        return ProcessObservation::Unknown;
    };
    let fields: Vec<_> = tail.split_whitespace().collect();
    if fields.first() == Some(&"Z") {
        return ProcessObservation::Gone;
    }
    let (Some(start), Ok(exe), Ok(boot)) = (
        fields.get(19),
        fs::read_link(path.join("exe")),
        fs::read_to_string("/proc/sys/kernel/random/boot_id"),
    ) else {
        return ProcessObservation::Unknown;
    };
    ProcessObservation::Running(ProcessIdentity {
        pid,
        birth: Some(format!("{}:{start}", boot.trim())),
        executable_hash: Some(hex_hash(exe.to_string_lossy().as_bytes())),
    })
}

#[cfg(windows)]
fn observe_process(pid: u32) -> ProcessObservation {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject,
        PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    };
    struct ProcessHandle(HANDLE);
    impl Drop for ProcessHandle {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    let handle = match unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            false,
            pid,
        )
    } {
        Ok(handle) => ProcessHandle(handle),
        Err(error) if error.code().0 as u32 == 0x80070057 => return ProcessObservation::Gone,
        Err(_) => return ProcessObservation::Unknown,
    };
    match unsafe { WaitForSingleObject(handle.0, 0) } {
        WAIT_OBJECT_0 => return ProcessObservation::Gone,
        WAIT_TIMEOUT => {}
        _ => return ProcessObservation::Unknown,
    }
    let (mut created, mut exited, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    if unsafe { GetProcessTimes(handle.0, &mut created, &mut exited, &mut kernel, &mut user) }
        .is_err()
    {
        return ProcessObservation::Unknown;
    }
    let mut buffer = vec![0u16; 32768];
    let mut len = buffer.len() as u32;
    if unsafe {
        QueryFullProcessImageNameW(
            handle.0,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
    }
    .is_err()
    {
        return ProcessObservation::Unknown;
    }
    let exe = String::from_utf16_lossy(&buffer[..len as usize]).to_lowercase();
    let birth = ((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64;
    ProcessObservation::Running(ProcessIdentity {
        pid,
        birth: Some(format!("{birth:016x}")),
        executable_hash: Some(hex_hash(exe.as_bytes())),
    })
}

#[cfg(not(any(target_os = "linux", windows)))]
fn observe_process(_: u32) -> ProcessObservation {
    ProcessObservation::Unknown
}

#[cfg(test)]
#[path = "diagnostics/tests.rs"]
mod tests;
