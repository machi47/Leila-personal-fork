# Local Windows build

`scripts/build-local.ps1` builds one explicitly pinned commit of this repository.
The default workspace is `D:\Games\GTA6\Leila-build`; the default is eight
parallel Cargo jobs, suitable as a conservative starting point on the personal
7800X3D / 64 GB machine. It does not change game settings or GPU drivers.

Run the verified helper in **64-bit, non-administrator Windows PowerShell 5.1
or later**. The release-specific bootstrap supplies a full 40-character commit
and verifies the helper before running it. To run an already verified copy:

```powershell
& 'D:\Games\GTA6\Leila-build\build-local.ps1' -SourceCommit '<full-40-character-commit>' -BuildRoot 'D:\Games\GTA6\Leila-build' -Jobs 8
```

Use the exact commit published with the candidate; a branch name is deliberately
not accepted. `-NoOpenExplorer` suppresses the final Explorer window. A successful
build opens the output executable's folder and prints its SHA-256. The helper
does not launch or replace your current game/launcher automatically.
Custom build roots must be local drive paths without spaces or command-shell
metacharacters; the repository's compiler path-remapping flags require this.

## What is stored locally

The helper claims an empty workspace, or a folder containing only the verified
`build-local.ps1`, and records ownership. It refuses unrelated existing files
and concurrent build/cleanup operations. Later runs reuse private tools and the
source checkout; local source changes are preserved and cause a clear stop.

| Folder | Contents |
| --- | --- |
| `tools` | Portable Git, Node, Python, Rustup manager; an owned MSVC instance only if required |
| `cargo`, `rustup`, `cache` | Private Cargo dependencies, Rust toolchain, npm cache |
| `source` | Checkout at the requested commit and Cargo/build outputs |
| `downloads`, `temp` | Verified downloads and temporary build files |
| `output\<commit>` | `leila.exe`, `SHA256SUMS.txt`, engine provenance and local build receipt |
| `logs`, `state` | Transcript, tool configuration and Microsoft installation ownership receipt |

PATH, tool homes, temporary locations and build variables are changed only for
the running process and restored when it exits. Existing Rust, Git, Node,
Python and Visual Studio installations are not uninstalled or overwritten.

## Microsoft compiler installation

The helper first finds an existing complete x64 MSVC/Windows SDK environment
using Microsoft's `vswhere`. It checks the compiler, linker, C runtime/import
libraries, Windows headers and resource compiler before selecting it.

If no complete installation exists, it uses the Microsoft-signed Visual Studio
2022 Build Tools installer, with the C++ workload, x64/x86 tools and Windows 11
SDK 26100. Only that installer requests administrator permission through UAC.
The normal build remains unelevated. An ownership receipt is saved **before**
installation begins.

**Microsoft Build Tools and Windows SDKs are not fully portable.** The selected
instance lives under `tools\vs2022`, but the Visual Studio Installer, registration,
shared SDKs and other shared components can use Windows/system locations.
Deleting the workspace alone is not the supported way to uninstall them.

A pre-existing Build Tools 2022 Release instance that lacks required components
is not silently modified. Microsoft does not support two instances with the
same version/edition/channel merely by choosing different paths. In that case,
complete the existing installation yourself or use a Windows Sandbox build.

Installer exit code **3010** is reported as reboot required. The helper does not
restart Windows. Restart when convenient and run the same command again. It
checks that a restart occurred before using an installation marked as requiring
one. Installation failures preserve the receipt and logs for recovery.

## Pinned tool downloads and dependencies

Portable downloads have fixed versions and SHA-256 values in the script:

| Tool | Version | Authoritative source |
| --- | --- | --- |
| MinGit x64, ordinary ZIP | 2.56.1.2 | [Git for Windows release and asset digest](https://github.com/git-for-windows/git/releases/tag/v2.56.1.windows.2) |
| Node x64 ZIP | 24.23.0 | [Node SHA-256 manifest](https://nodejs.org/dist/v24.23.0/SHASUMS256.txt) |
| Python x64 embeddable ZIP | 3.14.10 | [Python release checksums](https://www.python.org/downloads/release/python-31410/) |
| Rustup manager | 1.29.3 | [Rustup executable checksum](https://static.rust-lang.org/rustup/archive/1.29.3/x86_64-pc-windows-msvc/rustup-init.exe.sha256) |
| Rust MSVC toolchain | 1.98.1 | Repository toolchain pin; Rustup verifies distribution checksums |
| vswhere | 3.1.7 | [Microsoft release](https://github.com/microsoft/vswhere/releases/tag/3.1.7); fixed executable hash and valid Microsoft signature |

The VS bootstrapper is downloaded from Microsoft's supported VS 2022 Release
URL. Its trusted Microsoft Authenticode signature is mandatory, and its actual
SHA-256 is recorded. That servicing-channel installer is intentionally not
presented as a byte-for-byte pinned Microsoft toolchain; the resulting instance
and SDK versions are recorded in the local build receipt.

Rustup is run as a private **manager**, never as an installer. The official
`rustup-init` executable is saved as `rustup.exe`, automatic self-update is
disabled in its private configuration, and the pinned toolchain's real binaries
are used. This avoids the user-wide Windows uninstall registration performed by
the Rustup installer. See the [official Rustup executable-mode
instructions](https://blog.rust-lang.org/2026/11/03/Rustup-1.29.3/).

The audited locked Windows dependencies use MSVC for native C/C++ compilation:
`blake3`, `libmimalloc-sys`, `ring`, `vswhom-sys` and `embed-resource`. No CMake or
NASM installation is needed by the audited build. In particular, the packaged
[`ring` 0.17.14 build script](https://docs.rs/crate/ring/0.17.14/source/build.rs)
uses pregenerated Windows assembly objects; the maintainer's source-generation
path is not used. Python's startup-contract gate uses only its standard library.
The Tauri command uses `--no-bundle`, so installer packaging tools are unnecessary.
The working launcher on the target PC already establishes its WebView2 runtime.

## Cleanup

Run the generated `cleanup.ps1` from a normal PowerShell window. It checks the
ownership receipt and, if this helper installed Microsoft Build Tools, invokes
Microsoft's **scoped uninstaller for that exact instance**. Reused Visual Studio
installations are never selected for uninstall. If identity cannot be confirmed,
or an uninstall fails or requires restart, cleanup preserves the remaining files
and explains the next step.

After successful uninstall, cleanup removes the private source, tool, dependency,
download and temporary folders. It keeps `output`, `logs`, `state`, ownership
receipts and helper scripts so the EXE and the evidence of what happened survive.
Shared Microsoft SDK/installer components may remain in Windows. It never invokes
the global `InstallCleanup.exe`, edits registry settings, disables security
software, changes persistent PATH, or removes your game directory.

## Validation and limitations

The helper invokes the repository's supported `build-auto-capture.ps1`, which
verifies the exact patch recipe, runs transport/profile/startup checks, and builds
the embedded runtime, analysis helper and launcher. It stops on failed commands.
A local candidate is not automatically equivalent to every CI/native/GPU gate;
`local-build.json` explicitly records `gameValidated: false`.

The helper has parser and mocked control-flow checks. It has not been executed
end to end on the user's Windows machine. Build duration and required free disk
space depend on downloads, compiler caching and the source revision; the helper
makes no measured speed or memory claim. Eight jobs can be reduced with `-Jobs`.

For complete compiler-installation disposal, Windows Sandbox can build in its
guest and export the EXE to a mapped folder. Windows Pro/Enterprise/Education,
enabled virtualization and the optional Sandbox feature are required; enabling
the feature can require a host restart. It is a separate workflow, not an
automatic fallback that changes Windows features behind this helper.

Microsoft references: [installation locations](https://learn.microsoft.com/en-us/visualstudio/install/change-installation-locations?view=vs-2022),
[side-by-side instances](https://learn.microsoft.com/en-us/visualstudio/install/install-visual-studio-versions-side-by-side?view=vs-2022),
[installer arguments and exit codes](https://learn.microsoft.com/en-us/visualstudio/install/use-command-line-parameters-to-install-visual-studio?view=vs-2022),
and [Windows Sandbox](https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/).
