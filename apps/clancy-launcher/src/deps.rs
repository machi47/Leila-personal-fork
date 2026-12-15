//! The third-party DLLs Clancy needs, from their official sources, each checked against its
//! SHA-256 and its publisher's signature before it is put where `clancy.exe` looks (what
//! `install-deps.ps1` did):
//!
//! - `bin\D3D12\`: `D3D12Core.dll`, `d3d12SDKLayers.dll`, Microsoft's DirectX 12 Agility SDK
//!   1.620.2 (the `Microsoft.Direct3D.D3D12` package on nuget.org);
//! - `bin\fsr\`: AMD FidelityFX SDK v2.4.0's loader, upscaler and frame generation (AMD's
//!   GitHub, `signedbin`);
//! - `bin\dlss\`: NVIDIA DLSS v310.9.16 (NVIDIA's GitHub), on a PC with an NVIDIA card;
//! - `bin\dlss-<version>\`: an older DLSS upscaler of [`DLSS_OLDER`], when the Graphics page
//!   asks for it, with the frame generation of `bin\dlss\` beside it (NGX finds both in the
//!   folder `CLANCY_DLSS_PATH` names);
//! - `bin\xess\`: Intel XeSS frame generation and XeLL from the XeSS SDK v3.0.2 (Intel's GitHub
//!   release; the whole package, 73 MB, of which two DLLs and Intel's license are kept), when asked.
//!
//! A file already in place with the right SHA-256 is kept; nothing half-written is left.

use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::update::Progress;

const AGILITY_URL: &str = "https://www.nuget.org/api/v2/package/Microsoft.Direct3D.D3D12/1.620.2";
const AGILITY_SHA: &str = "70489669C2BBEAF318B62D72B0AC3E753D521387BFC848C9763791C4E920BFCC";
const AGILITY_FILES: [(&str, &str); 2] = [
    ("D3D12Core.dll", "70A6D47D335B4A15180544C01A35B84474522A369DC582D85FE057313A3AEAA0"),
    ("d3d12SDKLayers.dll", "3140822F550003D322B0A0681E0C40AF7364C561296A1D7EEB96B3258C9CD32D"),
];
const FSR_BASE: &str = "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX/signedbin/";
const FSR_FILES: [(&str, &str); 3] = [
    ("amd_fidelityfx_loader_dx12.dll", "E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB"),
    ("amd_fidelityfx_upscaler_dx12.dll", "AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE"),
    ("amd_fidelityfx_framegeneration_dx12.dll", "E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6"),
];
/// The DLSS fetched by default, and the older upscalers that can be picked in its place (the
/// SHA-256 of each `nvngx_dlss.dll`, all signed by NVIDIA): 310.5.3, the first of the second
/// transformer model's presets (M); 3.7.20, the last of the convolutional model, lighter on RTX
/// 20 and 30 cards.
pub const DLSS_VERSION: &str = "310.9.16";
pub const DLSS_OLDER: [(&str, &str); 2] = [
    ("310.5.3", "8707E53B26C68C606B98BF31C223485FF30D310A261B1A36D48B2EAABC1507EC"),
    ("3.7.20", "0D5560F8C09E23BCA5FF6922E41FE70FEFBEE2ED9D0D613EA3F12EF971D2D81B"),
];
const DLSS_BASE: &str = "https://raw.githubusercontent.com/NVIDIA/DLSS/v310.9.16/lib/Windows_x86_64/rel/";
/// Upscaling, frame generation and Ray Reconstruction (1.9: Ray Reconstruction too, which the
/// F10 switch had no file for).
const DLSS_FILES: [(&str, &str); 3] = [
    ("nvngx_dlss.dll", "D00B5B0AB29C3CA101B70C3A5ECB3A01B7EF33766A3383A28A18623083E6123E"),
    ("nvngx_dlssg.dll", "8D59D49B36410DD6B62FEF2503A5871D347415BD85D943FA0848563A95DD50C7"),
    ("nvngx_dlssd.dll", "B49435AE346F227FEAFE7BBE937D88277EA0EE7323975EC06488F377FDB46CEE"),
];

const XESS_URL: &str = "https://github.com/intel/xess/releases/download/v3.0.2/XeSS_SDK_3.0.2.zip";
const XESS_SHA: &str = "88B8A373F30E33F3558A77A93E634F11B8132FC3047EA1A8EDEEAD32B8471990";
const XESS_FILES: [(&str, &str); 2] = [
    ("libxess_fg.dll", "EC5E0C65E075570C6EDE72618BB666D0BE0C2E10B2EA9762C0FE8CB8E375AB27"),
    ("libxell.dll", "D2030DCD694FDA8F2EC7E044B13E6DB8F0B56D4BA9113A5EFAD334E3F3DED8C7"),
];

/// SDL3 (zlib licence), its official Windows build: pads XInput does not see (Nintendo's,
/// the Switch 2 Pro Controller over USB, 8BitDo and others), read by `clancy.exe` from
/// `bin\sdl` when the launcher's switch asks for it (`CLANCY_SDL_PATH`).
const SDL_URL: &str = "https://github.com/libsdl-org/SDL/releases/download/release-3.4.22/SDL3-3.4.22-win32-x64.zip";
const SDL_SHA: &str = "274A51D063F1E66DC4A529AF80E52E5F9DE382BE3F045B84F0560D76B277F417";
const SDL_DLL_SHA: &str = "6CFFCF8ABEA2D0368AC7685E1E9BDF02A4F8D02BC33F623801F5898DE70C9AA1";

/// NVIDIA Streamline 2.14.16 (its SDK's production DLLs, signed by NVIDIA): the frame
/// generation backend `clancy.exe` takes from `bin\streamline` (`clancy_gpu::slfg`), and what
/// OptiScaler answers for DLSS frame generation through. Only these five of the 276 MB SDK.
const SL_URL: &str = "https://github.com/NVIDIA-RTX/Streamline/releases/download/v2.14.16/streamline-sdk-v2.14.16.zip";
const SL_SHA: &str = "32041E51DB0CAB709A271B72A352281B690C2ABBD669A827809401A5DD23956B";
const SL_FILES: [(&str, &str); 5] = [
    ("sl.interposer.dll", "B1D7395AEBD7B9722841D64DCF7433680020B6A8E421F851C16D5BA0C2182EDF"),
    ("sl.common.dll", "38EEA3B4209AFC455636EA372B5933D65FCC13BECEC6C84D101DCFC4D8648F75"),
    ("sl.dlss_g.dll", "3ED9538DF724993BEA8A050195A6A78B9C8C8A566D5B05ADE477AAB3C390E90F"),
    ("sl.reflex.dll", "443577E869352436FF7EC8F4D9C90418D3E95368436CE219261E0F4F07A38122"),
    ("sl.pcl.dll", "5698C38E722318681F215C9FE68E45B9BEDD51378ACC699D8EEE26E961E57770"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    Agility,
    Fsr,
    Dlss,
    /// The older DLSS upscaler [`DLSS_OLDER`]`[n]`.
    DlssOlder(usize),
    Xess,
    Sdl,
    Streamline,
}

fn has_sha(path: &Path, sha: &str) -> bool {
    path.is_file() && clancy_net::sha256_file(path).is_ok_and(|s| s == sha)
}

fn signed_by(path: &Path, who: &str) -> bool {
    clancy_net::signer(path).is_ok_and(|s| s.contains(who))
}

/// `url` into `to`, checked against `sha`; nothing left at `to` otherwise.
fn save_checked(url: &str, to: &Path, sha: &str, say: &dyn Fn(String)) -> Result<()> {
    let name = to.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    clancy_net::download(url, to, |done, total| {
        say(match total {
            Some(t) if t > 0 => format!("{name}: {} / {} MB", done >> 20, (t >> 20).max(1)),
            _ => format!("{name}: {} MB", done >> 20),
        })
    })
    .with_context(|| format!("download of {url}"))?;
    let got = clancy_net::sha256_file(to)?;
    if got != sha {
        let _ = std::fs::remove_file(to);
        bail!("SHA-256 of {url} is {got}, not {sha}; not installed");
    }
    Ok(())
}

/// Installs `set` into `bin`; the lines of what was done.
pub fn install(bin: &Path, set: Set, progress: &Progress) -> Result<Vec<String>> {
    let say = |s: String| {
        if let Ok(mut p) = progress.lock() {
            *p = s;
        }
    };
    let mut done = Vec::new();
    let temp = std::env::temp_dir().join("clancy-deps");
    std::fs::create_dir_all(&temp)?;
    match set {
        Set::Agility => {
            let dir = bin.join("D3D12");
            std::fs::create_dir_all(&dir)?;
            if AGILITY_FILES.iter().all(|(n, sha)| has_sha(&dir.join(n), sha)) {
                done.push(format!("Agility SDK: already in {}", dir.display()));
            } else {
                let pkg = temp.join("Microsoft.Direct3D.D3D12.1.620.2.nupkg");
                save_checked(AGILITY_URL, &pkg, AGILITY_SHA, &say)?;
                let x = temp.join("agility");
                let _ = std::fs::remove_dir_all(&x);
                let members: Vec<String> = AGILITY_FILES.iter().map(|(n, _)| format!("build/native/bin/x64/{n}")).collect();
                clancy_net::unzip(&pkg, &x, &members)?;
                for (n, sha) in AGILITY_FILES {
                    let from = x.join("build").join("native").join("bin").join("x64").join(n);
                    if !from.is_file() {
                        bail!("{n} is not in the package");
                    }
                    let to = dir.join(n);
                    std::fs::copy(&from, &to)?;
                    if !has_sha(&to, sha) || !signed_by(&to, "Microsoft Corporation") {
                        let _ = std::fs::remove_file(&to);
                        bail!("{n} failed its SHA-256 or signature check");
                    }
                }
                let _ = std::fs::remove_dir_all(&x);
                let _ = std::fs::remove_file(&pkg);
                done.push(format!("Agility SDK: installed in {} (signed by Microsoft, SHA-256 checked)", dir.display()));
            }
        }
        Set::Xess => {
            let dir = bin.join("xess");
            std::fs::create_dir_all(&dir)?;
            if XESS_FILES.iter().all(|(n, sha)| has_sha(&dir.join(n), sha)) {
                done.push(format!("XeSS: already in {}", dir.display()));
            } else {
                let pkg = temp.join("XeSS_SDK_3.0.2.zip");
                save_checked(XESS_URL, &pkg, XESS_SHA, &say)?;
                let x = temp.join("xess");
                let _ = std::fs::remove_dir_all(&x);
                let mut members: Vec<String> = XESS_FILES.iter().map(|(n, _)| format!("bin/{n}")).collect();
                members.push("LICENSE.txt".to_owned());
                clancy_net::unzip(&pkg, &x, &members)?;
                for (n, sha) in XESS_FILES {
                    let from = x.join("bin").join(n);
                    if !from.is_file() {
                        bail!("{n} is not in the package");
                    }
                    let to = dir.join(n);
                    std::fs::copy(&from, &to)?;
                    if !has_sha(&to, sha) || !signed_by(&to, "Intel Corporation") {
                        let _ = std::fs::remove_file(&to);
                        bail!("{n} failed its SHA-256 or signature check");
                    }
                }
                // Intel's terms go with its files (its license asks for them with a redistribution).
                let _ = std::fs::copy(x.join("LICENSE.txt"), dir.join("LICENSE.txt"));
                let _ = std::fs::remove_dir_all(&x);
                let _ = std::fs::remove_file(&pkg);
                done.push(format!("XeSS: installed in {} (signed by Intel, SHA-256 checked)", dir.display()));
            }
        }
        Set::Streamline => {
            let dir = bin.join("streamline");
            std::fs::create_dir_all(&dir)?;
            if SL_FILES.iter().all(|(n, sha)| has_sha(&dir.join(n), sha)) {
                done.push(format!("Streamline: already in {}", dir.display()));
            } else {
                let pkg = temp.join("streamline-sdk-v2.14.16.zip");
                save_checked(SL_URL, &pkg, SL_SHA, &say)?;
                let x = temp.join("streamline");
                let _ = std::fs::remove_dir_all(&x);
                let mut members: Vec<String> = SL_FILES.iter().map(|(n, _)| format!("bin/x64/{n}")).collect();
                members.push("license.txt".to_owned());
                clancy_net::unzip(&pkg, &x, &members)?;
                for (n, sha) in SL_FILES {
                    let from = x.join("bin").join("x64").join(n);
                    if !from.is_file() {
                        bail!("{n} is not in the package");
                    }
                    let to = dir.join(n);
                    std::fs::copy(&from, &to)?;
                    if !has_sha(&to, sha) || !signed_by(&to, "NVIDIA Corporation") {
                        let _ = std::fs::remove_file(&to);
                        bail!("{n} failed its SHA-256 or signature check");
                    }
                }
                // NVIDIA's terms go with its files.
                let _ = std::fs::copy(x.join("license.txt"), dir.join("license.txt"));
                let _ = std::fs::remove_dir_all(&x);
                let _ = std::fs::remove_file(&pkg);
                done.push(format!("Streamline 2.14.16: installed in {} (signed by NVIDIA, SHA-256 checked)", dir.display()));
            }
        }
        Set::Sdl => {
            let dir = bin.join("sdl");
            std::fs::create_dir_all(&dir)?;
            if has_sha(&dir.join("SDL3.dll"), SDL_DLL_SHA) {
                done.push(format!("SDL3: already in {}", dir.display()));
            } else {
                let pkg = temp.join("SDL3-3.4.22-win32-x64.zip");
                save_checked(SDL_URL, &pkg, SDL_SHA, &say)?;
                let x = temp.join("sdl");
                let _ = std::fs::remove_dir_all(&x);
                clancy_net::unzip(&pkg, &x, &["SDL3.dll".to_owned(), "LICENSE.txt".to_owned()])?;
                let to = dir.join("SDL3.dll");
                std::fs::copy(x.join("SDL3.dll"), &to)?;
                if !has_sha(&to, SDL_DLL_SHA) {
                    let _ = std::fs::remove_file(&to);
                    bail!("SDL3.dll failed its SHA-256 check");
                }
                // SDL's licence goes with its file.
                let _ = std::fs::copy(x.join("LICENSE.txt"), dir.join("LICENSE.txt"));
                let _ = std::fs::remove_dir_all(&x);
                let _ = std::fs::remove_file(&pkg);
                done.push(format!("SDL3 3.4.22: installed in {} (SHA-256 checked)", dir.display()));
            }
        }
        Set::DlssOlder(n) => {
            let (version, sha) = DLSS_OLDER[n];
            let dir = bin.join(format!("dlss-{version}"));
            std::fs::create_dir_all(&dir)?;
            let to = dir.join("nvngx_dlss.dll");
            if has_sha(&to, sha) {
                done.push(format!("DLSS {version}: already in place"));
            } else {
                let url = format!("https://raw.githubusercontent.com/NVIDIA/DLSS/v{version}/lib/Windows_x86_64/rel/nvngx_dlss.dll");
                save_checked(&url, &to, sha, &say)?;
                if !signed_by(&to, "NVIDIA Corporation") {
                    let _ = std::fs::remove_file(&to);
                    bail!("nvngx_dlss.dll {version} is not signed by NVIDIA Corporation");
                }
                done.push(format!("DLSS {version}: nvngx_dlss.dll installed (signed, SHA-256 checked)"));
            }
            // Frame generation and Ray Reconstruction from the newest, beside it.
            for name in ["nvngx_dlssg.dll", "nvngx_dlssd.dll"] {
                let from = bin.join("dlss").join(name);
                if from.is_file() {
                    std::fs::copy(&from, dir.join(name)).with_context(|| format!("copying {} into {}", from.display(), dir.display()))?;
                }
            }
        }
        Set::Fsr | Set::Dlss => {
            let (sub, base, files, who, label) = match set {
                Set::Fsr => ("fsr", FSR_BASE, &FSR_FILES[..], "Advanced Micro Devices", "FSR"),
                _ => ("dlss", DLSS_BASE, &DLSS_FILES[..], "NVIDIA Corporation", "DLSS"),
            };
            let dir = bin.join(sub);
            std::fs::create_dir_all(&dir)?;
            for (n, sha) in files {
                let to = dir.join(n);
                if has_sha(&to, sha) {
                    done.push(format!("{label}: {n} already in place"));
                    continue;
                }
                save_checked(&format!("{base}{n}"), &to, sha, &say)?;
                if !signed_by(&to, who) {
                    let _ = std::fs::remove_file(&to);
                    bail!("{n} is not signed by {who}");
                }
                done.push(format!("{label}: {n} installed (signed, SHA-256 checked)"));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&temp);
    Ok(done)
}

#[cfg(test)]
mod older_dlss_tests {
    use super::*;

    /// With `CLANCY_TEST_DLSS_FETCH` set: the newest DLSS's three files are fetched from NVIDIA and
    /// checked, and a folder that lacks only Ray Reconstruction's gets that one alone.
    #[test]
    fn the_newest_dlss_is_fetched_and_a_missing_file_alone_completed() {
        if std::env::var_os("CLANCY_TEST_DLSS_FETCH").is_none() {
            return;
        }
        let bin = std::env::temp_dir().join(format!("clancy-dlss-newest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&bin);
        let progress: Progress = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let lines = install(&bin, Set::Dlss, &progress).unwrap();
        assert_eq!(lines.iter().filter(|l| l.contains("installed")).count(), 3, "{lines:?}");
        std::fs::remove_file(bin.join("dlss").join("nvngx_dlssd.dll")).unwrap();
        let lines = install(&bin, Set::Dlss, &progress).unwrap();
        assert_eq!(lines.iter().filter(|l| l.contains("installed")).count(), 1, "{lines:?}");
        assert!(bin.join("dlss").join("nvngx_dlssd.dll").is_file());
        let _ = std::fs::remove_dir_all(&bin);
    }

    /// With `CLANCY_TEST_DLSS_FETCH` set: each older DLSS is fetched from NVIDIA, checked, and the
    /// newest's frame generation copied beside it (downloads about 100 MB).
    #[test]
    fn older_dlss_upscalers_are_fetched_checked_and_given_frame_generation() {
        if std::env::var_os("CLANCY_TEST_DLSS_FETCH").is_none() {
            return;
        }
        let bin = std::env::temp_dir().join(format!("clancy-dlss-older-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&bin);
        std::fs::create_dir_all(bin.join("dlss")).unwrap();
        std::fs::write(bin.join("dlss").join("nvngx_dlssg.dll"), b"fg").unwrap();
        let progress: Progress = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        for (n, (version, _)) in DLSS_OLDER.iter().enumerate() {
            let lines = install(&bin, Set::DlssOlder(n), &progress).unwrap();
            assert!(lines[0].contains("installed"), "{lines:?}");
            let dir = bin.join(format!("dlss-{version}"));
            assert_eq!(std::fs::read(dir.join("nvngx_dlssg.dll")).unwrap(), b"fg");
            // Again: kept, not fetched.
            let lines = install(&bin, Set::DlssOlder(n), &progress).unwrap();
            assert!(lines[0].contains("already"), "{lines:?}");
        }
        let _ = std::fs::remove_dir_all(&bin);
    }
}
