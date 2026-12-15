//! The launcher's other services: the last crash and its report on GitHub, the logs' zip, the
//! saves of a Clancy folder beside this one, the shader cache, NVIDIA's shader heap.

use std::path::{Path, PathBuf};

use crate::paths::{Layer, Root};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The newest crash `crashes.log` holds (`unix time <n>, process <pid>` and the next line), if
/// it is under three days old.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crash {
    pub when: i64,
    pub what: String,
}

pub fn last_crash(layer: Option<&Layer>) -> Option<Crash> {
    let data = layer?.home.join("data");
    let mut best: Option<Crash> = None;
    for title in std::fs::read_dir(&data).ok()?.flatten() {
        let Ok(text) = std::fs::read_to_string(title.path().join("crashes.log")) else { continue };
        if let Some(c) = newest_in(&text)
            && best.as_ref().is_none_or(|b| c.when > b.when)
        {
            best = Some(c);
        }
    }
    let best = best?;
    (crate::paths::unix_now() - best.when <= 3 * 24 * 3600).then_some(best)
}

/// The text key of what to try for a crash whose line is `what`: the card stopped (device
/// removed: its memory full, or Windows resetting it for taking too long), the known crash while
/// loading, memory, or the report.
pub fn crash_hint(what: &str) -> &'static str {
    let w = what.to_ascii_lowercase();
    if ["0x887a0005", "0x887a0006", "0x887a0007", "device removed", "device_hung", "device hung"].iter().any(|k| w.contains(k)) {
        "hint_device_removed"
    } else if w.contains("+0x23cf683") {
        "hint_load_crash"
    } else if w.contains("+0x4da6315") {
        // (the report's line on the read, which `newest_in` adds)
        if w.contains("the drive stopped answering") { "hint_drive_gone" } else { "hint_game_file" }
    } else if w.contains("+0x2219650") {
        "hint_series_s_native"
    } else if ["0x8007000e", "out of memory", "e_outofmemory"].iter().any(|k| w.contains(k)) {
        "hint_memory"
    } else {
        "hint_generic"
    }
}

fn newest_in(text: &str) -> Option<Crash> {
    let lines: Vec<&str> = text.lines().collect();
    for i in (0..lines.len()).rev() {
        if let Some(rest) = lines[i].strip_prefix("unix time ")
            && let Some((n, _)) = rest.split_once(',')
            && let Ok(when) = n.trim().parse::<i64>()
        {
            let mut what = lines.get(i + 1).map_or(String::new(), |l| l.trim().to_owned());
            // Which read of the game's files failed, where the report says it (1.9.1).
            if let Some(read) = lines[i + 1..].iter().find_map(|l| l.trim().strip_prefix("the read that failed: ")) {
                what.push_str(&format!(" ({read})"));
            }
            return Some(Crash { when, what });
        }
    }
    None
}

/// `text` percent-encoded as .NET's `Uri.EscapeDataString` does (unreserved characters kept).
pub fn escape(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The address of a new issue on GitHub filled in for `crash`.
pub fn report_url(crash: &Crash, version: &str, gpu: &str, vram_gb: f64, ram_gb: f64, when: &str, zip: Option<&Path>) -> String {
    let mut what = crash.what.clone();
    let stripped = what.trim_start();
    if stripped.len() >= 7 && stripped[..7].eq_ignore_ascii_case("clancy:") {
        what = stripped[7..].trim_start().to_owned();
    }
    let title: String = format!("Crash: {what}").chars().take(120).collect();
    let zip_name = zip.and_then(|z| z.file_name()).map_or_else(|| "from the logs folder".to_owned(), |n| n.to_string_lossy().into_owned());
    let body = format!(
        "**Clancy** {version}\n**GPU** {gpu} ({:.0} GB)\n**RAM** {:.0} GB\n**When** {when}\n\n```\n{}\n```\n\nWhat was happening in the game: \n\n(Drag the zip {zip_name} here.)\n\n> Clancy never asks you to paste commands into PowerShell: a comment with `iex (irm ...)` or the like is a password stealer, do not run it (#354). / O Clancy nunca pede para colar comandos no PowerShell: um comentário com `iex (irm ...)` ou parecido rouba senhas, não rode (#354).\n",
        vram_gb.round(),
        ram_gb.round(),
        crash.what
    );
    format!("{}/issues/new?title={}&body={}", crate::paths::REPO_URL, escape(&title), escape(&body))
}

/// The logs' zip (`clancy.exe zip-logs`), the newest in `logs`; shown in Explorer.
pub fn log_zip(layer: &Layer) -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new(&layer.exe)
        .arg("zip-logs")
        .current_dir(&layer.home)
        .env("CLANCY_DATA_DIR", layer.home.join("data"))
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let zip = std::fs::read_dir(layer.home.join("logs"))
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")))
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())?
        .path();
    crate::paths::show_in_folder(&zip);
    Some(zip)
}

fn walk_files(d: &Path, n: &mut usize, newest: &mut Option<std::time::SystemTime>) {
    let Ok(entries) = std::fs::read_dir(d) else { return };
    for e in entries.flatten() {
        match e.file_type() {
            Ok(t) if t.is_dir() => walk_files(&e.path(), n, newest),
            Ok(_) => {
                *n += 1;
                if let Ok(m) = e.metadata().and_then(|m| m.modified())
                    && newest.is_none_or(|x| m > x)
                {
                    *newest = Some(m);
                }
            }
            Err(_) => {}
        }
    }
}

/// The files under `dir`, at any depth, and the newest one's time.
pub fn files_in(dir: &Path) -> (usize, Option<std::time::SystemTime>) {
    let (mut n, mut newest) = (0, None);
    walk_files(dir, &mut n, &mut newest);
    (n, newest)
}

/// The save files under `data\<title>\saves`, and the newest one's time.
fn saves_in(data: &Path) -> (usize, Option<std::time::SystemTime>) {
    let (mut n, mut newest) = (0, None);
    let Ok(titles) = std::fs::read_dir(data) else { return (0, None) };
    for t in titles.flatten() {
        walk_files(&t.path().join("saves"), &mut n, &mut newest);
    }
    (n, newest)
}

/// A Clancy folder beside this one with saves, when this one has none: (folder, files, newest).
pub fn other_saves(root: &Root) -> Option<(PathBuf, usize, i64)> {
    let layer = root.layer.as_ref()?;
    if !root.packaged || saves_in(&layer.home.join("data")).0 > 0 {
        return None;
    }
    let parent = root.dir.parent()?;
    let mut best: Option<(PathBuf, usize, std::time::SystemTime)> = None;
    for e in std::fs::read_dir(parent).ok()?.flatten() {
        let p = e.path();
        if p == root.dir || !p.join("bin").join("clancy.exe").is_file() {
            continue;
        }
        let (n, newest) = saves_in(&p.join("data"));
        if let Some(t) = newest
            && n > 0
            && best.as_ref().is_none_or(|b| t > b.2)
        {
            best = Some((p, n, t));
        }
    }
    let (p, n, t) = best?;
    let unix = t.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    Some((p, n, unix))
}

/// `robocopy from to` with the flags given and no listing; the exit code (8 or more is failure).
pub fn robocopy(from: &Path, to: &Path, flags: &[&str]) -> i32 {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("robocopy")
        .arg(from)
        .arg(to)
        .args(flags)
        .args(["/NFL", "/NDL", "/NJH", "/NJS", "/NP", "/R:2", "/W:1"])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_or(16, |s| s.code().unwrap_or(16))
}

/// Every file and folder in the shader cache's folder deleted.
pub fn clear_cache(dir: &Path) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        }
    }
}

/// NVIDIA's shader heap for `clancy.exe` in MiB as `clancy.exe nv-profile` reads it (512, the
/// driver's, where no profile sets it); `None` where it cannot be asked.
pub fn nv_heap_mb(layer: &Layer) -> Option<u32> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new(&layer.exe).arg("nv-profile").creation_flags(CREATE_NO_WINDOW).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mb = text
        .split("shader heap ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(512);
    Some(mb)
}

/// Whether `what` says the card stopped (device removed, a list that did not reset).
pub fn is_gpu_crash(what: &str) -> bool {
    let w = what.to_ascii_lowercase();
    w.contains("device removed") || w.contains("did not reset") || ["0x887a0005", "0x887a0006", "0x887a0007"].iter().any(|c| w.contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_crash_of_a_log() {
        let text = "unix time 100, process 1\nclancy: old\nunix time 200, process 2\nclancy: host GPU failure: device removed\n";
        assert_eq!(newest_in(text), Some(Crash { when: 200, what: "clancy: host GPU failure: device removed".into() }));
        assert!(is_gpu_crash("clancy: host GPU failure: device removed after 1 submissions"));
        assert!(is_gpu_crash("A instância (0x887A0005)"));
        assert!(!is_gpu_crash("clancy: unhandled exception 0xc0000005"));
    }

    #[test]
    fn the_report_address_is_escaped_and_named() {
        let c = Crash { when: 0, what: "clancy: unhandled exception 0x80000003".into() };
        let url = report_url(&c, "1.5.6", "AMD Radeon RX 7800 XT", 15.9, 31.8, "08/12/2026 12:00", Some(Path::new("C:\\x\\clancy-logs-1.zip")));
        assert!(url.starts_with("https://github.com/ka1qux/clancy-larp/issues/new?title=Crash%3A%20unhandled%20exception%200x80000003&body="));
        assert!(url.contains("%2A%2AGPU%2A%2A%20AMD%20Radeon%20RX%207800%20XT%20%2816%20GB%29"));
        assert!(url.contains("clancy-logs-1.zip"));
        assert_eq!(escape("a b~é"), "a%20b~%C3%A9");
    }
}

#[cfg(test)]
mod hint_tests {
    use super::crash_hint;

    #[test]
    fn crashes_get_the_hint_of_their_kind() {
        assert_eq!(crash_hint("clancy: host GPU failure: a host command list did not reset (The GPU device instance has been suspended. (0x887A0005)); device removed:"), "hint_device_removed");
        assert_eq!(crash_hint("clancy: unhandled exception 0xc0000005 at clancy-image-b99f876b74d4a77f.dll+0x23cf683 (write 0x0: nothing mapped there)"), "hint_load_crash");
        assert_eq!(crash_hint("clancy: unhandled exception 0xc0000005 at clancy-image-b99f876b74d4a77f.dll+0x2219650"), "hint_series_s_native");
        assert_eq!(crash_hint("allocation failed: E_OUTOFMEMORY"), "hint_memory");
        assert_eq!(crash_hint("clancy: unhandled exception 0xc0000005 at clancy-image.dll+0x1234567"), "hint_generic");
        assert_eq!(crash_hint("clancy: unhandled exception 0x80000003 at clancy-image.dll+0x4da6315"), "hint_game_file");
        let log = "unix time 5, process 1\nclancy: unhandled exception 0x80000003 at clancy-image.dll+0x4da6315\n  known cause: x\n  the read that failed: a.rpf at 64, the drive stopped answering (0x800701b1)\n  rax 0x2\n";
        let crash = super::newest_in(log).unwrap();
        assert!(crash.what.ends_with("+0x4da6315 (a.rpf at 64, the drive stopped answering (0x800701b1))"), "{}", crash.what);
        assert_eq!(crash_hint(&crash.what), "hint_drive_gone");
    }
}
