# Windows PowerShell 5.1 compatible. Pure analysis helpers also run in PowerShell 7.
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$script:Invariant = [Globalization.CultureInfo]::InvariantCulture

function Write-LeilaJson {
    param([Parameter(Mandatory=$true)][string]$Path, [Parameter(Mandatory=$true)]$Value)
    $temporary = $Path + '.writing-' + [Guid]::NewGuid().ToString('N')
    try {
        [IO.File]::WriteAllText($temporary, ($Value | ConvertTo-Json -Depth 16), (New-Object Text.UTF8Encoding($false)))
        if ([IO.File]::Exists($Path)) { [IO.File]::Replace($temporary, $Path, [System.Management.Automation.Language.NullString]::Value) }
        else { [IO.File]::Move($temporary, $Path) }
    } finally { if ([IO.File]::Exists($temporary)) { [IO.File]::Delete($temporary) } }
}

function Get-LeilaUnixMicroseconds {
    [long](([DateTime]::UtcNow.Ticks - [DateTime]::new(1970, 1, 1, 0, 0, 0, [DateTimeKind]::Utc).Ticks) / 10)
}

function Get-LeilaLaunchProfile {
    param(
        [Parameter(Mandatory=$true)][ValidateSet('DiagnosticUncapped','DiagnosticUncappedFG','Baseline60','Target120')][string]$Mode,
        [Parameter(Mandatory=$true)][string]$GameExecutable,
        [ValidateSet('Software','Off')][string]$RayTracing = 'Software',
        [switch]$TextureDirtyMips,
        [switch]$ReadbackJoin,
        [switch]$FsrAsync,
        [Collections.IDictionary]$Switches = @{}
    )
    $uncapped = $Mode -in @('DiagnosticUncapped','DiagnosticUncappedFG')
    $frameGeneration = $Mode -in @('DiagnosticUncappedFG','Target120')
    # This is the engine/launcher's existing "unlocked" convention, not infinity.
    $fps = if ($uncapped) { 1000 } else { 60 }
    $arguments = @('play', $GameExecutable, '--res', '4k', '--dlss', 'off', '--fg-type', 'fsr4', '--fps', [string]$fps)
    if ($frameGeneration) { $arguments += @('--framegen', '2') }
    # Explicit RT selection owns these switches, even if a caller passes stale
    # values. Do not mutate its dictionary or emit duplicate --set keys.
    $effectiveSwitches = [ordered]@{}
    foreach ($entry in $Switches.GetEnumerator()) { $effectiveSwitches[$entry.Key] = $entry.Value }
    $rtSwitches = [ordered]@{
        LEILA_RT_HARDWARE = '0'
        LEILA_HW_RT = '0'
        LEILA_BVH_BUILDER = $(if ($RayTracing -eq 'Software') { '1' } else { '0' })
        LEILA_BVH_MISS = '1'
        LEILA_MENU_RT = $RayTracing.ToLowerInvariant()
    }
    foreach ($entry in $rtSwitches.GetEnumerator()) { $effectiveSwitches[$entry.Key] = $entry.Value }
    # ProcessHost clears inherited LEILA_* values. Keep these opt-ins explicit,
    # and match the launcher's texture bundle including its prerequisites.
    $textureValue = if ($TextureDirtyMips) { '1' } else { '0' }
    $optimizationSwitches = [ordered]@{
        LEILA_TEXTURE_DIRTY_MIPS = $textureValue
        LEILA_TEXTURE_DIRTY_PARTS = $textureValue
        LEILA_TEXTURE_SOURCE_SPANS = $textureValue
        LEILA_TEXTURE_LOCAL_MAPPING = $textureValue
        LEILA_TEXTURE_SELECTIVE_UPLOADS = $textureValue
        LEILA_TEXTURE_ROW_BANDS = $textureValue
        LEILA_READBACK_JOIN = $(if ($ReadbackJoin) { '1' } else { '0' })
        LEILA_FSR_ASYNC = $(if ($FsrAsync) { '1' } else { '0' })
    }
    if ($TextureDirtyMips) {
        $optimizationSwitches['LEILA_RANGE_LOCK'] = '1'
        $optimizationSwitches['LEILA_PRELUDE_UPLOADS'] = '1'
    }
    foreach ($entry in $optimizationSwitches.GetEnumerator()) { $effectiveSwitches[$entry.Key] = $entry.Value }
    foreach ($entry in $effectiveSwitches.GetEnumerator()) { $arguments += @('--set', ($entry.Key + '=' + $entry.Value)) }
    [pscustomobject]@{
        Arguments = $arguments
        EngineFpsValue = $fps
        FpsLimitMode = $(if ($uncapped) { 'uncapped diagnostic (--fps 1000)' } else { '60 FPS cap' })
        Diagnostic = $uncapped
        FrameGenerationFactor = $(if ($frameGeneration) { 2 } else { 1 })
        RayTracing = $RayTracing.ToLowerInvariant()
        RayTracingSwitches = $rtSwitches
        RayTracingQualityComparison = $(if ($RayTracing -eq 'Software') { 'software RT requested; verify runtime and visual parity' } else { 'RT-off diagnostic changes lighting workload; not a Software-RT optimization result' })
        OptimizationFlags = [ordered]@{ textureDirtyMips = [bool]$TextureDirtyMips; readbackJoin = [bool]$ReadbackJoin; fsrAsync = [bool]$FsrAsync }
        OptimizationSwitches = $optimizationSwitches
        FsrAsyncApplicability = $(if (-not $FsrAsync) { 'not requested' } elseif (-not $frameGeneration) { 'requested, but this mode has frame generation off; no async generation workload' } else { 'requested for 2x frame generation; runtime eligibility and provider acceptance must be verified' })
    }
}

function ConvertTo-LeilaWindowsArgument {
    param([AllowEmptyString()][string]$Value)
    # CommandLineToArgvW/CRT quoting, including embedded quotes and trailing backslashes.
    if ($Value.Length -gt 0 -and $Value -notmatch '[\s"]') { return $Value }
    $out = New-Object Text.StringBuilder
    [void]$out.Append('"')
    $slashes = 0
    foreach ($character in $Value.ToCharArray()) {
        if ($character -eq '\') { $slashes++; continue }
        if ($character -eq '"') {
            [void]$out.Append(('\' * (2 * $slashes + 1)))
            [void]$out.Append('"')
        } else {
            [void]$out.Append(('\' * $slashes))
            [void]$out.Append($character)
        }
        $slashes = 0
    }
    [void]$out.Append(('\' * (2 * $slashes)))
    [void]$out.Append('"')
    $out.ToString()
}

function Get-LeilaFileIdentity {
    param([Parameter(Mandatory=$true)][string]$Path)
    $file = Get-Item -LiteralPath $Path -ErrorAction Stop
    if ($file.PSIsContainer) { throw "Expected a file: $Path" }
    [ordered]@{
        path = $file.FullName
        bytes = $file.Length
        sha256 = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        modifiedUtc = $file.LastWriteTimeUtc.ToString('o')
        fileVersion = $file.VersionInfo.FileVersion
        productVersion = $file.VersionInfo.ProductVersion
    }
}

function Get-LeilaPeSubsystem {
    param([Parameter(Mandatory=$true)][string]$Path)
    $stream = [IO.File]::OpenRead($Path)
    $reader = New-Object IO.BinaryReader($stream)
    try {
        if ($reader.ReadUInt16() -ne 0x5a4d) { throw "Not a Windows executable: $Path" }
        $stream.Position = 0x3c
        $header = $reader.ReadUInt32()
        if ($header -lt 0x40 -or $header + 94 -ge $stream.Length) { throw 'Invalid executable header.' }
        $stream.Position = $header
        if ($reader.ReadUInt32() -ne 0x4550) { throw 'Invalid PE signature.' }
        $stream.Position = $header + 24
        if ($reader.ReadUInt16() -notin @(0x10b, 0x20b)) { throw 'Unsupported PE optional header.' }
        $stream.Position = $header + 24 + 68
        [int]$reader.ReadUInt16()
    } finally { $reader.Dispose(); $stream.Dispose() }
}

function Get-LeilaNumber {
    param([AllowNull()][string]$Value)
    if ([string]::IsNullOrWhiteSpace($Value)) { return $null }
    $number = 0.0
    if (-not [double]::TryParse($Value, [Globalization.NumberStyles]::Float, $script:Invariant, [ref]$number)) { return $null }
    if ([double]::IsNaN($number) -or [double]::IsInfinity($number)) { return $null }
    return $number
}

function Get-LeilaPercentile {
    param([double[]]$Sorted, [ValidateRange(0,1)][double]$Quantile)
    if ($null -eq $Sorted -or $Sorted.Count -eq 0) { return $null }
    $index = [Math]::Max(0, [int][Math]::Ceiling($Quantile * $Sorted.Count) - 1)
    return $Sorted[$index]
}

function Read-LeilaCsvSnapshot {
    param([Parameter(Mandatory=$true)][string]$Path)
    # The writer is asynchronous. Only newline-terminated rows are complete.
    $stream = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
    $reader = New-Object IO.StreamReader($stream, [Text.Encoding]::UTF8, $true)
    try { $raw = $reader.ReadToEnd() } finally { $reader.Dispose(); $stream.Dispose() }
    $lastNewline = $raw.LastIndexOf("`n")
    if ($lastNewline -lt 0) { throw 'CSV has no complete header. The runtime may not have started recording yet.' }
    $partial = $lastNewline -lt ($raw.Length - 1)
    $lines = $raw.Substring(0, $lastNewline + 1).Split([char]10)
    $header = $lines[0].TrimEnd([char]13).TrimStart([char]0xfeff).Split(',')
    if (($header | Select-Object -Unique).Count -ne $header.Count) { throw 'Duplicate CSV column names.' }
    foreach ($required in @('host_row','unix_us','frame_ms','present_status','rows_lost')) {
        if ($header -notcontains $required) { throw "Required engine CSV column is missing: $required" }
    }
    $rows = New-Object 'Collections.Generic.List[object]'
    $malformed = 0
    for ($i = 1; $i -lt $lines.Length; $i++) {
        if ([string]::IsNullOrWhiteSpace($lines[$i])) { continue }
        # This engine emits numeric or empty cells, with no quoting or embedded commas.
        $cells = $lines[$i].TrimEnd([char]13).Split(',')
        if ($cells.Length -ne $header.Length) { $malformed++; continue }
        $record = @{}
        for ($c = 0; $c -lt $header.Length; $c++) { $record[$header[$c]] = Get-LeilaNumber $cells[$c] }
        $record['_line'] = $i + 1
        $rows.Add($record)
    }
    [pscustomobject]@{ Columns = $header; Rows = $rows; MalformedRows = $malformed; PartialTrailingRow = $partial }
}

function Get-LeilaCounterSummary {
    param([object[]]$Rows, [string]$Name, [ValidateSet('sum','max','min','mean')][string]$Operation)
    $count = 0
    $total = 0.0
    $maximum = [double]::NegativeInfinity
    $minimum = [double]::PositiveInfinity
    foreach ($row in $Rows) {
        if ($row.ContainsKey($Name) -and $null -ne $row[$Name]) {
            $number = [double]$row[$Name]
            $count++; $total += $number
            $maximum = [Math]::Max($maximum, $number)
            $minimum = [Math]::Min($minimum, $number)
        }
    }
    $value = $null
    if ($count -gt 0) {
        switch ($Operation) { 'sum' { $value = $total }; 'max' { $value = $maximum }; 'min' { $value = $minimum }; 'mean' { $value = $total / $count } }
    }
    [ordered]@{ value = $value; observedRows = $count; missingRows = $Rows.Count - $count; aggregation = $Operation }
}

function Get-LeilaAnalysis {
    param(
        [Parameter(Mandatory=$true)][string]$CsvPath,
        [Parameter(Mandatory=$true)][long]$StartUnixUs,
        [Parameter(Mandatory=$true)][long]$EndUnixUs,
        [double]$BudgetMs = (1000.0 / 60.0)
    )
    if ($StartUnixUs -ge $EndUnixUs) { throw 'Capture end must be later than capture start.' }
    $parsed = Read-LeilaCsvSnapshot $CsvPath
    $selected = New-Object 'Collections.Generic.List[object]'
    $invalid = 0; $boundary = 0; $timeReversals = 0; $sequenceReversals = 0; $sequenceGaps = 0
    $lastTime = $null; $lastRow = $null
    foreach ($row in $parsed.Rows) {
        $time = $row['unix_us']; $duration = $row['frame_ms']; $index = $row['host_row']
        if ($null -eq $time -or $null -eq $duration -or $null -eq $index -or $duration -le 0 -or $index -lt 0) {
            if ($null -eq $time -or ($time -ge $StartUnixUs -and $time -le $EndUnixUs)) { $invalid++ }
            continue
        }
        if ($time -gt $EndUnixUs -or $time -lt $StartUnixUs) { continue }
        # frame_ms is the interval ending at unix_us. Do not include a loading/menu interval crossing the start marker.
        if (($time - 1000.0 * $duration) -lt $StartUnixUs) { $boundary++; continue }
        if ($null -ne $lastTime -and $time -le $lastTime) { $timeReversals++ }
        if ($null -ne $lastRow) {
            if ($index -le $lastRow) { $sequenceReversals++ }
            elseif (($index - $lastRow) -gt 1) { $sequenceGaps += [long]($index - $lastRow - 1) }
        }
        $lastTime = $time; $lastRow = $index
        $selected.Add($row)
    }
    $frames = [double[]]@($selected | ForEach-Object { [double]$_['frame_ms'] })
    [Array]::Sort($frames)
    $sum = 0.0; $overBudget = 0; $over33 = 0; $over50 = 0; $over100 = 0
    foreach ($frame in $frames) {
        $sum += $frame
        if ($frame -gt $BudgetMs) { $overBudget++ }
        if ($frame -gt (1000.0 / 30)) { $over33++ }
        if ($frame -gt 50) { $over50++ }
        if ($frame -gt 100) { $over100++ }
    }
    $counters = [ordered]@{}
    foreach ($name in @('rows_lost','events_lost','title_presents','draws','dispatches','dropped','drop_not_made','drop_refused','drop_left_out','drop_bind','drop_other','close_failures','empty_recoveries','pipe_made','pipe_made_ms','pipe_loaded','pipe_loaded_ms','pipe_wait_ms','pipe_waits_without_pipeline','compile_put_off','shader_misses','shader_hits','copies_mb','copyback_mb','tex_refresh_read_mb','tex_uploaded_mb','tex_let_go_mb','tex_remade_mb','alloc_failed')) {
        $counters[$name] = Get-LeilaCounterSummary $selected.ToArray() $name sum
    }
    foreach ($name in @('pipe_queued','vram_used_mb','vram_budget_mb','shared_used_mb','shared_budget_mb','proc_private_mb','proc_ws_mb','tex_queue','tex_due','tex_oldest_due_frames','host_pressured','upload_refused')) {
        $counters[$name] = Get-LeilaCounterSummary $selected.ToArray() $name max
    }
    foreach ($name in @('sys_avail_phys_mb','sys_commit_left_mb','sys_commit_limit_mb')) {
        $counters[$name] = Get-LeilaCounterSummary $selected.ToArray() $name min
    }
    foreach ($name in @('present_call_ms','submit_before_prep_ms','prep_ms','copies_ms','tex_refresh_ms','copyback_ms','worked_ms','waited_card_ms','card_idle_ms','card_idle_behind_ms','card_lists_ms','card_sync_ms','card_check_ms','settle_ms','tex_pass_ms')) {
        $counters[$name] = Get-LeilaCounterSummary $selected.ToArray() $name mean
    }
    $failed = 0; $retried = 0; $nonzeroStatus = 0; $missingStatus = 0; $badStatus = 0
    foreach ($row in $selected) {
        $status = $row['present_status']
        if ($null -eq $status) { $missingStatus++ }
        elseif ($status -eq 1) { $retried++ }
        elseif ($status -eq 2) { $failed++ }
        elseif ($status -eq 3) { $nonzeroStatus++ }
        elseif ($status -ne 0) { $badStatus++ }
    }
    $durationSeconds = ($EndUnixUs - $StartUnixUs) / 1000000.0
    $coverage = if ($durationSeconds -gt 0) { ($sum / 1000.0) / $durationSeconds } else { 0.0 }
    $mean = $null; $fps = $null; $within = $null; $maximum = $null
    if ($frames.Count -gt 0 -and $sum -gt 0) {
        $mean = $sum / $frames.Count
        $fps = 1000.0 * $frames.Count / $sum
        $within = 100.0 * ($frames.Count - $overBudget) / $frames.Count
        $maximum = $frames[$frames.Count - 1]
    }
    $warnings = New-Object 'Collections.Generic.List[string]'
    if ($frames.Count -lt 1000) { $warnings.Add('Fewer than 1,000 complete intervals: tail estimates are weak. Record at least 120 seconds of the intended scene.') }
    if ($durationSeconds -lt 60) { $warnings.Add('This capture is shorter than 60 seconds; do not treat it as a sustained-play result.') }
    if ($parsed.PartialTrailingRow) { $warnings.Add('A partial trailing CSV row was ignored. The original file was not changed.') }
    if ($coverage -lt 0.97 -or $coverage -gt 1.02) { $warnings.Add('Recorded intervals do not cover the capture window consistently. Check missing rows, early process exit, or system-clock changes.') }
    $integrityIssues = $invalid + $parsed.MalformedRows + $timeReversals + $sequenceReversals + $sequenceGaps + $failed + $nonzeroStatus + $missingStatus + $badStatus
    if ($counters.rows_lost.value -gt 0) { $warnings.Add('The asynchronous CSV writer dropped rows; surviving-frame averages may be biased.'); $integrityIssues++ }
    if ($counters.rows_lost.missingRows -gt 0) { $warnings.Add('Missing rows_lost telemetry means sample completeness is unknown.'); $integrityIssues++ }
    if ($counters.events_lost.value -gt 0) { $warnings.Add('Detailed events were lost. Phase/counter summaries are incomplete.') }
    if ($counters.dropped.value -gt 0) { $warnings.Add('Some draw/dispatch work was dropped or intentionally left out. Visual completeness must be reviewed before accepting any speedup.') }
    if ($counters.dropped.missingRows -gt 0) { $warnings.Add('Dropped-work telemetry is missing in some rows; rendering completeness is unknown.') }
    if ($counters.close_failures.value -gt 0) { $warnings.Add('A command list failed to close. Inspect the captured engine error and provider state; the affected work may not have reached the GPU.') }
    if ($counters.empty_recoveries.value -gt 0) { $warnings.Add('Failed command lists were replaced by empty recoveries. Recorded rendering was erased, so this run cannot establish an equivalent-work speedup. All measured intervals remain in the report.'); $integrityIssues++ }
    if ($counters.empty_recoveries.missingRows -gt 0) { $warnings.Add('Empty-recovery telemetry is missing in some rows; an older capture cannot rule out erased command-list work.') }
    if ($counters.pipe_made.value -gt 0 -or $counters.shader_misses.value -gt 0 -or $counters.pipe_queued.value -gt 0) { $warnings.Add('Shader/pipeline work occurred or remained queued. Label this a compilation-active capture and repeat the route after warming.') }
    if ($counters.alloc_failed.value -gt 0 -or $counters.host_pressured.value -gt 0 -or $counters.upload_refused.value -gt 0) { $warnings.Add('Allocation, upload, or host-memory pressure was reported.') }
    if ($integrityIssues -gt 0) { $warnings.Add('Capture-integrity checks failed. Inspect raw evidence; do not use this run to claim a performance target.') }
    if ($frames.Count -gt 0 -and $counters.draws.observedRows -gt 0 -and ($counters.draws.value / $frames.Count) -lt 100) { $warnings.Add('Few draws were recorded on average. Confirm the capture contains gameplay rather than a menu, a loading screen, or an incomplete scene.') }
    $p95 = Get-LeilaPercentile $frames 0.95
    $p99 = Get-LeilaPercentile $frames 0.99
    $qualityReview = 'unverified: screenshots/route review and output-resolution/provider evidence are required'
    $nearTarget = $null
    if ($frames.Count -ge 1000 -and $durationSeconds -ge 60 -and $integrityIssues -eq 0 -and $coverage -ge 0.97 -and $coverage -le 1.02) {
        $nearTarget = ($fps -ge 59.0 -and $p95 -le 17.5 -and $p99 -le 20.0)
    }
    [ordered]@{
        schemaVersion = 1
        measurement = 'Host/application present intervals; not generated/displayed frames and not proof of unique simulation frames'
        csvPath = [IO.Path]::GetFullPath($CsvPath)
        capture = [ordered]@{ startUnixUs = $StartUnixUs; endUnixUs = $EndUnixUs; requestedSeconds = $durationSeconds; recordedIntervalSeconds = $sum / 1000.0; coverageFraction = $coverage }
        samples = [ordered]@{ selected = $frames.Count; totalCompleteRows = $parsed.Rows.Count; invalidRows = $invalid; malformedRows = $parsed.MalformedRows; boundaryIntervalsExcluded = $boundary; partialTrailingRow = $parsed.PartialTrailingRow; missingHostSequenceRows = $sequenceGaps; nonIncreasingHostSequence = $sequenceReversals; nonIncreasingTimestamp = $timeReversals }
        timing = [ordered]@{ averageHostFps = $fps; meanMs = $mean; p50Ms = (Get-LeilaPercentile $frames 0.5); p95Ms = $p95; p99Ms = $p99; p999Ms = (Get-LeilaPercentile $frames 0.999); maxMs = $maximum; targetBudgetMs = $BudgetMs; percentWithinBudget = $within; overBudget = $overBudget; over33_333Ms = $over33; over50Ms = $over50; over100Ms = $over100; percentileMethod = 'nearest rank on complete marked intervals; no outlier removal' }
        presentation = [ordered]@{ retried = $retried; failed = $failed; nonzeroSuccessStatus = $nonzeroStatus; missingStatus = $missingStatus; unknownStatus = $badStatus; displayedFps = $null; generatedFps = $null; note = 'Never multiply host FPS by the requested frame-generation factor. Use an independent presentation trace to verify displayed cadence.' }
        counters = $counters
        assessment = [ordered]@{ integrityIssues = $integrityIssues; near60HostCadence = $nearTarget; near60Criterion = '>=1000 samples; >=60s; valid/largely complete capture; mean >=59 FPS; p95 <=17.5ms; p99 <=20ms. A declared practical screen, not a locked-60 claim.'; graphicsCorrectness = $qualityReview; verified60Rendered120Displayed = $false }
        warnings = $warnings.ToArray()
    }
}

function Write-LeilaHtmlReport {
    param([Parameter(Mandatory=$true)]$Analysis, [Parameter(Mandatory=$true)][string]$Path, [string]$Title = 'Leila capture')
    $encode = { param($value) [Net.WebUtility]::HtmlEncode([string]$value) }
    $format = { param($value) if ($null -eq $value) { 'unknown' } else { ([double]$value).ToString('0.###', $script:Invariant) } }
    # Older manifests did not record optimization requests. Preserve unknown
    # rather than turning absent fields into false under StrictMode.
    $member = {
        param($object, [string]$name)
        if ($object -is [Collections.IDictionary]) {
            if ($object.Contains($name)) { return $object[$name] }
        } elseif ($null -ne $object -and $null -ne $object.PSObject.Properties[$name]) { return $object.$name }
        return $null
    }
    $profile = & $member $Analysis 'requestedProfile'
    $flags = & $member $profile 'optimizationFlags'
    $optimizationRows = New-Object Text.StringBuilder
    foreach ($control in @(
        @('textureDirtyMips','Dirty texture bundle','Eligible CPU conversion, source spans and immutable GPU uploads follow changed mip/row coverage; uncertain geometry, ownership and partial BC edges retain full updates. Windows parity review required.'),
        @('readbackJoin','Adjacent readback joins','Joins compatible adjacent copy commands; does not remove required copied bytes or waits.'),
        @('fsrAsync','Asynchronous FidelityFX generation','Needs a frame-generation mode, supported provider and eligible owned inputs; can fall back to ordinary presents.')
    )) {
        $value = & $member $flags $control[0]
        $request = if ($value -is [bool]) { if ($value) { 'on (requested)' } else { 'off' } } else { 'unknown (not recorded)' }
        [void]$optimizationRows.Append('<tr><th>' + (& $encode $control[1]) + '</th><td>' + (& $encode $request) + '</td><td>' + (& $encode $control[2]) + '</td></tr>')
    }
    $optimizationSwitches = & $member $profile 'optimizationSwitches'
    $switches = New-Object Text.StringBuilder
    foreach ($name in @('LEILA_TEXTURE_DIRTY_MIPS','LEILA_TEXTURE_DIRTY_PARTS','LEILA_TEXTURE_SOURCE_SPANS','LEILA_TEXTURE_LOCAL_MAPPING','LEILA_TEXTURE_SELECTIVE_UPLOADS','LEILA_TEXTURE_ROW_BANDS','LEILA_RANGE_LOCK','LEILA_PRELUDE_UPLOADS','LEILA_READBACK_JOIN','LEILA_FSR_ASYNC')) {
        $value = & $member $optimizationSwitches $name
        if ($null -ne $value) { [void]$switches.Append('<li><code>' + (& $encode ($name + '=' + $value)) + '</code></li>') }
    }
    $switchDetails = if ($switches.Length -gt 0) { '<details><summary>Exact requested optimization switches</summary><ul>' + $switches + '</ul></details>' } else { '<p>Exact optimization switch identity was not recorded in this manifest. Consult its original arguments.</p>' }
    $asyncApplicability = & $member $profile 'fsrAsyncApplicability'
    if ($null -eq $asyncApplicability) { $asyncApplicability = 'not recorded; consult capture mode and runtime logs' }
    $timing = $Analysis.timing
    $rows = New-Object Text.StringBuilder
    $mapping = [ordered]@{ 'Complete host intervals' = $Analysis.samples.selected; 'Average host presents / second' = $timing.averageHostFps; 'Mean interval (ms)' = $timing.meanMs; 'p50 (ms)' = $timing.p50Ms; 'p95 (ms)' = $timing.p95Ms; 'p99 (ms)' = $timing.p99Ms; 'p99.9 (ms)' = $timing.p999Ms; 'Worst interval (ms)' = $timing.maxMs; 'Percent within strict 16.667 ms budget' = $timing.percentWithinBudget; 'Intervals above 33.333 ms' = $timing.over33_333Ms; 'Intervals above 50 ms' = $timing.over50Ms; 'Intervals above 100 ms' = $timing.over100Ms; 'Sample coverage (%)' = (100 * $Analysis.capture.coverageFraction); 'Missing host sequence rows' = $Analysis.samples.missingHostSequenceRows; 'Failed presents' = $Analysis.presentation.failed; 'Displayed FPS' = $null }
    foreach ($item in $mapping.GetEnumerator()) { [void]$rows.Append('<tr><th>' + (& $encode $item.Key) + '</th><td>' + (& $format $item.Value) + '</td></tr>') }
    $warnings = ($Analysis.warnings | ForEach-Object { '<li>' + (& $encode $_) + '</li>' }) -join ''
    if (-not $warnings) { $warnings = '<li>No automatic capture-integrity warnings. Visual correctness and displayed cadence still require review.</li>' }
    $counterRows = New-Object Text.StringBuilder
    foreach ($counter in $Analysis.counters.GetEnumerator()) {
        [void]$counterRows.Append('<tr><th>' + (& $encode $counter.Key) + '</th><td>' + (& $format $counter.Value.value) + '</td><td>' + (& $encode $counter.Value.aggregation) + '</td><td>' + (& $encode $counter.Value.observedRows) + '</td><td>' + (& $encode $counter.Value.missingRows) + '</td></tr>')
    }
    $html = @"
<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>$(& $encode $Title)</title><style>body{font:16px system-ui,sans-serif;max-width:1050px;margin:32px auto;padding:0 24px;color:#172539;background:#f7f9fc}h1,h2{color:#153c65}table{border-collapse:collapse;background:white;width:100%;margin:18px 0}th,td{text-align:left;border-bottom:1px solid #dbe3ed;padding:9px 12px}th{font-weight:500}td{font-variant-numeric:tabular-nums}.notice{padding:18px;background:#e6effa;border-left:4px solid #2868a4}li{margin:10px 0}code{overflow-wrap:anywhere}small{color:#516176}</style>
<h1>$(& $encode $Title)</h1><p class="notice">These are host/application present intervals. Displayed FPS, unique game simulation rate, visual correctness, and a locked 60/120 result are <strong>not established</strong> by this CSV.</p>
<h2>Requested optimization controls</h2><table><tr><th>Control</th><th>Request</th><th>Runtime qualification</th></tr>$optimizationRows</table><p>These are launch requests, not proof that a path stayed active or improved performance. All three controls preserve the requested Series X, 4K, FSR Quality and explicit RT profile. Compare the same build and scene with one control changed.</p><p><strong>Async FG applicability:</strong> $(& $encode $asyncApplicability).</p>$switchDetails
<h2>Timing</h2><table>$rows</table><p>$(& $encode $Analysis.timing.percentileMethod).</p><p><strong>Practical near-60 screen:</strong> $(& $encode $Analysis.assessment.near60HostCadence). $(& $encode $Analysis.assessment.near60Criterion)</p>
<h2>Evidence checks</h2><ul>$warnings</ul><p>Keep all slow frames in the marked interval. Repeat the same save, route, weather, settings and warm-up. Compare several A-B-B-A runs, including the worst route segment.</p>
<h2>Work and pressure counters</h2><p>Missing values remain unknown. Counter sums and asynchronous phase timings cannot be added together into total frame time; CPU and GPU work can overlap. Gauge counters use the stated min/max/mean aggregation.</p><table><tr><th>Counter</th><th>Value</th><th>Aggregation</th><th>Observed rows</th><th>Missing rows</th></tr>$counterRows</table>
<h2>Files</h2><p>See <code>manifest.json</code>, <code>analysis.json</code>, <code>engine-frames.csv</code>, <code>engine-frames.snapshot.csv</code>, and the runtime logs beside this report. Preserve them when sharing a result.</p><small>Raw source: $(& $encode $Analysis.csvPath)</small></html>
"@
    [IO.File]::WriteAllText($Path, $html, (New-Object Text.UTF8Encoding($false)))
}

Export-ModuleMember -Function Write-LeilaJson, Get-LeilaUnixMicroseconds, Get-LeilaLaunchProfile, ConvertTo-LeilaWindowsArgument, Get-LeilaFileIdentity, Get-LeilaPeSubsystem, Get-LeilaNumber, Get-LeilaPercentile, Read-LeilaCsvSnapshot, Get-LeilaAnalysis, Write-LeilaHtmlReport
