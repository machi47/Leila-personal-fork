//! Native mod DLL/ASI loader and MFG Unlocker loader for `clancy`.
//!
//! - `CLANCY_MFG_UNLOCKER=1` (or `true`/`on`) or `CLANCY_MFG_UNLOCKER_DLL=<path>`: enables the
//!   built-in native MFG unlocker (`2x`–`6x` on RTX 40 Ada / RTX 50 Blackwell) and also loads
//!   an external MFG Unlocker DLL (`winmm.dll` or `MFGUnlocker.dll`) before the D3D12 device or
//!   Streamline initializes when present (picking Streamline automatically if external proxy +
//!   Streamline files exist on RTX 30/20-series GPUs via `fg_choice`).
//! - Built-in `mods\` loader: loads every `.dll` / `.asi` in `<clancy-root>\mods`, `<exe-dir>\mods`,
//!   and `%LOCALAPPDATA%\clancy\mods` (deduplicated by filename). Set `CLANCY_NO_MODS=1` to disable.
//! - A `winmm.dll` proxy beside `clancy.exe`: `winmm.dll` is delay-loaded (`build.rs`), so it is
//!   loaded here, first, by its full path, instead of while Windows starts the process (the
//!   log and the run summary say which `winmm.dll` was loaded and from where).
//! - `CLANCY_HOST_NAME=<file name>` (`host_name`): the main module goes by that name while all of
//!   the above load, for mods that only start in a host program they know.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Non-system `winmm.dll` proxy loaded beside `clancy.exe` by [`load_winmm`].
static WINMM_PROXY: OnceLock<PathBuf> = OnceLock::new();

#[cfg(windows)]
fn load_library(path: &Path) -> Result<(), u32> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: NUL-terminated UTF-16 path.
    let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
    if handle.is_null() {
        Err(unsafe { GetLastError() })
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn load_library(_path: &Path) -> Result<(), u32> {
    Err(0)
}

/// Whether an external MFG Unlocker DLL was loaded.
#[allow(dead_code)]
pub fn mfg_loaded() -> bool {
    clancy_hle::mfg::external_loaded()
}

/// Whether MFG Unlocker is asked for: `CLANCY_MFG_UNLOCKER=1`/`true`/`on` (the
/// environment's, or the settings menu's start option),
/// `CLANCY_MFG_UNLOCKER_DLL`, or the unlocker itself in clancy's folder
/// ([`mfg_installed`]).
fn mfg_asked() -> bool {
    std::env::var_os("CLANCY_MFG_UNLOCKER_DLL").is_some_and(|v| !v.is_empty())
        || clancy_hle::mfg::enabled()
        || mfg_installed().is_some()
}

/// MFG Unlocker in clancy's own folder (`bin\mfg`, `mfg`, or as `winmm.dll`
/// beside `clancy.exe`), known by its version resource
/// (`fgtools::identify`), when nobody asked for it or against it. It is
/// then used as if `CLANCY_MFG_UNLOCKER=1` were set: a `winmm.dll` beside
/// `clancy.exe` is loaded in any case ([`load_winmm`]), and an unlocker
/// loaded without the Streamline backend refuses DLSS frame generation
/// (`0xBAD00001`) and holds the menu at 2x. `CLANCY_MFG_UNLOCKER=0` (or
/// `false`, `off`, `no`) keeps this out.
fn mfg_installed() -> Option<PathBuf> {
    let found = crate::fgtools::found().unlocker.clone();
    installed_unlocker(
        found,
        clancy_hle::mfg::explicitly_off(),
        clancy_hle::mfg::enabled() || std::env::var_os("CLANCY_MFG_UNLOCKER_DLL").is_some_and(|v| !v.is_empty()),
    )
}

/// [`mfg_installed`]'s rule: the unlocker `found` in clancy's folder, unless
/// the user said off (`off`), or asked for an unlocker themselves (`asked`:
/// the search of [`mfg_candidates`] is theirs then, as before).
fn installed_unlocker(found: Option<PathBuf>, off: bool, asked: bool) -> Option<PathBuf> {
    found.filter(|_| !off && !asked)
}

/// Where an external MFG Unlocker DLL (`winmm.dll` or `MFGUnlocker.dll`) is
/// looked for, in order: `CLANCY_MFG_UNLOCKER_DLL` alone when set, else the
/// `mfg` folders, falling back to a `winmm.dll` proxy beside `clancy.exe`.
fn mfg_candidates() -> Vec<PathBuf> {
    if let Some(explicit) = std::env::var_os("CLANCY_MFG_UNLOCKER_DLL")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
    {
        return vec![explicit];
    }
    let mut dirs = Vec::new();
    let mut bin_winmm = None;
    if let Ok(exe) = std::env::current_exe()
        && let Some(bin_dir) = exe.parent() {
            dirs.push(bin_dir.join("mfg"));
            if let Some(root) = bin_dir.parent() {
                dirs.push(root.join("mfg"));
            }
            bin_winmm = Some(bin_dir.join("winmm.dll"));
        }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        dirs.push(local.join("clancy").join("mfg"));
        dirs.push(local.join("clancy").join("mfg-unlocker"));
        dirs.push(local.join("darner").join("mfg"));
        // Darner's packaged layout uses `mfg-unlocker\` (not only `mfg\`).
        dirs.push(local.join("darner").join("mfg-unlocker"));
    }
    let mut candidates: Vec<PathBuf> = dirs
        .into_iter()
        .flat_map(|dir| [dir.join("winmm.dll"), dir.join("MFGUnlocker.dll")])
        .collect();
    if let Some(beside) = bin_winmm {
        candidates.push(beside);
    }
    candidates
}

/// What MFG Unlocker needs that is not there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Missing {
    /// Streamline's files (`clancy_hle::slfg::find_runtime`).
    Streamline,
    /// The unlocker's own `winmm.dll`.
    Proxy,
    Both,
}

/// What is done about the frame generation backend at the start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FgChoice {
    /// The Streamline backend is picked for the unlocker
    /// (`clancy_hle::slfg::prefer`); else the backend is as without it.
    streamline: bool,
    /// What the one warning is of, if there is one.
    warn: Option<Missing>,
}

/// The frame generation backend with MFG Unlocker. The unlocker lets DLSS
/// frame generation through only once Streamline has started; on clancy's own
/// NGX path it refuses every creation (`0xBAD00001`). So with the unlocker
/// asked for (`unlocker`), no backend named by the user (`backend_named`:
/// `CLANCY_FG_BACKEND` is set), Streamline's files found (`streamline`) and
/// the unlocker's `winmm.dll` found (`proxy`), Streamline is picked. A
/// backend the user named stands; without the unlocker nothing is done.
/// Whatever is missing is warned of once and the backend left as it was.
fn fg_choice(unlocker: bool, backend_named: bool, streamline: bool, proxy: bool) -> FgChoice {
    let leave = |warn| FgChoice { streamline: false, warn };
    if !unlocker {
        return leave(None);
    }
    if backend_named {
        // Streamline's own start says what it misses.
        return leave((!proxy).then_some(Missing::Proxy));
    }
    match (streamline, proxy) {
        (true, true) => FgChoice { streamline: true, warn: None },
        (false, true) => leave(Some(Missing::Streamline)),
        (true, false) => leave(Some(Missing::Proxy)),
        (false, false) => leave(Some(Missing::Both)),
    }
}

fn folders(paths: &[PathBuf]) -> String {
    let shown: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
    if shown.is_empty() { "no folder".to_owned() } else { shown.join(", ") }
}

/// The one warning of [`fg_choice`]: each file missing, where it was looked
/// for and what follows, then what to do on a line of its own. `streamline` is what
/// `clancy_hle::slfg::find_runtime` missed, `proxy` every path tried for the
/// unlocker's `winmm.dll`.
fn fg_warning(missing: Missing, streamline: Option<&clancy_hle::slfg::MissingFile>, proxy: &[PathBuf]) -> String {
    let mut lines = Vec::new();
    if matches!(missing, Missing::Proxy | Missing::Both) {
        lines.push(format!(
            "MFG Unlocker: its winmm.dll was not found (looked for: {}), so it is not loaded",
            folders(proxy)
        ));
        lines.push("put it in the mfg folder beside clancy.exe, or set CLANCY_MFG_UNLOCKER_DLL to the file".to_owned());
    }
    if matches!(missing, Missing::Streamline | Missing::Both) {
        let nowhere: &[PathBuf] = &[];
        let (file, searched) = streamline.map_or(("sl.interposer.dll", nowhere), |m| (m.file, m.searched.as_slice()));
        lines.push(format!(
            "MFG Unlocker: Streamline's {file} was not found (looked in: {}), so frame generation stays on the ngx \
             backend, where the unlocker refuses DLSS frame generation",
            folders(searched)
        ));
        lines.push(
            "put sl.interposer.dll, sl.common.dll, sl.dlss_g.dll, sl.reflex.dll and sl.pcl.dll in the streamline \
             folder beside clancy.exe, or set CLANCY_STREAMLINE_DIR to their folder"
                .to_owned(),
        );
    }
    lines.join("\n  ")
}

fn should_use_builtin_unlocker(has_dll: bool, explicit_dll: bool, arch: clancy_hle::mfg::Arch) -> bool {
    !has_dll && !explicit_dll && arch != clancy_hle::mfg::Arch::AmpereTuring
}

/// Loads MFG Unlocker before D3D12 / Streamline initialization when
/// requested, and picks the frame generation backend it works with
/// ([`fg_choice`]).
pub fn load_mfg() {
    if !mfg_asked() {
        return;
    }
    let explicit_dll = std::env::var_os("CLANCY_MFG_UNLOCKER_DLL").is_some_and(|v| !v.is_empty());
    let installed = mfg_installed();
    if let Some(dll) = &installed {
        tracing::info!(
            path = %dll.display(),
            "MFG Unlocker found in clancy's folder: used as with CLANCY_MFG_UNLOCKER=1 (CLANCY_MFG_UNLOCKER=0 keeps it out)"
        );
    }
    // Found without being asked for: that file alone, not another install's.
    let searched = installed.map_or_else(mfg_candidates, |dll| vec![dll]);
    let dll = searched.iter().find(|p| p.is_file()).cloned();
    let beside_proxy = (!explicit_dll).then(|| WINMM_PROXY.get().cloned()).flatten();
    let arch = clancy_hle::mfg::arch();
    if should_use_builtin_unlocker(dll.is_some() || beside_proxy.is_some(), explicit_dll, arch) {
        tracing::info!(
            ?arch,
            "CLANCY_MFG_UNLOCKER=1: built-in native MFG unlocker active (no external mfg\\winmm.dll needed on RTX 40/50)"
        );
        return;
    }
    let backend_named = std::env::var_os("CLANCY_FG_BACKEND").is_some_and(|v| !v.to_string_lossy().trim().is_empty());
    let streamline = clancy_hle::slfg::find_runtime();
    let has_proxy = dll.is_some() || beside_proxy.is_some();
    let choice = fg_choice(true, backend_named, streamline.is_ok(), has_proxy);
    if let Some(missing) = choice.warn {
        tracing::warn!("{}", fg_warning(missing, streamline.as_ref().err(), &searched));
    }
    let already_loaded_beside = beside_proxy.as_ref().is_some_and(|proxy| {
        dll.as_ref().is_none_or(|d| {
            d.to_string_lossy()
                .eq_ignore_ascii_case(&proxy.to_string_lossy())
        })
    });
    if already_loaded_beside
        && let Some(proxy) = beside_proxy
    {
        clancy_hle::mfg::set_external_loaded(true);
        if choice.streamline
            && let Ok(dir) = &streamline
        {
            clancy_hle::slfg::prefer();
            tracing::info!(
                streamline = %dir.display(),
                "frame generation: Streamline backend picked for MFG Unlocker (CLANCY_FG_BACKEND is not set)"
            );
        }
        tracing::info!(
            path = %proxy.display(),
            "MFG Unlocker active via winmm.dll proxy already loaded beside clancy.exe (Backspace opens its menu)"
        );
        eprintln!("MFG Unlocker active ({}). Backspace opens its menu.", proxy.display());
        warn_ampere_external_unlocker_dlss();
        return;
    }
    let Some(dll) = dll else { return };
    if streamline.is_err() && !backend_named {
        tracing::warn!(
            path = %dll.display(),
            "MFG Unlocker DLL not loaded because Streamline runtime is missing (avoids 0xBAD00001 on NGX)"
        );
        return;
    }
    match load_library(&dll) {
        Ok(()) => {
            clancy_hle::mfg::set_external_loaded(true);
            if choice.streamline
                && let Ok(dir) = &streamline
            {
                clancy_hle::slfg::prefer();
                tracing::info!(
                    streamline = %dir.display(),
                    "frame generation: Streamline backend picked for MFG Unlocker (CLANCY_FG_BACKEND is not set)"
                );
            }
            tracing::info!(path = %dll.display(), "MFG Unlocker loaded (Backspace opens its menu)");
            eprintln!("MFG Unlocker loaded ({}). Backspace opens its menu.", dll.display());
            warn_ampere_external_unlocker_dlss();
        }
        Err(code) => {
            tracing::warn!(path = %dll.display(), error = code, "MFG Unlocker failed to load");
            eprintln!("MFG Unlocker did not load (Windows error {code}): running without it.");
        }
    }
}

/// OptiScaler beside `clancy.exe`, and an unlocker on a card it does not start
/// on by itself: what `fgtools::plan` says is logged, the Streamline backend
/// picked where OptiScaler answers for DLSS-G, and the menu's frame
/// generation status given OptiScaler's sentence. Call after [`load_mfg`]
/// and before the host device is made. Without OptiScaler and without an
/// external unlocker nothing is done.
fn note_fg_tools() {
    let found = crate::fgtools::found();
    let unlocker = clancy_hle::mfg::external_loaded();
    if found.optiscaler.is_none() && !unlocker {
        return;
    }
    if let Some((dll, ini)) = &found.optiscaler {
        tracing::info!(path = %dll.display(), ini = ini.is_some(), "OptiScaler found beside clancy.exe (not part of clancy; docs/frame-generation.md)");
    }
    let backend = std::env::var("CLANCY_FG_BACKEND").ok().filter(|v| !v.trim().is_empty());
    let streamline = clancy_hle::slfg::find_runtime();
    let plan = crate::fgtools::plan(
        found.optiscaler.as_ref().map(|(_, ini)| ini.as_ref()),
        crate::fgtools::Run {
            unlocker,
            arch: clancy_hle::mfg::arch(),
            backend: backend.as_deref(),
            streamline: streamline.as_ref().map(|_| ()),
        },
    );
    for (level, line) in &plan.lines {
        match level {
            crate::fgtools::Level::Info => tracing::info!("{line}"),
            crate::fgtools::Level::Warn => tracing::warn!("{line}"),
        }
    }
    if plan.streamline {
        clancy_hle::slfg::prefer();
    }
    if let Some(note) = plan.note {
        clancy_hle::mfg::set_optiscaler(note);
    }
    let other_generates = unlocker
        || found
            .optiscaler
            .as_ref()
            .and_then(|(_, ini)| ini.as_ref())
            .is_some_and(|ini| ini.route() != crate::fgtools::Route::Off);
    if other_generates {
        watch_rtss();
    }
}

/// RivaTuner's overlay hooks (`RTSSHooks64.dll`, injected by RivaTuner Statistics Server, which
/// MSI Afterburner starts) in a process where another tool's frame generation presents: a player's
/// run (RTX 4060, OptiScaler with XeSS frame generation, MFG Unlocker) faulted inside them at
/// every present of the generated frames' swap chain, the present failed and each fault left a
/// dump: the shader preparation and the game stopped there. They are injected some time after
/// the start, so they are looked for every few seconds for the first two minutes; said once.
fn watch_rtss() {
    #[cfg(windows)]
    let _ = std::thread::Builder::new().name("clancy-rtss-watch".into()).spawn(|| {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let names = [wide("RTSSHooks64.dll"), wide("RTSSHooks.dll")];
        for _ in 0..40 {
            // SAFETY: a lookup of a loaded module by a null-terminated name; nothing is loaded.
            if names.iter().any(|n| !unsafe { GetModuleHandleW(n.as_ptr()) }.is_null()) {
                tracing::warn!(
                    "RivaTuner's overlay (RTSSHooks64.dll, RivaTuner Statistics Server / MSI Afterburner) is in the game \
                     together with another tool's frame generation (OptiScaler or MFG Unlocker): it has been seen to make \
                     every present of the generated frames fail and the game stop. Close RivaTuner, or set clancy.exe's \
                     Application detection level to None in it"
                );
                return;
            }
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
    });
}

/// External MFG Unlocker detours NGX; on Ampere/Turing that often breaks clancy's
/// direct DLSS SuperSampling init (`0xBAD00004`) while Streamline FG still works
/// (#818, #1080). Ada/Blackwell use the built-in unlocker path above and skip this.
fn warn_ampere_external_unlocker_dlss() {
    if !matches!(clancy_hle::mfg::arch(), clancy_hle::mfg::Arch::AmpereTuring) {
        return;
    }
    tracing::warn!(
        "MFG Unlocker (external): on RTX 20/30 the unlocker's NGX detours often make clancy's DLSS \
         upscaler fail with 0xBAD00004; Streamline frame generation still works. For DLSS \
         SuperSampling without that error, unset CLANCY_MFG_UNLOCKER or remove the unlocker DLL \
         (see #818 / #1080)."
    );
}

/// Whether `load_mods` takes the file at `path`: a `.dll` or an `.asi`, by
/// its last extension. A mod the launcher turned off is renamed to
/// `<name>.off` (`x.asi.off`) and so is not taken.
fn is_mod_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("dll") || ext.eq_ignore_ascii_case("asi"))
}

/// Loads `.dll` and `.asi` mods from `<clancy-root>\mods`, `<exe-dir>\mods`, and `%LOCALAPPDATA%\clancy\mods`.
pub fn load_mods() {
    if std::env::var("CLANCY_NO_MODS").is_ok_and(|v| v.trim() == "1") {
        return;
    }
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(bin_dir) = exe.parent() {
            if let Some(root) = bin_dir.parent() {
                dirs.push(root.join("mods"));
            }
            dirs.push(bin_dir.join("mods"));
        }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        dirs.push(local.join("clancy").join("mods"));
    }

    let mut seen_names: HashSet<String> = HashSet::new();
    let mut dlls: Vec<PathBuf> = Vec::new();

    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut found: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && is_mod_file(p))
            .collect();
        found.sort();
        for path in found {
            if let Some(file_name) = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase())
                && seen_names.insert(file_name) {
                    dlls.push(path);
                }
        }
    }

    for dll in dlls {
        let name = dll
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match load_library(&dll) {
            Ok(()) => {
                tracing::info!(mod_name = %name, path = %dll.display(), "mod loaded");
                eprintln!("Mod {name} loaded ({}).", dll.display());
            }
            Err(code) => {
                tracing::warn!(mod_name = %name, path = %dll.display(), error = code, "mod failed to load");
                eprintln!("Mod {name} did not load (Windows error {code}): running without it.");
            }
        }
    }
}

/// Loads MFG Unlocker, `winmm.dll` (a proxy beside `clancy.exe`, else Windows'
/// own), and `mods\`, in that order. `host` (from `host_name::apply`,
/// called before anything else that can load a mod) is dropped, and the main
/// module's real name back, when they are loaded.
pub fn load_all(host: crate::host_name::Guard) {
    load_mfg();
    note_fg_tools();
    load_winmm(host.shown_as());
    load_mods();
    drop(host);
}

/// Whether `path` lives under the system directory `system`. An empty
/// `system` (e.g. `GetSystemDirectoryW` failed) is unknown, so nothing
/// is classified as a system path.
fn is_system_path(path: &str, system: &str) -> bool {
    !system.is_empty() && path.to_ascii_lowercase().starts_with(&system.to_ascii_lowercase())
}

/// Loads (or finds) `winmm.dll` and says which one it is: the proxy beside
/// `clancy.exe`, loaded by its full path, or Windows' own. Skips loading if
/// an external MFG Unlocker already loaded.
#[cfg(windows)]
fn load_winmm(host_name: Option<&str>) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

    if clancy_hle::mfg::external_loaded() {
        let name: Vec<u16> = "winmm.dll\0".encode_utf16().collect();
        // SAFETY: NUL-terminated name.
        let module = unsafe { GetModuleHandleW(name.as_ptr()) };
        if !module.is_null() {
            let mut path = [0u16; 520];
            let path = module_file_name_string(module, &mut path);
            let host = host_name.map_or("real name".to_owned(), |n| format!("shown as {n}"));
            tracing::info!(path = %path, host = %host, "winmm.dll already loaded by MFG Unlocker");
            println!("mods           winmm.dll: {path} (MFG Unlocker, already loaded); program {host} while it loaded");
        } else {
            tracing::debug!("mods: skipping load_winmm (external MFG Unlocker already active)");
        }
        return;
    }

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(Some(0)).collect()
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join("winmm.dll")))
        .filter(|p| p.is_file());
    let name = wide("winmm.dll".as_ref());
    // SAFETY: NUL-terminated name.
    let mut module = unsafe { GetModuleHandleW(name.as_ptr()) };
    let already = !module.is_null();
    if module.is_null() {
        let target = beside.as_ref().map_or(name.clone(), |p| wide(p.as_os_str()));
        // SAFETY: NUL-terminated path or name.
        module = unsafe { LoadLibraryW(target.as_ptr()) };
    }
    if module.is_null() {
        tracing::warn!("winmm.dll did not load");
        eprintln!("mods: winmm.dll did not load.");
        return;
    }
    let mut path = [0u16; 520];
    let path = module_file_name_string(module, &mut path);
    let mut system = [0u16; 260];
    // SAFETY: our own buffer and its length.
    let n = unsafe { GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) };
    let system = String::from_utf16_lossy(&system[..n as usize]);
    let is_system = is_system_path(&path, &system);
    if !is_system {
        let _ = WINMM_PROXY.set(PathBuf::from(&path));
    }
    let kind = if is_system { "Windows' own" } else { "proxy beside clancy" };
    let when = if already { "already loaded at startup" } else { "loaded now" };
    let host = host_name.map_or("real name".to_owned(), |n| format!("shown as {n}"));
    tracing::info!(path = %path, kind, when, host = %host, "winmm.dll");
    println!("mods           winmm.dll: {path} ({kind}, {when}); program {host} while it loaded");
    if !is_system && !mfg_asked() {
        tracing::info!(
            "if this winmm.dll is MFG Unlocker, enable F10 -> Start -> MFG Unlocker (or CLANCY_MFG_UNLOCKER=1) and place Streamline DLLs in bin\\streamline\\"
        );
    }
    if is_system && beside.is_some() {
        tracing::warn!("a winmm.dll beside clancy.exe exists, but Windows' own is the one loaded");
        println!("mods           winmm.dll beside clancy.exe NOT in use: Windows' own was loaded first");
    }
}

#[cfg(not(windows))]
fn load_winmm(_host_name: Option<&str>) {}

/// The longest path Windows supports, in UTF-16 units: the cap for buffer growth.
const MAX_PATH_UNITS: usize = 32_768;

/// The full path of `module` as a `String`, starting with a buffer of `buf.len()` units.
/// `GetModuleFileNameW` truncates a path that does not fit and returns the buffer size (with
/// `ERROR_INSUFFICIENT_BUFFER`), so the result would silently be a cut-off path. On that, the
/// buffer is grown until the whole path fits.
#[cfg(windows)]
fn module_file_name_string(module: windows_sys::Win32::Foundation::HMODULE, buf: &mut [u16]) -> String {
    use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;

    module_path_growing(buf, |b| {
        // SAFETY: our own buffer and its length.
        unsafe { GetModuleFileNameW(module, b.as_mut_ptr(), b.len() as u32) as usize }
    })
}

/// The retry loop behind `module_file_name_string`, with the Win32 call injected as `get`.
/// `get` fills the slice it is given and returns the units written: less than the slice length
/// on success, exactly the slice length when the path was truncated, 0 on failure.
///
/// A truncated first result is returned only if growing fails (`get` returns 0) or the path is
/// longer than `MAX_PATH_UNITS`.
#[cfg_attr(not(windows), allow(dead_code))]
fn module_path_growing(buf: &mut [u16], mut get: impl FnMut(&mut [u16]) -> usize) -> String {
    let n = get(buf);
    if n < buf.len() {
        return String::from_utf16_lossy(&buf[..n]);
    }
    // n == buf.len(): the path was cut off at the buffer size, and Windows put a NUL in the
    // buffer's last unit, which the fallback text must not keep.
    let truncated = String::from_utf16_lossy(buf).trim_end_matches('\0').to_owned();
    let mut cap = buf.len();
    while cap < MAX_PATH_UNITS {
        cap = (cap.max(1) * 2).min(MAX_PATH_UNITS);
        let mut big = vec![0u16; cap];
        let n = get(&mut big);
        if n == 0 {
            break;
        }
        if n < cap {
            return String::from_utf16_lossy(&big[..n]);
        }
    }
    truncated
}

#[cfg(test)]
mod fg_choice_tests {
    use super::*;

    const LEFT: FgChoice = FgChoice { streamline: false, warn: None };

    #[test]
    fn without_the_unlocker_nothing_is_picked_or_warned_of() {
        for backend_named in [false, true] {
            for streamline in [false, true] {
                for proxy in [false, true] {
                    assert_eq!(
                        fg_choice(false, backend_named, streamline, proxy),
                        LEFT,
                        "backend named {backend_named}, Streamline {streamline}, proxy {proxy}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_backend_the_user_named_is_never_replaced() {
        for streamline in [false, true] {
            assert_eq!(fg_choice(true, true, streamline, true), LEFT, "Streamline {streamline}");
            assert_eq!(
                fg_choice(true, true, streamline, false),
                FgChoice { streamline: false, warn: Some(Missing::Proxy) },
                "Streamline {streamline}"
            );
        }
    }

    #[test]
    fn streamline_is_picked_with_the_unlocker_when_both_are_found() {
        assert_eq!(fg_choice(true, false, true, true), FgChoice { streamline: true, warn: None });
    }

    #[test]
    fn what_is_missing_is_warned_of_and_the_backend_left() {
        assert_eq!(fg_choice(true, false, false, true), FgChoice { streamline: false, warn: Some(Missing::Streamline) });
        assert_eq!(fg_choice(true, false, true, false), FgChoice { streamline: false, warn: Some(Missing::Proxy) });
        assert_eq!(fg_choice(true, false, false, false), FgChoice { streamline: false, warn: Some(Missing::Both) });
    }

    #[test]
    fn streamline_is_picked_in_one_combination_of_sixteen() {
        let mut picked = 0;
        for bits in 0..16u32 {
            let on = |bit: u32| bits & (1 << bit) != 0;
            let choice = fg_choice(on(0), on(1), on(2), on(3));
            // Never both a pick and a warning.
            assert!(!(choice.streamline && choice.warn.is_some()), "{bits:04b}");
            picked += u32::from(choice.streamline);
        }
        assert_eq!(picked, 1);
    }

    fn missed(file: &'static str, searched: &[&str]) -> clancy_hle::slfg::MissingFile {
        clancy_hle::slfg::MissingFile { file, searched: searched.iter().map(PathBuf::from).collect() }
    }

    #[test]
    fn the_warning_names_the_missing_streamline_file_and_its_folders() {
        let streamline = missed("sl.interposer.dll", &[r"C:\clancy\bin\streamline", r"C:\clancy\bin\dlss"]);
        let text = fg_warning(Missing::Streamline, Some(&streamline), &[]);
        assert!(text.contains("Streamline's sl.interposer.dll was not found"), "{text}");
        assert!(text.contains(r"C:\clancy\bin\streamline, C:\clancy\bin\dlss"), "{text}");
        assert!(text.contains("CLANCY_STREAMLINE_DIR"), "{text}");
        assert!(!text.contains("winmm.dll"), "{text}");
        assert_eq!(text.lines().count(), 2, "{text}");
    }

    #[test]
    fn the_warning_names_a_missing_plugin_in_the_folder_found() {
        let streamline = missed("sl.dlss_g.dll", &[r"D:\sl"]);
        let text = fg_warning(Missing::Streamline, Some(&streamline), &[]);
        assert!(text.contains(r"Streamline's sl.dlss_g.dll was not found (looked in: D:\sl)"), "{text}");
    }

    #[test]
    fn the_warning_names_the_missing_proxy_and_where_it_was_looked_for() {
        let proxy = [PathBuf::from(r"C:\clancy\bin\mfg\winmm.dll"), PathBuf::from(r"C:\clancy\mfg\winmm.dll")];
        let text = fg_warning(Missing::Proxy, None, &proxy);
        assert!(text.contains(r"looked for: C:\clancy\bin\mfg\winmm.dll, C:\clancy\mfg\winmm.dll"), "{text}");
        assert!(text.contains("CLANCY_MFG_UNLOCKER_DLL"), "{text}");
        assert!(!text.contains("Streamline"), "{text}");
        assert_eq!(text.lines().count(), 2, "{text}");
    }

    #[test]
    fn the_warning_of_both_says_each_and_what_to_do_on_indented_lines() {
        let streamline = missed("sl.interposer.dll", &[r"C:\clancy\bin\streamline"]);
        let proxy = [PathBuf::from(r"C:\clancy\bin\mfg\winmm.dll")];
        let text = fg_warning(Missing::Both, Some(&streamline), &proxy);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4, "{text}");
        assert!(lines[0].contains("winmm.dll") && lines[2].contains("Streamline's sl.interposer.dll"), "{text}");
        assert!(!lines[0].starts_with(' ') && lines[1..].iter().all(|l| l.starts_with("  ")), "{text}");
    }

    /// The pack's `winmm.dll` dropped into `bin` with the menu's MFG
    /// Unlocker option off: loaded by `load_winmm` all the same, and then
    /// frame generation stood at 2x on the NGX path.
    #[test]
    fn an_unlocker_in_clancys_folder_is_used_unless_said_off_or_asked_for_otherwise() {
        let dll = || Some(PathBuf::from("winmm.dll"));
        assert_eq!(installed_unlocker(dll(), false, false), dll());
        assert_eq!(installed_unlocker(dll(), true, false), None, "CLANCY_MFG_UNLOCKER=0");
        assert_eq!(installed_unlocker(dll(), false, true), None, "asked for: the usual search");
        assert_eq!(installed_unlocker(None, false, false), None, "a stock folder");
    }

    #[test]
    fn builtin_short_circuit_respects_explicit_dll_and_ampere_turing() {
        use clancy_hle::mfg::Arch;
        assert!(should_use_builtin_unlocker(false, false, Arch::Ada));
        assert!(should_use_builtin_unlocker(false, false, Arch::Blackwell));
        assert!(!should_use_builtin_unlocker(false, false, Arch::AmpereTuring));
        assert!(!should_use_builtin_unlocker(false, true, Arch::Ada));
        assert!(!should_use_builtin_unlocker(false, true, Arch::Blackwell));
        assert!(!should_use_builtin_unlocker(true, false, Arch::Ada));
    }

    #[test]
    fn only_dll_and_asi_files_are_mods_and_a_mod_turned_off_is_not() {
        for name in ["a.dll", "b.asi", "C.DLL", "d.Asi", "e.x.asi"] {
            assert!(is_mod_file(Path::new(name)), "{name}");
        }
        for name in ["a.dll.off", "b.asi.off", "c.ASI.OFF", "d.ini", "dll", "e.asi.bak", "f"] {
            assert!(!is_mod_file(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn is_system_path_classifies_the_system_dir_and_rejects_other_paths() {
        assert!(is_system_path(
            r"c:\windows\system32\winmm.dll",
            r"c:\windows\system32"
        ));
        assert!(!is_system_path(
            r"c:\games\clancy\bin\winmm.dll",
            r"c:\windows\system32"
        ));
    }

    #[test]
    fn an_empty_system_directory_classifies_nothing_as_a_system_path() {
        assert!(!is_system_path(r"c:\games\clancy\bin\winmm.dll", ""));
    }

    #[test]
    fn mfg_candidates_falls_back_to_winmm_beside_exe() {
        if std::env::var_os("CLANCY_MFG_UNLOCKER_DLL").is_some_and(|v| !v.is_empty()) {
            return;
        }
        let cands = mfg_candidates();
        if let Ok(exe) = std::env::current_exe()
            && let Some(bin_dir) = exe.parent()
        {
            assert_eq!(cands.last(), Some(&bin_dir.join("winmm.dll")));
        }
    }
}

#[cfg(all(test, windows))]
mod module_file_name_tests {
    use super::module_file_name_string;
    use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;

    /// The current module's handle (`GetModuleFileNameW(NULL)`).
    fn current_module() -> windows_sys::Win32::Foundation::HMODULE {
        std::ptr::null_mut()
    }

    /// With the normal 520-unit buffer the helper returns the same full path
    /// the inline logic used to return: the whole path, no truncation.
    #[test]
    fn short_path_output_is_unchanged() {
        let mut buf = [0u16; 520];
        let via_helper = module_file_name_string(current_module(), &mut buf);
        // The old inline logic, for comparison: slice the buffer to n.
        // SAFETY: our own buffer and its length.
        let n = unsafe { GetModuleFileNameW(current_module(), buf.as_mut_ptr(), buf.len() as u32) };
        assert!(n > 0 && (n as usize) < buf.len(), "test exe path must fit in 520 units");
        let inline = String::from_utf16_lossy(&buf[..n as usize]);
        assert_eq!(via_helper, inline);
        assert!(!via_helper.is_empty());
    }

    /// A buffer too small for the path makes `GetModuleFileNameW` truncate and
    /// return the buffer size; the helper must still return the complete path.
    #[test]
    fn small_buffer_returns_the_full_path_without_truncation() {
        let mut small = [0u16; 8];
        let via_helper = module_file_name_string(current_module(), &mut small);
        // The complete path, from a buffer big enough to hold it.
        let mut big = [0u16; 1024];
        // SAFETY: our own buffer and its length.
        let required = unsafe { GetModuleFileNameW(current_module(), big.as_mut_ptr(), big.len() as u32) };
        assert!(required > 8, "test exe path must exceed the 8-unit buffer");
        let full = String::from_utf16_lossy(&big[..required as usize]);
        assert_eq!(via_helper, full);
        assert_eq!(via_helper.encode_utf16().count(), required as usize);
    }
}

#[cfg(test)]
mod module_path_growing_tests {
    use super::{MAX_PATH_UNITS, module_path_growing};

    /// A fake `GetModuleFileNameW` for a path of `len` units: it needs `len + 1` units (the
    /// NUL). When the buffer is smaller it truncates, NUL-terminates in the last unit and
    /// returns the buffer size, like the real call. Records every buffer size it is called with.
    fn fake(len: usize, sizes: &mut Vec<usize>) -> impl FnMut(&mut [u16]) -> usize + '_ {
        move |buf| {
            sizes.push(buf.len());
            let n = len.min(buf.len());
            buf[..n].fill(u16::from(b'a'));
            if len + 1 > buf.len() {
                buf[buf.len() - 1] = 0;
                buf.len()
            } else {
                len
            }
        }
    }

    #[test]
    fn a_path_that_fits_is_returned_after_one_call() {
        let mut sizes = Vec::new();
        let mut buf = [0u16; 520];
        let path = module_path_growing(&mut buf, fake(519, &mut sizes));
        assert_eq!(path.len(), 519);
        assert_eq!(sizes, [520]);
    }

    #[test]
    fn a_truncated_path_grows_the_buffer_and_returns_the_whole_path() {
        // 520 units is the first call's buffer: it truncates and returns 520 (== nSize).
        let mut sizes = Vec::new();
        let mut buf = [0u16; 520];
        let path = module_path_growing(&mut buf, fake(520, &mut sizes));
        assert_eq!(path.len(), 520);
        assert_eq!(sizes, [520, 1040]);

        let mut sizes = Vec::new();
        let mut buf = [0u16; 520];
        let path = module_path_growing(&mut buf, fake(3000, &mut sizes));
        assert_eq!(path.len(), 3000);
        assert_eq!(sizes, [520, 1040, 2080, 4160]);
    }

    #[test]
    fn growth_stops_at_the_longest_windows_path_and_keeps_the_truncated_text() {
        let mut sizes = Vec::new();
        let mut buf = [0u16; 520];
        let path = module_path_growing(&mut buf, fake(40_000, &mut sizes));
        assert_eq!(path.len(), 519, "falls back to the first, truncated result");
        assert!(!path.contains('\0'), "without the NUL Windows wrote in the last unit");
        assert_eq!(*sizes.last().unwrap(), MAX_PATH_UNITS);
        assert!(sizes.iter().all(|&n| n <= MAX_PATH_UNITS));
    }

    #[test]
    fn a_failed_retry_keeps_the_truncated_text() {
        let mut calls = 0;
        let mut buf = [b'x' as u16; 4];
        let path = module_path_growing(&mut buf, |b| {
            calls += 1;
            if calls == 1 { b.len() } else { 0 }
        });
        assert_eq!(path, "xxxx");
        assert_eq!(calls, 2);
    }
}
