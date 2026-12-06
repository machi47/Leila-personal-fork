#Requires -Version 5.1
[CmdletBinding()]
param(
    [string]$EnginePath,
    [string]$GameDirectory,
    [string]$InstallDirectory,
    [string]$SourceDataDirectory,
    [string]$SdkDirectory,
    [ValidateSet('DiagnosticUncapped','DiagnosticUncappedFG','Target120','Baseline60')][string]$Mode = 'DiagnosticUncapped',
    [ValidateSet('Software','Off')][string]$RayTracing = 'Software',
    [switch]$TextureDirtyMips,
    [switch]$ReadbackJoin,
    [switch]$FsrAsync,
    [ValidateRange(30,1800)][int]$CaptureSeconds = 120,
    [string]$RunLabel = 'busy-street',
    [string]$SceneNotes = '',
    [string]$ResultsDirectory,
    [switch]$NoGui,
    [ValidateRange(0,7200)][int]$StartAfterSeconds = 180
)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'Leila.Performance.psm1') -Force
if ($env:OS -ne 'Windows_NT') { throw 'The launcher requires Windows. The analyzer and its fixtures can also run on PowerShell 7 on other systems.' }
if ([Threading.Thread]::CurrentThread.ApartmentState -ne 'STA' -and -not $NoGui) {
    throw 'Run the adjacent Run-Leila-Performance.cmd, or start powershell.exe with -STA.'
}
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
if (-not ('LeilaPerformance.LoggedProcess' -as [type])) {
    Add-Type -Path (Join-Path $PSScriptRoot 'ProcessHost.cs') -ReferencedAssemblies System.dll, System.Core.dll, System.Windows.Forms.dll, System.Drawing.dll
}
[Windows.Forms.Application]::EnableVisualStyles()

function Get-ConfigValue {
    param($Object, [string]$Name, $Fallback = $null)
    if ($null -ne $Object -and $null -ne $Object.PSObject.Properties[$Name]) { return $Object.$Name }
    return $Fallback
}

function Show-PathPicker {
    param([string]$Kind, [string]$Current, [string]$Caption)
    if ($Kind -eq 'file') {
        $dialog = New-Object Windows.Forms.OpenFileDialog
        $dialog.Title = $Caption
        $dialog.Filter = 'Leila runtime (leila.exe)|leila.exe|Windows executables (*.exe)|*.exe'
        if ($Current -and (Test-Path -LiteralPath (Split-Path -Parent $Current) -PathType Container)) { $dialog.InitialDirectory = Split-Path -Parent $Current }
    } else {
        $dialog = New-Object Windows.Forms.FolderBrowserDialog
        $dialog.Description = $Caption
        $dialog.ShowNewFolderButton = $false
        if ($Current -and (Test-Path -LiteralPath $Current -PathType Container)) { $dialog.SelectedPath = $Current }
    }
    try {
        if ($dialog.ShowDialog() -ne [Windows.Forms.DialogResult]::OK) { return $Current }
        if ($Kind -eq 'file') { return $dialog.FileName }
        return $dialog.SelectedPath
    } finally { $dialog.Dispose() }
}

function Show-Setup {
    param([hashtable]$Defaults)
    $form = New-Object Windows.Forms.Form
    $form.Text = 'Leila - RX 7900 XT performance capture'
    $form.Size = New-Object Drawing.Size(850, 800)
    $form.StartPosition = 'CenterScreen'
    $form.FormBorderStyle = 'FixedDialog'
    $form.MaximizeBox = $false
    $form.Font = New-Object Drawing.Font('Segoe UI', 10)
    $intro = New-Object Windows.Forms.Label
    $intro.Location = New-Object Drawing.Point(18, 16)
    $intro.Size = New-Object Drawing.Size(795, 62)
    $intro.Text = "Series X, 3840 x 2160 output, PC FSR Quality, Software RT by default; uncapped, FG off.`r`nChoose the CLI runtime inside <install>\engine, not the downloaded launcher EXE.`r`nSaves/settings are copied into a new run folder; original files stay in place."
    $form.Controls.Add($intro)
    $inputs = @{}
    $definitions = @(
        @('EnginePath','CLI runtime leila.exe','file'),
        @('GameDirectory','Game folder containing game_scarlett_master.exe','folder'),
        @('SourceDataDirectory','Source data folder (saves/settings; blank starts fresh)','folder'),
        @('SdkDirectory','AMD SDK folder (blank uses engine\amd)','folder')
    )
    $y = 88
    foreach ($definition in $definitions) {
        $label = New-Object Windows.Forms.Label
        $label.Location = New-Object Drawing.Point(18, $y)
        $label.Size = New-Object Drawing.Size(790, 22)
        $label.Text = $definition[1]
        $form.Controls.Add($label)
        $box = New-Object Windows.Forms.TextBox
        $box.Location = New-Object Drawing.Point(18, ($y + 24))
        $box.Size = New-Object Drawing.Size(695, 26)
        $box.Text = [string]$Defaults[$definition[0]]
        $inputs[$definition[0]] = $box
        $form.Controls.Add($box)
        $browse = New-Object Windows.Forms.Button
        $browse.Location = New-Object Drawing.Point(722, ($y + 22))
        $browse.Size = New-Object Drawing.Size(90, 29)
        $browse.Text = 'Browse...'
        $browse.Tag = @{ Input = $box; Kind = $definition[2]; Caption = $definition[1] }
        $browse.Add_Click({ param($sender, $eventArgs) $sender.Tag.Input.Text = Show-PathPicker $sender.Tag.Kind $sender.Tag.Input.Text $sender.Tag.Caption })
        $form.Controls.Add($browse)
        $y += 68
    }
    $modeLabel = New-Object Windows.Forms.Label
    $modeLabel.Location = New-Object Drawing.Point(18, 369); $modeLabel.Size = New-Object Drawing.Size(330, 22); $modeLabel.Text = 'Mode'
    $form.Controls.Add($modeLabel)
    $modeBox = New-Object Windows.Forms.ComboBox
    $modeBox.Location = New-Object Drawing.Point(18, 393); $modeBox.Size = New-Object Drawing.Size(350, 26); $modeBox.DropDownStyle = 'DropDownList'
    $modeKeys = @('DiagnosticUncapped','DiagnosticUncappedFG','Baseline60','Target120')
    [void]$modeBox.Items.Add('Uncapped diagnostic - FG off (first run)')
    [void]$modeBox.Items.Add('Uncapped diagnostic - 2x FG')
    [void]$modeBox.Items.Add('60 FPS cap - FG off')
    [void]$modeBox.Items.Add('60 FPS cap - 2x FG (120 target)')
    $modeBox.SelectedIndex = [Array]::IndexOf($modeKeys, $Defaults.Mode)
    $form.Controls.Add($modeBox)
    $durationLabel = New-Object Windows.Forms.Label
    $durationLabel.Location = New-Object Drawing.Point(395, 369); $durationLabel.Size = New-Object Drawing.Size(180, 22); $durationLabel.Text = 'Capture length (seconds)'
    $form.Controls.Add($durationLabel)
    $durationBox = New-Object Windows.Forms.NumericUpDown
    $durationBox.Location = New-Object Drawing.Point(395, 393); $durationBox.Size = New-Object Drawing.Size(130, 26); $durationBox.Minimum = 30; $durationBox.Maximum = 1800; $durationBox.Value = $Defaults.CaptureSeconds
    $form.Controls.Add($durationBox)
    $rtLabel = New-Object Windows.Forms.Label
    $rtLabel.Location = New-Object Drawing.Point(585, 369); $rtLabel.Size = New-Object Drawing.Size(225, 22); $rtLabel.Text = 'Ray tracing'
    $form.Controls.Add($rtLabel)
    $rtBox = New-Object Windows.Forms.ComboBox
    $rtBox.Location = New-Object Drawing.Point(585, 393); $rtBox.Size = New-Object Drawing.Size(225, 26); $rtBox.DropDownStyle = 'DropDownList'
    $rtKeys = @('Software','Off')
    [void]$rtBox.Items.Add('Software (primary comparison)')
    [void]$rtBox.Items.Add('Off (changes lighting)')
    $rtBox.SelectedIndex = [Array]::IndexOf($rtKeys, $Defaults.RayTracing)
    $form.Controls.Add($rtBox)
    $routeLabel = New-Object Windows.Forms.Label
    $routeLabel.Location = New-Object Drawing.Point(18, 435); $routeLabel.Size = New-Object Drawing.Size(790, 22); $routeLabel.Text = 'Scene/run label and repeatability notes (save, route, weather, time of day)'
    $form.Controls.Add($routeLabel)
    $routeBox = New-Object Windows.Forms.TextBox
    $routeBox.Location = New-Object Drawing.Point(18, 459); $routeBox.Size = New-Object Drawing.Size(790, 26); $routeBox.Text = $Defaults.RunLabel
    $form.Controls.Add($routeBox)
    $notesBox = New-Object Windows.Forms.TextBox
    $notesBox.Location = New-Object Drawing.Point(18, 492); $notesBox.Size = New-Object Drawing.Size(790, 65); $notesBox.Multiline = $true; $notesBox.Text = $Defaults.SceneNotes
    $form.Controls.Add($notesBox)
    $dirtyMipsBox = New-Object Windows.Forms.CheckBox
    $dirtyMipsBox.Location = New-Object Drawing.Point(18, 565); $dirtyMipsBox.Size = New-Object Drawing.Size(790, 32)
    $dirtyMipsBox.Text = 'Experimental dirty texture bundle: CPU detile, source spans, local mapping, selective uploads'
    $dirtyMipsBox.Checked = [bool]$Defaults.TextureDirtyMips
    $form.Controls.Add($dirtyMipsBox)
    $readbackBox = New-Object Windows.Forms.CheckBox
    $readbackBox.Location = New-Object Drawing.Point(18, 599); $readbackBox.Size = New-Object Drawing.Size(790, 32)
    $readbackBox.Text = 'Experimental adjacent readback joins (same copied bytes and required waits)'
    $readbackBox.Checked = [bool]$Defaults.ReadbackJoin
    $form.Controls.Add($readbackBox)
    $asyncBox = New-Object Windows.Forms.CheckBox
    $asyncBox.Location = New-Object Drawing.Point(18, 633); $asyncBox.Size = New-Object Drawing.Size(790, 32)
    $asyncBox.Text = 'Experimental asynchronous FidelityFX generation (only applies in a 2x FG mode)'
    $asyncBox.Checked = [bool]$Defaults.FsrAsync
    $form.Controls.Add($asyncBox)
    $hint = New-Object Windows.Forms.Label
    $hint.Location = New-Object Drawing.Point(18, 679); $hint.Size = New-Object Drawing.Size(575, 60)
    $hint.Text = "Load your save and warm the route. Ctrl+Alt+F8 starts/stops the marked capture in game. A fresh cache needs warm-up. A requested 60/120 profile is not a measured result."
    $form.Controls.Add($hint)
    $start = New-Object Windows.Forms.Button
    $start.Location = New-Object Drawing.Point(618, 691); $start.Size = New-Object Drawing.Size(190, 40); $start.Text = 'Launch and capture'
    $start.DialogResult = [Windows.Forms.DialogResult]::OK
    $form.Controls.Add($start); $form.AcceptButton = $start
    try {
        if ($form.ShowDialog() -ne [Windows.Forms.DialogResult]::OK) { return $null }
        $answer = @{}
        foreach ($key in $inputs.Keys) { $answer[$key] = $inputs[$key].Text.Trim() }
        $answer.Mode = $modeKeys[$modeBox.SelectedIndex]
        $answer.RayTracing = $rtKeys[$rtBox.SelectedIndex]
        $answer.TextureDirtyMips = $dirtyMipsBox.Checked
        $answer.ReadbackJoin = $readbackBox.Checked
        $answer.FsrAsync = $asyncBox.Checked
        $answer.CaptureSeconds = [int]$durationBox.Value
        $answer.RunLabel = $routeBox.Text.Trim(); $answer.SceneNotes = $notesBox.Text.Trim()
        return $answer
    } finally { $form.Dispose() }
}

function Test-Runtime {
    param([string]$Path, [string]$RunDirectory)
    $subsystem = Get-LeilaPeSubsystem $Path
    if ($subsystem -ne 3) {
        throw "This EXE uses the GUI subsystem and appears to be the launcher, not the CLI engine. Choose <Leila install folder>\engine\leila.exe. File: $Path"
    }
    foreach ($probe in @(@('--help'), @('play','--help'))) {
        $probeName = if ($probe.Count -eq 1) { 'runtime-help' } else { 'play-help' }
        $stdout = Join-Path $RunDirectory ($probeName + '.stdout.log')
        $stderr = Join-Path $RunDirectory ($probeName + '.stderr.log')
        $process = New-Object LeilaPerformance.LoggedProcess
        try {
            $arguments = ($probe | ForEach-Object { ConvertTo-LeilaWindowsArgument $_ }) -join ' '
            $process.Start($Path, $arguments, (Split-Path -Parent $Path), @{}, $stdout, $stderr)
            if (-not $process.WaitForExit(10000)) { $process.StopProbe(); [void]$process.WaitForExit(3000); throw 'Runtime help probe timed out. Select the CLI engine, not the launcher.' }
            $help = [IO.File]::ReadAllText($stdout) + [IO.File]::ReadAllText($stderr)
            if ($process.ExitCode -ne 0) { throw "Runtime help failed with exit code $($process.ExitCode). See $stdout and $stderr." }
            if ($probeName -eq 'runtime-help' -and $help -notmatch '(?im)^\s+play\b') { throw 'The selected executable does not advertise the expected play command.' }
            if ($probeName -eq 'play-help') {
                foreach ($option in @('--res','--dlss','--framegen','--fg-type','--fps','--set')) {
                    if ($help -notmatch [regex]::Escape($option)) { throw "Selected engine does not support required option $option. Use the matching Leila runtime build." }
                }
            }
        } finally { $process.Dispose() }
    }
}

function Copy-DataSnapshot {
    param([string]$Source, [string]$Destination, [string]$Log)
    [void][IO.Directory]::CreateDirectory($Destination)
    if (-not $Source) { return }
    $sourceItem = Get-Item -LiteralPath $Source
    if (-not $sourceItem.PSIsContainer -or ($sourceItem.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'The source data folder must be a real directory, not a link/junction.' }
    if (Test-Path -LiteralPath (Join-Path $Source 'game_scarlett_master.exe')) { throw 'The source data field points at the game assets. Select the installed Leila data folder containing saves/settings.' }
    $sourceFull = $sourceItem.FullName.TrimEnd('\') + '\'
    $destinationFull = [IO.Path]::GetFullPath($Destination).TrimEnd('\') + '\'
    if ($destinationFull.StartsWith($sourceFull, [StringComparison]::OrdinalIgnoreCase) -or $sourceFull.StartsWith($destinationFull, [StringComparison]::OrdinalIgnoreCase)) { throw 'Source data and the run snapshot must be separate directories.' }
    $robo = Join-Path $env:SystemRoot 'System32\robocopy.exe'
    & $robo $Source $Destination /E /COPY:DAT /DCOPY:DAT /XJ /XJD /XJF /R:1 /W:1 /NFL /NDL /NP ("/LOG:$Log") | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "Copying save/settings data failed (robocopy $LASTEXITCODE). The original directory was not changed. See $Log." }
}

function Get-DataInventory {
    param([string]$Directory)
    $prefix = [IO.Path]::GetFullPath($Directory).TrimEnd('\') + '\'
    $records = @(
        Get-ChildItem -LiteralPath $Directory -File -Recurse | Sort-Object FullName | ForEach-Object {
            [ordered]@{ relativePath = $_.FullName.Substring($prefix.Length).Replace('\','/'); bytes = $_.Length; sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant() }
        }
    )
    $text = ($records | ForEach-Object { $_.relativePath + '|' + $_.bytes + '|' + $_.sha256 }) -join "`n"
    $hash = [Security.Cryptography.SHA256]::Create()
    try { $digest = ([BitConverter]::ToString($hash.ComputeHash([Text.Encoding]::UTF8.GetBytes($text)))).Replace('-','').ToLowerInvariant() }
    finally { $hash.Dispose() }
    return [ordered]@{ sha256 = $digest; files = $records }
}

function Set-DisplaySettingsInCopy {
    param([string]$DataDirectory)
    $changes = @()
    foreach ($title in @(Get-ChildItem -LiteralPath $DataDirectory -Directory)) {
        $file = Join-Path $title.FullName 'storage\settings\settings.xml'
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { continue }
        $readerSettings = New-Object Xml.XmlReaderSettings
        $readerSettings.DtdProcessing = [Xml.DtdProcessing]::Prohibit; $readerSettings.XmlResolver = $null
        $reader = [Xml.XmlReader]::Create($file, $readerSettings)
        $document = New-Object Xml.XmlDocument
        $document.PreserveWhitespace = $true; $document.XmlResolver = $null
        try { $document.Load($reader) } finally { $reader.Dispose() }
        foreach ($setting in @(@('video/uiResolution/width','3840'), @('video/uiResolution/height','2160'), @('graphics/hdr','false'))) {
            $node = $document.SelectSingleNode('/*/' + $setting[0])
            if ($null -ne $node -and $node.HasAttribute('value')) {
                $changes += [ordered]@{ file = $file; setting = $setting[0]; old = $node.GetAttribute('value'); new = $setting[1] }
                $node.SetAttribute('value', $setting[1])
            }
        }
        $document.Save($file)
    }
    return $changes
}

function Get-SystemEvidence {
    $evidence = [ordered]@{ capturedUtc = [DateTime]::UtcNow.ToString('o'); powershell = $PSVersionTable.PSVersion.ToString(); cpu = @(); gpu = @(); os = $null; memoryBytes = $null; errors = @() }
    try { $evidence.cpu = @(Get-CimInstance Win32_Processor | Select-Object Name, NumberOfCores, NumberOfLogicalProcessors, MaxClockSpeed) } catch { $evidence.errors += $_.Exception.Message }
    try { $evidence.gpu = @(Get-CimInstance Win32_VideoController | Select-Object Name, PNPDeviceID, DriverVersion, DriverDate, VideoModeDescription, CurrentHorizontalResolution, CurrentVerticalResolution, CurrentRefreshRate) } catch { $evidence.errors += $_.Exception.Message }
    try { $evidence.os = Get-CimInstance Win32_OperatingSystem | Select-Object Caption, Version, BuildNumber, OSArchitecture; $evidence.memoryBytes = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory } catch { $evidence.errors += $_.Exception.Message }
    # Win32_VideoController.AdapterRAM is a 32-bit property and cannot verify a 20 GB card; runtime budget telemetry is retained instead.
    return $evidence
}

$script:run = $null
$script:child = $null
$script:manifest = $null
$script:manifestPath = $null
$script:captureWatch = $null
$script:pendingStart = $null
$script:analysisDue = $null
$script:analyzed = $false
$script:form = $null
$script:timer = $null

function Save-Manifest { Write-LeilaJson $script:manifestPath $script:manifest }
function Start-Capture {
    if ($null -ne $script:manifest.capture.startUnixUs -or $script:child.HasExited) { return }
    $script:manifest.capture.startUnixUs = Get-LeilaUnixMicroseconds
    $script:manifest.capture.startUtc = [DateTime]::UtcNow.ToString('o')
    $script:manifest.capture.status = 'recording'
    $script:captureWatch = [Diagnostics.Stopwatch]::StartNew()
    $script:pendingStart = $null
    Save-Manifest
    Write-Host "Capture started: $($script:manifest.runLabel)"
}
function Stop-Capture {
    param([string]$Reason)
    if ($null -eq $script:manifest.capture.startUnixUs -or $null -ne $script:manifest.capture.endUnixUs) { return }
    $script:manifest.capture.endUnixUs = Get-LeilaUnixMicroseconds
    $script:manifest.capture.endUtc = [DateTime]::UtcNow.ToString('o')
    $script:manifest.capture.stopReason = $Reason
    $script:manifest.capture.monotonicElapsedSeconds = $script:captureWatch.Elapsed.TotalSeconds
    $script:manifest.capture.status = 'completed'
    $script:analysisDue = [DateTime]::UtcNow.AddSeconds(1)
    Save-Manifest
    Write-Host 'Capture finished. The game keeps running; the evidence snapshot will be analyzed.'
}
function Complete-CaptureAnalysis {
    if ($script:analyzed) { return }
    $script:analyzed = $true
    try {
        $raw = Join-Path $script:run 'engine-frames.csv'
        if (-not (Test-Path -LiteralPath $raw -PathType Leaf)) { throw 'No engine CSV was created. Inspect stdout/stderr and runtime logs. This engine may not include LEILA_BENCH_CSV instrumentation.' }
        $snapshot = Join-Path $script:run 'engine-frames.snapshot.csv'
        # Copy a stable byte snapshot without modifying or locking out the live writer.
        $inputStream = [IO.File]::Open($raw, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
        $outputStream = [IO.File]::Open($snapshot, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read)
        try { $inputStream.CopyTo($outputStream) } finally { $outputStream.Dispose(); $inputStream.Dispose() }
        $script:manifest.capture.snapshot = Get-LeilaFileIdentity $snapshot
        Save-Manifest
        & (Join-Path $PSScriptRoot 'Analyze-LeilaRun.ps1') -RunDirectory $script:run
        $script:manifest.capture.analysisStatus = 'written'
    } catch {
        $script:manifest.capture.analysisStatus = 'failed'
        $script:manifest.capture.analysisError = $_.Exception.Message
        Write-Warning $_.Exception.Message
    }
    Save-Manifest
}

try {
    $configPath = Join-Path $env:APPDATA 'Leila\config.json'
    $config = $null
    if (Test-Path -LiteralPath $configPath -PathType Leaf) {
        try { $config = Get-Content -LiteralPath $configPath -Raw | ConvertFrom-Json }
        catch { Write-Warning "Could not read installed launcher config: $($_.Exception.Message)" }
    }
    if (-not $InstallDirectory) { $InstallDirectory = Get-ConfigValue $config 'installDir' (Join-Path $env:LOCALAPPDATA 'Leila') }
    if (-not $GameDirectory) { $GameDirectory = Get-ConfigValue $config 'gameDir' '' }
    if (-not $SourceDataDirectory) {
        $candidate = Join-Path $InstallDirectory 'data'
        if (Test-Path -LiteralPath $candidate -PathType Container) { $SourceDataDirectory = $candidate }
    }
    if (-not $EnginePath) {
        $repoRoot = Split-Path -Parent $PSScriptRoot
        foreach ($candidate in @((Join-Path $repoRoot 'target\engine\release\leila.exe'), (Join-Path $repoRoot 'launcher\src-tauri\resources\engine\leila.exe'), (Join-Path $InstallDirectory 'engine\leila.exe'))) {
            if (Test-Path -LiteralPath $candidate -PathType Leaf) { $EnginePath = $candidate; break }
        }
    }
    $choices = @{ EnginePath = $EnginePath; GameDirectory = $GameDirectory; SourceDataDirectory = $SourceDataDirectory; SdkDirectory = $SdkDirectory; Mode = $Mode; RayTracing = $RayTracing; TextureDirtyMips = [bool]$TextureDirtyMips; ReadbackJoin = [bool]$ReadbackJoin; FsrAsync = [bool]$FsrAsync; CaptureSeconds = $CaptureSeconds; RunLabel = $RunLabel; SceneNotes = $SceneNotes }
    if (-not $NoGui) { $choices = Show-Setup $choices; if ($null -eq $choices) { return } }
    $EnginePath = $choices.EnginePath; $GameDirectory = $choices.GameDirectory; $SourceDataDirectory = $choices.SourceDataDirectory; $SdkDirectory = $choices.SdkDirectory
    $Mode = $choices.Mode; $RayTracing = $choices.RayTracing; $TextureDirtyMips = $choices.TextureDirtyMips; $ReadbackJoin = $choices.ReadbackJoin; $FsrAsync = $choices.FsrAsync; $CaptureSeconds = $choices.CaptureSeconds; $RunLabel = $choices.RunLabel; $SceneNotes = $choices.SceneNotes
    if (-not $EnginePath -or -not (Test-Path -LiteralPath $EnginePath -PathType Leaf)) { throw 'Choose the actual runtime at <install>\engine\leila.exe, or the release runtime produced by the build script.' }
    $EnginePath = (Resolve-Path -LiteralPath $EnginePath).Path
    if (-not $GameDirectory) { throw 'Choose the folder containing game_scarlett_master.exe.' }
    $GameDirectory = (Resolve-Path -LiteralPath $GameDirectory).Path
    $gameExe = Join-Path $GameDirectory 'game_scarlett_master.exe'
    if (-not (Test-Path -LiteralPath $gameExe -PathType Leaf)) { throw "The selected game folder does not contain game_scarlett_master.exe: $GameDirectory" }
    if ($SourceDataDirectory) { $SourceDataDirectory = (Resolve-Path -LiteralPath $SourceDataDirectory).Path }
    if (-not $SdkDirectory) {
        foreach ($candidate in @((Join-Path (Split-Path -Parent $EnginePath) 'amd'), (Join-Path $InstallDirectory 'engine\amd'))) {
            if (Test-Path -LiteralPath (Join-Path $candidate 'amd_fidelityfx_loader_dx12.dll') -PathType Leaf) { $SdkDirectory = $candidate; break }
        }
    }
    if (-not $SdkDirectory) { throw 'No AMD FidelityFX SDK was found. Select the installed engine\amd folder, or complete the normal runtime build/install first.' }
    $SdkDirectory = (Resolve-Path -LiteralPath $SdkDirectory).Path
    $sdkFiles = @('amd_fidelityfx_loader_dx12.dll','amd_fidelityfx_framegeneration_dx12.dll','amd_fidelityfx_upscaler_dx12.dll')
    foreach ($file in $sdkFiles) { if (-not (Test-Path -LiteralPath (Join-Path $SdkDirectory $file) -PathType Leaf)) { throw "Required AMD SDK file is missing: $file in $SdkDirectory" } }
    foreach ($process in @(Get-Process -Name 'leila' -ErrorAction SilentlyContinue)) {
        try { $activePath = $process.Path } catch { $activePath = $null }
        if ($activePath -and [string]::Equals($activePath, $EnginePath, [StringComparison]::OrdinalIgnoreCase)) { throw 'This engine is already running. Exit the game before taking a save/settings snapshot and starting another run.' }
    }
    if (-not $ResultsDirectory) { $ResultsDirectory = Join-Path $env:LOCALAPPDATA 'Leila-Performance' }
    $ResultsDirectory = [IO.Path]::GetFullPath($ResultsDirectory)
    $safeLabel = [regex]::Replace($RunLabel, '[^A-Za-z0-9_-]', '-').Trim('-')
    if (-not $safeLabel) { $safeLabel = 'run' }
    if ($safeLabel.Length -gt 50) { $safeLabel = $safeLabel.Substring(0,50) }
    $runName = [DateTime]::Now.ToString('yyyyMMdd-HHmmss') + '-' + $safeLabel + '-' + $Mode + '-RT-' + $RayTracing + '-' + [Guid]::NewGuid().ToString('N').Substring(0,8)
    $script:run = Join-Path (Join-Path $ResultsDirectory 'runs') $runName
    [void][IO.Directory]::CreateDirectory($script:run)
    Test-Runtime $EnginePath $script:run
    $engineIdentity = Get-LeilaFileIdentity $EnginePath
    $system = Get-SystemEvidence
    $driverText = ($system.gpu | ForEach-Object { $_.Name + '=' + $_.DriverVersion }) -join ';'
    $hash = [Security.Cryptography.SHA256]::Create()
    try { $driverKey = ([BitConverter]::ToString($hash.ComputeHash([Text.Encoding]::UTF8.GetBytes($driverText)))).Replace('-','').Substring(0,12).ToLowerInvariant() } finally { $hash.Dispose() }
    $cache = Join-Path (Join-Path $ResultsDirectory 'cache') ($engineIdentity.sha256.Substring(0,16) + '-' + $driverKey)
    $cacheExisted = Test-Path -LiteralPath $cache -PathType Container
    [void][IO.Directory]::CreateDirectory($cache)
    $runHome = Join-Path $script:run 'home'; [void][IO.Directory]::CreateDirectory($runHome)
    $runData = Join-Path $script:run 'data'
    Copy-DataSnapshot $SourceDataDirectory $runData (Join-Path $script:run 'save-copy.log')
    $sourceInventory = Get-DataInventory $runData
    Write-LeilaJson (Join-Path $script:run 'save-seed.json') $sourceInventory
    $displayChanges = @(Set-DisplaySettingsInCopy $runData)
    $preparedInventory = Get-DataInventory $runData
    Write-LeilaJson (Join-Path $script:run 'prepared-data.json') $preparedInventory
    $originals = Join-Path $script:run 'original-config'; [void][IO.Directory]::CreateDirectory($originals)
    if (Test-Path -LiteralPath $configPath -PathType Leaf) { Copy-Item -LiteralPath $configPath -Destination (Join-Path $originals 'launcher-config.json') }
    $oldMenu = Join-Path $InstallDirectory 'home\leila-settings.txt'
    if (Test-Path -LiteralPath $oldMenu -PathType Leaf) { Copy-Item -LiteralPath $oldMenu -Destination (Join-Path $originals 'leila-settings.txt') }
    [IO.File]::WriteAllText((Join-Path $runHome 'leila-settings.txt'), "# Isolated capture: command-line profile is authoritative.`r`n", (New-Object Text.UTF8Encoding($false)))
    [IO.File]::WriteAllText((Join-Path $runHome 'leila.toml'), "[paths]`r`n", (New-Object Text.UTF8Encoding($false)))
    $bindings = $null
    foreach ($candidate in @((Join-Path $InstallDirectory 'bindings.ini'), (Join-Path $InstallDirectory 'home\bindings.ini'))) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) { $bindings = Join-Path $runHome 'bindings.ini'; Copy-Item -LiteralPath $candidate -Destination $bindings; break }
    }
    $switches = [ordered]@{
        LEILA_BENCH_CSV = (Join-Path $script:run 'engine-frames.csv')
        LEILA_PC_FSR = '1'
        LEILA_DLSS_MODE = 'quality'
        LEILA_VIEW_START_REMAINDER = '0'
        LEILA_SIZE_FROM_TABLE = '1'
        LEILA_RELAY_COPY = '0'
        LEILA_FULLSCREEN = '1'
        LEILA_FIRST_START_PRELOAD = '0'
        LEILA_FILL_TITLE = '1'
        LEILA_LAUNCHER = '1'
    }
    $options = Get-ConfigValue $config 'options' $null
    if (Get-ConfigValue $options 'mouseKeyboard' $false) { $switches.LEILA_MNK = '1'; $switches.LEILA_MOUSE_CAPTURE = '1'; if ($bindings) { $switches.LEILA_MNK_BINDINGS = $bindings } }
    if (Get-ConfigValue $options 'englishKeyboard' $false) { $switches.LEILA_IME_ENGLISH = '1' }
    if (Get-ConfigValue $options 'modMenu' $false) { $switches.LEILA_MOD_MENU = '1' }
    # Upstream deliberately uses the fsr4 selector for PC FidelityFX. On RDNA3 the provider may be FSR3.x; record it from logs.
    $launchProfile = Get-LeilaLaunchProfile -Mode $Mode -GameExecutable $gameExe -RayTracing $RayTracing -TextureDirtyMips:$TextureDirtyMips -ReadbackJoin:$ReadbackJoin -FsrAsync:$FsrAsync -Switches $switches
    $arguments = $launchProfile.Arguments
    $environment = [ordered]@{ LEILA_HOME = $runHome; LEILA_CONFIG = (Join-Path $runHome 'leila.toml'); LEILA_CACHE_DIR = $cache; LEILA_DATA_DIR = $runData; LEILA_GAME_DIR = $GameDirectory; LEILA_FIDELITYFX_DIR = $SdkDirectory }
    # Deliberately omit HOME_PICKED/CACHE_DIR_PICKED: explicit paths are external and the engine must not rotate/delete this named cache.
    $sdkIdentity = @($sdkFiles | ForEach-Object { Get-LeilaFileIdentity (Join-Path $SdkDirectory $_) })
    $engineMetadata = Join-Path (Split-Path -Parent $EnginePath) 'engine.txt'
    $metadataText = if (Test-Path -LiteralPath $engineMetadata -PathType Leaf) { [IO.File]::ReadAllText($engineMetadata) } else { $null }
    $script:manifest = [ordered]@{
        schemaVersion = 1; createdUtc = [DateTime]::UtcNow.ToString('o'); runLabel = $RunLabel; mode = $Mode
        requestedProfile = [ordered]@{ console = 'series-x'; outputWidth = 3840; outputHeight = 2160; expectedQualityInputWidth = 2560; expectedQualityInputHeight = 1440; upscaler = 'PC FidelityFX Quality'; titleFpsCap = $launchProfile.EngineFpsValue; fpsLimitMode = $launchProfile.FpsLimitMode; diagnostic = $launchProfile.Diagnostic; requestedFrameGenerationFactor = $launchProfile.FrameGenerationFactor; providerVersion = 'must be verified from runtime logs'; rayTracing = $launchProfile.RayTracing; rayTracingSwitches = $launchProfile.RayTracingSwitches; rayTracingQualityComparison = $launchProfile.RayTracingQualityComparison; optimizationFlags = $launchProfile.OptimizationFlags; optimizationSwitches = $launchProfile.OptimizationSwitches; fsrAsyncApplicability = $launchProfile.FsrAsyncApplicability; graphics = 'cloned game settings; UI resolution and HDR adjusted; explicit RT selection recorded separately' }
        engine = $engineIdentity; engineMetadata = $metadataText; sdk = $sdkIdentity; gameExe = (Get-LeilaFileIdentity $gameExe); system = $system
        kitFiles = @(Get-ChildItem -LiteralPath $PSScriptRoot -File | Where-Object { $_.Extension -in @('.ps1','.psm1','.cs','.cmd') } | ForEach-Object { Get-LeilaFileIdentity $_.FullName })
        scene = [ordered]@{ notes = $SceneNotes; seedDataSha256 = $sourceInventory.sha256; preparedDataSha256 = $preparedInventory.sha256; automatedInputReplay = $false; qualityVerified = $false }
        paths = [ordered]@{ run = $script:run; install = $InstallDirectory; sourceData = $SourceDataDirectory; dataCopy = $runData; home = $runHome; cache = $cache; sourceConfig = $configPath }
        cache = [ordered]@{ existedBeforeLaunch = $cacheExisted; policy = 'separate per engine hash and driver; never deleted by this kit; prior existence does not establish warm state' }
        settingsChanges = $displayChanges; arguments = $arguments; environment = $environment
        capture = [ordered]@{ requestedSeconds = $CaptureSeconds; status = 'waiting'; startUnixUs = $null; endUnixUs = $null; startUtc = $null; endUtc = $null; monotonicElapsedSeconds = $null; stopReason = $null; snapshot = $null; analysisStatus = 'not started'; analysisError = $null }
        process = [ordered]@{ id = $null; startedUtc = $null; exitedUtc = $null; exitCode = $null; loggingErrors = @() }
    }
    $script:manifestPath = Join-Path $script:run 'manifest.json'; Save-Manifest
    $argumentString = ($arguments | ForEach-Object { ConvertTo-LeilaWindowsArgument $_ }) -join ' '
    $script:child = New-Object LeilaPerformance.LoggedProcess
    $script:child.Start($EnginePath, $argumentString, (Split-Path -Parent $EnginePath), $environment, (Join-Path $script:run 'runtime.stdout.log'), (Join-Path $script:run 'runtime.stderr.log'))
    $script:manifest.process.id = $script:child.Id; $script:manifest.process.startedUtc = [DateTime]::UtcNow.ToString('o'); Save-Manifest
    Write-Host "Runtime started. Evidence: $script:run"
    Write-Host ("Ray tracing: " + $launchProfile.RayTracingQualityComparison)
    Write-Host ("Experimental controls requested: dirty texture bundle=" + $launchProfile.OptimizationFlags.textureDirtyMips + "; readback join=" + $launchProfile.OptimizationFlags.readbackJoin + "; async FG=" + $launchProfile.OptimizationFlags.fsrAsync)
    Write-Host ("Async FG applicability: " + $launchProfile.FsrAsyncApplicability)
    Write-Host 'Capture data measures host frames; actual displayed 120 FPS requires an independent presentation trace.'

    if ($NoGui) {
        Write-Host "Capture starts in $StartAfterSeconds seconds. Load and warm the stated route before then. The helper stays open until the game exits."
        $launchWatch = [Diagnostics.Stopwatch]::StartNew()
        while (-not $script:child.HasExited) {
            if ($null -eq $script:manifest.capture.startUnixUs -and $launchWatch.Elapsed.TotalSeconds -ge $StartAfterSeconds) { Start-Capture }
            if ($null -ne $script:captureWatch -and $null -eq $script:manifest.capture.endUnixUs -and $script:captureWatch.Elapsed.TotalSeconds -ge $CaptureSeconds) { Stop-Capture 'duration reached' }
            if ($null -ne $script:analysisDue -and [DateTime]::UtcNow -ge $script:analysisDue) { Complete-CaptureAnalysis }
            Start-Sleep -Milliseconds 200
        }
    } else {
        $script:form = New-Object LeilaPerformance.CaptureForm
        $script:form.Text = 'Leila capture - Ctrl+Alt+F8'; $script:form.Size = New-Object Drawing.Size(700, 350); $script:form.StartPosition = 'CenterScreen'
        $script:form.Font = New-Object Drawing.Font('Segoe UI', 10)
        $statusLabel = New-Object Windows.Forms.Label
        $statusLabel.Location = New-Object Drawing.Point(18, 18); $statusLabel.Size = New-Object Drawing.Size(650, 90)
        $statusLabel.Text = 'Load your save and warm the intended route. In game, press Ctrl+Alt+F8 to start. The button starts after a five-second return-to-game countdown.'
        $script:form.Controls.Add($statusLabel)
        $detailLabel = New-Object Windows.Forms.Label
        $detailLabel.Location = New-Object Drawing.Point(18, 114); $detailLabel.Size = New-Object Drawing.Size(650, 70)
        $detailLabel.Text = "$RunLabel | $Mode | $CaptureSeconds seconds`r`nDo not change F1/menu settings during the run. Exit the game normally when finished. Closing this helper while the game runs minimizes it so logs can finish."
        $script:form.Controls.Add($detailLabel)
        $captureButton = New-Object Windows.Forms.Button
        $captureButton.Location = New-Object Drawing.Point(18, 200); $captureButton.Size = New-Object Drawing.Size(205, 42); $captureButton.Text = 'Start capture in 5 seconds'
        $captureButton.Add_Click({
            if ($null -eq $script:manifest.capture.startUnixUs) { $script:pendingStart = [DateTime]::UtcNow.AddSeconds(5) }
            elseif ($null -eq $script:manifest.capture.endUnixUs) { Stop-Capture 'button' }
        })
        $script:form.Controls.Add($captureButton)
        $openButton = New-Object Windows.Forms.Button
        $openButton.Location = New-Object Drawing.Point(237, 200); $openButton.Size = New-Object Drawing.Size(180, 42); $openButton.Text = 'Open results folder'
        $openButton.Add_Click({ Start-Process -FilePath 'explorer.exe' -ArgumentList (ConvertTo-LeilaWindowsArgument $script:run) })
        $script:form.Controls.Add($openButton)
        $reportButton = New-Object Windows.Forms.Button
        $reportButton.Location = New-Object Drawing.Point(431, 200); $reportButton.Size = New-Object Drawing.Size(180, 42); $reportButton.Text = 'Open report'; $reportButton.Enabled = $false
        $reportButton.Add_Click({ $report = Join-Path $script:run 'report.html'; if (Test-Path -LiteralPath $report) { Start-Process -FilePath $report } })
        $script:form.Controls.Add($reportButton)
        $hotkeyLabel = New-Object Windows.Forms.Label
        $hotkeyLabel.Location = New-Object Drawing.Point(18, 255); $hotkeyLabel.Size = New-Object Drawing.Size(650, 45)
        $script:form.Controls.Add($hotkeyLabel)
        $script:form.Add_Shown({ $hotkeyLabel.Text = if ($script:form.HotkeyRegistered) { 'Global hotkey ready: Ctrl+Alt+F8.' } else { 'Ctrl+Alt+F8 is already in use. Use the capture button and return to the game during its countdown.' } })
        $script:form.Add_CaptureHotkey({ if ($null -eq $script:manifest.capture.startUnixUs) { Start-Capture } elseif ($null -eq $script:manifest.capture.endUnixUs) { Stop-Capture 'hotkey' } })
        $script:form.Add_FormClosing({ param($sender, $eventArgs) if (-not $script:child.HasExited) { $eventArgs.Cancel = $true; $script:form.WindowState = 'Minimized' } })
        $script:timer = New-Object Windows.Forms.Timer; $script:timer.Interval = 200
        $script:timer.Add_Tick({
            try {
                if ($null -ne $script:pendingStart -and [DateTime]::UtcNow -ge $script:pendingStart) { Start-Capture }
                if ($null -ne $script:captureWatch -and $null -eq $script:manifest.capture.endUnixUs) {
                    $remaining = [Math]::Max(0, [Math]::Ceiling($CaptureSeconds - $script:captureWatch.Elapsed.TotalSeconds))
                    $statusLabel.Text = "Recording marked gameplay: $remaining seconds remain. Ctrl+Alt+F8 ends the interval early."
                    $captureButton.Text = 'Stop capture'
                    if ($remaining -le 0) { Stop-Capture 'duration reached' }
                } elseif ($null -ne $script:pendingStart) { $statusLabel.Text = 'Return to the game now. Capture starts after the five-second countdown.' }
                if ($null -ne $script:analysisDue -and [DateTime]::UtcNow -ge $script:analysisDue -and -not $script:analyzed) {
                    Complete-CaptureAnalysis
                    $captureButton.Enabled = $false
                    $reportButton.Enabled = Test-Path -LiteralPath (Join-Path $script:run 'report.html')
                    $statusLabel.Text = "Capture $($script:manifest.capture.analysisStatus). Open the report/results. The game is still running; exit it normally to finish the logs."
                }
                if ($script:child.HasExited) { if ($null -ne $script:manifest.capture.startUnixUs -and $null -eq $script:manifest.capture.endUnixUs) { Stop-Capture 'runtime exited early' }; $script:timer.Stop(); $script:form.Close() }
            } catch {
                $script:timer.Stop()
                $statusLabel.Text = 'Capture helper error: ' + $_.Exception.Message + '. Exit the game normally; preserve the run folder.'
                Write-Warning $_.Exception.Message
            }
        })
        $script:timer.Start()
        [void]$script:form.ShowDialog()
    }
    $script:child.Finish()
    if ($null -ne $script:manifest.capture.startUnixUs -and $null -eq $script:manifest.capture.endUnixUs) { Stop-Capture 'runtime exited early' }
    if ($null -ne $script:manifest.capture.endUnixUs -and -not $script:analyzed) { Complete-CaptureAnalysis }
    $script:manifest.process.exitedUtc = [DateTime]::UtcNow.ToString('o'); $script:manifest.process.exitCode = $script:child.ExitCode; $script:manifest.process.loggingErrors = $script:child.LoggingErrors
    $script:manifest['finalData'] = Get-DataInventory $runData
    $script:manifest['finalMenu'] = if (Test-Path -LiteralPath (Join-Path $runHome 'leila-settings.txt')) { [IO.File]::ReadAllText((Join-Path $runHome 'leila-settings.txt')) } else { $null }
    if ($null -eq $script:manifest.capture.startUnixUs) { $script:manifest.capture.status = 'no gameplay interval marked' }
    Save-Manifest
    Write-Host "Finished. Exit code: $($script:child.ExitCode). Evidence: $script:run"
    if (-not $NoGui) { Start-Process -FilePath 'explorer.exe' -ArgumentList (ConvertTo-LeilaWindowsArgument $script:run) }
} catch {
    $message = $_.Exception.Message
    if ($script:run) { [IO.File]::WriteAllText((Join-Path $script:run 'helper-error.txt'), ($_ | Out-String), (New-Object Text.UTF8Encoding($false))) }
    if (-not $NoGui) { [void][Windows.Forms.MessageBox]::Show($message, 'Leila performance capture', [Windows.Forms.MessageBoxButtons]::OK, [Windows.Forms.MessageBoxIcon]::Error) }
    if ($null -ne $script:child -and $script:child.HasStarted -and -not $script:child.HasExited) {
        Write-Warning 'The helper encountered an error. It will keep draining logs until you exit the game normally; it will not terminate the game.'
        while (-not $script:child.HasExited) { Start-Sleep -Milliseconds 250 }
        $script:child.Finish()
    }
    throw
} finally {
    if ($null -ne $script:timer) { $script:timer.Dispose() }
    if ($null -ne $script:form) { $script:form.Dispose() }
    if ($null -ne $script:child) { $script:child.Dispose() }
}
