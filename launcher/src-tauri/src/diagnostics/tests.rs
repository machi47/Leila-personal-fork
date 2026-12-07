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

fn finished_replay_fixture(s: &DiagnosticsSession) {
    for leaf in REPLAY_BINARY_FILES {
        fs::write(evidence_path(s, &format!("evidence/replay/capture-1/{leaf}")), b"payload").unwrap();
    }
    fs::write(evidence_path(s, "evidence/replay/capture-1/coverage.json"),
        json!({"schema":1,"files":REPLAY_BINARY_FILES.iter().map(|leaf|
            json!({"name":leaf,"bytes":7})).collect::<Vec<_>>()}).to_string()).unwrap();
    fs::write(evidence_path(s, "evidence/replay/capture-1/metadata.json"),
        json!({"schema":1,"finishedUnixMillis":123456}).to_string()).unwrap();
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
fn crash_archive_preserves_the_middle_of_a_retained_one_mib_log_segment() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    let mut log = "before the transition\n".repeat(18_000);
    log.push_str("transition evidence between the old head and tail limits\n");
    log.push_str(&"after the transition\n".repeat(18_000));
    assert!(log.len() > 512 * KIB && log.len() <= MIB);
    fs::write(s.directory().join("stderr-000.log"), &log).unwrap();
    let archive = s.finish(json!({"kind":"exit","exit_code":-2005270523i64})).unwrap();
    assert_eq!(entry(&archive, "stderr-000.log"), log);
    let report = manifest(&archive);
    let log_entry = report["entries"].as_array().unwrap().iter()
        .find(|entry| entry["name"] == "stderr-000.log").unwrap();
    assert_eq!(log_entry["state"], "included");
    assert!(fs::metadata(archive).unwrap().len() < MAX_ARCHIVE_BYTES);
}

#[test]
fn requested_capture_is_not_confirmation_that_the_engine_recorder_started() {
    let (missing, _) = frame_coverage(&[]);
    assert_eq!(missing["recorder_activation_confirmed"], false);
    let invalid = vec![("frame-summary.json".into(), b"{\"schema\":1}".to_vec())];
    assert_eq!(frame_coverage(&invalid).0["recorder_activation_confirmed"], false);
    let valid = vec![("frame-summary.json".into(), serde_json::to_vec(&stopped_summary(3)).unwrap())];
    let (observed, _) = frame_coverage(&valid);
    assert_eq!(observed["recorder_activation_confirmed"], true);
    assert_eq!(observed["full_execution_trace"], false);
}

#[test]
fn live_snapshot_schedule_waits_fifteen_minutes_and_coalesces_busy_intervals() {
    let mut schedule = LiveSnapshotSchedule::new();
    assert!(!schedule.take_due(Duration::from_secs(899), false));
    assert!(schedule.take_due(Duration::from_secs(900), false));
    assert!(!schedule.take_due(Duration::from_secs(900), false));
    assert!(!schedule.take_due(Duration::from_secs(1800), true));
    assert!(!schedule.take_due(Duration::from_secs(3600), true));
    assert!(schedule.take_due(Duration::from_secs(3601), false));
    assert!(!schedule.take_due(Duration::from_secs(3601), false));
    assert!(!schedule.take_due(Duration::from_secs(4500), false));
    assert!(schedule.take_due(Duration::from_secs(4501), false));
}

#[test]
fn live_snapshot_keeps_active_ownership_and_exit_produces_separate_final_report() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    s.set_pid(424242).unwrap();
    let before = fs::read(s.directory().join("session.json")).unwrap();
    let live = s.snapshot().unwrap().publish().unwrap();
    assert_eq!(fs::read(s.directory().join("session.json")).unwrap(), before);
    let report = manifest(&live);
    assert_eq!(report["report_kind"], "live_snapshot");
    assert_eq!(report["session_still_running"], true);
    assert_eq!(report["session_state_at_snapshot"], "capturing");
    assert!(report["termination"].is_null());
    assert_eq!(report["completeness"], "partial");
    assert!(safe_archive(&scratch.0, &live));
    let status = latest(&scratch.0).unwrap();
    assert_eq!(status.state, "capturing");
    assert_eq!(status.archive_path, Some(live.to_string_lossy().into_owned()));
    s.checkpoint("still_playing", json!({"frame":88})).unwrap();
    fs::write(s.directory().join("frames-000.csv"), "sequence,frame_ms\n0,12.5\n1,16.6\n").unwrap();
    let final_path = s.finish(json!({"kind":"exit","exit_code":0})).unwrap();
    assert_ne!(live, final_path);
    assert!(live.exists());
    assert_eq!(manifest(&final_path)["report_kind"], "final_session");
    assert_eq!(manifest(&final_path)["session_still_running"], false);
    assert!(entry(&final_path, "frames-000.csv").contains("12.5"));
    assert_eq!(latest(&scratch.0).unwrap().state, "ready");
    assert!(s.snapshot().is_err());
}

#[test]
fn live_snapshot_has_complete_stream_lines_and_does_not_hold_session_metadata_lock() {
    let scratch = Scratch::new();
    let s = Arc::new(populated(&scratch.0));
    fs::write(s.directory().join("frames-000.csv"), "sequence,frame_ms\n0,16.6\n1,17.").unwrap();
    fs::write(s.directory().join("stdout-000.log"), "finished line\nunfinished").unwrap();
    let request = s.snapshot().unwrap();
    let producer = s.clone();
    let writer = std::thread::spawn(move || {
        for sequence in 0..20 {
            producer.checkpoint("playing", json!({"sequence":sequence})).unwrap();
        }
    });
    let live = request.publish().unwrap();
    writer.join().unwrap();
    assert_eq!(entry(&live, "frames-000.csv"), "sequence,frame_ms\n0,16.6\n");
    assert_eq!(entry(&live, "stdout-000.log"), "finished line\n");
    assert_eq!(s.record.lock().unwrap().last_checkpoint["sequence"], 19);
    let report = manifest(&live);
    for name in ["frames-000.csv", "stdout-000.log", "events.jsonl"] {
        let item = report["entries"].as_array().unwrap().iter().find(|entry| entry["name"] == name).unwrap();
        assert_eq!(item["state"], "live_partial");
    }
    assert_eq!(report["live_snapshot"]["cross_file_atomic"], false);
}

#[test]
fn live_snapshot_waits_for_complete_replay_publication_and_matching_sizes() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    finished_replay_fixture(&s);
    fs::remove_file(s.directory().join("evidence/replay/capture-1/metadata.json")).unwrap();
    let pending = s.snapshot().unwrap().publish().unwrap();
    let pending_report = manifest(&pending);
    assert_eq!(pending_report["raw_replay_groups"][0]["all_required_binary_files_included"], false);
    let zip = zip::ZipArchive::new(File::open(&pending).unwrap()).unwrap();
    assert!(!zip.file_names().any(|name| name.ends_with(".bin")));
    drop(zip);
    fs::write(s.directory().join("evidence/replay/capture-1/metadata.json"),
        br#"{"schema":1,"finishedUnixMillis":123456}"#).unwrap();
    let completed = s.snapshot().unwrap().publish().unwrap();
    let report = manifest(&completed);
    assert_eq!(report["raw_replay_groups"][0]["all_required_binary_files_included"], true);
    assert_eq!(entry(&completed, "evidence/replay/capture-1/frame.bin"), "payload");
    fs::write(s.directory().join("evidence/replay/capture-1/contents.bin"), b"changed payload").unwrap();
    let changed = s.snapshot().unwrap().publish().unwrap();
    assert_eq!(manifest(&changed)["raw_replay_groups"][0]["all_required_binary_files_included"], false);
    assert!(manifest(&changed)["entries"].as_array().unwrap().iter().any(|entry|
        entry["state"] == "omitted_pending_completion"));
}

#[test]
fn failed_live_publish_preserves_prior_report_and_active_session() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    let prior = s.snapshot().unwrap().publish().unwrap();
    let request = s.snapshot().unwrap();
    let blocked = scratch.0.join(live_archive_name(&request.record.session_id, request.live.sequence));
    fs::create_dir(&blocked).unwrap();
    assert!(request.publish().unwrap_err().contains("destination already exists"));
    assert!(blocked.is_dir());
    assert!(!blocked.with_extension("zip.partial").exists());
    assert_eq!(latest(&scratch.0).unwrap().archive_path, Some(prior.to_string_lossy().into_owned()));
    assert_eq!(s.record.lock().unwrap().state, "capturing");
    assert!(s.record.lock().unwrap().error.is_none());
    s.checkpoint("playing_after_snapshot_failure", json!({})).unwrap();
    assert!(s.finish(json!({"kind":"exit"})).unwrap().exists());
}

#[test]
fn finalization_cancels_queued_snapshot_without_publishing_after_exit() {
    let scratch = Scratch::new();
    let s = Arc::new(populated(&scratch.0));
    let request = s.snapshot().unwrap();
    let gate = s.publication_gate.lock().unwrap();
    let live = std::thread::spawn(move || request.publish());
    let finishing = s.clone();
    let final_worker = std::thread::spawn(move || finishing.finish(json!({"kind":"exit"})));
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while !s.snapshot_closing.load(Ordering::Acquire) && std::time::Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert!(s.snapshot_closing.load(Ordering::Acquire));
    drop(gate);
    assert!(live.join().unwrap().unwrap_err().contains("cancelled"));
    let path = final_worker.join().unwrap().unwrap();
    assert!(safe_archive(&scratch.0, &path));
    assert!(live_archives(&scratch.0).is_empty());
}

#[test]
fn live_retention_keeps_latest_two_and_never_removes_final_or_unknown_files() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    let mut paths = Vec::new();
    for _ in 0..4 { paths.push(s.snapshot().unwrap().publish().unwrap()); }
    assert!(!paths[0].exists()); assert!(!paths[1].exists());
    assert!(paths[2].exists()); assert!(paths[3].exists());
    fs::write(scratch.0.join("unrelated-live-0000000000000001.zip"), b"keep").unwrap();
    let final_path = s.finish(json!({})).unwrap();
    retain_live_reports_globally(&scratch.0);
    assert!(final_path.exists());
    assert_eq!(live_archives(&scratch.0).len(), 2);
    assert_eq!(fs::read(scratch.0.join("unrelated-live-0000000000000001.zip")).unwrap(), b"keep");
}

#[test]
fn live_raw_source_mutation_during_streaming_removes_the_binary_group() {
    struct MutatingWriter { inner: Cursor<Vec<u8>>, path: PathBuf, changed: bool }
    impl Write for MutatingWriter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if !self.changed {
                OpenOptions::new().append(true).open(&self.path)?.write_all(b"changed during stream")?;
                self.changed = true;
            }
            self.inner.write(bytes)
        }
        fn flush(&mut self) -> io::Result<()> { self.inner.flush() }
    }
    impl Seek for MutatingWriter {
        fn seek(&mut self, position: SeekFrom) -> io::Result<u64> { self.inner.seek(position) }
    }
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    finished_replay_fixture(&s);
    let request = s.snapshot().unwrap();
    let (mut files, mut entries, mut remaining, mut partial) =
        (Vec::new(), Vec::new(), MAX_PAYLOAD_BYTES, false);
    let (sources, _) = plan_evidence_with_live(s.directory(), &s.redactor,
        &mut files, &mut entries, &mut remaining, &mut partial, Some(&request.live));
    assert_eq!(sources.len(), 5);
    let writer = MutatingWriter { inner: Cursor::new(Vec::new()), path: s.directory().join(&sources[0].name), changed: false };
    let mut zip = zip::ZipWriter::new(writer);
    assert!(!stream_binary_groups(&mut zip, s.directory(), &sources, &mut entries, &s.redactor).unwrap());
    let mut cursor = zip.finish().unwrap().inner;
    let length = cursor.position() as usize;
    cursor.get_mut().truncate(length);
    assert_eq!(zip::ZipArchive::new(cursor).unwrap().len(), 0);
    assert_eq!(replay_export_coverage(&entries)[0]["all_required_binary_files_included"], false);
    assert!(entries.iter().any(|entry| entry.state == "incomplete_source"));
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
    assert!(text.len() <= MIB);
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
    assert_eq!(manifest(&archive)["termination"]["evidence_analysis"]["post_run_helpers_resumed"], false);
    assert_eq!(manifest(&archive)["termination"]["evidence_analysis"]["state"], "not_recorded_or_pending");
}

#[test]
fn recovery_preserves_saved_analysis_status_without_claiming_it_reran() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    fs::write(evidence_path(&s, "evidence/replay/capture-1/analysis.json"),
        br#"{"schema":1,"status":"ineligible","reason":"missing queue work"}"#).unwrap();
    let recovered = recover_with(&scratch.0, &[], &|_| ProcessObservation::Gone);
    let path = PathBuf::from(recovered[0].archive_path.as_ref().unwrap());
    let report = manifest(&path);
    let state = &report["termination"]["evidence_analysis"];
    assert_eq!(state["post_run_helpers_resumed"], false);
    assert_eq!(state["state"], "saved_analysis_reports_present");
    assert_eq!(state["saved_analysis_reports"][0]["reported_state"], "ineligible");
    assert!(entry(&path, "evidence/replay/capture-1/analysis.json").contains("missing queue work"));
}

#[test]
fn recovery_of_own_idle_session_requires_explicit_caller_gate() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    let owner = s.record.lock().unwrap().launcher.clone();
    let observe = |pid| if pid == owner.pid {
        ProcessObservation::Running(owner.clone())
    } else { ProcessObservation::Gone };
    assert_eq!(recover_with(&scratch.0, &[], &observe)[0].state, "preserved_live");
    drop(s);
    let recovered = recover_with_idle_owner(&scratch.0, &[], Some(&owner), &observe);
    assert_eq!(recovered[0].state, "ready");
    let report = manifest(Path::new(recovered[0].archive_path.as_ref().unwrap()));
    assert_eq!(report["termination"]["kind"], "recovered_after_deferred_finalization");
    assert_eq!(report["termination"]["current_launcher_verified_idle"], true);
    assert_eq!(report["recovered_after_abrupt_exit"], false);
    assert_eq!(report["recovered_after_deferred_finalization"], true);
}

#[test]
fn idle_owner_gate_never_exempts_a_different_live_launcher() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    let current = s.record.lock().unwrap().launcher.clone();
    // Even identical image and start fields cannot waive a different PID.
    let foreign = ProcessIdentity { pid: current.pid.wrapping_add(42), ..current.clone() };
    {
        let mut record = s.record.lock().unwrap();
        record.launcher = foreign.clone();
        s.persist(&record).unwrap();
    }
    let recovered = recover_with_idle_owner(&scratch.0, &[], Some(&current), &|pid| {
        if pid == foreign.pid { ProcessObservation::Running(foreign.clone()) }
        else { ProcessObservation::Gone }
    });
    assert_eq!(recovered[0].state, "preserved_live");
    assert!(recovered[0].archive_path.is_none());
}

#[test]
fn idle_owner_gate_preserves_unknown_or_mismatched_owner_identity() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    let current = s.record.lock().unwrap().launcher.clone();
    let incomplete_gate = ProcessIdentity { birth: None, ..current.clone() };
    let running = |_: u32| ProcessObservation::Running(current.clone());
    assert_eq!(recover_with_idle_owner(&scratch.0, &[], Some(&incomplete_gate), &running)[0].state, "preserved_live");
    let unknown = recover_with_idle_owner(&scratch.0, &[], Some(&current), &|_| ProcessObservation::Unknown);
    assert_eq!(unknown[0].state, "preserved_uncertain");
    let changed = recover_with_idle_owner(&scratch.0, &[], Some(&current), &|pid| {
        ProcessObservation::Running(ProcessIdentity {
            pid, executable_hash: Some("different-image".into()), ..current.clone()
        })
    });
    assert_eq!(changed[0].state, "preserved_uncertain");
}

#[test]
fn idle_owner_gate_still_checks_every_child_and_uncertain_helper() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    let current = s.record.lock().unwrap().launcher.clone();
    let helper = ProcessIdentity {
        pid: current.pid.wrapping_add(43), birth: Some("helper-start".into()),
        executable_hash: Some("helper-image".into()),
    };
    {
        let mut record = s.record.lock().unwrap();
        record.children.push(helper.clone());
        s.persist(&record).unwrap();
    }
    for state in ["running", "unknown", "gone"] {
        let results = recover_with_idle_owner(&scratch.0, &[], Some(&current), &|pid| {
            if pid == current.pid { ProcessObservation::Running(current.clone()) }
            else if state == "running" { ProcessObservation::Running(helper.clone()) }
            else if state == "unknown" { ProcessObservation::Unknown }
            else { ProcessObservation::Gone }
        });
        assert_eq!(results[0].state, match state {
            "running" => "preserved_live", "unknown" => "preserved_uncertain", _ => "ready",
        });
    }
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
            fs::write(evidence_path(&s, &format!("evidence/shaders/{}.dxil", "d".repeat(64))),
                b"retire with completed report").unwrap();
            fs::write(evidence_path(&s, "evidence/shaders/unknown.dat"), b"retained").unwrap();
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
    assert!(!first_dir.join(format!("evidence/shaders/{}.dxil", "d".repeat(64))).exists());
    assert_eq!(fs::read(first_dir.join("evidence/shaders/unknown.dat")).unwrap(), b"retained");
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

fn evidence_path(s: &DiagnosticsSession, name: &str) -> PathBuf {
    let path = s.directory().join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    path
}

#[test]
fn complete_shader_bytes_larger_than_old_cap_are_streamed_and_hashed() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    let name = format!("evidence/shaders/{}.dxil", "a".repeat(64));
    let path = evidence_path(&s, &name);
    // 20 MiB of incompressible bytes crosses the OLD finished-ZIP limit. Generation,
    // hashing, writing, and readback all use a fixed buffer rather than a 20 MiB Vec.
    let mut source = File::create(path).unwrap();
    let mut block = vec![0u8; EVIDENCE_STREAM_BYTES];
    let mut state = 0x1badf00d12345678u64;
    let mut expected = Sha256::new();
    for _ in 0..(20 * MIB / block.len()) {
        for byte in &mut block {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = (state >> 24) as u8;
        }
        source.write_all(&block).unwrap();
        expected.update(&block);
    }
    drop(source);
    let expected = format!("{:x}", expected.finalize());
    fs::write(evidence_path(&s, "evidence/shaders/index.json"),
        json!({"schema_version":1,"selected":[name]}).to_string()).unwrap();
    let archive_path = s.finish(json!({"kind":"exit"})).unwrap();
    let size = fs::metadata(&archive_path).unwrap().len();
    assert!(size > 16 * MIB as u64);
    assert!(size <= MAX_ARCHIVE_BYTES);
    let report = manifest(&archive_path);
    assert_eq!(report["hard_archive_byte_limit"], 469_762_048u64);
    assert_eq!(report["uncompressed_payload_budget"], 440 * MIB);
    assert_eq!(report["evidence"]["binary_stream_buffer_bytes"], 128 * KIB);
    let binary = report["entries"].as_array().unwrap().iter()
        .find(|v| v["name"] == name).unwrap();
    assert_eq!(binary["state"], "included");
    assert_eq!(binary["included_bytes"], 20 * MIB);
    assert_eq!(binary["sha256"], expected);
    let mut archive = zip::ZipArchive::new(File::open(&archive_path).unwrap()).unwrap();
    let mut payload = archive.by_name(&name).unwrap();
    let mut actual = Sha256::new();
    loop {
        let n = payload.read(&mut block).unwrap();
        if n == 0 { break; }
        actual.update(&block[..n]);
    }
    assert_eq!(format!("{:x}", actual.finalize()), expected);
    assert!(safe_archive(&scratch.0, &archive_path));
}

#[test]
fn raw_replay_binary_group_is_never_partially_selected_to_fit_budget() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    for (i, leaf) in REPLAY_BINARY_FILES.iter().enumerate() {
        fs::write(evidence_path(&s, &format!("evidence/replay/capture-1/{leaf}")),
            vec![i as u8; 1024]).unwrap();
    }
    let mut files = Vec::new();
    let mut entries = Vec::new();
    let mut budget = 5 * 1024 - 1;
    let mut partial = false;
    let (sources, _) = plan_evidence(s.directory(), &Redactor::new(&[]),
        &mut files, &mut entries, &mut budget, &mut partial);
    assert!(sources.is_empty());
    assert!(files.is_empty());
    assert!(partial);
    assert_eq!(budget, 5 * 1024 - 1);
    assert_eq!(entries.len(), 5);
    assert!(entries.iter().all(|e| e.state.starts_with("omitted_")
        && e.included_bytes == 0 && e.sha256.is_none()));
}

#[test]
fn missing_raw_replay_member_keeps_analysis_and_refuses_binary_group() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    for leaf in REPLAY_BINARY_FILES.iter().filter(|leaf| **leaf != "contents.bin") {
        fs::write(evidence_path(&s, &format!("evidence/replay/capture-1/{leaf}")), b"binary").unwrap();
    }
    fs::write(evidence_path(&s, "evidence/replay/capture-1/coverage.json"),
        br#"{"status":"incomplete","missing":["contents.bin"]}"#).unwrap();
    let path = s.finish(json!({})).unwrap();
    let report = manifest(&path);
    assert_eq!(report["raw_replay_groups"][0]["all_required_binary_files_included"], false);
    assert_eq!(report["archive_completeness"], "partial");
    let mut zip = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
    assert!(zip.by_name("evidence/replay/capture-1/coverage.json").is_ok());
    for leaf in REPLAY_BINARY_FILES {
        assert!(zip.by_name(&format!("evidence/replay/capture-1/{leaf}")).is_err());
    }
    assert!(report["entries"].as_array().unwrap().iter().any(|e|
        e["name"] == "evidence/replay/capture-1/contents.bin" && e["state"] == "unavailable"));
}

#[test]
fn replay_group_hashes_and_many_shader_entries_survive_archive_recovery() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    for leaf in REPLAY_BINARY_FILES {
        fs::write(evidence_path(&s, &format!("evidence/replay/capture-1/{leaf}")), leaf).unwrap();
    }
    for i in 0..50 {
        fs::write(evidence_path(&s, &format!("evidence/shaders/{i:064x}.dxil")), [i]).unwrap();
    }
    let path = s.finish(json!({})).unwrap();
    assert!(safe_archive(&scratch.0, &path));
    assert!(zip::ZipArchive::new(File::open(&path).unwrap()).unwrap().len() > 40);
    let report = manifest(&path);
    assert_eq!(report["raw_replay_groups"][0]["all_required_binary_files_included"], true);
    for leaf in REPLAY_BINARY_FILES {
        let name = format!("evidence/replay/capture-1/{leaf}");
        let recorded = report["entries"].as_array().unwrap().iter()
            .find(|e| e["name"] == name).unwrap();
        assert_eq!(recorded["sha256"], hex_hash(leaf.as_bytes()));
        assert_eq!(entry(&path, &name), leaf);
    }
    assert_eq!(latest(&scratch.0).unwrap().archive_path, Some(path.to_string_lossy().into_owned()));
}

#[test]
fn evidence_manifest_cannot_request_arbitrary_files_and_changed_sources_are_refused() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    fs::write(evidence_path(&s, "evidence/manifest.json"),
        br#"{"files":["../../secret.txt","saves/profile.dat"]}"#).unwrap();
    fs::write(evidence_path(&s, "evidence/secret.txt"), b"DO_NOT_INCLUDE").unwrap();
    let name = format!("evidence/shaders/{}.cdxil", "b".repeat(64));
    let path = evidence_path(&s, &name);
    fs::write(&path, b"initial").unwrap();
    let inventory = discover_evidence(s.directory());
    assert_eq!(inventory.ignored, 1);
    assert_eq!(inventory.sources.len(), 2);
    let mut report = evidence_report(name.clone(), "pending", 7, None);
    let source = BinarySource { name, bytes: 7, report: 0 };
    fs::write(path, b"changed size").unwrap();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    assert!(!stream_binary(&mut zip, s.directory(), &source, &mut report, &Redactor::new(&[])).unwrap());
    assert_eq!(report.state, "source_changed");
    assert_eq!(report.included_bytes, 0);
    let cursor = zip.finish().unwrap();
    assert_eq!(zip::ZipArchive::new(cursor).unwrap().len(), 0);
    for bad in ["evidence/../secret.txt", "evidence/shaders/short.dxil",
        "evidence/replay/capture-1/save.dat", "evidence/replay/capture-17/frame.bin",
        "evidence/replay/capture-1/../../frame.bin"] {
        assert!(!safe_archive_entry_name(bad));
    }
}

#[cfg(unix)]
#[test]
fn nested_evidence_links_are_excluded_without_reading_external_payloads() {
    use std::os::unix::fs::symlink;
    let scratch = Scratch::new();
    let outside = Scratch::new();
    let s = populated(&scratch.0);
    fs::create_dir_all(s.directory().join("evidence")).unwrap();
    fs::write(outside.0.join(format!("{}.dxil", "c".repeat(64))), b"DO_NOT_READ").unwrap();
    symlink(&outside.0, s.directory().join("evidence/shaders")).unwrap();
    let path = s.finish(json!({})).unwrap();
    let report = manifest(&path);
    assert_eq!(report["archive_completeness"], "partial");
    assert!(report["entries"].as_array().unwrap().iter().any(|e|
        e["name"] == "evidence/shaders" && e["state"] == "rejected"));
    let zip = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
    assert!(!zip.file_names().any(|name| name.ends_with(".dxil")));
}

#[test]
fn changed_raw_member_rolls_back_earlier_members_of_the_same_group() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    for leaf in REPLAY_BINARY_FILES {
        fs::write(evidence_path(&s, &format!("evidence/replay/capture-1/{leaf}")), b"payload").unwrap();
    }
    let (mut files, mut entries, mut remaining, mut partial) =
        (Vec::new(), Vec::new(), MAX_PAYLOAD_BYTES, false);
    let (sources, _) = plan_evidence(s.directory(), &Redactor::new(&[]),
        &mut files, &mut entries, &mut remaining, &mut partial);
    assert_eq!(sources.len(), 5);
    // The third file changes after collection but before streaming. Earlier writes must
    // be removed as well; a surviving frame.bin would falsely resemble a usable replay.
    fs::write(s.directory().join(&sources[2].name), b"different length").unwrap();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    assert!(!stream_binary_groups(&mut zip, s.directory(), &sources,
        &mut entries, &Redactor::new(&[])).unwrap());
    zip.start_file("manifest.json", SimpleFileOptions::default()).unwrap();
    zip.write_all(b"{}").unwrap();
    let mut cursor = zip.finish().unwrap();
    let len = cursor.position() as usize;
    cursor.get_mut().truncate(len);
    let mut archive = zip::ZipArchive::new(cursor).unwrap();
    assert_eq!(archive.len(), 1);
    assert!(archive.by_name("manifest.json").is_ok());
    assert!(entries.iter().all(|entry| entry.included_bytes == 0 && entry.sha256.is_none()));
    assert_eq!(replay_export_coverage(&entries)[0]["all_required_binary_files_included"], false);
}

#[test]
fn twelve_mib_structured_command_capture_is_preserved_whole() {
    let scratch = Scratch::new();
    let s = populated(&scratch.0);
    let name = "evidence/replay/capture-1/commands.jsonl";
    let line = json!({"command":"root_constants", "value":"x".repeat(4000)}).to_string() + "\n";
    let count = (12 * MIB) / line.len();
    let mut file = File::create(evidence_path(&s, name)).unwrap();
    let mut expected = Sha256::new();
    for _ in 0..count { file.write_all(line.as_bytes()).unwrap(); expected.update(line.as_bytes()); }
    drop(file);
    let archive = s.finish(json!({})).unwrap();
    let report = manifest(&archive);
    let member = report["entries"].as_array().unwrap().iter().find(|e| e["name"] == name).unwrap();
    assert_eq!(member["state"], "included");
    assert_eq!(member["included_bytes"], count * line.len());
    assert_eq!(member["sha256"], format!("{:x}", expected.finalize()));
}
