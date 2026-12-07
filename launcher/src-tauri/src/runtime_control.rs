//! Launcher control flow kept independent of Tauri so failure paths can be tested.

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PreloadOutcome<T = ()> {
    Complete(T),
    Deferred(String),
}

/// A deferred preload preserves completed cache files but must never receive a
/// completion marker. The caller decides whether an error is retryable (for
/// example, cancellation and low disk space are not).
pub(crate) fn preload_with_retries<T>(
    attempts: u32,
    start_game: bool,
    mut run: impl FnMut() -> Result<T, String>,
    mut retryable: impl FnMut(&str) -> bool,
    mut on_retry: impl FnMut(u32, u32, &str),
) -> Result<PreloadOutcome<T>, String> {
    let attempts = attempts.max(1);
    for attempt in 1..=attempts {
        match run() {
            Ok(receipt) => return Ok(PreloadOutcome::Complete(receipt)),
            Err(error) => {
                if !retryable(&error) {
                    return Err(error);
                }
                if attempt == attempts {
                    return if start_game {
                        Ok(PreloadOutcome::Deferred(error))
                    } else {
                        Err(error)
                    };
                }
                on_retry(attempt + 1, attempts, &error);
            }
        }
    }
    unreachable!("at least one preload attempt always terminates the loop")
}

fn normalized_image_path(path: &str) -> String {
    let path = path.replace('/', "\\");
    if let Some(rest) = path.strip_prefix("\\\\?\\UNC\\") {
        format!("\\\\{rest}").to_lowercase()
    } else {
        path.strip_prefix("\\\\?\\").unwrap_or(&path).to_lowercase()
    }
}

fn is_engine_image(pid: u32, launcher_pid: u32, actual: &str, expected: &str) -> bool {
    pid != launcher_pid && normalized_image_path(actual) == normalized_image_path(expected)
}

/// Keep the owned process until its exit is known. An OS query error is not
/// evidence that the process ended, so it must not free the launch slot.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ChildPoll<S, E> {
    Absent,
    Running,
    Exited(S),
    Failed(E),
}

pub(crate) fn poll_child<C, S, E>(
    child: &mut Option<C>,
    mut poll: impl FnMut(&mut C) -> Result<Option<S>, E>,
) -> ChildPoll<S, E> {
    match child.as_mut().map(&mut poll) {
        None => ChildPoll::Absent,
        Some(Ok(None)) => ChildPoll::Running,
        Some(Err(error)) => ChildPoll::Failed(error),
        Some(Ok(Some(status))) => {
            *child = None;
            ChildPoll::Exited(status)
        }
    }
}

/// Query every installed runtime image by its full path. The analysis helper can
/// outlive a crashed launcher just like the game runtime; neither image may be
/// omitted from launch, recovery, or Stop ownership checks. Any query failure
/// remains uncertainty instead of being treated as an empty process list.
pub(crate) fn processes_for_images(
    executables: &[std::path::PathBuf],
    mut enumerate: impl FnMut(&std::path::Path) -> Result<Vec<u32>, String>,
) -> Result<Vec<u32>, String> {
    let mut pids = std::collections::BTreeSet::new();
    for executable in executables {
        pids.extend(enumerate(executable)?);
    }
    Ok(pids.into_iter().collect())
}

/// The GUI and runtime are both called leila.exe. A tasklist name match also
/// matches this launcher and can wait forever after the actual engine exits.
#[cfg(windows)]
pub(crate) fn engine_running(executable: &std::path::Path) -> Result<bool, String> {
    engine_processes(executable).map(|pids| !pids.is_empty())
}

/// Identify the installed runtime by its full image path, also for Stop. Never
/// kill every process named leila.exe: that includes the launcher and other installs.
#[cfg(windows)]
pub(crate) fn engine_processes(executable: &std::path::Path) -> Result<Vec<u32>, String> {
    use windows::core::{HRESULT, PWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES, HANDLE,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    struct OwnedHandle(HANDLE);
    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    let resolved = std::fs::canonicalize(executable).unwrap_or_else(|_| executable.to_path_buf());
    let expected = resolved.to_string_lossy();
    let expected_name = executable
        .file_name()
        .ok_or("engine path has no filename")?
        .to_string_lossy();
    let launcher_pid = std::process::id();
    let snapshot = OwnedHandle(
        unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
            .map_err(|e| format!("could not inspect engine processes: {e}"))?,
    );
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut pids = Vec::new();
    let mut next = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    loop {
        match next {
            Ok(()) => {}
            Err(error) if error.code() == HRESULT::from_win32(ERROR_NO_MORE_FILES.0) => {
                return Ok(pids)
            }
            Err(error) => return Err(format!("could not inspect engine processes: {error}")),
        }
        let end = entry
            .szExeFile
            .iter()
            .position(|&v| v == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
        if entry.th32ProcessID != launcher_pid && name.eq_ignore_ascii_case(&expected_name) {
            // An exited process may disappear between enumeration and OpenProcess.
            // Other query failures are uncertainty, not proof that no engine exists.
            match unsafe {
                OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION,
                    false,
                    entry.th32ProcessID,
                )
            } {
                Ok(handle) => {
                    let process = OwnedHandle(handle);
                    let mut buffer = vec![0u16; 32768];
                    let mut length = buffer.len() as u32;
                    unsafe {
                        QueryFullProcessImageNameW(
                            process.0,
                            PROCESS_NAME_WIN32,
                            PWSTR(buffer.as_mut_ptr()),
                            &mut length,
                        )
                    }
                    .map_err(|error| {
                        format!(
                            "could not identify engine candidate {}: {error}",
                            entry.th32ProcessID
                        )
                    })?;
                    let image = String::from_utf16_lossy(&buffer[..length as usize]);
                    if is_engine_image(entry.th32ProcessID, launcher_pid, &image, &expected) {
                        pids.push(entry.th32ProcessID);
                    }
                }
                Err(error) if error.code() == HRESULT::from_win32(ERROR_INVALID_PARAMETER.0) => {}
                Err(error) => {
                    return Err(format!(
                        "could not inspect engine candidate {}: {error}",
                        entry.th32ProcessID
                    ))
                }
            }
        }
        next = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn failed_attempts_then_success_are_complete_only_after_success() {
        let mut attempts = 0;
        let mut retries = Vec::new();
        let result = preload_with_retries(
            4,
            true,
            || {
                attempts += 1;
                if attempts < 3 {
                    Err(format!("failure {attempts}"))
                } else {
                    Ok(())
                }
            },
            |_| true,
            |next, max, error| retries.push((next, max, error.to_owned())),
        );
        assert_eq!(result, Ok(PreloadOutcome::Complete(())));
        assert_eq!(attempts, 3);
        assert_eq!(
            retries,
            [(2, 4, "failure 1".into()), (3, 4, "failure 2".into())]
        );
    }

    #[test]
    fn exhausted_play_attempts_are_deferred_and_can_be_retried_next_launch() {
        let calls = Cell::new(0);
        let mut run = || {
            calls.set(calls.get() + 1);
            Err("compiler failed".to_owned())
        };
        for expected_calls in [3, 6] {
            assert_eq!(
                preload_with_retries::<()>(3, true, &mut run, |_| true, |_, _, _| {}),
                Ok(PreloadOutcome::Deferred("compiler failed".into()))
            );
            assert_eq!(calls.get(), expected_calls);
        }
    }

    #[test]
    fn prepare_only_never_reports_ready_after_exhaustion() {
        assert_eq!(
            preload_with_retries::<()>(
                2,
                false,
                || Err("pipeline error".into()),
                |_| true,
                |_, _, _| {}
            ),
            Err("pipeline error".into())
        );
    }

    #[test]
    fn cancellation_or_resource_failure_never_enters_game() {
        for start_game in [false, true] {
            for failure in ["cancelled", "disk full"] {
                let mut calls = 0;
                let result = preload_with_retries::<()>(
                    15,
                    start_game,
                    || {
                        calls += 1;
                        Err(failure.to_owned())
                    },
                    |_| false,
                    |_, _, _| panic!("must not retry"),
                );
                assert_eq!(result, Err(failure.to_owned()));
                assert_eq!(calls, 1);
            }
        }
    }

    #[test]
    fn zero_budget_still_makes_one_real_attempt() {
        let mut calls = 0;
        assert_eq!(
            preload_with_retries(
                0,
                true,
                || {
                    calls += 1;
                    Ok(())
                },
                |_| true,
                |_, _, _| {}
            ),
            Ok(PreloadOutcome::Complete(()))
        );
        assert_eq!(calls, 1);
    }

    #[test]
    fn successful_preload_carries_only_the_executed_starter_receipt() {
        // The UI can enable starter pipelines while a no-starter preload runs.
        // Completion carries what actually ran; the reloaded option cannot certify it.
        let reloaded_option = true;
        let completed = preload_with_retries(1, true, || Ok(false), |_| true, |_, _, _| {});
        assert!(reloaded_option);
        assert_eq!(completed, Ok(PreloadOutcome::Complete(false)));
        let completed = preload_with_retries(1, true, || Ok(true), |_| true, |_, _, _| {});
        assert_eq!(completed, Ok(PreloadOutcome::Complete(true)));
    }

    #[test]
    fn query_failure_retains_child_until_exit_is_observed() {
        let mut child = Some(42);
        assert_eq!(
            poll_child(&mut child, |_| Err::<Option<u32>, _>("query failed")),
            ChildPoll::Failed("query failed")
        );
        assert_eq!(child, Some(42));
        assert_eq!(
            poll_child(&mut child, |_| Ok::<_, &str>(None::<u32>)),
            ChildPoll::Running
        );
        assert_eq!(child, Some(42));
        assert_eq!(
            poll_child(&mut child, |_| Ok::<_, &str>(Some(17))),
            ChildPoll::Exited(17)
        );
        assert_eq!(child, None);
    }

    #[test]
    fn confirmed_stop_is_distinct_from_a_successful_process_exit() {
        let child = std::sync::Mutex::new(None::<std::process::Child>);
        let result = poll_child(&mut child.lock().unwrap(), std::process::Child::try_wait);
        assert!(matches!(result, ChildPoll::Absent));
    }

    #[test]
    fn runtime_and_orphaned_analysis_helper_are_both_enumerated() {
        let images = [
            std::path::PathBuf::from(r"C:\Leila\engine\leila.exe"),
            std::path::PathBuf::from(r"C:\Leila\engine\leila-analysis.exe"),
        ];
        let mut visited = Vec::new();
        let pids = processes_for_images(&images, |image| {
            visited.push(image.to_path_buf());
            if image == images[0] { Ok(Vec::new()) } else { Ok(vec![74, 74]) }
        }).unwrap();
        assert_eq!(visited, images);
        assert_eq!(pids, [74]);
        assert!(!is_engine_image(74, 1, r"D:\Other\engine\leila-analysis.exe", &images[1].to_string_lossy()));
        assert!(is_engine_image(74, 1, r"C:\Leila\engine\leila-analysis.exe", &images[1].to_string_lossy()));
    }

    #[test]
    fn helper_query_failure_cannot_certify_that_all_runtimes_exited() {
        let images = [std::path::PathBuf::from("runtime"), std::path::PathBuf::from("helper")];
        let result = processes_for_images(&images, |image| {
            if image == images[0] { Ok(Vec::new()) } else { Err("helper identity unavailable".into()) }
        });
        assert_eq!(result, Err("helper identity unavailable".into()));
    }

    #[test]
    fn launcher_and_unrelated_same_name_do_not_keep_engine_running() {
        let engine = r"C:\Users\machi\Leila\engine\leila.exe";
        assert!(!is_engine_image(100, 100, engine, engine));
        assert!(!is_engine_image(
            101,
            100,
            r"C:\Downloads\leila.exe",
            engine
        ));
        assert!(!is_engine_image(
            102,
            100,
            r"D:\Other\engine\leila.exe",
            engine
        ));
        assert!(is_engine_image(
            103,
            100,
            r"\\?\C:\USERS\MACHI\Leila\engine\leila.exe",
            engine
        ));
        assert!(is_engine_image(
            104,
            100,
            r"\\?\UNC\server\share\engine\leila.exe",
            r"\\server\share\engine\leila.exe"
        ));
    }
}
