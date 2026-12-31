<#
.SYNOPSIS
Run the Ultra viewer with fade diagnostics and a fresh log for each launch.
.DESCRIPTION
Press X to enter LAB BENCH. Keep the viewer open across grid switches so
good and bad entries can be compared in one log. Logs go under target/.
.PARAMETER Mode
Baseline launches the regular viewer. CPU adds fade decisions and routing.
Full (default) also samples GPU buffers. All modes log the console output.
.EXAMPLE
.\scripts\Trace-UltraFade.ps1
.EXAMPLE
.\scripts\Trace-UltraFade.ps1 -Mode Baseline
.EXAMPLE
.\scripts\Trace-UltraFade.ps1 -Mode CPU
.EXAMPLE
.\scripts\Trace-UltraFade.ps1 -Model costume_panda -Animation running -Paused
#>
[CmdletBinding()]
param(
    [ValidateNotNullOrEmpty()][string] $Model = 'soldier_cowboy_pink',
    [ValidateNotNullOrEmpty()][string] $Animation = 'running',
    [switch] $Paused,
    [switch] $DryRun,
    [ValidateSet('Baseline', 'CPU', 'Full')][string] $Mode = 'Full'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$target = Join-Path $root 'target'
$log = Join-Path $target "ultra-fade-$($Mode.ToLowerInvariant())-$(Get-Date -Format yyyyMMdd-HHmmss-fff)-$PID.log"
$cargoArgs = @('dev')
switch ($Mode) {
    'CPU'  { $cargoArgs += @('--features', 'ultra-fade-trace-cpu') }
    'Full' { $cargoArgs += @('--features', 'ultra-fade-trace') }
}
$cargoArgs += @('--', 'view', $Model, '-a', $Animation, '--graphics', 'ultra')
if ($Paused) { $cargoArgs += '--paused' }

Write-Host "Mode: $Mode"
Write-Host "cargo $cargoArgs"
Write-Host "Log: $log"
if ($DryRun) { return }

$cargo = Get-Command cargo -ErrorAction Stop
$oldFilter = $env:RUST_LOG
Push-Location -LiteralPath $root
try {
    # Restore Bevy's normal info level even if the shell suppresses it.
    $env:RUST_LOG = $null
    [IO.Directory]::CreateDirectory($target) | Out-Null
    $writer = [IO.StreamWriter]::new($log, $false, [Text.UTF8Encoding]::new($false))
    try {
        $writer.AutoFlush = $true
        $writer.WriteLine("Mode: $Mode")
        $writer.WriteLine("cargo $cargoArgs")
        # Windows PowerShell wraps native stderr in ErrorRecords. Cargo
        # writes normal build progress there too, so use its exit code.
        & {
            $ErrorActionPreference = 'Continue'
            & $cargo @cargoArgs 2>&1
        } | ForEach-Object {
            $line = $_.ToString()
            $writer.WriteLine($line)
            Write-Output $line
        }
        $code = $LASTEXITCODE
        $writer.WriteLine("Exit code: $code")
    } finally {
        $writer.Dispose()
    }
} finally {
    $env:RUST_LOG = $oldFilter
    Pop-Location
    Write-Host "Log: $log"
}
exit $code
