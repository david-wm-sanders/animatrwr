# Shared by Compare-LabBench.ps1 and its offline fixture checks.
function Get-BenchLine([string[]] $Lines, [string] $Prefix) {
    $found = @($Lines.Where({ $_.StartsWith($Prefix, [StringComparison]::Ordinal) }))
    if ($found.Count -ne 1) { throw "Expected one '$Prefix' line, found $($found.Count)." }
    return $found[0]
}

function Get-RenderArguments([string] $Path, [switch] $LegacyCompact) {
    if ($Path -eq 'compute-raster') { return '--graphics','ultra','--submission','auto' }
    if ($Path -eq 'compact-indirect') {
        if ($LegacyCompact) {
            return '--graphics','medium','--submission','indirect','--compact-voxels'
        }
        return '--graphics','high'
    }
    $graphics = if ($Path -eq 'vertex-direct') { 'low' } else { 'medium' }
    $submission = switch ($Path) {
        'gpu-indirect' { 'gpu-indirect' }
        'compute-indirect' { 'indirect' }
        default { 'direct' }
    }
    return '--graphics',$graphics,'--submission',$submission
}

function Read-RenderReport($Lines, $Path, $Frames, $Cycles, $Models, $Grid) {
    if (!$Path -and !($Lines -cmatch '^LAB BENCH (graphics|active)=')) { return } # Legacy
    $request = Get-BenchLine $Lines 'LAB BENCH graphics='
    $actual = Get-BenchLine $Lines 'LAB BENCH active='
    $compact = $Path -eq 'compact-indirect'
    if ($compact) {
        # Both CLI spellings must also prove complete compaction below.
        $resolved = 'compute-indirect'
        if ($request -cnotmatch '^LAB BENCH graphics=(high submission=(auto|indirect)|medium submission=indirect) resolved=compute-indirect$') {
            throw "Unexpected renderer request. $request"
        }
    } else {
        $graphics, $submission, $resolved = 'auto','auto','vertex-direct'
        if ($Path) {
            $flags = Get-RenderArguments $Path
            $graphics, $submission, $resolved = $flags[1],$flags[3],$Path.ToLowerInvariant()
        }
        if ($request -cne "LAB BENCH graphics=$graphics submission=$submission resolved=$resolved") {
            throw "Unexpected renderer request. $request"
        }
    }
    $transitions = 5 * (1 + 2 * $Cycles)
    $prefix = "^LAB BENCH active=$resolved support=(DirectOnly|Native|MayEmulate) playing=$Frames paused=$Frames transitions=$transitions fallback=0 missing=0 "
    if ($resolved -eq 'compute-raster') {
        if ($actual -cnotmatch ($prefix + 'billboards=0 composed=(\d+) partial=0 hidden=0$')) {
            throw "Invalid Ultra coverage. $actual"
        }
        $support, $members = $Matches[1], [long]$Matches[2]
        $maximum = $Models * 2 * $Frames
        if ($members -lt (2 * $Frames) -or $members -gt $maximum -or
            ($Grid -eq 'full' -and $members -ne $maximum) -or
            ($Lines -cmatch '^LAB BENCH compacted_members=')) {
            throw "Inconsistent Ultra composition. $actual"
        }
        return [ordered]@{ Request=$request; Active=$resolved; Support=$support
            Members=$members; Billboards=0; Composed=$members }
    }
    if ($actual -cnotmatch ($prefix + 'calls=(\d+) members=(\d+) dispatches=(\d+) reuse=(\d+)$')) {
        throw "Invalid renderer coverage. $actual"
    }
    $support = $Matches[1]
    $calls, $members, $dispatches, $reuse = [long]$Matches[2],[long]$Matches[3],[long]$Matches[4],[long]$Matches[5]
    $total = 2 * $Frames
    if ($calls -lt $total -or $calls -gt $members -or
        ($Grid -eq 'full' -and $members -ne $Models * $total) -or
        ($resolved -like '*-direct' -and $calls -ne $members) -or
        ($resolved -eq 'gpu-indirect' -and $support -ne 'Native') -or
        ($resolved -eq 'compute-indirect' -and $support -eq 'DirectOnly') -or
        ($resolved -eq 'vertex-direct' -and $dispatches + $reuse -ne 0) -or
        ($resolved -ne 'vertex-direct' -and ($dispatches + $reuse -lt $total -or $reuse -gt $total))) {
        throw "Inconsistent renderer counters. $actual"
    }
    if ($compact) {
        $coverage = Get-BenchLine $Lines 'LAB BENCH compacted_members='
        if ($coverage -cne "LAB BENCH compacted_members=$members") { throw 'Incomplete voxel compaction coverage.' }
        $request += " compact_voxels=true"
        $resolved = 'compact-indirect'
    } elseif ($Lines -cmatch '^LAB BENCH compacted_members=') {
        throw 'Unexpected voxel compaction.'
    }
    return [ordered]@{ Request=$request; Active=$resolved; Support=$support; Calls=$calls
        Members=$members; Dispatches=$dispatches; Reuse=$reuse }
}

function Read-BenchReport {
    param([string] $Stdout, [string] $Stderr, [int] $ExitCode, [string] $Target,
          [string] $Preset, [string] $Grid, [string] $Skeleton, [string] $Build, [string] $Path)

    if ($ExitCode -ne 0) { throw "Benchmark exited with code $ExitCode." }
    $log = "$Stdout`n$Stderr" -replace '\x1B\[[0-9;]*m', ''
    $failure = 'LAB BENCH (?:aborted|exited|exceeded)|Using embedded character|panicked at|\bERROR\s+\w+::'
    # The viewer logs camera changes even during shader warmup. The strict
    # LAB BENCH report checks every timed frame and transition separately.
    if ($Path -eq 'compute-raster') {
        $log = $log -replace '(?m)(graphics=Ultra active=\S+ outline=Classic reason=Pending raster=Some\(VoxelRasterReport .+?)fallback: Some\(ComputeDirect\)', '$1warmup'
    }
    $fallback = 'retaining (?:direct draws|vertex skinning)|\bfallbacks?[=: ]+(?!0\b|false\b|None\b)\S+'
    # A vertex-only run can legitimately report zero compute capacity.
    if ($Stdout -cnotmatch '(?m)^LAB BENCH active=vertex-direct ') { $fallback += '|max_centres=0\b' }
    if ($log -match "(?im)^.*(?:$failure|$fallback).*$") {
        throw "Benchmark failure or fallback reported. $($Matches[0])"
    }
    # Both experimental builds report device limits, even for direct-only
    # submission. Never infer an actual dispatch or draw from these limits.
    $support = if ($log -cmatch 'Voxel multi-draw support=(DirectOnly|Native|MayEmulate)\b') { $Matches[1] }
    if ($Build -match 'experimental-(compute-skinning|multi-draw)' -and
        $log -cnotmatch 'Voxel skinning .*max_centres=[1-9]\d*') {
        throw 'Missing compute capabilities for experimental build.'
    }
    if ($Build -match 'experimental-multi-draw' -and $support -notin 'Native','MayEmulate') {
        throw 'Missing indirect support for multi-draw build.'
    }

    $lines = $Stdout.TrimEnd() -split '\r?\n'
    $partial = ($Grid -eq 'partial').ToString().ToLowerInvariant()
    $sticks = ($Skeleton -eq 'overlay').ToString().ToLowerInvariant()
    if ((Get-BenchLine $lines 'LAB BENCH partial_grid=') -cne "LAB BENCH partial_grid=$partial") {
        throw 'Unexpected grid.'
    }
    $rotation = Get-BenchLine $lines 'LAB BENCH rotation='
    if ($rotation -cnotmatch '^LAB BENCH rotation=(?:local-transport transport_range=\d+(?:\.\d+)?,\d+(?:\.\d+)?|shortest-arc|corrected-slerp)$') {
        throw "Invalid rotation report. $rotation"
    }
    $package = Get-BenchLine $lines 'LAB BENCH package='
    if ($package -cnotmatch '^LAB BENCH package=.+ animations=.+ origin=\w+ models=([1-9]\d*) clip=running$') {
        throw "Invalid package report. $package"
    }
    $models = [int]$Matches[1]
    $cache = [ordered]@{}
    $points = [ordered]@{}
    foreach ($phase in 'single','first_grid','last_single','last_grid') {
        $line = Get-BenchLine $lines "geometry_cache $phase "
        if ($line -cnotmatch ' hits=\d+ misses=\d+ .*entries=\d+ payload_bytes=\d+ scene_points=([1-9]\d*) cached_points=\d+\b') {
            throw "Invalid cache report. $line"
        }
        $cache[$phase] = $line
        $points[$phase] = [long]$Matches[1]
    }
    if ($points.first_grid -ne $points.last_grid) { throw 'Grid point count changed.' }
    $bindings = Get-BenchLine $lines 'voxel_bindings '
    if ($bindings -cne 'voxel_bindings mode=custom material_assets=0') { throw "Unexpected bindings. $bindings" }

    $presentation = if ($Target -eq 'image') { 'n/a' } else { 'AutoNoVsync' }
    $display = $null
    if ($lines -cmatch '^LAB BENCH target=') {
        $display = Get-BenchLine $lines 'LAB BENCH target='
        if ($display -cnotmatch '^LAB BENCH target=(image|window) physical=(\d+x\d+) logical=\d+x\d+ scale=[0-9.]+ msaa=\d+ backend=(\w+) adapter=(".+?") driver=(".*?") driver_info=(".*?") locale=\S+ presentation=(\S+)$' -or
            $Matches[1] -cne $Target -or $Matches[7] -cne $presentation) {
            throw "Invalid or unexpected target. $display"
        }
        $size = $Matches[2]
        $adapter = $Matches[3..6] -join ' '
        if ($Target -eq 'image' -and !$display.StartsWith('LAB BENCH target=image physical=800x600 logical=800x600 scale=1 msaa=4 ')) {
            throw 'Uncalibrated image target.'
        }
    } else {
        # Before --headless, the window summary used a fixed size. Require the
        # renderer log for adapter identity and flag the unverified viewport.
        if ($Target -ne 'window') { throw 'Missing image target metadata.' }
        $info = @($log -split '\r?\n' | Where-Object { $_ -cmatch 'AdapterInfo \{' })
        if ($info.Count -ne 1 -or $info[0] -cnotmatch 'AdapterInfo \{ name: (".+?"), .*driver: (".*?"), driver_info: (".*?"), backend: (\w+)') {
            throw 'Legacy window requires one AdapterInfo log.'
        }
        $adapter = $Matches[4,1,2,3] -join ' '
        $size = '800x600'
    }
    $warmup, $frames, $cycles = if ($Preset -eq 'quick') { 30,250,3 } else { 120,500,10 }
    $renderer = Read-RenderReport $lines $Path $frames $cycles $models $Grid
    if ($renderer) { $support = $renderer.Support }
    $header = Get-BenchLine $lines 'LAB BENCH |'
    $expected = "LAB BENCH | $models models | running | $size | $presentation | preset=$Preset | warmup=$warmup | frames=$frames | cycles=$cycles | transition=5 | settle=30 | sticks=$sticks"
    if ($header -ne $expected) { throw "Unexpected benchmark workload. $header" }

    $counts = [ordered]@{first_entry_5_frames=1; playing=$frames; paused=$frames; entry_5_frames=$cycles; exit_5_frames=$cycles}
    $csv = Get-BenchLine $lines 'scenario,'
    if ($csv -cne 'scenario,samples,median_ms,p95_ms') { throw 'Invalid timing header.' }
    $rows = @($lines | Select-Object -Skip ([array]::IndexOf($lines, $csv) + 1))
    if ($rows.Count -ne $counts.Count) { throw 'Expected five timing rows.' }
    $metrics = [ordered]@{}
    foreach ($row in $rows) {
        if ($row -cnotmatch '^([a-z0-9_]+),(\d+),(\d+\.\d+),(\d+\.\d+)$') { throw "Malformed timing. $row" }
        $name = $Matches[1]
        $samples = [int]$Matches[2]
        $median = [double]$Matches[3]
        $p95 = [double]$Matches[4]
        if (!$counts.Contains($name) -or $metrics.Contains($name) -or $counts[$name] -ne $samples -or
            $median -le 0 -or $p95 -lt $median -or [double]::IsInfinity($p95) -or ($samples -eq 1 -and $median -ne $p95)) {
            throw "Unexpected scenario, sample count or timing. $row"
        }
        $metrics[$name] = [ordered]@{samples=$samples; median_ms=$median; p95_ms=$p95}
    }
    return [ordered]@{
        Target=$Target; Adapter=$adapter; Display=$display; Package=$package; Rotation=$rotation
        Grid=$Grid; Skeleton=$Skeleton; Preset=$Preset; Cache=$cache; Points=$points; Bindings=$bindings
        MultiDrawSupport=$support; Renderer=$renderer; Metrics=$metrics
    }
}

function Assert-BenchMatch($Reference, $Run, [switch] $CompareOverlay, [switch] $ComparePath, [switch] $CompareBuild) {
    if ($Reference.Renderer -and $Run.Renderer) {
        if (!$ComparePath -and $Reference.Renderer.Request -cne $Run.Renderer.Request) { throw 'Renderer mismatch.' }
        if ($Reference.Renderer.Support -ne $Run.Renderer.Support) { throw 'Renderer support mismatch.' }
    } elseif (!$CompareBuild -and [bool]$Reference.Renderer -ne [bool]$Run.Renderer) {
        throw 'Missing renderer metadata.'
    }
    $fields = 'Target','Adapter','Package','Rotation','Grid','Preset','Bindings'
    if (!$CompareOverlay) { $fields += 'Skeleton' }
    foreach ($field in $fields) {
        if ($Reference[$field] -cne $Run[$field]) { throw "$field mismatch. Expected '$($Reference[$field])', got '$($Run[$field])'." }
    }
    if ($Reference.Display -and $Run.Display -and $Reference.Display -cne $Run.Display) {
        throw "Display mismatch. $($Run.Display)"
    }
    foreach ($phase in $Reference.Points.Keys) {
        if ($Reference.Points[$phase] -ne $Run.Points[$phase]) { throw "Scene point mismatch at $phase." }
    }
}

function Read-BenchAttempt($Directory, $Job, $Code, $Reference) {
    $stdout = [IO.File]::ReadAllText((Join-Path $Directory 'stdout.log'))
    $stderr = [IO.File]::ReadAllText((Join-Path $Directory 'stderr.log'))
    $run = Read-BenchReport $stdout $stderr $Code $Job.Target $Job.Preset $Job.Grid $Job.Skeleton $Job.Binary.Build $Job.RenderPath
    if ($Reference) {
        Assert-BenchMatch $Reference $run -CompareOverlay:$Job.CompareOverlay -ComparePath:$Job.ComparePath -CompareBuild:$Job.CompareBuild
    }
    return $run
}

function Get-BenchPair($A, $B, [string] $Series, [int] $Pair, [string] $Order) {
    foreach ($name in $A.Metrics.Keys) {
        foreach ($metric in 'median_ms','p95_ms') {
            $left = $A.Metrics[$name][$metric]
            $right = $B.Metrics[$name][$metric]
            $delta = [math]::Round($right - $left, 6)
            [pscustomobject]@{
                Series=$Series; Pair=$Pair; Order=$Order; Scenario=$name; Metric=$metric
                Samples=$A.Metrics[$name].samples; Ams=$left; Bms=$right
                DeltaMs=$delta; DeltaPct=[math]::Round(100 * $delta / $left, 4)
            }
        }
    }
}

function Get-BenchMedian([double[]] $Values) {
    [array]::Sort($Values)
    $middle = $Values.Length -shr 1
    if ($Values.Length % 2) { return $Values[$middle] }
    return ($Values[$middle - 1] + $Values[$middle]) / 2
}

function Get-BenchSummary($Results, [string] $Target, [string] $Grid) {
    foreach ($group in $Results | Group-Object Scenario,Metric) {
        $control = $group.Group.Where({ $_.Series -eq 'AA' })
        $noise = ($control | ForEach-Object { [math]::Abs($_.DeltaMs) } | Measure-Object -Maximum).Maximum
        foreach ($series in 'AA','AB') {
            $rows = @($group.Group.Where({ $_.Series -eq $series }))
            if (!$rows.Count) { continue }
            $name = $rows[0].Scenario
            $metric = $rows[0].Metric
            $delta = Get-BenchMedian $rows.DeltaMs
            $faster = $rows.Where({ $_.DeltaMs -lt 0 }).Count
            $slower = $rows.Where({ $_.DeltaMs -gt 0 }).Count
            $exploratory = $Target -eq 'image' -and ($Grid -ne 'full' -or
                $name -notin 'playing','paused' -or $metric -ne 'median_ms')
            $assessment = if ($series -eq 'AA') { 'Control' }
                elseif ($exploratory) { 'Exploratory' }
                elseif ($rows.Count -lt 3 -or [math]::Abs($delta) -le $noise) { 'Inconclusive' }
                elseif ($slower -eq $rows.Count) { 'Slower signal' }
                elseif ($faster -eq $rows.Count) { 'Faster signal' }
                else { 'Mixed' }
            $range = $rows | Measure-Object DeltaMs -Minimum -Maximum
            $pct = $rows | Measure-Object DeltaPct -Minimum -Maximum
            [pscustomobject]@{
                Series=$series; Scenario=$name; Metric=$metric; Pairs=$rows.Count
                DeltaMs=[math]::Round($delta,4); DeltaPct=[math]::Round((Get-BenchMedian $rows.DeltaPct),2)
                MinMs=$range.Minimum; MaxMs=$range.Maximum; MinPct=$pct.Minimum; MaxPct=$pct.Maximum
                NoiseMs=$noise; Faster=$faster; Slower=$slower; Tied=$rows.Count-$faster-$slower
                Assessment=$assessment
            }
        }
    }
}
