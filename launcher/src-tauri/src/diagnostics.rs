//! Local, bounded diagnostics capture. No network access and no arbitrary-file collection.
//!
//! A session contains only launcher-owned logs and engine-owned CSV/JSON captures. A finished
//! archive is exposed only after ZIP finalization, fsync, size verification and atomic rename.
//! Public methods return errors so a diagnostics failure never has to terminate the game.

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use zip::write::SimpleFileOptions;

const KIB: usize = 1024;
const MIB: usize = 1024 * KIB;
pub const MAX_ARCHIVE_BYTES: u64 = 16 * MIB as u64;
const MAX_PAYLOAD_BYTES: usize = 14 * MIB;
const MAX_METADATA_BYTES: usize = 128 * KIB;
const MAX_SESSION_BYTES: usize = 256 * KIB;
const MAX_EVENT_BYTES: u64 = 256 * KIB as u64;
const MAX_COMPLETED: usize = 8;
static UNIQUE: AtomicU64 = AtomicU64::new(0);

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
        let result = self.finish_inner(outcome);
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

fn recover_with(
    root: &Path,
    redactions: &[(String, String)],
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
        for identity in std::iter::once(&record.launcher).chain(&record.children) {
            match observe(identity.pid) {
                ProcessObservation::Gone => {}
                ProcessObservation::Unknown => uncertain = true,
                ProcessObservation::Running(actual) => {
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
        let session = DiagnosticsSession {
            root: root.clone(),
            directory,
            record: Mutex::new(record),
            redactor: Redactor::new(redactions),
            finishing: AtomicBool::new(false),
        };
        let result = session.finish(json!({
            "kind":"recovered_after_abrupt_exit", "last_stage":previous_stage,
            "exit_code":null, "note":"No exit callback was recorded; final CSV/log rows may be incomplete."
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
    DiagnosticsStatus {
        session_id: record.session_id.clone(),
        state: if ready {
            "ready".into()
        } else {
            record.state.clone()
        },
        archive_path: ready.then(|| archive.to_string_lossy().into_owned()),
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
                    limit: 512 * KIB,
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
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut entries = Vec::new();
    let mut remaining = MAX_PAYLOAD_BYTES;
    let capture_error = record
        .termination
        .as_ref()
        .and_then(|v| v.get("captureError"))
        .is_some_and(|v| !v.is_null() && v.as_str() != Some(""));
    let metadata_truncated =
        record.metadata.get("truncated").and_then(Value::as_bool) == Some(true);
    let mut partial = record.recovered
        || record.dropped_events != 0
        || record.error.is_some()
        || capture_error
        || metadata_truncated;
    let metadata =
        serde_json::to_vec_pretty(&redactor.value(record.metadata.clone())).map_err(err)?;
    remaining = remaining.saturating_sub(metadata.len());
    files.push(("metadata.json".into(), metadata));
    for spec in source_specs() {
        let mut report = EntryReport {
            name: spec.name.clone(),
            priority: spec.priority,
            state: "missing".into(),
            source_bytes: 0,
            included_bytes: 0,
            sha256: None,
            detail: None,
        };
        match read_bounded(directory, Path::new(&spec.name), spec.limit) {
            Ok((bytes, original, mut truncated)) => {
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
                    report.state = if truncated { "truncated" } else { "included" }.into();
                    report.included_bytes = included.len();
                    report.sha256 = Some(hex_hash(included.as_bytes()));
                    if invalid_json {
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
    let (frame_coverage, coverage_has_loss) = frame_coverage(&files);
    partial |= coverage_has_loss;
    let completeness = if partial { "partial" } else { "complete" };
    let final_ms = now_ms();
    let manifest = json!({
        "schema_version":1,"session_id":record.session_id,"created_unix_ms":record.created_unix_ms,
        "last_heartbeat_unix_ms":record.heartbeat_unix_ms,"finalized_unix_ms":final_ms,
        "last_stage":record.stage,"termination":record.termination,"last_checkpoint":record.last_checkpoint,
        "completeness":completeness,"recovered_after_abrupt_exit":record.recovered,
        "capture_scope":"bounded_snapshot","archive_completeness":completeness,
        "completeness_semantics":"Completeness of the requested bounded archive sources, not proof of full-session frame coverage.",
        "frame_coverage":frame_coverage,
        "event_records_dropped":record.dropped_events,"hard_archive_byte_limit":MAX_ARCHIVE_BYTES,
        "capture_error":record.error,
        "metadata_truncated":metadata_truncated,
        "uncompressed_payload_budget":MAX_PAYLOAD_BYTES,"entries":entries,
        "privacy":{"scope":"Allowlisted launcher/engine diagnostic text only",
            "redaction":"Known paths plus common credential/token patterns. Review before sharing; redaction is not a guarantee of anonymity.",
            "redaction_limitations":["Raw log rotation boundaries and truncated excerpts can remove context needed to recognize a path or credential.","Unknown sensitive values and unrecognized credential formats may remain."],
            "excluded":["game assets","save files","memory dumps","environment variables","unknown files"],
            "network_upload":false},
        "measurement_notes":["GPU busy in existing overlays may be a queue-duration estimate, not GPU timestamp duration.",
            "CPU GPU-wait time overlaps queued GPU work; do not add it to GPU duration.",
            "Shared GPU memory allocation is not evidence of PCIe transfer rate or paging by itself.",
            "CSV files may end with a partial row after an abrupt exit. Use summary generation/sequence fields when ordering rotations."]
    });
    let manifest = redactor.value(manifest);
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(err)?;
    if manifest_bytes.len() > 128 * KIB {
        return Err("Diagnostics manifest limit reached".into());
    }
    files.push(("manifest.json".into(), manifest_bytes));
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
        "LEILA LOCAL DIAGNOSTICS\n\nSession: {}\nArchive completeness (bounded snapshot): {}\nLast launcher capture heartbeat (Unix ms): {}\nFinalized (Unix ms): {}\nLast stage: {}\nTermination: {}\nRecovered after abrupt exit: {}\nDriver metadata: {}\nFrame coverage: {}\n\n\
         Read manifest.json for every included, missing, rejected, truncated or budget-omitted entry.\n\
         Read frame-summary.json for frame counts, rotation order, timestamp coverage and lost samples.\n\
         This is a bounded record, not a full execution trace. CSV/log endings may be partial after a crash.\n\
         Archive completeness does not mean that the entire game session or its final frames were captured.\n\
         A recording engine summary is a periodic checkpoint; only stopped confirms a terminal checkpoint.\n\
         Frame files retain engine-selected first/worst samples and a bounded rotating history.\n\
         Logs may contain only their beginning and end; truncation is explicit.\n\
         No game assets, saves, memory dumps, environment dump or automatic upload are included.\n\
         Known path and common credential patterns are redacted. Review this archive before sharing.\n\
         Raw log rotation and truncation can remove context needed to recognize a path or credential.\n\
         A 16 MiB hard ZIP limit includes the central directory. Higher-priority capture data wins.\n\
         GPU queue estimates and CPU wait intervals overlap; never add them as independent costs.\n",
        record.session_id,completeness,record.heartbeat_unix_ms,final_ms,record.stage,termination,record.recovered,driver,frame_coverage,
    );
    files.insert(
        0,
        ("README.txt".into(), redactor.text(&readme).into_bytes()),
    );
    let name = format!("{}.zip", record.session_id);
    let partial_name = format!("{name}.partial");
    let final_path = root.join(&name);
    let partial_path = root.join(&partial_name);
    if safe_archive(root, &final_path) {
        return Ok((final_path, completeness.into()));
    }
    remove_regular_if_exists(root, Path::new(&partial_name))?;
    let archive_file = safe_create(root, Path::new(&partial_name), false)?;
    let result = (|| -> Result<(), String> {
        let mut zip = zip::ZipWriter::new(CappedWriter::new(archive_file, MAX_ARCHIVE_BYTES));
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o600);
        for (entry, bytes) in files {
            if !safe_zip_name(&entry) {
                return Err("Unsafe ZIP entry name".into());
            }
            zip.start_file(entry, options).map_err(err)?;
            zip.write_all(&bytes).map_err(err)?;
        }
        let mut writer = zip.finish().map_err(err)?;
        writer.flush().map_err(err)?;
        writer.inner.sync_all().map_err(err)?;
        if writer.inner.metadata().map_err(err)?.len() > MAX_ARCHIVE_BYTES {
            return Err("ZIP exceeds its hard byte limit".into());
        }
        drop(writer);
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
}
impl<W> CappedWriter<W> {
    fn new(inner: W, cap: u64) -> Self {
        Self { inner, cap }
    }
}
impl<W: Write + Seek> Write for CappedWriter<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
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
        self.inner.flush()
    }
}
impl<W: Write + Seek> Seek for CappedWriter<W> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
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
    if size <= limit as u64 {
        let mut bytes = Vec::with_capacity(size as usize);
        (&mut file)
            .take(limit as u64)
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
    (&mut file)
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
    if archive.len() > 40 || !archive.file_names().all(safe_zip_name) {
        return false;
    }
    let Ok(manifest) = archive.by_name("manifest.json") else {
        return false;
    };
    if manifest.size() > 128 * KIB as u64 {
        return false;
    }
    let mut bytes = Vec::new();
    if manifest
        .take((128 * KIB + 1) as u64)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() > 128 * KIB
    {
        return false;
    }
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return false;
    };
    let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    value.get("session_id").and_then(Value::as_str) == Some(id)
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
