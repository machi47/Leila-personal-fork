//! Native keyboard and mouse controls: the truekeys plug-in (GPL-3.0, its own GitHub release,
//! credited in NOTICE), set up in the game's folder so that keys send the game's own actions and
//! its prompts show key caps for the state the player is in.
//!
//! - The release's zip is downloaded once, checked against its SHA-256, and its installer, its
//!   DLL and their licences are kept in `bin\truekeys` (the installer wants the DLL beside it).
//! - The installer does the work in the game's folder, as its own README says: it keeps the
//!   game's `amd_fidelityfx_loader_xbox.dll` as `..._original.dll`, puts its DLL in its place,
//!   writes its key icons and its `truekeys.ini` (a newer version keeps the player's changed
//!   lines), and its uninstall puts the game's files back.
//! - With it in the game's folder, Clancy's own keyboard and mouse to controller mapping is off
//!   for the game (`play`'s `CLANCY_CONTROLS=pad`): the two would answer the same keys. What the
//!   layer sends as a pad is then only a real controller's, so the file's `host_pad` is `keep`
//!   (its default, `ignore`, would drop the controller).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::update::Progress;

pub const VERSION: &str = "0.4.4";
pub const PAGE: &str = "https://github.com/FiveNine/truekeys/releases/tag/v0.4.4";
const URL: &str = "https://github.com/FiveNine/truekeys/releases/download/v0.4.4/truekeys-0.4.4-windows.zip";
/// The zip's SHA-256, as the release lists it.
const SHA: &str = "07ACA668F166BD896512E932180BB188855A1E194ADD10555A74284DA28CE8D5";
/// The files taken from the zip into `bin\truekeys`, each with its SHA-256.
const MEMBERS: [(&str, &str); 4] = [
    ("truekeys-installer.exe", "4EBB94184D58D735CB01F2101CFA27B61AE34DD8D09FE2BC6EE6B7E76ABC647D"),
    ("truekeys.dll", "0AA8018F2AA3C5D9E7A5CCBA99DC405AE4A0AC3C29E14604D4D2600A97CAD48C"),
    ("LICENSE.txt", "3972DC9744F6499F0F9B2DBF76696F2AE7AD8AF9B23DDE66D6AF86C9DFB36986"),
    ("THIRD-PARTY.txt", "57D40A35888E7074BD7EFD4CD3877AB3ECBF30659D42220B895D90610F9A5560"),
];
/// The folder of the zip's files in it.
const ZIP_DIR: &str = "truekeys-0.4.4";
/// The game's FidelityFX loader, and the name the installer keeps it under.
const LOADER: &str = "amd_fidelityfx_loader_xbox.dll";
const LOADER_ORIGINAL: &str = "amd_fidelityfx_loader_xbox_original.dll";
/// The bindings file in the game's folder.
pub const INI: &str = "truekeys.ini";

/// Where the release's files are kept.
pub fn dir(bin: &Path) -> PathBuf {
    bin.join("truekeys")
}

/// Whether the release's files are in `bin` as downloaded.
pub fn fetched(bin: &Path) -> bool {
    MEMBERS.iter().all(|(name, sha)| clancy_net::sha256_file(&dir(bin).join(name)).is_ok_and(|got| got.eq_ignore_ascii_case(sha)))
}

/// Whether the game's folder `game` has it set up: the game's loader kept under its other name
/// and the bindings file beside it (read from the folder, no installer run).
pub fn installed(game: &Path) -> bool {
    game.join(LOADER_ORIGINAL).is_file() && game.join(LOADER).is_file() && game.join(INI).is_file()
}

/// Downloads the release into `bin\truekeys` (once: files already there as released are kept).
pub fn fetch(bin: &Path, progress: &Progress) -> Result<()> {
    if fetched(bin) {
        return Ok(());
    }
    let say = |s: String| {
        if let Ok(mut p) = progress.lock() {
            *p = s;
        }
    };
    let temp = std::env::temp_dir().join("clancy-truekeys");
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp)?;
    let zip = temp.join("truekeys.zip");
    say(format!("truekeys {VERSION}: downloading"));
    clancy_net::download(URL, &zip, |got, total| {
        if let Some(total) = total.filter(|t| *t > 0) {
            say(format!("truekeys {VERSION}: {} %", got * 100 / total));
        }
    })?;
    let sha = clancy_net::sha256_file(&zip)?;
    if !sha.eq_ignore_ascii_case(SHA) {
        bail!("the truekeys {VERSION} zip failed its SHA-256 check");
    }
    let members: Vec<String> = MEMBERS.iter().map(|(name, _)| format!("{ZIP_DIR}/{name}")).collect();
    clancy_net::unzip(&zip, &temp, &members)?;
    let to = dir(bin);
    std::fs::create_dir_all(&to)?;
    for (name, want) in MEMBERS {
        let from = temp.join(ZIP_DIR).join(name);
        let got = clancy_net::sha256_file(&from)?;
        if !got.eq_ignore_ascii_case(want) {
            bail!("{name} of truekeys {VERSION} failed its SHA-256 check");
        }
        std::fs::copy(&from, to.join(name)).with_context(|| format!("copying {name} into {}", to.display()))?;
    }
    let _ = std::fs::remove_dir_all(&temp);
    Ok(())
}

/// Runs the installer on the game's folder `game` with `what` (`--install`, `--uninstall`,
/// `--status`); its lines.
fn run(bin: &Path, game: &Path, what: &str) -> Result<Vec<String>> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let exe = dir(bin).join("truekeys-installer.exe");
    let out = std::process::Command::new(&exe)
        .arg(what)
        .arg(game)
        .current_dir(dir(bin))
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .with_context(|| format!("running {}", exe.display()))?;
    let lines: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .chain(String::from_utf8_lossy(&out.stderr).lines())
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    if !out.status.success() {
        bail!("{}", if lines.is_empty() { format!("the installer ended with {}", out.status) } else { lines.join("\n") });
    }
    Ok(lines)
}

/// Sets it up in the game's folder `game` (fetched first); the installer's lines.
pub fn install(bin: &Path, game: &Path, progress: &Progress) -> Result<Vec<String>> {
    fetch(bin, progress)?;
    if let Ok(mut p) = progress.lock() {
        *p = format!("truekeys {VERSION}: installing");
    }
    let lines = run(bin, game, "--install")?;
    let ini = game.join(INI);
    let text = std::fs::read_to_string(&ini).with_context(|| format!("reading {}", ini.display()))?;
    let kept = crate::keymap::set_option(&text, "host_pad", "keep");
    if kept != text {
        std::fs::write(&ini, kept).with_context(|| format!("writing {}", ini.display()))?;
    }
    Ok(lines)
}

/// Takes it out of the game's folder `game`, the game's files back; the installer's lines.
pub fn uninstall(bin: &Path, game: &Path) -> Result<Vec<String>> {
    if !fetched(bin) {
        bail!("the truekeys {VERSION} files are not in {}", dir(bin).display());
    }
    run(bin, game, "--uninstall")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_set_up_only_with_the_kept_loader_and_the_bindings() {
        let d = std::env::temp_dir().join(format!("clancy-nativekeys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(LOADER), b"x").unwrap();
        assert!(!installed(&d));
        std::fs::write(d.join(LOADER_ORIGINAL), b"x").unwrap();
        assert!(!installed(&d));
        std::fs::write(d.join(INI), b"[foot]\n").unwrap();
        assert!(installed(&d));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_members_are_named_as_the_zip_has_them() {
        assert!(URL.ends_with(&format!("{ZIP_DIR}-windows.zip")));
        assert!(PAGE.ends_with(&format!("v{VERSION}")));
        assert_eq!(MEMBERS.len(), 4);
    }
}
