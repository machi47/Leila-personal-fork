# Leila 4K performance branch

## R5 source candidate

The `parallel/r5/09-integration` branch is the 106-patch source handoff for lane
10's independent Windows qualification. Its [report](engineering/parallel-r5/delivery/09-integration/REPORT.md)
records exact inputs, repairs, tests and exclusions. It has not published a new
EXE. Native-half lowering and producer heap feeding are excluded; IOCP stays
experimental/default-off. The ordinary GUI settings, installation and automatic
reports retain their existing behavior. The release instructions below describe
the published campaign baseline and remain available during qualification.

This branch contains implemented changes for a Ryzen 7 7800X3D / RX 7900 XT
20 GB / 64 GB Windows PC. The target remains Series X, **3840 × 2160 output,
FSR Quality and Software RT**, with 60 rendered FPS and separately verified
2× frame generation toward 120 displayed FPS. No target-game FPS gain or
cutscene-crash repair has been measured yet.

## Normal use: one launcher EXE

The complete GUI `leila.exe` is built, verified and published at source
`6e87875f4695522371f07fb1288ed39900d00cf8` with its **84-patch recipe**.
**[Download leila.exe](https://github.com/machi47/Leila-personal-fork/releases/download/performance-6e87875f4695/leila.exe)**
from the [preview release](https://github.com/machi47/Leila-personal-fork/releases/tag/performance-6e87875f4695).
It includes the Round 4 changes and automatic live reports. The EXE is the only program you
need to download. [VALIDATION.md](VALIDATION.md) records the exact source,
native check results, executable hash and verified publication.

1. Close the existing Leila launcher and game, then open the matching release's
   `leila.exe` under the same Windows account.
2. Keep the existing game folder and installation location, then press **Play**.
3. Keep playing. A background ZIP is requested after **15 minutes**, then about
   every 15 minutes. **Show diagnostics** reveals the latest published ZIP while
   the game is still running. Drop that file into chat whenever useful.
4. After exit, crash or Stop, the launcher finishes its local analysis and writes
   a separate final ZIP. Every live or final ZIP is capped at **448 MiB**.

There is no terminal, Codex session, compiler, access token or manual capture
control in this workflow. The GUI EXE embeds the runtime and helper, and Play
installs their updates automatically. The game does not need to be unpacked or
rebuilt again.

The same-account configuration at `%APPDATA%\Leila\config.json` selects the
existing installation. Its default is `%LOCALAPPDATA%\Leila`; saved custom
locations are reused. Keep the cache and game-data directories. If a translator
identity changes, Play automatically prepares compatible shaders. This release
includes shader-analysis changes, so that preparation may run after updating.
Shader preparation is separate from unpacking or rebuilding the game; no manual
game-file preparation is required for this update.

Live reports retain completed evidence and bounded partial stream excerpts;
they do not stop the game or run GPU replay. A failed publication keeps the
previous report available. Retention keeps the latest two live ZIPs per session,
up to 16 across sessions, plus the existing eight completed final sessions.
The 15-minute reporting interval does not trigger another intrusive GPU capture.

**Developers: start an implementation session with [CODEX-START-HERE.md](CODEX-START-HERE.md).**
The [complete 109-item checklist](engineering/SPACE-CHECKLIST-CROSSWALK.md)
accounts for the earlier requests without dropping open work. The
[implementation matrix](engineering/IMPLEMENTATION-ROUND-2.md) tracks the formal
tickets; [32 further source-grounded proposals](engineering/NEXT-OPTIMIZATIONS.md)
define the next opportunities. The detailed source contracts and commands remain
in [WINDOWS-PERFORMANCE-HANDOFF.md](WINDOWS-PERFORMANCE-HANDOFF.md).
The [CNF/Larp source comparison](engineering/CNF-LARP-COMPARISON.md) adds
architectural investigations while distinguishing prior art from changes already
implemented in this fork.

## What is implemented

The candidate includes exact integer and software-BVH address lowering,
complete-key shader/PSO work sharing, bounded compilation admission, immutable
XOR copy-plan reuse, and an optional texture bundle that selects dirty parts,
source spans and eligible CPU-prelude uploads. Local mapping history, CPU-only
prelude parallelism, adjacent readback-copy joining, exact placed-view overlap
queries and DirectStorage scratch reuse/accounting remove specific repeated work.
The late direct-SRV descriptor repair retains the correct owner and refreshes it
before submission preparation; broader descriptor cases remain separate work.

FSR changes protect input contents and callback owners, distinguish native SR
recording outcomes from queued work, reset invalid history and expose actual
provider/dimension samples. Async FG is implemented as a default-off startup
option with a bounded ownership protocol and a native fixture. Failed native
provider calls, actual cutscene transitions and generated images still need
target validation. Exact-build modification manifests, guarded shader payloads
and read-only outer-file overlays exist; they do not supply a game-specific
optimized shader or arbitrary executable hooks.

The published **84-patch release passed native Windows CPU/DXIL checks, both
embedded engine builds and complete GUI packaging**. It contains the
[Round 3 work reductions](engineering/IMPLEMENTATION-ROUND-3.md) plus
[automatic shader/workload evidence](engineering/AUTOMATIC-WORKLOAD-EVIDENCE.md)
from the earlier 76-patch checkpoint, and the
[Round 4 mechanisms](engineering/IMPLEMENTATION-ROUND-4.md): cancellation of
abandoned pending stream reads, reuse of successful scatter-decode scratch,
generation-qualified physical aliases with fewer temporary allocations,
shader-analysis work reuse and bounded first-use graphics-pipeline retention.
These changes use their normal eligible paths; the optional fitting-request
scheduler retains its existing switch.

SM 6.6 WARP shader replay was unavailable and is not recorded as a pass.
Radeon/game execution, FPS gains and cutscene-crash repair remain unverified. The manifest identifies
the exact ordered source recipe; older binaries do not contain subsequent
source changes. The [CNF/Larp comparison](engineering/CNF-LARP-COMPARISON.md)
records additional unimplemented mechanisms. The full CNF producer-announced GPU
heap feed remains unported; the Round 4 report distinguishes the implemented
memory changes from that larger integration.

## Evidence and current validation

The full launcher records automatically and publishes live and final reports
as described above. Recovery preserves incomplete sessions and uncertain
process identities. Nothing is uploaded automatically.

The report contains the 119-column frame stream, bounded logs and process
samples, an independent phase snapshot, exact build/settings identity and
available crash evidence. It also retains actual original/translated shader bytes,
selected GPU resource contents and exact command operands. A bundled helper
exports structured evidence and attempts guarded replay after the game exits.
The initial GPU snapshot alters scheduling, so the live FPS in this evidence
session is not a performance acceptance run. Sampled GPU queries retire against their producer
fences. Archive completeness, trace coverage and a valid performance comparison
are separate judgments; erased command lists invalidate equivalent-work gains.

See [automatic diagnostics](engineering/AUTOMATIC-DIAGNOSTICS.md) for contents,
limits, interpretation and Windows lifecycle acceptance. The verified artifact
linked above contains the collector and its matching local analysis helper.

## Developer-only: build the full launcher

The normal user downloads the packaged GUI EXE. For source development, install
Git, Rust/rustup, Node.js and Visual Studio C++ Build Tools with a Windows SDK,
then run from the repository root:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-auto-capture.ps1
```

Run `target/launcher/release/leila.exe`. This builds the GUI and embeds the
manifest's candidate engine. The upstream EXE already downloaded is a separate
binary. This is a build procedure, not a claim that native validation completed.

## Developer-only: build both engines on Windows

Install Git, Rust/rustup and Visual Studio C++ Build Tools with a Windows SDK.
From this repository's root:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-performance.ps1 -Variant Both
```

The script verifies ordered patch hashes and builds matching baseline/candidate
CLI engines. It retains resolved sources, logs and executable manifests under
`performance-build/<build-id>/`. Baseline uses the original 20 patches; candidate
uses every additional entry in `performance-provenance.json`. Node is needed for
the GUI launcher build. `engine/base-d` is only the vendored input to patch
application, not the complete candidate.

## Developer-only: controlled performance experiments

Open `performance-kit/Run-Leila-Performance.cmd` and select the built **CLI
runtime**, game directory, source save/data directory and AMD SDK directory.
The kit isolates save/settings copies and caches. Keep Software RT for the
primary comparison. Its texture, readback-join and async-FG checkboxes are
independent and off by default. The main launcher's Engine controls additionally
expose the separate experimental DirectStorage reservation and decode-replay
paths. Preserve each requested/effective setting in the report.

Use matched `DiagnosticUncapped` and `DiagnosticUncappedFG` runs, then capped
`Baseline60` and `Target120` for pacing. See
[performance-kit/README.md](performance-kit/README.md) for commands and isolation.
Logs measure host presents; displayed 120 FPS needs independent presentation
evidence. The separate `Collect-Leila-Stall.cmd` remains available for specialized
collection during a stall or after exit.

The earlier dirty-mip CPU benchmark and shader IR reductions remain useful
historical evidence. They predate later source/upload changes and are not
measurements of current game performance. Native parity, target-GPU execution,
capture overhead and the reported cutscene skip crash remain open gates.

Original upstream notices, README content and licenses are retained.
