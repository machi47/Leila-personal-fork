use super::*;
use std::io::Cursor;

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "leila-diagnostics-test-{}-{}-{}",
            std::process::id(),
            now_ms(),
            UNIQUE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(fs::canonicalize(path).unwrap())
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn session(root: &Path) -> DiagnosticsSession {
    DiagnosticsSession::start(
        root,
        json!({"gpu":"7900 XT","driver_version":"test-driver"}),
        vec![],
    )
    .unwrap()
}
fn stopped_summary(rows: u64) -> Value {
    json!({"schema":1,"writer_state":"stopped","rows_observed":rows,
        "producer_rows_attempted_at_checkpoint":rows,"producer_rows_lost_at_checkpoint":0,
        "producer_rows_pending_approx":0,"checkpoint_failures":0,"checkpoint_unix_us":123,
        "recent_ring":{"discarded_old_rows":0},
        "samples":{"first_checkpoint_pending":false,"worst_checkpoint_pending":false}})
}
fn populated(root: &Path) -> DiagnosticsSession {
    let session = session(root);
    fs::write(
        session.directory().join("frame-summary.json"),
        stopped_summary(3).to_string(),
    )
    .unwrap();
    fs::write(
        session.directory().join("frames-000.csv"),
        "sequence,frame_ms\n0,70.2\n1,65.8\n2,16.6\n",
    )
    .unwrap();
    session
}
fn entry(path: &Path, name: &str) -> String {
    let mut archive = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
    let mut value = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut value)
        .unwrap();
    value
}
fn manifest(path: &Path) -> Value {
    serde_json::from_str(&entry(path, "manifest.json")).unwrap()
}

#[test]
fn archive_is_complete_atomic_allowlisted_and_redacted() {
    let scratch = Scratch::new();
    let s = DiagnosticsSession::start(
        &scratch.0,
        json!({
            "game_path":r"C:\Users\Alice\Games\Title", "access_token":"very-secret",
            "system":{"driver_version":"driver-123"}
        }),
        vec![(r"C:\Users\Alice".into(), "[USER]".into())],
    )
    .unwrap();
    fs::write(
        s.directory().join("frames-000.csv"),
        "sequence,frame_ms\n0,70.2\n",
    )
    .unwrap();
    fs::write(
        s.directory().join("frame-summary.json"),
        stopped_summary(1).to_string(),
    )
    .unwrap();
    fs::write(s.directory().join("stdout-000.log"),
        "path=C:/Users/Alice/Games\nAuthorization: Bearer abc123.def456\naccess_token=abc123\n{\"password\":\"secret456\"}\n").unwrap();
    fs::write(s.directory().join("game.rpf"), "NEVER_CAPTURE_THIS_ASSET").unwrap();
    fs::write(s.directory().join("save.dat"), "NEVER_CAPTURE_THIS_SAVE").unwrap();
    s.checkpoint("playing", json!({"path":r"c:\users\alice\game"}))
        .unwrap();
    let heartbeat = s.record.lock().unwrap().heartbeat_unix_ms;
    let path = s
        .finish(json!({"kind":"process_exit","exit_code":0}))
        .unwrap();
    assert!(path.exists());
    assert!(!path.with_extension("zip.partial").exists());
    assert!(fs::metadata(&path).unwrap().len() <= MAX_ARCHIVE_BYTES);
    let mut archive = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).unwrap();
        assert!(safe_zip_name(file.name()));
        let mut bytes = String::new();
        file.read_to_string(&mut bytes).unwrap();
        assert!(
            !bytes.to_ascii_lowercase().contains("alice"),
            "{} leaked known user root",
            file.name()
        );
        for secret in [
            "very-secret",
            "abc123",
            "secret456",
            "NEVER_CAPTURE_THIS_ASSET",
            "NEVER_CAPTURE_THIS_SAVE",
        ] {
            assert!(
                !bytes.contains(secret),
                "{} leaked excluded content",
                file.name()
            );
        }
    }
    assert!(archive.by_name("game.rpf").is_err());
    assert!(archive.by_name("save.dat").is_err());
    let report = manifest(&path);
    assert_eq!(report["completeness"], "complete");
    assert_eq!(report["last_heartbeat_unix_ms"], heartbeat);
    assert!(entry(&path, "README.txt").contains("driver-123"));
    assert_eq!(latest(&scratch.0).unwrap().state, "ready");
    assert_eq!(s.finish(json!({})).unwrap(), path);
}

#[test]
fn oversized_text_retains_head_tail_and_reports_loss() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    let mut content = vec![b'x'; 2 * MIB];
    content[..10].copy_from_slice(b"HEAD-FIRST");
    let end = content.len();
    content[end - 9..].copy_from_slice(b"TAIL-LAST");
    fs::write(s.directory().join("stdout-000.log"), content).unwrap();
    let path = s.finish(json!({"kind":"exit"})).unwrap();
    let text = entry(&path, "stdout-000.log");
    assert!(text.starts_with("HEAD-FIRST"));
    assert!(text.ends_with("TAIL-LAST"));
    assert!(text.contains("omitted middle bytes"));
    assert!(text.len() <= 512 * KIB);
    let report = manifest(&path);
    let log = report["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "stdout-000.log")
        .unwrap();
    assert_eq!(log["state"], "truncated");
    assert_eq!(log["source_bytes"], 2 * MIB);
    assert_eq!(report["completeness"], "partial");
}

#[test]
fn hard_writer_limit_covers_seeks_and_zip_central_directory() {
    let mut writer = CappedWriter::new(Cursor::new(Vec::new()), 8);
    writer.write_all(b"12345678").unwrap();
    assert!(writer.write_all(b"9").is_err());
    assert!(writer.seek(SeekFrom::Start(9)).is_err());
    writer.seek(SeekFrom::Start(2)).unwrap();
    writer.write_all(b"AB").unwrap();
    assert_eq!(writer.inner.into_inner(), b"12AB5678");
    let mut writer = zip::ZipWriter::new(CappedWriter::new(Cursor::new(Vec::new()), 80));
    writer
        .start_file(
            "a.txt",
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
        )
        .unwrap();
    writer.write_all(b"payload").unwrap();
    assert!(
        writer.finish().is_err(),
        "central directory must count toward the cap"
    );
}

#[test]
fn full_incompressible_capture_stays_under_finished_zip_cap() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    // Deterministic printable data is deliberately hard to compress; no extra random dependency.
    let mut random = vec![0u8; MIB];
    let mut state = 0x1badf00du64;
    for value in &mut random {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *value = 33 + (state % 90) as u8;
    }
    for spec in source_specs() {
        if spec.name.ends_with(".csv") || spec.name.ends_with(".log") {
            fs::write(s.directory().join(spec.name), &random).unwrap();
        }
    }
    let path = s.finish(json!({"kind":"exit"})).unwrap();
    assert!(fs::metadata(&path).unwrap().len() <= MAX_ARCHIVE_BYTES);
    let mut archive = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
    let total: u64 = (0..archive.len())
        .map(|i| archive.by_index(i).unwrap().size())
        .sum();
    assert!(total < MAX_ARCHIVE_BYTES);
    assert!(manifest(&path)["entries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v["state"] == "truncated" || v["state"] == "omitted_budget"));
}

#[test]
fn recovery_preserves_live_unknown_and_reused_pid_is_safe() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    s.set_pid(12345).unwrap();
    let existing = s.record.lock().unwrap().launcher.clone();
    let live = recover_with(&scratch.0, &[], &|pid| {
        if pid == existing.pid {
            ProcessObservation::Running(existing.clone())
        } else {
            ProcessObservation::Gone
        }
    });
    assert_eq!(live[0].state, "preserved_live");
    assert!(live[0].archive_path.is_none());
    let changed_exe = recover_with(&scratch.0, &[], &|pid| {
        if pid == existing.pid {
            ProcessObservation::Running(ProcessIdentity {
                pid,
                birth: existing.birth.clone(),
                executable_hash: Some("changed-executable".into()),
            })
        } else {
            ProcessObservation::Gone
        }
    });
    assert_eq!(changed_exe[0].state, "preserved_uncertain");
    let unknown = recover_with(&scratch.0, &[], &|_| ProcessObservation::Unknown);
    assert_eq!(unknown[0].state, "preserved_uncertain");
    let recovered = recover_with(&scratch.0, &[], &|pid| {
        if pid == existing.pid {
            ProcessObservation::Running(ProcessIdentity {
                pid,
                birth: Some("different-start".into()),
                executable_hash: Some("different-exe".into()),
            })
        } else {
            ProcessObservation::Gone
        }
    });
    assert_eq!(recovered[0].state, "ready");
    let archive = PathBuf::from(recovered[0].archive_path.as_ref().unwrap());
    assert_eq!(manifest(&archive)["recovered_after_abrupt_exit"], true);
    assert_eq!(manifest(&archive)["completeness"], "partial");
    assert_eq!(
        manifest(&archive)["termination"]["kind"],
        "recovered_after_abrupt_exit"
    );
}

#[test]
fn recovery_never_trusts_metadata_paths_or_oversized_records() {
    let scratch = Scratch::new();
    let outside = Scratch::new();
    fs::write(outside.0.join("secret.txt"), "private").unwrap();
    let s = populated(&scratch.0);
    let mut record = s.record.lock().unwrap().clone();
    record.session_id = "../../outside".into();
    record.metadata = json!({"log_path":outside.0.join("secret.txt")});
    fs::write(
        s.directory().join("session.json"),
        serde_json::to_vec(&record).unwrap(),
    )
    .unwrap();
    assert!(recover_with(&scratch.0, &[], &|_| ProcessObservation::Gone).is_empty());
    fs::write(
        s.directory().join("session.json"),
        vec![b'x'; MAX_SESSION_BYTES + 1],
    )
    .unwrap();
    assert!(recover_with(&scratch.0, &[], &|_| ProcessObservation::Gone).is_empty());
    assert_eq!(fs::read(outside.0.join("secret.txt")).unwrap(), b"private");
    for name in [
        "../oops",
        "/absolute",
        "a/b",
        "C:\\evil",
        "..",
        ".hidden",
        "a..b",
    ] {
        assert!(!safe_zip_name(name));
    }
}

#[cfg(unix)]
#[test]
fn symlink_sources_directories_and_destinations_are_rejected() {
    use std::os::unix::fs::symlink;
    let scratch = Scratch::new();
    let outside = Scratch::new();
    let s = populated(&scratch.0);
    fs::write(outside.0.join("secret"), "DO_NOT_READ").unwrap();
    symlink(
        outside.0.join("secret"),
        s.directory().join("stdout-000.log"),
    )
    .unwrap();
    let path = s.finish(json!({})).unwrap();
    let report = manifest(&path);
    let log = report["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "stdout-000.log")
        .unwrap();
    assert_eq!(log["state"], "rejected");
    let mut zip = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
    assert!(zip.by_name("stdout-000.log").is_err());
    let fake = "session-0000000000000000-00000000-00000000";
    symlink(&outside.0, scratch.0.join(fake)).unwrap();
    assert!(!session_directories(&scratch.0).contains(&scratch.0.join(fake)));
    let other = session(&scratch.0);
    fs::remove_file(other.directory().join("session.json")).unwrap();
    symlink(
        outside.0.join("secret"),
        other.directory().join("session.json"),
    )
    .unwrap();
    assert!(other.checkpoint("must-fail", json!({})).is_err());
    assert_eq!(fs::read(outside.0.join("secret")).unwrap(), b"DO_NOT_READ");
}

#[test]
fn crash_log_is_bounded_and_only_title_relative_path_is_allowed() {
    let scratch = Scratch::new();
    let data = Scratch::new();
    let s = session(&scratch.0);
    fs::create_dir(data.0.join("1234ABCD")).unwrap();
    fs::write(data.0.join("1234ABCD/crashes.log"), vec![b'c'; MIB]).unwrap();
    for bad in [
        "crashes.log",
        "../crashes.log",
        "1234ABCD/save.dat",
        "notatitle/crashes.log",
        "1234ABCD/sub/crashes.log",
    ] {
        assert!(s.copy_crash_log(&data.0, Path::new(bad)).is_err());
    }
    s.copy_crash_log(&data.0, Path::new("1234ABCD/crashes.log"))
        .unwrap();
    assert!(
        fs::metadata(s.directory().join("crashes.log"))
            .unwrap()
            .len()
            <= 512 * KIB as u64
    );
    assert!(fs::read_to_string(s.directory().join("crashes.log"))
        .unwrap()
        .contains("omitted middle"));
}

#[test]
fn event_log_is_bounded_and_dropped_events_are_recorded() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    let detail = "z".repeat(7 * KIB);
    for _ in 0..80 {
        s.checkpoint("playing", json!({"detail":detail})).unwrap();
    }
    assert!(fs::metadata(s.events_path()).unwrap().len() <= MAX_EVENT_BYTES);
    assert!(s.record.lock().unwrap().dropped_events > 0);
    let path = s.finish(json!({})).unwrap();
    assert!(manifest(&path)["event_records_dropped"].as_u64().unwrap() > 0);
}

#[test]
fn retention_keeps_eight_valid_archives_and_never_removes_unknown_files() {
    let scratch = Scratch::new();
    let mut paths = Vec::new();
    let mut first_dir = PathBuf::new();
    for index in 0..10 {
        let s = populated(&scratch.0);
        if index == 0 {
            first_dir = s.directory().to_path_buf();
            fs::write(first_dir.join("do-not-delete.dat"), b"retained").unwrap();
        }
        paths.push(s.finish(json!({"exit_code":0})).unwrap());
    }
    assert_eq!(paths.iter().filter(|p| p.exists()).count(), MAX_COMPLETED);
    assert!(!paths[0].exists());
    assert!(!paths[1].exists());
    assert_eq!(
        fs::read(first_dir.join("do-not-delete.dat")).unwrap(),
        b"retained"
    );
    assert_eq!(recent(&scratch.0).len(), MAX_COMPLETED);
}

#[test]
fn incomplete_partial_archive_is_rebuilt_and_missing_sources_are_explicit() {
    let scratch = Scratch::new();
    let s = session(&scratch.0);
    let id = s.record.lock().unwrap().session_id.clone();
    fs::write(
        scratch.0.join(format!("{id}.zip.partial")),
        b"interrupted zip",
    )
    .unwrap();
    let recovered = recover_with(&scratch.0, &[], &|_| ProcessObservation::Gone);
    let path = PathBuf::from(recovered[0].archive_path.as_ref().unwrap());
    assert!(safe_archive(&scratch.0, &path));
    assert!(!scratch.0.join(format!("{id}.zip.partial")).exists());
    assert!(manifest(&path)["entries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v["name"] == "frame-summary.json" && v["state"] == "unavailable"));
}

#[test]
fn multithreaded_checkpoints_and_utf8_truncation_remain_valid() {
    let scratch = Scratch::new();
    let s = std::sync::Arc::new(session(&scratch.0));
    let threads: Vec<_> = (0..4)
        .map(|thread| {
            let s = s.clone();
            std::thread::spawn(move || {
                for sample in 0..20 {
                    s.checkpoint("sample", json!({"thread":thread,"sample":sample}))
                        .unwrap();
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    let events = fs::read_to_string(s.events_path()).unwrap();
    assert_eq!(events.lines().count(), 81);
    for line in events.lines() {
        serde_json::from_str::<Value>(line).unwrap();
    }
    let unicode = "😃é漢字".repeat(100);
    for limit in 0..100 {
        assert!(bounded_text(&unicode, limit).len() <= limit);
    }
    assert!(read_record(&scratch.0, s.directory()).is_ok());
}

#[test]
fn merged_metadata_preserves_full_launch_evidence_and_reports_capture_errors() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    let details = "build-details".repeat(1500);
    s.merge_metadata(
        json!({"hardware":{"displayDrivers":[{"version":"new-driver"}]},
        "settings":{"fsr":"quality"},"buildManifest":details}),
    )
    .unwrap();
    s.merge_metadata(json!({"settings":{"resolution":"3840x2160"}}))
        .unwrap();
    s.checkpoint("after_launch", json!({})).unwrap();
    let path = s
        .finish(json!({"captureError":"A stream reader failed"}))
        .unwrap();
    let metadata: Value = serde_json::from_str(&entry(&path, "metadata.json")).unwrap();
    assert_eq!(metadata["buildManifest"], details);
    assert_eq!(metadata["settings"]["fsr"], "quality");
    assert_eq!(metadata["settings"]["resolution"], "3840x2160");
    assert_eq!(manifest(&path)["completeness"], "partial");
    assert_eq!(
        manifest(&path)["termination"]["captureError"],
        "A stream reader failed"
    );
}

#[test]
fn metadata_overflow_and_heartbeat_are_bounded_without_event_spam() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    let events_before = fs::read(s.events_path()).unwrap();
    s.record.lock().unwrap().heartbeat_unix_ms = 0;
    s.heartbeat().unwrap();
    assert!(s.record.lock().unwrap().heartbeat_unix_ms > 0);
    for _ in 0..10 {
        s.heartbeat().unwrap();
    }
    assert_eq!(fs::read(s.events_path()).unwrap(), events_before);
    s.merge_metadata(json!({"big":"\\".repeat(MAX_METADATA_BYTES)}))
        .unwrap();
    let path = s.finish(json!({})).unwrap();
    let metadata = entry(&path, "metadata.json");
    assert!(metadata.len() <= MAX_METADATA_BYTES);
    assert_eq!(manifest(&path)["metadata_truncated"], true);
    assert_eq!(manifest(&path)["completeness"], "partial");
}

#[test]
fn redaction_handles_json_escaped_windows_paths_and_common_credentials() {
    let redactor = Redactor::new(&[
        (r"C:\Users\Alice".into(), "[USER]".into()),
        ("////".into(), "[IGNORE]".into()),
    ]);
    let text = r#"{"path":"C:\\Users\\Alice\\Game","token":"secret-one","password":"secret-two","header":"Authorization: Basic YWxhZGRpbjpvcGVuc2VzYW1l"}"#;
    let result = redactor.text(text);
    assert!(!result.to_ascii_lowercase().contains("alice"));
    assert!(!result.contains("secret-one"));
    assert!(!result.contains("secret-two"));
    assert!(!result.contains("YWxhZGRpbjpvcGVuc2VzYW1l"));
    assert!(!result.contains("[IGNORE]"));
    serde_json::from_str::<Value>(&result).unwrap();
}

#[test]
fn real_engine_capture_fixture_survives_bundle_with_units_and_sample_order() {
    let scratch = Scratch::new();
    let s = session(&scratch.0);
    let fixtures = [
        (
            "frame-summary.json",
            include_str!("fixtures/frame-summary.json"),
        ),
        ("frames-000.csv", include_str!("fixtures/frames-000.csv")),
        (
            "frames-first.csv",
            include_str!("fixtures/frames-first.csv"),
        ),
        (
            "frames-worst.csv",
            include_str!("fixtures/frames-worst.csv"),
        ),
    ];
    for (name, text) in fixtures {
        fs::write(s.directory().join(name), text).unwrap();
    }
    let path = s.finish(json!({"kind":"fixture-completion"})).unwrap();
    for (name, text) in fixtures {
        assert_eq!(entry(&path, name), text, "fixture bytes changed: {name}");
    }
    let summary: Value = serde_json::from_str(&entry(&path, "frame-summary.json")).unwrap();
    assert_eq!(summary["rows_observed"], 512);
    assert_eq!(summary["producer_rows_lost_at_checkpoint"], 0);
    assert_eq!(summary["columns"]["copyback_mb"]["raw_unit"], "bytes");
    assert_eq!(
        summary["columns"]["copyback_mb"]["sum_raw"],
        512 * 1_048_576
    );
    assert_eq!(summary["recent_ring"]["segments"][0]["last_host_row"], 512);
    assert_eq!(entry(&path, "frames-000.csv").lines().count(), 513);
    assert_eq!(entry(&path, "frames-first.csv").lines().count(), 65);
    assert_eq!(entry(&path, "frames-worst.csv").lines().count(), 65);
    assert_eq!(manifest(&path)["completeness"], "complete");
    assert_eq!(manifest(&path)["capture_scope"], "bounded_snapshot");
    assert_eq!(
        manifest(&path)["frame_coverage"]["status"],
        "bounded_periodic_checkpoint"
    );
    assert_eq!(
        manifest(&path)["frame_coverage"]["terminal_checkpoint_confirmed"],
        false
    );
}

#[test]
fn incomplete_engine_coverage_is_explicit_even_when_archive_sources_exist() {
    for (state, lost, pending, failures) in [
        ("failed", 0, 0, 0),
        ("stopped", 4, 0, 0),
        ("recording", 0, 3, 0),
        ("stopped", 0, 0, 1),
    ] {
        let scratch = Scratch::new();
        let s = populated(&scratch.0);
        let mut summary = stopped_summary(3);
        summary["writer_state"] = state.into();
        summary["producer_rows_lost_at_checkpoint"] = lost.into();
        summary["producer_rows_pending_approx"] = pending.into();
        summary["checkpoint_failures"] = failures.into();
        fs::write(
            s.directory().join("frame-summary.json"),
            summary.to_string(),
        )
        .unwrap();
        let path = s.finish(json!({})).unwrap();
        let report = manifest(&path);
        assert_eq!(report["archive_completeness"], "partial");
        assert_eq!(
            report["frame_coverage"]["status"],
            "loss_or_pending_work_observed"
        );
        assert_eq!(report["frame_coverage"]["full_execution_trace"], false);
    }
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    fs::write(
        s.directory().join("frame-summary.json"),
        "{interrupted JSON",
    )
    .unwrap();
    let path = s.finish(json!({})).unwrap();
    assert_eq!(manifest(&path)["archive_completeness"], "partial");
    assert_eq!(manifest(&path)["frame_coverage"]["status"], "unknown");
}

#[test]
fn json_and_jsonl_redaction_preserves_escaped_quotes_and_u128_counter_lexemes() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    let huge = "340282366920938463463374607431768211455";
    let original = format!(r#"{{"counter":{huge},"password":12345678,"error":"token=abc\"tail"}}"#);
    fs::write(s.directory().join("stdout-summary.json"), &original).unwrap();
    fs::write(s.events_path(), format!("{original}\n")).unwrap();
    // The archive applies its second structural scrub to already-redacted lifecycle data too.
    s.checkpoint("quoted", json!({"error":"token=abc\"tail"}))
        .unwrap();
    let path = s.finish(json!({})).unwrap();
    let summary: Value = serde_json::from_str(&entry(&path, "stdout-summary.json")).unwrap();
    assert_eq!(summary["counter"].to_string(), huge);
    assert_eq!(summary["password"], "[redacted]");
    assert_eq!(summary["error"], "token=[redacted]\"tail");
    let records: Vec<Value> = entry(&path, "events.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(records[0]["counter"].to_string(), huge);
    assert_eq!(records[0]["password"], "[redacted]");
    assert_eq!(records[1]["detail"]["error"], "token=[redacted]\"tail");
}

#[test]
fn truncated_json_and_jsonl_remain_parseable_and_explicitly_partial() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    let huge = json!({"long":"x".repeat(200*KIB)}).to_string();
    fs::write(s.directory().join("stderr-summary.json"), huge).unwrap();
    let line = json!({"sample":1,"text":"y".repeat(1200)}).to_string() + "\n";
    fs::write(s.directory().join("process-000.log"), line.repeat(160)).unwrap();
    let path = s.finish(json!({})).unwrap();
    let summary = entry(&path, "stderr-summary.json");
    serde_json::from_str::<Value>(&summary).unwrap();
    assert!(summary.len() <= 64 * KIB);
    let process = entry(&path, "process-000.log");
    assert!(process.len() <= 128 * KIB);
    for line in process.lines() {
        serde_json::from_str::<Value>(line).unwrap();
    }
    let report = manifest(&path);
    for name in ["stderr-summary.json", "process-000.log"] {
        let entry = report["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["name"] == name)
            .unwrap();
        assert_eq!(entry["state"], "truncated");
    }
    assert_eq!(report["archive_completeness"], "partial");
}
