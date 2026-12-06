#Requires -Version 5.1
<#!
Read-only collection from the normal Leila launcher. No game-asset/cache/save reads,
configuration changes, process termination, elevation or memory dumps.
Portable fixtures: pwsh -NoProfile -File .\Collect-Leila-Stall.ps1 -SelfTest
!#>
[CmdletBinding()]
param(
    [string]$OutputDirectory,
    [string]$InstallDirectory,
    [ValidateRange(2,15)][int]$SampleSeconds = 5,
    [ValidateRange(1,24)][int]$MaxLogFiles = 12,
    [ValidateRange(65536,2097152)][int]$MaxBytesPerLog = 524288,
    [switch]$SelfTest
)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$script:CollectionErrors = New-Object 'Collections.Generic.List[string]'
$script:Utf8 = New-Object Text.UTF8Encoding($false)

function Write-CollectorJson {
    param([string]$Path, $Value)
    [IO.File]::WriteAllText($Path, ($Value | ConvertTo-Json -Depth 12), $script:Utf8)
}
function Get-PropertyValue {
    param($Object, [string]$Name)
    if ($null -ne $Object -and $null -ne $Object.PSObject.Properties[$Name]) { return $Object.$Name }
    return $null
}
function Convert-Counter {
    param($Value)
    if ($null -eq $Value) { return $null }
    [UInt64]$number = 0
    if ([UInt64]::TryParse([string]$Value, [ref]$number)) { return $number }
    return $null
}
function Read-LauncherConfig {
    param([string]$Path)
    if (-not [IO.File]::Exists($Path)) { return $null }
    $stream = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
    try {
        if ($stream.Length -gt 262144) { throw 'Launcher config exceeds the 256 KiB collection limit.' }
        $reader = New-Object IO.StreamReader($stream, [Text.Encoding]::UTF8, $true)
        try { return ($reader.ReadToEnd() | ConvertFrom-Json) } finally { $reader.Dispose() }
    } finally { $stream.Dispose() }
}
function Get-InstallCandidates {
    param([string]$Explicit, $Config, [string]$Default, [object[]]$Processes)
    $asked = New-Object 'Collections.Generic.List[object]'
    if ($Explicit) { $asked.Add([pscustomobject]@{path=$Explicit;source='explicit argument'}) }
    foreach ($process in $Processes) {
        $exe = Get-PropertyValue $process 'executablePath'
        if ($exe) {
            $parent = Split-Path -Parent $exe
            if ((Split-Path -Leaf $parent) -eq 'engine') { $asked.Add([pscustomobject]@{path=(Split-Path -Parent $parent);source='running engine path'}) }
        }
    }
    $configured = Get-PropertyValue $Config 'installDir'
    if ($configured) { $asked.Add([pscustomobject]@{path=[string]$configured;source='launcher config installDir'}) }
    if ($Default) { $asked.Add([pscustomobject]@{path=$Default;source='launcher default'}) }
    $seen = @{}
    foreach ($candidate in $asked) {
        try {
            $full = [IO.Path]::GetFullPath($candidate.path)
            $root = [IO.Path]::GetPathRoot($full)
            $trimmed = $full.TrimEnd([IO.Path]::DirectorySeparatorChar, [IO.Path]::AltDirectorySeparatorChar)
            $full = if ($trimmed.Length -lt $root.Length) { $root } else { $trimmed }
        }
        catch { $script:CollectionErrors.Add("Invalid install path: $($_.Exception.Message)"); continue }
        if ($seen.ContainsKey($full)) { continue }
        $seen[$full] = $true
        [pscustomobject]@{path=$full;source=$candidate.source}
        if ($seen.Count -ge 6) { break }
    }
}
function Find-CurrentLogs {
    param([object[]]$Installs, [int]$Limit)
    $chosen = New-Object 'Collections.Generic.List[object]'
    $seen = @{}
    foreach ($install in $Installs) {
        # Only the engine's exact crash-log basename in title-ID directories is
        # whitelisted. Do not recurse through saves, storage or game assets.
        $data = Join-Path $install.path 'data'
        if (Test-Path -LiteralPath $data -PathType Container) {
            try {
                $dataInfo = Get-Item -LiteralPath $data
                if (-not ($dataInfo.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                    $titleDirs = @(Get-ChildItem -LiteralPath $data -Directory | Where-Object { $_.Name -match '^[0-9a-fA-F]{8}$' -and -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) })
                    $crashes = @($titleDirs | ForEach-Object {
                        $path = Join-Path $_.FullName 'crashes.log'
                        if (Test-Path -LiteralPath $path -PathType Leaf) { Get-Item -LiteralPath $path }
                    } | Where-Object { -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) } | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 2)
                    foreach ($file in $crashes) {
                        if ($seen.ContainsKey($file.FullName)) { continue }
                        $seen[$file.FullName] = $true
                        $chosen.Add([pscustomobject]@{path=$file.FullName;install=$install.path;group='title-crash';modifiedUtc=$file.LastWriteTimeUtc.ToString('o')})
                        if ($chosen.Count -ge $Limit) { return $chosen.ToArray() }
                    }
                }
            } catch { $script:CollectionErrors.Add("Crash-log discovery: $($_.Exception.Message)") }
        }
        foreach ($group in @(@('logs','game-*.log'), @('logs','preload-*.log'), @('home/logs','leila-play-*.log'))) {
            $folder = Join-Path $install.path $group[0]
            if (-not (Test-Path -LiteralPath $folder -PathType Container)) { continue }
            try { $files = @(Get-ChildItem -LiteralPath $folder -File -Filter $group[1] | Where-Object { -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) } | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 2) }
            catch { $script:CollectionErrors.Add("Log discovery: $($_.Exception.Message)"); continue }
            foreach ($file in $files) {
                if ($seen.ContainsKey($file.FullName)) { continue }
                $seen[$file.FullName] = $true
                $chosen.Add([pscustomobject]@{path=$file.FullName;install=$install.path;group=$group[0];modifiedUtc=$file.LastWriteTimeUtc.ToString('o')})
                if ($chosen.Count -ge $Limit) { return $chosen.ToArray() }
            }
        }
    }
    return $chosen.ToArray()
}
function Get-ExecutableCandidates {
    param([object[]]$Installs, [object[]]$Processes)
    $seen = @{}
    foreach ($process in $Processes) {
        $path = Get-PropertyValue $process 'executablePath'
        if ($path -and -not $seen.ContainsKey($path)) {
            $seen[$path] = $true
            [pscustomobject]@{path=[string]$path;source='observed process'}
        }
    }
    foreach ($install in $Installs) {
        $path = Join-Path (Join-Path $install.path 'engine') 'leila.exe'
        if ($seen.ContainsKey($path) -or -not [IO.File]::Exists($path)) { continue }
        $seen[$path] = $true
        [pscustomobject]@{path=$path;source='installed runtime; may no longer be running'}
    }
}
function Copy-StreamRange {
    param([IO.Stream]$InputStream, [long]$Offset, [int]$Count, [string]$Destination)
    $InputStream.Position = $Offset
    $output = [IO.File]::Open($Destination, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read)
    $buffer = New-Object byte[] 32768
    $copied = 0
    try {
        while ($copied -lt $Count) {
            $read = $InputStream.Read($buffer, 0, [Math]::Min($buffer.Length, $Count - $copied))
            if ($read -eq 0) { break }
            $output.Write($buffer, 0, $read); $copied += $read
        }
    } finally { $output.Dispose() }
    return $copied
}
function Copy-BoundedLog {
    param([string]$Source, [string]$DestinationBase, [int]$Limit)
    $info = Get-Item -LiteralPath $Source
    if ($info.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Log links/junctions are not followed.' }
    $stream = [IO.File]::Open($Source, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
    $parts = @()
    try {
        $initialLength = $stream.Length
        $plans = New-Object 'Collections.Generic.List[object]'
        if ($initialLength -le $Limit) {
            $plans.Add(@('full', 0L, [int]$initialLength))
        } else {
            $head = [Math]::Min(32768, [int]($Limit / 4))
            $plans.Add(@('head',0L,$head))
            $plans.Add(@('tail',($initialLength - ($Limit - $head)),($Limit - $head)))
        }
        foreach ($plan in $plans) {
            $destination = $DestinationBase + '.' + $plan[0] + '.log'
            $copied = Copy-StreamRange $stream ([long]$plan[1]) ([int]$plan[2]) $destination
            $parts += [ordered]@{file=[IO.Path]::GetFileName($destination);part=$plan[0];sourceOffsetBytes=[long]$plan[1];requestedBytes=[int]$plan[2];copiedBytes=$copied;sha256=(Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash.ToLowerInvariant()}
        }
        $finalLength = $stream.Length
    } finally { $stream.Dispose() }
    return [ordered]@{
        sourcePath=$Source;sourceLastWriteUtc=$info.LastWriteTimeUtc.ToString('o');initialBytes=$initialLength;finalBytes=$finalLength
        truncated=($initialLength -gt $Limit);parts=$parts
        note='Byte snapshot while the game can continue writing. A head/tail boundary may split a UTF-8 character or line; parts are not continuous. No full-source hash was read.'
    }
}
function Get-PeIdentity {
    param([string]$Path)
    $stream = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
    $reader = New-Object IO.BinaryReader($stream)
    try {
        if ($reader.ReadUInt16() -ne 0x5a4d) { throw 'Not an MZ executable.' }
        $stream.Position = 0x3c; $pe = $reader.ReadUInt32()
        if ($pe -lt 0x40 -or $pe + 94 -gt $stream.Length) { throw 'Invalid PE header bounds.' }
        $stream.Position = $pe
        if ($reader.ReadUInt32() -ne 0x4550) { throw 'Invalid PE signature.' }
        $machine = $reader.ReadUInt16(); [void]$reader.ReadUInt16(); $stamp = $reader.ReadUInt32()
        $stream.Position = $pe + 24; $magic = $reader.ReadUInt16()
        if ($magic -notin @(0x10b,0x20b)) { throw 'Unknown optional PE header.' }
        $stream.Position = $pe + 24 + 68; $subsystem = $reader.ReadUInt16()
        return [ordered]@{machine=('0x{0:x4}' -f $machine);optionalHeader=('0x{0:x4}' -f $magic);subsystem=$subsystem;subsystemName=$(if ($subsystem -eq 3) {'console runtime'} elseif ($subsystem -eq 2) {'GUI application/launcher'} else {'other'});linkerTimestamp=$stamp}
    } finally { $reader.Dispose(); $stream.Dispose() }
}
function Get-ProcessSample {
    $processes = @()
    try {
        $rows = @(Get-CimInstance Win32_Process -Filter "Name LIKE '%leila%'" -OperationTimeoutSec 3)
        foreach ($row in $rows) {
            $started = Get-PropertyValue $row 'CreationDate'
            $processes += [pscustomobject]@{
                id=[int]$row.ProcessId;parentId=[int]$row.ParentProcessId;name=$row.Name;executablePath=$row.ExecutablePath;commandLine=$row.CommandLine
                startedUtc=$(if ($null -ne $started) {$started.ToUniversalTime().ToString('o')} else {$null})
                kernel100ns=(Convert-Counter $row.KernelModeTime);user100ns=(Convert-Counter $row.UserModeTime)
                readBytes=(Convert-Counter $row.ReadTransferCount);writeBytes=(Convert-Counter $row.WriteTransferCount);otherBytes=(Convert-Counter $row.OtherTransferCount)
                workingSetBytes=(Convert-Counter $row.WorkingSetSize);privatePageBytes=(Convert-Counter $row.PrivatePageCount);source='Win32_Process'
            }
        }
    } catch {
        $script:CollectionErrors.Add("CIM process query: $($_.Exception.Message)")
        foreach ($process in @(Get-Process -Name '*leila*' -ErrorAction SilentlyContinue)) {
            try {
                $processes += [pscustomobject]@{id=$process.Id;parentId=$null;name=$process.ProcessName;executablePath=$process.Path;commandLine=$null;startedUtc=$process.StartTime.ToUniversalTime().ToString('o');kernel100ns=$process.PrivilegedProcessorTime.Ticks;user100ns=$process.UserProcessorTime.Ticks;readBytes=$null;writeBytes=$null;otherBytes=$null;workingSetBytes=$process.WorkingSet64;privatePageBytes=$process.PrivateMemorySize64;source='Get-Process fallback; command line and IO unavailable'}
            } catch { $script:CollectionErrors.Add("Process $($process.Id): $($_.Exception.Message)") }
        }
    }
    return [pscustomobject]@{observedUtc=[DateTime]::UtcNow.ToString('o');tick=[Diagnostics.Stopwatch]::GetTimestamp();processes=$processes}
}
function Get-SampleDeltas {
    param($Before, $After, [int]$LogicalProcessors)
    $seconds = ($After.tick - $Before.tick) / [double][Diagnostics.Stopwatch]::Frequency
    foreach ($first in $Before.processes) {
        $last = @($After.processes | Where-Object { $_.id -eq $first.id })
        $record = [ordered]@{id=$first.id;name=$first.name;sampleSeconds=$seconds;status='exited or not observed again';cpuSeconds=$null;cpuPercentAllLogicalProcessors=$null;readBytes=$null;writeBytes=$null;otherBytes=$null}
        if ($last.Count -eq 1 -and $first.startedUtc -and $first.startedUtc -eq $last[0].startedUtc -and $seconds -gt 0) {
            $record.status = 'same process observed twice'
            $second = $last[0]
            if ($null -ne $first.kernel100ns -and $null -ne $first.user100ns -and $null -ne $second.kernel100ns -and $null -ne $second.user100ns) {
                $cpu = ([double]$second.kernel100ns + [double]$second.user100ns - [double]$first.kernel100ns - [double]$first.user100ns) / 10000000.0
                if ($cpu -ge 0) { $record.cpuSeconds=$cpu; $record.cpuPercentAllLogicalProcessors=100.0*$cpu/($seconds*[Math]::Max(1,$LogicalProcessors)) }
            }
            foreach ($key in @('readBytes','writeBytes','otherBytes')) {
                if ($null -ne $first.$key -and $null -ne $second.$key -and [double]$second.$key -ge [double]$first.$key) { $record[$key]=[double]$second.$key-[double]$first.$key }
            }
        } elseif ($last.Count -gt 0) { $record.status='PID reused, start time unknown, or invalid interval; no delta inferred' }
        [pscustomobject]$record
    }
}
function Read-SystemClass {
    param([string]$Class, [string[]]$Properties, [string]$Filter)
    try {
        $arguments = @{ClassName=$Class;OperationTimeoutSec=3;ErrorAction='Stop'}
        if ($Filter) { $arguments.Filter=$Filter }
        return @(Get-CimInstance @arguments | Select-Object -Property $Properties)
    } catch { $script:CollectionErrors.Add("$Class : $($_.Exception.Message)"); return @() }
}

if ($SelfTest) {
    $temporary = Join-Path ([IO.Path]::GetTempPath()) ('leila-stall-fixture-'+[Guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($temporary)
    $checks=0
    try {
        $tokens=$null;$parseErrors=$null
        [void][Management.Automation.Language.Parser]::ParseFile($PSCommandPath,[ref]$tokens,[ref]$parseErrors)
        if ($parseErrors.Count) { throw ($parseErrors | Out-String) };$checks++
        $install=Join-Path $temporary 'custom install';$logs=Join-Path $install 'logs';[void][IO.Directory]::CreateDirectory($logs)
        $small=Join-Path $logs 'game-1.log';[IO.File]::WriteAllText($small,"# console=series-x switches=fixture`nprogress`n",$script:Utf8)
        $live=[IO.File]::Open($small,[IO.FileMode]::Open,[IO.FileAccess]::ReadWrite,([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
        try { $copy=Copy-BoundedLog $small (Join-Path $temporary 'small') 65536 } finally { $live.Dispose() }
        if ($copy.truncated -or $copy.parts.Count -ne 1 -or [IO.File]::ReadAllText((Join-Path $temporary $copy.parts[0].file)) -ne [IO.File]::ReadAllText($small)) { throw 'Open-file complete snapshot failed.' };$checks++
        $large=Join-Path $logs 'game-2.log';$bytes=New-Object byte[] 200000
        for ($i=0;$i -lt $bytes.Length;$i++) {$bytes[$i]=[byte]($i % 251)}
        [IO.File]::WriteAllBytes($large,$bytes);$copy=Copy-BoundedLog $large (Join-Path $temporary 'large') 65536
        if (-not $copy.truncated -or $copy.parts.Count -ne 2 -or ($copy.parts | ForEach-Object {$_.copiedBytes} | Measure-Object -Sum).Sum -ne 65536) { throw 'Snapshot byte cap failed.' };$checks++
        foreach ($part in $copy.parts) {
            $captured=[IO.File]::ReadAllBytes((Join-Path $temporary $part.file))
            for ($i=0;$i -lt $captured.Length;$i++) {if ($captured[$i] -ne $bytes[$part.sourceOffsetBytes+$i]) {throw 'Head/tail bytes or offsets differ.'}}
        };$checks++
        $candidates=@(Get-InstallCandidates '' ([pscustomobject]@{installDir=$install}) $install @([pscustomobject]@{executablePath=(Join-Path (Join-Path $install 'engine') 'leila.exe')}))
        if ($candidates.Count -ne 1 -or $candidates[0].path -ne $install) {throw 'Install discovery/deduplication failed.'};$checks++
        $rootPath=[IO.Path]::GetPathRoot([IO.Path]::GetFullPath($temporary))
        $rootCandidates=@(Get-InstallCandidates '' $null $rootPath @())
        if ($rootCandidates.Count -ne 1 -or $rootCandidates[0].path -ne $rootPath) {throw 'Filesystem/drive root lost its separator during normalization.'};$checks++
        [IO.File]::WriteAllText((Join-Path $logs 'unrelated-private.txt'),'not collected')
        $found=@(Find-CurrentLogs $candidates 1)
        if ($found.Count -ne 1 -or $found[0].path -notlike '*game-*.log') {throw 'Bounded known-log discovery failed.'};$checks++
        $title=Join-Path (Join-Path $install 'data') '12AB34CD';[void][IO.Directory]::CreateDirectory($title)
        $crash=Join-Path $title 'crashes.log';[IO.File]::WriteAllText($crash,'fault fixture')
        $save=Join-Path $title 'saves';[void][IO.Directory]::CreateDirectory($save)
        [IO.File]::WriteAllText((Join-Path $save 'crashes.log'),'private save must not be collected')
        $wrong=Join-Path (Join-Path $install 'data') 'not-a-title';[void][IO.Directory]::CreateDirectory($wrong)
        [IO.File]::WriteAllText((Join-Path $wrong 'crashes.log'),'wrong directory')
        $found=@(Find-CurrentLogs $candidates 12)
        if (@($found | Where-Object {$_.group -eq 'title-crash'}).Count -ne 1 -or $found[0].path -ne $crash) {throw 'Crash-log whitelist or priority failed.'};$checks++
        if (@(Find-CurrentLogs $candidates 1).Count -ne 1) {throw 'Crash logs exceeded the global file limit.'};$checks++
        $engineFolder=Join-Path $install 'engine';[void][IO.Directory]::CreateDirectory($engineFolder)
        $runtimePath=Join-Path $engineFolder 'leila.exe';[IO.File]::WriteAllText($runtimePath,'identity fixture')
        $exeCandidates=@(Get-ExecutableCandidates $candidates @())
        if ($exeCandidates.Count -ne 1 -or $exeCandidates[0].path -ne $runtimePath) {throw 'Exited runtime identity discovery failed.'};$checks++
        $exeCandidates=@(Get-ExecutableCandidates $candidates @([pscustomobject]@{executablePath=$runtimePath}))
        if ($exeCandidates.Count -ne 1 -or $exeCandidates[0].source -ne 'observed process') {throw 'Runtime identity deduplication failed.'};$checks++
        $configPath=Join-Path $temporary 'config.json';Write-CollectorJson $configPath @{installDir=$install;options=@{console='series-x'}}
        if ((Read-LauncherConfig $configPath).installDir -ne $install) {throw 'Config discovery failed.'};$checks++
        $pePath=Join-Path $temporary 'leila-fixture.exe';$peBytes=New-Object byte[] 256
        $peBytes[0]=0x4d;$peBytes[1]=0x5a;$peBytes[0x3c]=0x80;$peBytes[0x80]=0x50;$peBytes[0x81]=0x45;$peBytes[0x84]=0x64;$peBytes[0x85]=0x86;$peBytes[0x98]=0x0b;$peBytes[0x99]=0x02;$peBytes[0xdc]=3
        [IO.File]::WriteAllBytes($pePath,$peBytes);$peInfo=Get-PeIdentity $pePath
        if ($peInfo.subsystem -ne 3 -or $peInfo.machine -ne '0x8664') {throw 'PE subsystem/machine parser failed.'};$checks++
        $p=[pscustomobject]@{id=5;name='leila.exe';startedUtc='same';kernel100ns=10000000L;user100ns=10000000L;readBytes=10L;writeBytes=20L;otherBytes=$null}
        $q=[pscustomobject]@{id=5;name='leila.exe';startedUtc='same';kernel100ns=20000000L;user100ns=10000000L;readBytes=30L;writeBytes=50L;otherBytes=$null}
        $a=[pscustomobject]@{tick=0L;processes=@($p)};$b=[pscustomobject]@{tick=5L*[Diagnostics.Stopwatch]::Frequency;processes=@($q)}
        $delta=@(Get-SampleDeltas $a $b 16)[0]
        if ($delta.cpuSeconds -ne 1 -or $delta.cpuPercentAllLogicalProcessors -ne 1.25 -or $delta.readBytes -ne 20 -or $null -ne $delta.otherBytes) {throw 'CPU/IO delta or unknown-value handling failed.'};$checks++
        $q.startedUtc='reused';$delta=@(Get-SampleDeltas $a $b 16)[0]
        if ($null -ne $delta.cpuSeconds) {throw 'PID reuse must not produce a delta.'};$checks++
        $archiveStage=Join-Path $temporary 'archive';[void][IO.Directory]::CreateDirectory($archiveStage)
        Copy-Item -LiteralPath (Join-Path $temporary 'small.full.log') -Destination $archiveStage
        Write-CollectorJson (Join-Path $archiveStage 'diagnostics.json') @{sampleDelta=$delta;unknown=$null}
        $archivePath=Join-Path $temporary 'fixture.zip';Compress-Archive -LiteralPath $archiveStage -DestinationPath $archivePath
        $expanded=Join-Path $temporary 'expanded';Expand-Archive -LiteralPath $archivePath -DestinationPath $expanded
        $roundtrip=Get-Content -LiteralPath (Join-Path $expanded 'archive/diagnostics.json') -Raw | ConvertFrom-Json
        if ($null -ne $roundtrip.unknown -or -not (Test-Path -LiteralPath (Join-Path $expanded 'archive/small.full.log'))) {throw 'ZIP/JSON evidence roundtrip failed.'};$checks++
        Write-Host "PASS: $checks collector syntax/discovery/open-log/bounded-snapshot/PE/CPU-IO/ZIP fixtures. Windows CIM and live Leila collection not exercised."
    } finally { if (Test-Path -LiteralPath $temporary) {Remove-Item -LiteralPath $temporary -Recurse -Force} }
    return
}

if ($env:OS -ne 'Windows_NT') { throw 'Run this collector on the Windows PC running Leila. -SelfTest is portable.' }
if (-not $OutputDirectory) { $OutputDirectory=[Environment]::GetFolderPath([Environment+SpecialFolder]::Desktop) }
if (-not $OutputDirectory) { throw 'Windows did not provide a Desktop folder. Pass -OutputDirectory with an existing writable folder.' }
$OutputDirectory=[IO.Path]::GetFullPath($OutputDirectory);[void][IO.Directory]::CreateDirectory($OutputDirectory)
$name='Leila-Diagnostics-'+[DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss')+'Z-'+[Guid]::NewGuid().ToString('N').Substring(0,8)
$staging=Join-Path ([IO.Path]::GetTempPath()) $name
[void][IO.Directory]::CreateDirectory($staging)
$zip=Join-Path $OutputDirectory ($name+'.zip')
try {
    Write-Host "Collecting current Leila evidence, including logs after a crash. Sampling for $SampleSeconds seconds."
    $configPath=Join-Path $env:APPDATA 'Leila\config.json'
    $config=$null
    try {$config=Read-LauncherConfig $configPath} catch {$script:CollectionErrors.Add("Launcher config: $($_.Exception.Message)")}
    $before=Get-ProcessSample
    Start-Sleep -Seconds $SampleSeconds
    $after=Get-ProcessSample
    $logical=[Environment]::ProcessorCount
    $allProcesses=@(@($before.processes)+@($after.processes) | Sort-Object id,startedUtc -Unique)
    $installs=@(Get-InstallCandidates $InstallDirectory $config (Join-Path $env:LOCALAPPDATA 'Leila') $allProcesses)
    $executables=@()
    foreach ($candidate in @(Get-ExecutableCandidates $installs $allProcesses)) {
        $path=$candidate.path
        $record=[ordered]@{path=$path;source=$candidate.source;bytes=$null;sha256=$null;pe=$null;fileVersion=$null;error=$null}
        try {
            $file=Get-Item -LiteralPath $path
            if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) {throw 'Executable links are not followed.'}
            $record.bytes=$file.Length;$record.fileVersion=$file.VersionInfo.FileVersion
            $record.pe=Get-PeIdentity $path
            $record.sha256=(Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
        } catch {$record.error=$_.Exception.Message}
        $executables+=$record
    }
    $logDirectory=Join-Path $staging 'logs';[void][IO.Directory]::CreateDirectory($logDirectory)
    $logs=@();$index=0
    foreach ($log in @(Find-CurrentLogs $installs $MaxLogFiles)) {
        $index++
        $base=Join-Path $logDirectory (('{0:00}-' -f $index)+[IO.Path]::GetFileNameWithoutExtension($log.path))
        try {$logs+=Copy-BoundedLog $log.path $base $MaxBytesPerLog} catch {$logs+=[ordered]@{sourcePath=$log.path;error=$_.Exception.Message}}
    }
    $system=[ordered]@{
        cpu=@(Read-SystemClass 'Win32_Processor' @('Name','NumberOfCores','NumberOfLogicalProcessors','MaxClockSpeed') '')
        gpu=@(Read-SystemClass 'Win32_VideoController' @('Name','PNPDeviceID','DriverVersion','DriverDate','Status','VideoProcessor','CurrentHorizontalResolution','CurrentVerticalResolution','CurrentRefreshRate') '')
        os=@(Read-SystemClass 'Win32_OperatingSystem' @('Caption','Version','BuildNumber','OSArchitecture','TotalVisibleMemorySize','FreePhysicalMemory','TotalVirtualMemorySize','FreeVirtualMemory') '')
        computer=@(Read-SystemClass 'Win32_ComputerSystem' @('TotalPhysicalMemory','NumberOfLogicalProcessors') '')
        pageFiles=@(Read-SystemClass 'Win32_PageFileUsage' @('Name','AllocatedBaseSize','CurrentUsage','PeakUsage') '')
        disks=@(Read-SystemClass 'Win32_LogicalDisk' @('DeviceID','DriveType','FileSystem','Size','FreeSpace') '(DriveType=3 OR DriveType=2)')
        units='OS memory fields are KiB; TotalPhysicalMemory and disk Size/FreeSpace are bytes; page-file allocation/usage fields are MiB.'
        gpuActivity='Not measured. Locale-dependent performance counters are deliberately omitted. AdapterRAM is omitted because its 32-bit field cannot describe a 20 GB card accurately.'
    }
    $manifest=[ordered]@{
        schemaVersion=2;createdUtc=[DateTime]::UtcNow.ToString('o');collectorSha256=(Get-FileHash -LiteralPath $PSCommandPath -Algorithm SHA256).Hash.ToLowerInvariant();powershell=$PSVersionTable.PSVersion.ToString()
        scope='Read-only current-launcher/process/log evidence. No game assets, cache, saves or memory dumps collected; no settings changed; no process stopped.'
        launcherConfigPath=$configPath;configuredInstallDir=(Get-PropertyValue $config 'installDir');launcherOptions=(Get-PropertyValue $config 'options');installCandidates=$installs
        sampleBefore=$before;sampleAfter=$after;sampleDeltas=@(Get-SampleDeltas $before $after $logical);logicalProcessorsForCpuPercent=$logical
        sampleInterpretation='Process CPU is normalized across all logical processors. Read/write/other bytes are cumulative process IO transfer deltas, not exclusively disk traffic. Missing counters stay null. A five-second sample does not identify a bottleneck or prove deadlock.'
        executables=$executables;system=$system;logSnapshots=$logs;limits=@{maxLogFiles=$MaxLogFiles;maxBytesPerLog=$MaxBytesPerLog};errors=$script:CollectionErrors.ToArray()
    }
    Write-CollectorJson (Join-Path $staging 'diagnostics.json') $manifest
    $readme=@"
Leila live-stall snapshot
========================
Collected UTC: $($manifest.createdUtc)

The game was not restarted or stopped. No settings, game assets, saves or caches were changed or collected.
diagnostics.json contains launcher options, process IDs/command lines, executable PE/hash identities,
a short CPU/IO sample, adapter/driver, memory/page-file/disk metadata, and snapshot source paths.

logs contains at most $MaxLogFiles current game/preload/detailed-engine/title-crash log snapshots, each capped
at $MaxBytesPerLog bytes. Small logs are complete. Larger logs preserve their beginning and end
as separate head/tail files, so initial effective settings and the latest operations remain available.
These are byte snapshots taken while the process can write. Boundaries may split lines/UTF-8 characters;
check source offsets and any collection errors in diagnostics.json. Snapshot hashes cover captured parts only.

CPU percentages cover all $logical logical processors. Process IO includes more than disk traffic.
GPU utilization, engine frame times and displayed FPS are not independently measured here.
No process found does not prove the game is absent: its executable may have another name or access may fail.
Windows CIM/query failures are recorded instead of triggering elevation or inventing missing values.

This archive contains local paths, command lines, launcher options and runtime log text.
Share it privately with the person diagnosing this run. No network upload was performed.
"@
    [IO.File]::WriteAllText((Join-Path $staging 'READ-ME.txt'),$readme,$script:Utf8)
    Compress-Archive -LiteralPath $staging -DestinationPath $zip -CompressionLevel Optimal -ErrorAction Stop
    Write-Host ''
    Write-Host "Created: $zip"
    Write-Host 'Send this ZIP privately. Keep the game running if you want to continue observing it.'
    if ($logs.Count -eq 0) {Write-Warning 'No known launcher logs were found. The archive still contains process/system evidence and discovery errors. A custom installation can be supplied with -InstallDirectory.'}
    if ($script:CollectionErrors.Count) {Write-Warning "$($script:CollectionErrors.Count) read/query issue(s) were recorded in diagnostics.json; other evidence was preserved."}
    Remove-Item -LiteralPath $staging -Recurse -Force
} catch {
    Write-Warning "Collection could not finish: $($_.Exception.Message)"
    Write-Host "Partial evidence, if any, is retained at: $staging"
    throw
}
