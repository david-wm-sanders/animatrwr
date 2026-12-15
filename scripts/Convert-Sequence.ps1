<#
.SYNOPSIS
Converts a Photographrwr PNG sequence to animated WebP, GIF or H.264 MP4.
.DESCRIPTION
Requires ffmpeg and ffprobe on PATH. Frames start at 0001.png.
Omit -Background for transparent WebP. GIF and MP4 use solid backgrounds.
GIF delays are rounded to hundredths of a second. MP4 pads odd dimensions
on the right or bottom to keep the original scale.
.PARAMETER InputDir
Directory containing the numbered frames.
.PARAMETER Output
Destination ending in .webp, .gif or .mp4.
.PARAMETER Fps
Playback frames per second. Defaults to 30. Match the render rate.
.PARAMETER Background
FFmpeg colour name or quoted '#RRGGBB'. Defaults to transparent for WebP
and '#1a1a1e' for GIF and MP4.
.PARAMETER Loop
Total plays for GIF and WebP. Zero means forever.
.PARAMETER Overwrite
Allow an existing destination to be replaced after successful encoding.
.EXAMPLE
.\scripts\Convert-Sequence.ps1 -InputDir ./renders/panda -Output ./renders/panda.webp -Fps 30
.EXAMPLE
.\scripts\Convert-Sequence.ps1 -InputDir ./renders/panda -Output ./renders/solid.webp -Background '#1a1a1e'
.EXAMPLE
.\scripts\Convert-Sequence.ps1 -InputDir ./renders/panda -Output ./renders/panda.gif -Background '#263238'
.EXAMPLE
.\scripts\Convert-Sequence.ps1 -InputDir ./renders/panda -Output ./renders/panda.mp4 -Background white
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $InputDir,
    [Parameter(Mandatory)][string] $Output,
    [double] $Fps = 30,
    [ValidateNotNullOrEmpty()][string] $Background,
    [ValidateRange(0, 65535)][int] $Loop = 0,
    [switch] $Overwrite
)

function Get-SequenceTool([string] $Name) {
    $tool = Get-Command $Name -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if (!$tool) { throw "Install FFmpeg and ensure $Name is on PATH." }
    return $tool.Source
}

function Get-SequenceFrames([string] $Directory) {
    $frames = @{}
    foreach ($file in Get-ChildItem -LiteralPath $Directory -File -Force) {
        if ($file.Name -notmatch '^[0-9]+\.png$') { continue }
        $index = 0
        if (![int]::TryParse($file.BaseName, [ref] $index) -or $index -lt 1) {
            throw "Invalid frame '$($file.Name)'. Number frames from 0001.png."
        }
        if ($frames.ContainsKey($index)) {
            throw "Duplicate frame number in '$($frames[$index])' and '$($file.Name)'."
        }
        $frames[$index] = $file.Name
    }
    if (!$frames.Count) { throw "No numbered PNGs found in '$Directory'. Expected 0001.png." }
    for ($i = 1; $i -le $frames.Count; $i++) {
        $expected = '{0:D4}.png' -f $i
        if (!$frames.ContainsKey($i)) { throw "Missing frame '$expected'." }
        if ($frames[$i] -cne $expected) {
            throw "Rename '$($frames[$i])' to '$expected' for FFmpeg sequence input."
        }
    }
    return $frames.Count
}

function Get-SequenceSize([string] $Probe, [string[]] $InputArgs, [int] $Count) {
    # Decode the entire sequence in one process. FFprobe can skip damaged
    # frames while still returning success, so also check the decoded count.
    $sizes = @(& $Probe -v error @InputArgs -show_entries frame=width,height -of csv=p=0)
    if ($LASTEXITCODE -ne 0 -or $sizes.Count -ne $Count) {
        throw "FFprobe could not decode all $Count PNGs (read $($sizes.Count)). Check for corrupt frames."
    }
    for ($i = 0; $i -lt $Count; $i++) {
        if ($sizes[$i] -notmatch '^[1-9][0-9]*,[1-9][0-9]*$' -or $sizes[$i] -ne $sizes[0]) {
            throw ('Unexpected dimensions in {0:D4}.png ({1}, expected {2}).' -f ($i + 1), $sizes[$i], $sizes[0])
        }
    }
    return $sizes[0].Replace(',', 'x')
}

function Invoke-SequenceExport {
    param([string] $EncoderPath, [string[]] $EncoderArgs, [string] $Destination, [switch] $Replace)

    $directory = [IO.Path]::GetDirectoryName($Destination)
    $extension = [IO.Path]::GetExtension($Destination)
    $temporary = [IO.Path]::Combine($directory, [guid]::NewGuid().ToString('N') + $extension)
    [void] [IO.Directory]::CreateDirectory($directory)
    try {
        & $EncoderPath -nostdin -n @EncoderArgs $temporary
        if ($LASTEXITCODE -ne 0) { throw "FFmpeg failed with exit code $LASTEXITCODE." }

        # Check the container header even on builds unable to decode animated WebP.
        $header = [byte[]]::new(12)
        $stream = [IO.File]::OpenRead($temporary)
        try { $length = $stream.Read($header, 0, $header.Length) }
        finally { $stream.Dispose() }
        $signature = [Text.Encoding]::ASCII.GetString($header)
        $pattern = @{ '.webp' = '^RIFF.{4}WEBP'; '.gif' = '^GIF8[79]a'; '.mp4' = '^.{4}ftyp' }
        if ($length -lt 12 -or $signature -cnotmatch ('(?s)' + $pattern[$extension])) {
            throw "Invalid $extension output from FFmpeg."
        }
        if ($Replace -and [IO.File]::Exists($Destination)) {
            # Windows PowerShell converts $null to an invalid empty backup path.
            [IO.File]::Replace($temporary, $Destination, [NullString]::Value)
        } else {
            # Move fails safely if another process created the file during encoding.
            [IO.File]::Move($temporary, $Destination)
        }
    } finally {
        [IO.File]::Delete($temporary)
    }
}

$ErrorActionPreference = 'Stop'
$extension = [IO.Path]::GetExtension($Output).ToLowerInvariant()
$encoder = @{ '.webp' = 'libwebp_anim'; '.gif' = 'gif'; '.mp4' = 'libx264' }[$extension]
if (!$encoder) { throw 'Choose an output ending in .webp, .gif or .mp4.' }
if ($extension -eq '.mp4' -and $PSBoundParameters.ContainsKey('Loop')) {
    throw '-Loop applies only to GIF and WebP.'
}
if ($Fps -le 0 -or [double]::IsNaN($Fps) -or [double]::IsInfinity($Fps)) {
    throw '-Fps must be a positive finite number.'
}

$destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output)
if ([IO.Directory]::Exists($destination)) { throw "Output is a directory: $destination" }
if (!$Overwrite -and [IO.File]::Exists($destination)) {
    throw "Output already exists. Use -Overwrite to replace '$destination'."
}
$directory = Get-Item -LiteralPath $InputDir
if (!$directory.PSIsContainer) { throw "Expected an input directory: $InputDir" }
$count = Get-SequenceFrames $directory.FullName

$ffmpeg = Get-SequenceTool ffmpeg
$ffprobe = Get-SequenceTool ffprobe
$encoders = & $ffmpeg -hide_banner -encoders
if ($LASTEXITCODE -ne 0 -or !($encoders -match "^\s*V\S+\s+$encoder\s")) {
    throw "Install a full FFmpeg build with $encoder from https://ffmpeg.org/download.html and put its bin directory first on PATH."
}
if (!$Background -and $extension -ne '.webp') { $Background = '#1a1a1e' }
if ($Background -and $Background -notmatch '\A#[0-9a-f]{6}\z') {
    if ($Background -notmatch '\A[a-z]+\z') { throw "Expected an FFmpeg colour name or '#RRGGBB'." }
    $colours = & $ffmpeg -hide_banner -colors
    if ($LASTEXITCODE -ne 0 -or !($colours -match "^$Background\s")) {
        throw "Unknown FFmpeg colour '$Background'."
    }
}

$rate = $Fps.ToString('R', [Globalization.CultureInfo]::InvariantCulture)
$pattern = [IO.Path]::Combine($directory.FullName.Replace('%', '%%'), '%04d.png')
$inputArgs = @('-framerate', $rate, '-start_number', '1', '-i', $pattern)
$size = Get-SequenceSize $ffprobe $inputArgs $count
Write-Host ("{0} frames | {1} | {2} FPS | {3:F3} seconds" -f $count, $size, $rate, ($count / $Fps))
Write-Host "Destination: $destination"
$encodeArgs = @('-hide_banner', '-loglevel', 'error', '-xerror') + $inputArgs
if ($Background) {
    # Keep the colour source in RGB so subsampling cannot round odd sizes down.
    $graph = "color=c=${Background}:s=${size}:r=$rate,format=rgb24[bg];" +
             '[bg][0:v]overlay=alpha=straight:format=rgb:shortest=1[composite]'
}

switch ($extension) {
    '.webp' {
        if ($Background) { $encodeArgs += @('-filter_complex', $graph, '-map', '[composite]') }
        # The WebP muxer needs a seekable file to set the loop count.
        $encodeArgs += @('-c:v', 'libwebp_anim', '-pix_fmt', 'bgra', '-lossless', '1', '-loop', $Loop)
    }
    '.gif' {
        $delay = 100 / $Fps
        if ($delay -lt 1 -or $delay -gt 65535) {
            throw 'GIF frame delays must be between 0.01 and 655.35 seconds. Adjust -Fps.'
        }
        if ($delay -ne [math]::Round($delay)) {
            Write-Warning "GIF cannot represent $rate FPS exactly. Frame delays will vary in 0.01 second steps."
        }
        # Match FFmpeg's rounded timestamps at the end, including the final frame.
        $lastDelay = [math]::Floor($count * $delay + 0.5) - [math]::Floor(($count - 1) * $delay + 0.5)
        $repeats = if ($Loop -eq 1) { -1 } elseif ($Loop -eq 0) { 0 } else { $Loop - 1 }
        # One palette keeps colours stable without introducing patterns on flat surfaces.
        $graph += ';[composite]split[frames][colours];[colours]palettegen=reserve_transparent=0[palette];' +
                  '[frames][palette]paletteuse=dither=none[gif]'
        $encodeArgs += @('-filter_complex', $graph, '-map', '[gif]', '-c:v', 'gif',
                         '-loop', $repeats, '-final_delay', $lastDelay)
    }
    '.mp4' {
        $graph += ";[composite]pad=ceil(iw/2)*2:ceil(ih/2)*2:0:0:color=$Background,format=yuv420p[video]"
        $encodeArgs += @('-filter_complex', $graph, '-map', '[video]', '-an', '-c:v', 'libx264',
                         '-crf', '18', '-preset', 'medium', '-movflags', '+faststart')
    }
}
Invoke-SequenceExport $ffmpeg $encodeArgs $destination -Replace:$Overwrite
Write-Host "Saved animation: $destination"
