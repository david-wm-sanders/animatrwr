# Run with powershell -NoProfile -File scripts/benchmark/Test-Report.ps1.
# Uses synthetic reports only. No installation, GPU, Pester or executables.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/Report.ps1"

function Assert-Rejected([string] $Message, [scriptblock] $Action) {
    try { $null = & $Action } catch {
        if ($_.Exception.Message -notmatch $Message) { throw }
        return
    }
    throw "Expected rejection matching '$Message'."
}

$targetLine = 'LAB BENCH target=image physical=800x600 logical=800x600 scale=1 msaa=4 backend=Vulkan adapter="Test GPU" driver="Test" driver_info="1" locale=en-GB presentation=n/a'
$fixture = @"
LAB BENCH partial_grid=false
LAB BENCH rotation=local-transport transport_range=150,175
LAB BENCH package=game/vanilla animations=game/vanilla origin=Local models=2 clip=running
geometry_cache single hits=0 misses=1 entries=1 payload_bytes=400 scene_points=30 cached_points=30
geometry_cache first_grid hits=1 misses=2 entries=2 payload_bytes=800 scene_points=60 cached_points=60
geometry_cache last_single hits=5 misses=2 entries=2 payload_bytes=800 scene_points=30 cached_points=60
geometry_cache last_grid hits=7 misses=2 entries=2 payload_bytes=800 scene_points=60 cached_points=60
$targetLine
LAB BENCH | 2 models | running | 800x600 | n/a | preset=Quick | warmup=30 | frames=250 | cycles=3 | transition=5 | settle=30 | sticks=false
voxel_bindings mode=custom material_assets=0
scenario,samples,median_ms,p95_ms
first_entry_5_frames,1,9.000,9.000
playing,250,2.000,3.000
paused,250,1.000,1.500
entry_5_frames,3,4.000,5.000
exit_5_frames,3,3.000,4.000
"@
function Read-Fixture([string] $Text, [string] $Log = '', [int] $Code = 0) {
    Read-BenchReport $Text $Log $Code image quick full off
}

$base = Read-Fixture $fixture
$request = 'LAB BENCH graphics=auto submission=auto resolved=vertex-direct'
$actual = 'LAB BENCH active=vertex-direct support=Native playing=250 paused=250 transitions=35 fallback=0 missing=0 calls=1000 members=1000 dispatches=0 reuse=0'
$auto = "$request`n$actual`n$fixture"
$ultra = @"
LAB BENCH graphics=ultra submission=auto resolved=compute-raster
LAB BENCH active=compute-raster support=Native playing=250 paused=250 transitions=35 fallback=0 missing=0 billboards=0 composed=1000 partial=0 hidden=0
$fixture
"@
if (((Get-RenderArguments compute-raster) -join ' ') -cne '--graphics ultra --submission auto') { throw 'Ultra CLI mismatch.' }
$warmup = 'graphics=Ultra active=compute-direct outline=Classic reason=Pending raster=Some(VoxelRasterReport { fallback: Some(ComputeDirect) })'
$raster = Read-BenchReport $ultra "$warmup`nfallback: None" 0 image quick full off '' compute-raster
Assert-Rejected 'fallback' { Read-BenchReport $ultra 'fallback: Some(ComputeDirect)' 0 image quick full off '' compute-raster }
if ($raster.Renderer.Composed -ne 1000) { throw 'Missing Ultra members.' }
Assert-Rejected 'composition' { Read-BenchReport $ultra.Replace('composed=1000','composed=999') '' 0 image quick full off '' compute-raster }
Assert-Rejected 'coverage' { Read-BenchReport $ultra.Replace('billboards=0','billboards=1') '' 0 image quick full off '' compute-raster }
Assert-Rejected 'coverage' { Read-BenchReport $ultra.Replace('active=compute-raster','active=compute-direct') '' 0 image quick full off '' compute-raster }
$vertex = Read-Fixture $auto
$null = Read-Fixture $auto 'Voxel skinning max_centres=0'
$indirect = $auto.Replace('graphics=auto submission=auto','graphics=medium submission=indirect').Replace('vertex-direct','compute-indirect').Replace('calls=1000','calls=500').Replace('dispatches=0 reuse=0','dispatches=250 reuse=250')
$compute = Read-BenchReport $indirect '' 0 image quick full off '' compute-indirect
Assert-BenchMatch $vertex $compute -ComparePath
$compact = "LAB BENCH compacted_members=1000`n$indirect"
$hybrid = Read-BenchReport $compact '' 0 image quick full off '' compact-indirect
if (((Get-RenderArguments compact-indirect) -join ' ') -cne '--graphics high') { throw 'High CLI mismatch.' }
if (((Get-RenderArguments compact-indirect -LegacyCompact) -join ' ') -cne '--graphics medium --submission indirect --compact-voxels') {
    throw 'Legacy compaction CLI mismatch.'
}
foreach ($submission in 'auto','indirect') {
    $high = $compact.Replace('graphics=medium submission=indirect',"graphics=high submission=$submission")
    $promoted = Read-BenchReport $high '' 0 image quick full off '' compact-indirect
    if ($promoted.Renderer.Active -cne 'compact-indirect') { throw 'Lost High compaction label.' }
    Assert-BenchMatch $compute $promoted -ComparePath
    Assert-Rejected 'Expected one' { Read-BenchReport $high.Replace('compacted_members','absent') '' 0 image quick full off '' compact-indirect }
    Assert-Rejected 'compaction coverage' { Read-BenchReport $high.Replace('compacted_members=1000','compacted_members=999') '' 0 image quick full off '' compact-indirect }
    Assert-Rejected 'counters' { Read-BenchReport $high.Replace('reuse=250','reuse=0') '' 0 image quick full off '' compact-indirect }
    Assert-Rejected 'renderer request' { Read-BenchReport $high.Replace("submission=$submission",'submission=direct') '' 0 image quick full off '' compact-indirect }
    Assert-Rejected 'renderer request' { Read-BenchReport $high '' 0 image quick full off '' compute-indirect }
}
Assert-BenchMatch $compute $hybrid -ComparePath
if ($hybrid.Renderer.Active -ne 'compact-indirect') { throw 'Missing compact renderer label.' }
Assert-Rejected 'Renderer mismatch' { Assert-BenchMatch $compute $hybrid }
Assert-Rejected 'Expected one' { Read-BenchReport $indirect '' 0 image quick full off '' compact-indirect }
Assert-Rejected 'compaction coverage' { Read-BenchReport $compact.Replace('compacted_members=1000','compacted_members=999') '' 0 image quick full off '' compact-indirect }
Assert-Rejected 'Unexpected voxel compaction' { Read-BenchReport $compact '' 0 image quick full off '' compute-indirect }
$gpu = $indirect.Replace('submission=indirect','submission=gpu-indirect').Replace('compute-indirect','gpu-indirect')
$native = Read-BenchReport $gpu '' 0 image quick full off '' gpu-indirect
Assert-BenchMatch $compute $native -ComparePath
Assert-Rejected 'counters' { Read-BenchReport $gpu.Replace('Native','MayEmulate') '' 0 image quick full off '' gpu-indirect }
Assert-Rejected 'Renderer mismatch' { Assert-BenchMatch $vertex $compute }
Assert-Rejected 'renderer request' { Read-Fixture $indirect }
Assert-Rejected 'Expected one' { Read-BenchReport $fixture '' 0 image quick full off '' compute-direct }
Assert-Rejected 'coverage' { Read-Fixture $auto.Replace('active=vertex-direct','active=compute-direct') }
Assert-Rejected 'coverage' { Read-Fixture $auto.Replace('missing=0','missing=1') }
Assert-Rejected 'coverage' { Read-Fixture $auto.Replace('transitions=35','transitions=34') }
Assert-Rejected 'fallback' { Read-Fixture $auto.Replace('fallback=0','fallback=1') }
Assert-Rejected 'counters' { Read-Fixture $auto.Replace('members=1000','members=999') }
Assert-Rejected 'counters' { Read-Fixture $auto.Replace('reuse=0','reuse=1') }
Assert-Rejected 'counters' { Read-BenchReport $indirect.Replace('Native','DirectOnly') '' 0 image quick full off '' compute-indirect }
Assert-BenchMatch $base (Read-Fixture $fixture)
Assert-Rejected 'code 1' { Read-Fixture $fixture '' 1 }
Assert-Rejected 'fallback' { Read-Fixture $fixture 'Using embedded character.' }
Assert-Rejected 'fallback' { Read-Fixture $fixture 'LAB BENCH fallbacks=9' }
Assert-Rejected 'fallback' { Read-Fixture $fixture 'Voxel skinning scratch exceeds device capacity, retaining vertex skinning' }
Assert-Rejected 'fallback' { Read-Fixture $fixture 'LAB BENCH aborted: keyboard input' }
Assert-Rejected 'Missing compute' { Read-BenchReport $fixture '' 0 image quick full off experimental-compute-skinning }
$limits = 'Voxel skinning storage_buffers=12 max_centres=999 Voxel multi-draw support=DirectOnly'
Assert-Rejected 'Missing indirect' { Read-BenchReport $fixture $limits 0 image quick full off experimental-multi-draw }
$null = Read-BenchReport $fixture $limits 0 image quick full off experimental-compute-skinning
Assert-Rejected 'five timing' { Read-Fixture ($fixture -replace 'exit_5_frames,.*','') }
Assert-Rejected 'Unexpected scenario' { Read-Fixture $fixture.Replace('paused,','playing,') }
Assert-Rejected 'Unexpected scenario' { Read-Fixture $fixture.Replace('paused,250','paused,249') }
Assert-Rejected 'Unexpected scenario' { Read-Fixture $fixture.Replace('2.000','0.000') }
Assert-Rejected 'Unexpected scenario' { Read-Fixture $fixture.Replace('1.500','0.500') }
Assert-Rejected 'Malformed' { Read-Fixture $fixture.Replace('1.500','NaN') }
Assert-Rejected 'Expected one' { Read-Fixture ($fixture + "`n" + $targetLine) }
Assert-Rejected 'Grid point count' { Read-Fixture $fixture.Replace('last_grid hits=7 misses=2 entries=2 payload_bytes=800 scene_points=60','last_grid hits=7 misses=2 entries=2 payload_bytes=800 scene_points=55') }
Assert-Rejected 'Unexpected grid' { Read-Fixture $fixture.Replace('grid=false','grid=true') }
Assert-Rejected 'workload' { Read-Fixture $fixture.Replace('sticks=false','sticks=true') }
Assert-Rejected 'target' { Read-Fixture $fixture.Replace('target=image','target=window') }
Assert-Rejected 'Adapter mismatch' { Assert-BenchMatch $base (Read-Fixture $fixture.Replace('Test GPU','Other GPU')) }
Assert-Rejected 'Display mismatch' { Assert-BenchMatch $base (Read-Fixture $fixture.Replace('en-GB','en-XA')) }
Assert-Rejected 'Package mismatch' { Assert-BenchMatch $base (Read-Fixture $fixture.Replace('game/vanilla','game/winter')) }
Assert-Rejected 'Scene point mismatch' { Assert-BenchMatch $base (Read-Fixture $fixture.Replace('scene_points=60','scene_points=61')) }

$legacy = $fixture.Replace($targetLine,'').Replace('n/a','AutoNoVsync')
$adapter = 'AdapterInfo { name: "Test GPU", vendor: 0, driver: "Test", driver_info: "1", backend: Vulkan }'
$old = Read-BenchReport $legacy $adapter 0 window quick full off
Assert-BenchMatch $old (Read-BenchReport $legacy $adapter 0 window quick full off)
Assert-Rejected 'AdapterInfo' { Read-BenchReport $legacy '' 0 window quick full off }
Assert-Rejected 'Target mismatch' { Assert-BenchMatch $base $old }

$noise = Read-Fixture $fixture.Replace('2.000','2.100')
$changed = Read-Fixture $fixture.Replace('2.000','2.500')
$rows = foreach ($i in 1..3) {
    Get-BenchPair $base $noise AA $i AB
    Get-BenchPair $base $changed AB $i BA
}
$summary = @(Get-BenchSummary $rows image full)
$playing = $summary.Where({ $_.Series -eq 'AB' -and $_.Scenario -eq 'playing' -and $_.Metric -eq 'median_ms' })[0]
if ($summary.Count -ne 20 -or $playing.NoiseMs -ne 0.1 -or $playing.DeltaMs -ne 0.5 -or
    $playing.DeltaPct -ne 25 -or $playing.Slower -ne 3 -or $playing.Assessment -ne 'Slower signal' -or
    $summary.Where({ $_.Assessment -eq 'Exploratory' }).Count -ne 8 -or
    $summary.Where({ $_.Assessment -eq 'Inconclusive' }).Count -ne 1) { throw 'Unexpected paired summary.' }
$partial = @(Get-BenchSummary $rows image partial)
if ($partial.Where({ $_.Assessment -eq 'Exploratory' }).Count -ne 10) { throw 'Partial results require confirmation.' }
if ((Get-BenchMedian @(9,1,2,5)) -ne 3.5) { throw 'Even median.' }
Write-Host 'LAB BENCH report checks passed.'
