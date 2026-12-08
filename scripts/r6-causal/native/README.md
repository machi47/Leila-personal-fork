# Native submission-boundary experiment

The probe is intentionally independent of the title. It records identical deterministic compute dispatches into disjoint UAV buffers using documented COMMON promotion/decay only at completed outer scopes, never depending on decay between dispatches. Before every measurement all outputs are poisoned and independently verified, so an omitted dispatch cannot pass by leaving old output. Every measured run reads back and compares **every word** against a CPU oracle; verification is outside the measured workload interval. The same list objects are reused only after the native fence and verification complete. A separate gate fence allows prequeueing work; a bounded watchdog opens it if the driver stalls the CPU and invalidates that row. No input injection, game launch, registry changes, access protection changes or installation writes.

Build in an existing x64 MSVC environment (the script can locate installed Visual Studio Build Tools):
```powershell
cmd /c scripts\r6-causal\native\build-native.cmd D:\Dev\leila-out\r6-causal-probe
```
Run the correctness pass with the debug layer if installed, while no game or competing build is active:
```powershell
& D:\Dev\leila-out\r6-causal-probe\submit_probe.exe --debug --dispatches 64 --words 1024 --loops 8 --reps 1
```
Then measure without the debug layer:
```powershell
$dir = 'D:\Dev\leila-out\r6-causal-probe'
$run = Start-Process -FilePath "$dir\submit_probe.exe" -ArgumentList @('--dispatches','256','--words','4096','--loops','16','--reps','7') -Wait -PassThru -NoNewWindow -RedirectStandardOutput "$dir\probe.csv" -RedirectStandardError "$dir\probe-meta.txt"
if ($run.ExitCode -ne 0) { throw "Native probe failed: $($run.ExitCode)" }
python scripts\r6-causal\native\report.py D:\Dev\leila-out\r6-causal-probe\probe.csv
```
The program selects an actual AMD adapter matching "7900 XT" rather than silently using WARP or the CPU iGPU; use --adapter for a more specific substring if necessary. Repeat on the same driver at 64, 256 and 512 dispatches (adjust work to stay in the documented bound), and optionally run --loops 1 and 32 to vary work per dispatch. Save adapter metadata, release binary hash, exact command and CSV. Do not run the performance experiment simultaneously with native builds, RGP capture, or gameplay. The test cannot establish actual game workload equivalence; it establishes this machine's sensitivity to separate native submit calls and fine command buffers.

`separate` and `batchall` use the exact same list objects and dispatches but change call grouping. `fused*` additionally changes the number of native command buffers. All modes retain one pair of timestamp markers, one completion fence and separate validation. `queued` removes most host feeding delay via a gate; `live` deliberately includes it. GPU brackets include driver/queue effects, not just shader execution. Readback validation does not enter the bracket. Warmups are rep=-1. Reject invalid/failed rows, do not average debug and release timing, and use paired replicate medians. Use hardware RGP traces for actual gameplay attribution separately.

This is newly authored native source, not a locally compiled Windows binary. Windows/MSVC execution, actual Radeon results and debug-layer qualification remain pending. Do not claim a speedup until those runs succeed.
