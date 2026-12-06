# Collect a Leila stall or crash snapshot

Extract this package, keep `Collect-Leila-Stall.cmd` and `Collect-Leila-Stall.ps1` together, and **double-click `Collect-Leila-Stall.cmd`**. It works while the game runs or after it has crashed. No game-menu interaction, administrator privileges or restart is required.

The collector samples the Leila processes for about five seconds, then gathers local metadata and current logs. System queries and ZIP creation can take additional time. The command window prints the location of a timestamped **`Leila-Diagnostics-...zip` on your Desktop**. Send that ZIP privately to the person diagnosing the run.

## What it records

- The launcher configuration's install directory and options, running Leila process IDs/command lines when accessible, and executable SHA-256/PE identities. The installed `engine/leila.exe` is identified even after its process exits.
- A short CPU and process-I/O sample, CPU/GPU/driver identity, memory/page-file information and local disk free space. Process I/O includes more than disk traffic; the sample does not establish a bottleneck or prove a deadlock.
- Up to **12 known game, preload, detailed-engine and title crash log files**, capped at **512 KiB per source file**. The two newest title crash logs per installation are prioritized. Small logs are complete. Larger logs become separate **head** and **tail** files so initial effective settings and recent activity remain available. The JSON records source paths, offsets, lengths, hashes and errors. A byte boundary can split a line or UTF-8 character.

The script discovers the configured install through `%APPDATA%\Leila\config.json`, running engines and the normal `%LOCALAPPDATA%\Leila` default. It reads the known `logs` and `home\logs` locations and the exact `data/<eight-hex-digit-title-id>/crashes.log` paths. It does not traverse save directories or read game assets, saves or cache contents; edit settings; stop processes; create memory dumps; or upload anything.

Logs and metadata can contain local paths, command lines and other runtime text. Review the ZIP before sharing it publicly. GPU utilization counters are deliberately omitted; an existing stats-panel or Task Manager screenshot can complement the archive.

## Custom locations

Open PowerShell in the extracted package folder and run:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\Collect-Leila-Stall.ps1 -InstallDirectory "D:\Leila" -OutputDirectory "D:\Diagnostics"
```

`-InstallDirectory` and `-OutputDirectory` are optional. The execution-policy option applies only to this PowerShell process. If collection fails, the command window prints the temporary folder containing any partial evidence.

## Validation and limits

The collector uses Windows PowerShell 5.1-compatible syntax and APIs. Portable fixtures validate syntax, install/root-path handling, bounded discovery, reading open logs, exact head/tail bytes, PE parsing, CPU/I/O arithmetic, missing counters, PID reuse and a ZIP/JSON round trip:

```powershell
pwsh -NoProfile -File .\Collect-Leila-Stall.ps1 -SelfTest
```

Those fixtures ran under PowerShell 7.7. **Windows PowerShell 5.1 execution, Windows CIM queries and collection from a live Leila game have not been tested in the preparation environment.** Inaccessible fields remain unknown; query failures are recorded without asking for elevation. The archive is diagnostic evidence, not a measured game-performance result.
