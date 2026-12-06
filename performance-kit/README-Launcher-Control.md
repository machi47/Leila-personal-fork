# Launcher preload and process ownership corrections

These are launcher correctness changes. They do not claim increased in-game FPS or prove that cutscene crashes are fixed.

## Changes

- Shader preparation retries distinguish completed preparation from a partial cache. A partial cache may be used for Play after retry exhaustion, but never receives a completion marker. Prepare-only reports failure. Cancellation and low disk space cannot fall through into Play.
- A successful preload carries whether that process actually used the starter pipeline file. Toggling the starter option while preparation runs can no longer falsely certify starter completion. The launcher refuses to stamp or launch with a different game/install folder after preparation. Changing either folder clears both associated completion markers; folder changes are serialized against an active run.
- Both preload and game process polling retain the owned child on an OS status-query error. They continue monitoring, report the first failure, and leave Stop available. The game launcher window is revealed on a query failure. A failed query cannot release the launch slot for a second engine process.
- Preload EOF no longer takes the child handle out of shared state and blocks in wait while Stop has no access to it.
- Before unpacking/starting a run, the launcher rejects an existing owned child or exact-path installed runtime. Runtime checks exclude the launcher PID and same-name executables from other installations, and resolve the installed executable path when available. Unknown/inaccessible same-name candidates report uncertainty rather than being declared absent.
- Stop kills an owned process tree by PID, then any remaining exact-path runtime process trees. It never kills every process named leila.exe. Failed termination preserves the owned handle. Stop failures are surfaced through the existing notice UI.
- Unexpected engine exit reports its code and log path instead of silently reporting Ready.

## Verification completed here

- Nine dependency-free runtime-control tests pass, including retry exhaustion, cancellation, preserved completion receipts, failed status-query ownership, explicit stop, and process path/PID filtering.
- The Windows runtime-control helper type-checks for `x86_64-pc-windows-msvc` against windows 0.62.2, including Toolhelp enumeration, process image querying, and Win32 error handling.
- The complete launcher passes `cargo check --locked --target x86_64-pc-windows-msvc`, including Tauri and the changed call sites, using the restored Windows SDK and clang-cl toolchain. The check completed in 1 minute 55 seconds with exit code 0. Two nonfatal compiler-family detection warnings were emitted by the resource compiler setup.
- Modified launcher Rust files parse with rustfmt; `git diff --check` passes.

The complete Windows-target check validates types and build scripts; it does not link a distributable executable or exercise Windows process creation, taskkill, the GUI, a real preload, or the engine. A native Windows launcher build and the runtime checks below remain required. Full-check output is recorded in `evidence/2026-12-06/windows-check/launcher-check.log`.

## Windows acceptance checks

1. Fail preload attempts before eventual success, exhaust attempts in Play and Prepare-only, and stop an active preload. Confirm markers are written only for a successful process and cancellation does not start the game.
2. Start preload with starter pipelines off, enable the option while it runs, then finish. Confirm the starter marker is not written for that run. Repeat with a missing starter file.
3. Stop an active preload after its output pipe closes but before its process exits. Confirm Stop still owns and terminates the process tree.
4. Inject a child status-query error, then a successful query; verify the launch slot stays occupied throughout. A repeated query error must keep Stop reachable, and a failed Stop must retain ownership.
5. Keep another leila.exe from a different installation and the launcher itself running. Confirm successful game exit returns to Ready and Stop does not target either unrelated process.
6. Confirm an unexpected game exit shows the hexadecimal exit code and log path, and another installed-runtime process prevents unpacking/starting an overlapping run.

Existing limitations: Stop during download/unpack before child creation is not a general cancellation token. Concurrent config writers are not fully transactional. Exact-path process enumeration followed by taskkill is not an atomic handle-based termination protocol; target Windows testing remains necessary.
