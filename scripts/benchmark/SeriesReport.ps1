# Private callback from series.py. Always rebuild metrics from the raw logs.
[CmdletBinding(DefaultParameterSetName='Validate')]
param(
    [Parameter(Mandatory,ParameterSetName='Validate')][string] $Directory,
    [Parameter(ParameterSetName='Validate')][string] $First,
    [Parameter(Mandatory,ParameterSetName='Publish')][string] $Root
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/Report.ps1"

function Read-SeriesRun($Folder, $Reference) {
    $command = [IO.File]::ReadAllText((Join-Path $Folder 'command.json')) | ConvertFrom-Json
    $run = Read-BenchAttempt $Folder $command $command.ExitCode $Reference
    if (!$run.Renderer -or !$run.Display) { throw 'Legacy report lacks supervised renderer or target evidence.' }
    if ($run.Adapter -notlike "$($command.Backend) *") { throw 'Wrong graphics backend.' }
    return $run
}

if ($Directory) {
    $reference = if ($First) { Read-SeriesRun $First $null }
    $run = Read-SeriesRun $Directory $reference
    [IO.File]::WriteAllText((Join-Path $Directory 'parsed.json'), ($run | ConvertTo-Json -Depth 8))
    return
}

$state = [IO.File]::ReadAllText((Join-Path $Root 'comparison.json')) | ConvertFrom-Json
$reference = $null
$rows = @(foreach ($attempt in $state.Attempts) {
    if ($attempt.Status -ne 'accepted') { continue }
    $group = $state.Plan.Groups[$attempt.Index]
    $runs = @{}
    foreach ($entry in $attempt.Runs) {
        $run = Read-SeriesRun (Join-Path $Root $entry.Directory) $reference
        if (!$reference) { $reference = $run }
        $runs[$entry.Side] = $run
    }
    Get-BenchPair $runs.A $runs.B $group.Series $group.Pair $group.Order
})
if (!$rows.Count) { return }
$summary = @(Get-BenchSummary $rows $state.Plan.Target $state.Plan.Grid)
$suffix = ''
if ($state.Status -ne 'complete') {
    $suffix = '.partial'
    foreach ($row in $summary) { $row.Assessment = 'Partial' }
}
$rows | Export-Csv -LiteralPath (Join-Path $Root "pairs$suffix.csv") -NoTypeInformation -Encoding UTF8
$summary | Export-Csv -LiteralPath (Join-Path $Root "summary$suffix.csv") -NoTypeInformation -Encoding UTF8
Write-Host "$($state.Status) | $($state.Conditions.Pacing) | $($reference.Adapter) | $($reference.Package)"
$summary | Format-Table Series,Scenario,Metric,DeltaMs,DeltaPct,NoiseMs,Faster,Slower,Assessment -AutoSize
