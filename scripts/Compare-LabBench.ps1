<#
.SYNOPSIS
Measure LAB BENCH A/A noise and compare release builds or render paths.
.DESCRIPTION
Runs sequential fresh processes, alternating AB and BA within each series.
Use a new output directory. Supply only -Baseline and -Output for A/A.
Child processes use default logging so RUST_LOG tracing cannot skew timings.
Pass -Windowed for two visible controls, including pre-headless builds.
-CompareOverlay tests the same executable with sticks off versus on.
-BaselinePath and -CandidatePath compare two explicit render paths in one
executable. For two builds use -RenderPath to hold the renderer fixed.
Omit path options for the binary's default, including legacy builds.

Each run keeps the exact argument array, exit code, stdout, stderr and parsed
metrics. pairs.csv contains B minus A for every pair. summary.csv reports
the median paired change against the largest absolute A/A change.
The compact-indirect path requests --graphics high.
Compare it with compute-indirect on the same binary. Both use CPU-counted
runs. The candidate compacts points within each draw on the GPU.

Current releases report the actual render path and submission counters.
Check legacy submission paths separately on the actual binaries.
For legacy builds only, include experimental-compute-skinning or
experimental-multi-draw in -BaselineBuild and -CandidateBuild to require
the corresponding device capability logs.
.PARAMETER LegacyCompact
Use the old Medium indirect --compact-voxels spelling for compact-indirect
runs when comparing against a pre-promotion visibility-probe build.
.PARAMETER BenchmarkArgs
Shared additional CLI arguments, for example @('--package','game/vanilla').
Use -Grid, -Skeleton, -Preset and -Windowed to select the workload.
.EXAMPLE
.\scripts\Compare-LabBench.ps1 -Baseline .\target\release\animatrwr.exe -Output target\noise
.EXAMPLE
.\scripts\Compare-LabBench.ps1 -Baseline .\a.exe -Candidate .\b.exe -Difference 'Cache change' -Output target\cache
#>
[CmdletBinding(DefaultParameterSetName='Control')]
param(
    [Parameter(Mandatory)][string] $Baseline,
    [Parameter(Mandatory, ParameterSetName='Build')][string] $Candidate,
    [Parameter(Mandatory, ParameterSetName='Build')][ValidatePattern('\S')][string] $Difference,
    [Parameter(ParameterSetName='Build')]
    [ValidateSet('vertex-direct','compute-direct','compute-indirect','gpu-indirect','compact-indirect')][string] $RenderPath,
    [Parameter(Mandatory, ParameterSetName='Overlay')][switch] $CompareOverlay,
    [Parameter(Mandatory, ParameterSetName='Path')]
    [ValidateSet('vertex-direct','compute-direct','compute-indirect','gpu-indirect','compact-indirect')][string] $BaselinePath,
    [Parameter(Mandatory, ParameterSetName='Path')]
    [ValidateSet('vertex-direct','compute-direct','compute-indirect','gpu-indirect','compact-indirect')][string] $CandidatePath,
    [Parameter(Mandatory)][string] $Output,
    [ValidateRange(1,100)][int] $Pairs = 3,
    [ValidateSet('quick','standard')][string] $Preset = 'quick',
    [ValidateSet('full','partial')][string] $Grid = 'full',
    [ValidateSet('off','overlay')][string] $Skeleton = 'off',
    [switch] $Windowed,
    [switch] $LegacyCompact,
    [string[]] $BenchmarkArgs = @(),
    [string] $BaselineRevision,
    [string] $BaselineBuild,
    [Parameter(ParameterSetName='Build')][string] $CandidateRevision,
    [Parameter(ParameterSetName='Build')][string] $CandidateBuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/benchmark/Report.ps1"

function Get-BenchBinary([string] $File, [string] $Revision, [string] $Build) {
    $item = Get-Item -LiteralPath $File
    if ($item.PSIsContainer) { throw "Expected a prebuilt executable at '$File'." }
    return [ordered]@{
        Path=$item.FullName; SHA256=(Get-FileHash -LiteralPath $item.FullName).Hash
        Revision=$Revision; Build=$Build
    }
}

function Invoke-BenchProcess($Binary, [string[]] $Arguments, [string] $Directory) {
    if ((Get-FileHash -LiteralPath $Binary.Path).Hash -ne $Binary.SHA256) {
        throw "Executable changed during the comparison. $($Binary.Path)"
    }
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $Binary.Path
    $start.WorkingDirectory = $PWD.ProviderPath
    $start.UseShellExecute = $false
    $start.EnvironmentVariables.Remove('RUST_LOG')
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    # Pass argv directly on modern .NET. Windows PowerShell 5.1 requires
    # quoting backslashes before embedded quotes and the closing quote.
    if ($start.PSObject.Properties['ArgumentList']) {
        foreach ($arg in $Arguments) { $start.ArgumentList.Add($arg) }
    } else {
        $start.Arguments = ($Arguments | ForEach-Object {
            '"' + ($_ -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"'
        }) -join ' '
    }
    $record = [ordered]@{
        Binary=$Binary; Arguments=$Arguments; WorkingDirectory=$start.WorkingDirectory
        StartedUtc=[DateTime]::UtcNow.ToString('o'); ExitCode=$null; TimedOut=$false
    }
    $recordPath = Join-Path $Directory 'command.json'
    $record | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $recordPath -Encoding UTF8
    $process = [Diagnostics.Process]::new()
    $process.StartInfo = $start
    $stdout = $stderr = $null
    try {
        $stdout = [IO.File]::Create((Join-Path $Directory 'stdout.log'))
        $stderr = [IO.File]::Create((Join-Path $Directory 'stderr.log'))
        [void] $process.Start()
        $outTask = $process.StandardOutput.BaseStream.CopyToAsync($stdout)
        $errTask = $process.StandardError.BaseStream.CopyToAsync($stderr)
        # Also bound older releases without the five-minute watchdog.
        if (!$process.WaitForExit(330000)) {
            $record.TimedOut = $true
            $process.Kill()
            $process.WaitForExit()
        }
        $record.ExitCode = $process.ExitCode
        [Threading.Tasks.Task]::WaitAll(@($outTask, $errTask))
    } finally {
        if ($stdout) { $stdout.Dispose() }
        if ($stderr) { $stderr.Dispose() }
        $process.Dispose()
        $record | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $recordPath -Encoding UTF8
    }
    if ($record.TimedOut) { throw 'Benchmark timed out.' }
    return $record.ExitCode
}

if ($CompareOverlay -and $Skeleton -ne 'off') { throw 'Overlay trial requires a sticks-off baseline.' }
if ($LegacyCompact -and 'compact-indirect' -notin @($RenderPath, $BaselinePath, $CandidatePath)) {
    throw '-LegacyCompact requires a compact-indirect render path.'
}
if ($BenchmarkArgs -match '^--(headless|preset|grid|skeleton|graphics|submission|compact-voxels)(=|$)') {
    throw 'Use the workload parameters instead of overriding them in -BenchmarkArgs.'
}
$target = if ($Windowed) { 'window' } else { 'image' }
$common = @('benchmark','--preset',$Preset.ToLowerInvariant(),'--grid',$Grid.ToLowerInvariant())
if (!$Windowed) { $common += '--headless' }
$common += $BenchmarkArgs
$a = Get-BenchBinary $Baseline $BaselineRevision $BaselineBuild
$b = $a
$series = @('AA')
if ($Candidate) {
    $b = Get-BenchBinary $Candidate $CandidateRevision $CandidateBuild
    $BaselinePath = $RenderPath
    $CandidatePath = $RenderPath
    $series += 'AB'
} elseif ($CandidatePath) {
    if ($BaselinePath -eq $CandidatePath) { throw 'Choose different render paths for A/B.' }
    $Difference = "$BaselinePath vs $CandidatePath"
    $series += 'AB'
} elseif ($CompareOverlay) {
    $Difference = 'Enable the skeleton overlay'
    $series += 'AB'
} else {
    $Difference = 'A/A noise only'
}

$root = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output)
if (Test-Path -LiteralPath $root) { throw "Choose a fresh output directory. '$root' already exists." }
[void] (New-Item -ItemType Directory -Path $root)
[ordered]@{ Baseline=$a; Candidate=$b; Difference=$Difference; Pairs=$Pairs; Target=$target
    Arguments=$common; Skeleton=$Skeleton; CompareOverlay=$CompareOverlay.IsPresent
    BaselinePath=$BaselinePath; CandidatePath=$CandidatePath
} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $root 'comparison.json') -Encoding UTF8

$reference = $null
$results = foreach ($kind in $series) {
    for ($i = 1; $i -le $Pairs; $i++) {
        $order = if ($i % 2) { 'AB' } else { 'BA' }
        $runs = @{}
        foreach ($side in $order.ToCharArray()) {
            $label = '{0}-{1:D2}-{2}' -f $kind,$i,$side
            $dir = Join-Path $root $label
            [void] (New-Item -ItemType Directory -Path $dir)
            $trial = $kind -eq 'AB' -and $side -eq 'B'
            $binary = if ($trial) { $b } else { $a }
            $overlay = if ($trial -and $CompareOverlay) { 'overlay' } else { $Skeleton.ToLowerInvariant() }
            Write-Host "Running $label ($target, $Preset, $Grid, sticks $overlay)"
            try {
                $path = if ($trial) { $CandidatePath } else { $BaselinePath }
                $arguments = $common + @('--skeleton',$overlay)
                if ($path) { $arguments += Get-RenderArguments $path -LegacyCompact:$LegacyCompact }
                $code = Invoke-BenchProcess $binary $arguments $dir
                $stdout = [IO.File]::ReadAllText((Join-Path $dir 'stdout.log'))
                $stderr = [IO.File]::ReadAllText((Join-Path $dir 'stderr.log'))
                $run = Read-BenchReport $stdout $stderr $code $target $Preset $Grid $overlay $binary.Build $path
                $run | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $dir 'parsed.json') -Encoding UTF8
                if ($reference) {
                    Assert-BenchMatch $reference $run -CompareOverlay:$CompareOverlay -ComparePath:($trial -and $PSCmdlet.ParameterSetName -eq 'Path') -CompareBuild:([bool]$Candidate)
                }
                if (!$reference -or !$reference.Display) { $reference = $run }
                if (!$run.Display) { Write-Warning "$label uses legacy window metadata. Verify actual viewport, MSAA and locale separately." }
                $runs[[string]$side] = $run
            } catch {
                throw "Invalid run $label in '$dir'. $($_.Exception.Message)"
            }
        }
        Get-BenchPair $runs.A $runs.B $kind $i $order
    }
}

$results | Export-Csv -LiteralPath (Join-Path $root 'pairs.csv') -NoTypeInformation -Encoding UTF8
$summary = Get-BenchSummary $results $target $Grid
$summary | Export-Csv -LiteralPath (Join-Path $root 'summary.csv') -NoTypeInformation -Encoding UTF8
Write-Host "$Difference | $($reference.Adapter) | $($reference.Package) | $($reference.Points.first_grid) grid points"
if ($reference.Renderer -and $runs.B.Renderer) {
    Write-Host "Verified submissions for $($reference.Renderer.Active) and $($runs.B.Renderer.Active)."
} elseif ($reference.MultiDrawSupport -or $runs.B.MultiDrawSupport) {
    Write-Warning 'Verify actual compute and submission paths separately. Capability logs cannot detect silent per-draw fallback.'
}
$summary | Format-Table Series,Scenario,Metric,DeltaMs,DeltaPct,NoiseMs,Faster,Slower,Assessment -AutoSize
Write-Host "Reports in $root. Positive changes are slower. Timing changes are advisory."
Write-Host 'Confirm marginal results windowed. Repeat with Standard before claiming a regression.'
