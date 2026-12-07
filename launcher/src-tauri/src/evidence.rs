//! Launcher-owned evidence policy and safe, explicit helper invocations.
//! These budgets cover evidence, not game assets or the ordinary shader cache.

use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(crate) const RAW_BYTES: u64 = 224 * 1024 * 1024;
pub(crate) const STAGING_BYTES: u64 = 64 * 1024 * 1024;
pub(crate) const CPU_BYTES: u64 = 128 * 1024 * 1024;
pub(crate) const SHADER_BYTES: u64 = 128 * 1024 * 1024;
pub(crate) const ARCHIVE_BYTES: u64 = 448 * 1024 * 1024;
const MIN_FREE_MB: u64 = 1024;
const MAX_CAPTURES: usize = 1;

pub(crate) struct Prepared {
    pub environment: Vec<(String, String)>,
    pub report: Value,
}

pub(crate) fn prepare(session: &Path, free_mb: Option<u64>) -> Result<Prepared, String> {
    let root = session.join("evidence");
    directory(&root)?;
    let record = free_mb.is_none_or(|free| free >= MIN_FREE_MB);
    let mut environment = vec![("LEILA_EVIDENCE_DIR".into(), root.to_string_lossy().into_owned())];
    if record {
        let replay = root.join("replay");
        directory(&replay)?;
        environment.extend([
            ("LEILA_RECORD".into(), replay.to_string_lossy().into_owned()),
            // The existing recorder arms after this elapsed time and waits for
            // complete subsequent command recordings. This is not a retroactive
            // capture of the preceding slow frame.
            ("LEILA_RECORD_AT".into(), "15".into()),
            ("LEILA_RECORD_FRAMES".into(), "1".into()),
            ("LEILA_RECORD_MAX_BYTES".into(), RAW_BYTES.to_string()),
            ("LEILA_RECORD_STAGING_BYTES".into(), STAGING_BYTES.to_string()),
            ("LEILA_RECORD_CPU_BYTES".into(), CPU_BYTES.to_string()),
        ]);
    }
    let report = json!({
        "schema": 1,
        "automatic": true,
        "network_upload": false,
        "state": "collecting",
        "archive_max_bytes": ARCHIVE_BYTES,
        "shader_payload_max_bytes": SHADER_BYTES,
        "raw_capture_max_bytes": RAW_BYTES,
        "capture_staging_bytes": STAGING_BYTES,
        "capture_cpu_snapshot_max_bytes": CPU_BYTES,
        "record_after_seconds": 15,
        "trigger_scope": "elapsed time from recorder/device startup, followed by a complete subsequent command recording; initial workload capture, not adaptive hotspot selection",
        "record_frames": 1,
        "free_disk_mb_at_start": free_mb,
        "resource_recording_enabled": record,
        "live_fps_comparison_valid": false,
        "live_fps_acceptance_eligible": false,
        "timing_scope": "capture_instrumented",
        "live_fps_comparison_note": "This is an evidence session. Shader export and an intrusive GPU snapshot can change its timing; use the independently reported replay measurements only within their declared coverage.",
        "resource_recording_disabled_reason": if record { None } else { Some("less than 1024 MB free; shader evidence remains enabled") },
        "captures": [],
        "scope": "Actual selected original/translated shader binaries and bounded host GPU capture data. Capture alters scheduling; ordinary session frame statistics are not replay timings. An incomplete resource capture is still evidence, but is not an independently replayable equivalent workload.",
    });
    save(&root, &report)?;
    Ok(Prepared { environment, report })
}

fn directory(path: &Path) -> Result<(), String> {
    match std::fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            if plain_directory(path) { Ok(()) } else { Err("evidence directory is not a regular managed directory".into()) }
        }
        Err(error) => Err(format!("could not prepare evidence directory: {error}")),
    }
}

fn reparse(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    { metadata.file_type().is_symlink() }
}

fn plain_directory(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir() && !reparse(&metadata))
}

pub(crate) fn plain_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file() && !reparse(&metadata))
}

pub(crate) fn captures(root: &Path) -> Result<Vec<PathBuf>, String> {
    if !plain_directory(root) { return Err("evidence root is missing or is not a regular managed directory".into()); }
    let replay = root.join("replay");
    if !replay.exists() { return Ok(Vec::new()); }
    if !plain_directory(&replay) { return Err("replay evidence directory is not a regular managed directory".into()); }
    // Only the one capture requested by this launcher is executed. Do not let a
    // directory inventory turn into an unbounded queue of GPU jobs.
    let mut out = Vec::new();
    for n in 1..=MAX_CAPTURES {
        let candidate = replay.join(format!("capture-{n}"));
        if plain_directory(&candidate) && plain_file(&candidate.join("frame.bin")) { out.push(candidate); }
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Job { Export, Replay }

impl Job {
    pub fn label(self) -> &'static str {
        match self { Self::Export => "export", Self::Replay => "analysis" }
    }
    pub fn timeout(self) -> Duration {
        match self { Self::Export => Duration::from_secs(30), Self::Replay => Duration::from_secs(90) }
    }
    pub fn arguments(self, capture: &Path) -> Vec<OsString> {
        let mut args = vec!["replay".into(), capture.as_os_str().to_owned()];
        match self {
            Self::Export => args.extend(["--export-evidence".into(), capture.as_os_str().to_owned()]),
            Self::Replay => args.extend([
                "--report-json".into(), capture.join("analysis.json").into_os_string(),
                "--require-complete".into(), "--no-merge".into(),
                "--timing".into(), "detailed".into(), "--loops".into(), "3".into(),
            ]),
        }
        args
    }
}

pub(crate) fn load(root: &Path) -> Value {
    let path = root.join("collection.json");
    if plain_directory(root) && plain_file(&path) && std::fs::metadata(&path).is_ok_and(|m| m.len() <= 256 * 1024) {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
                if value.is_object() { return value; }
            }
        }
    }
    json!({"schema":1,"automatic":true,"network_upload":false,"state":"missing_start_metadata","captures":[]})
}

pub(crate) fn save(root: &Path, report: &Value) -> Result<(), String> {
    if !plain_directory(root) { return Err("cannot write outside the managed evidence directory".into()); }
    let bytes = serde_json::to_vec_pretty(report).map_err(|error| error.to_string())?;
    if bytes.len() > 256 * 1024 { return Err("evidence collection summary exceeds its bounded metadata allowance".into()); }
    let temporary = root.join("collection.partial");
    if std::fs::symlink_metadata(&temporary).is_ok_and(|m| reparse(&m) || !m.is_file()) {
        return Err("evidence summary temporary file is not a regular file".into());
    }
    std::fs::write(&temporary, bytes).map_err(|error| format!("could not save evidence summary: {error}"))?;
    std::fs::rename(temporary, root.join("collection.json")).map_err(|error| format!("could not publish evidence summary: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("leila-evidence-policy-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            std::fs::create_dir(&path).unwrap(); Self(path)
        }
    }
    impl Drop for Directory { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

    #[test]
    fn ordinary_launch_explicitly_enables_real_evidence_without_shader_preload_or_game_quality_changes() {
        let d = Directory::new(); let p = prepare(&d.0, Some(4096)).unwrap();
        let get = |key| p.environment.iter().find(|(k,_)| k == key).map(|(_,v)|v.as_str());
        assert!(get("LEILA_EVIDENCE_DIR").is_some());
        assert!(get("LEILA_RECORD").is_some());
        assert_eq!(get("LEILA_RECORD_AT"),Some("15"));
        assert_eq!(get("LEILA_RECORD_FRAMES"),Some("1"));
        assert!(get("LEILA_PRELOAD").is_none());
        assert!(p.environment.iter().all(|(k,_)| k=="LEILA_EVIDENCE_DIR" || k.starts_with("LEILA_RECORD")));
        assert_eq!(load(&d.0.join("evidence"))["resource_recording_enabled"],true);
    }

    #[test]
    fn low_storage_preserves_shader_export_and_explains_missing_resource_capture() {
        let d=Directory::new(); let p=prepare(&d.0,Some(512)).unwrap();
        assert!(p.environment.iter().any(|(k,_)|k=="LEILA_EVIDENCE_DIR"));
        assert!(!p.environment.iter().any(|(k,_)|k=="LEILA_RECORD"));
        assert_eq!(p.report["resource_recording_enabled"],false);
        assert!(p.report["resource_recording_disabled_reason"].as_str().unwrap().contains("1024"));
    }

    #[test]
    fn only_managed_completed_frame_manifests_become_helper_jobs() {
        let d=Directory::new(); prepare(&d.0,None).unwrap(); let root=d.0.join("evidence");
        let first=root.join("replay/capture-1");std::fs::create_dir(&first).unwrap();
        assert!(captures(&root).unwrap().is_empty());
        std::fs::write(first.join("frame.bin"),[]).unwrap();
        for name in ["capture-2","capture-999999999999","external"] {
            let p=root.join("replay").join(name);std::fs::create_dir(&p).unwrap();std::fs::write(p.join("frame.bin"),[]).unwrap();
        }
        assert_eq!(captures(&root).unwrap(),vec![first]);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_capture_and_summary_are_rejected() {
        use std::os::unix::fs::symlink;
        let d=Directory::new();let other=Directory::new();prepare(&d.0,None).unwrap();let root=d.0.join("evidence");
        std::fs::write(other.0.join("frame.bin"),[]).unwrap();
        symlink(&other.0,root.join("replay/capture-1")).unwrap();
        assert!(captures(&root).unwrap().is_empty());
        symlink(other.0.join("must-not-write"),root.join("collection.partial")).unwrap();
        assert!(save(&root,&json!({"x":1})).is_err());
        assert!(!other.0.join("must-not-write").exists());
    }

    #[test]
    fn replay_requires_complete_capture_and_preserves_commands_without_experiments() {
        let args=Job::Replay.arguments(Path::new("capture with spaces"));
        let text:Vec<_>=args.iter().map(|a|a.to_string_lossy()).collect();
        assert_eq!(text[1],"capture with spaces");
        assert!(text.iter().any(|a|a=="--require-complete"));assert!(text.iter().any(|a|a=="--no-merge"));
        assert!(!text.iter().any(|a|a.starts_with("--skip")||a.as_ref()=="--no-barriers"));
        assert_eq!(Job::Export.arguments(Path::new("x")),vec![OsString::from("replay"),"x".into(),"--export-evidence".into(),"x".into()]);
    }

    #[test]
    fn attachment_budget_leaves_headroom_under_both_512_mb_interpretations() {
        assert!(ARCHIVE_BYTES<512_000_000);assert!(RAW_BYTES+SHADER_BYTES+32*1024*1024<ARCHIVE_BYTES);
    }
}
