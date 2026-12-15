# Photographrwr — Convert PNG sequences to animated WebP, GIF and MP4

**Status** — Complete · Archived after Stage 6

Turn a [Photographrwr sequence](plan_00004_photographrwr.md#animation-sequence) into a shareable animation with one PowerShell command. Keep the original PNGs untouched. The converter runs independently of Rust, Bevy and the game installation.

**Feasibility confirmed** — The installed FFmpeg 8.1.1 build encoded three frames from `renders/panda` in memory using `libwebp_anim`, BGRA and lossless compression. The WebP contained an animation header, three frame chunks and the alpha flag. Checkpoint A will verify the decoded edges and playback.

## Choose a format

| Output | Best suited to | Background when omitted | Encoding |
| --- | --- | --- | --- |
| **Animated WebP** | Transparent characters over changing backgrounds | Preserve source alpha | Lossless, full colour |
| GIF | Sharing where GIF is required | Solid `#1a1a1e` | Shared palette, up to 256 colours |
| MP4 | Conventional video playback | Solid `#1a1a1e` | H.264, CRF 18 |

WebP preserves partially transparent outline pixels. GIF offers binary transparency, which would force a cutoff through those edges. Composite GIF and H.264 exports over a solid colour before encoding. Allow the same treatment for WebP when the user supplies a colour.

## Proposed usage

Run from the repository root. Each example uses the same 30 FPS panda sequence.

```powershell
# Keep transparent edges for display on any background
.\scripts\Convert-Sequence.ps1 -InputDir ./renders/panda -Output ./renders/panda.webp -Fps 30

# Bake a dark blue background into a looping GIF
.\scripts\Convert-Sequence.ps1 -InputDir ./renders/panda -Output ./renders/panda.gif -Background '#263238'

# Export a video on white
.\scripts\Convert-Sequence.ps1 -InputDir ./renders/panda -Output ./renders/panda.mp4 -Background white
```

| Argument | Default | Behaviour |
| --- | --- | --- |
| `-InputDir` | Required | Folder containing `0001.png`, `0002.png` and so on |
| `-Output` | Required | Choose the encoder by extension, ignoring case |
| `-Fps` | `30` | Positive finite playback rate, including fractional rates |
| `-Background` | Format dependent | Opaque FFmpeg colour name or quoted `'#RRGGBB'` |
| `-Loop` | `0` | WebP and GIF only. Zero loops forever. Positive values specify total plays |
| `-Overwrite` | Off | Permit replacement after successful encoding |

Match `-Fps` to the rate used for `--sequence --fps`. PNG filenames contain no timing information. For authored keyframes, the converter gives every image the same duration, so the result may differ from in-game playback.

## Conversion flow

```mermaid
flowchart TD
    A[Validate options and numbered PNGs] --> B{WebP with no background?}
    B -->|Yes| C[Keep straight alpha]
    B -->|No| D[Composite over solid RGB colour]
    C --> E[Lossless animated WebP]
    D --> F{Output extension}
    F -->|.webp| E
    F -->|.gif| G[Build shared palette and apply dithering]
    F -->|.mp4| H[Pad to even dimensions and encode H.264]
    E --> I[Check temporary output]
    G --> I
    H --> I
    I -->|Success| J[Publish destination]
    I -->|Failure| K[Clean up and report error]
```

## Implementation stages

### Stage 1 — Validate the sequence and protect existing exports

- [x] Create `scripts/Convert-Sequence.ps1` for Windows PowerShell 5.1 and PowerShell 7. Include comment-based help and the examples above.
- [x] Locate FFmpeg and FFprobe on PATH. Check encoder availability for the selected format and identify missing dependencies in errors.
- [x] Resolve literal paths and pass native arguments as arrays. Validate colour tokens before constructing filters. Reject unsupported extensions, invalid rates and explicit MP4 loop settings.
- [x] Check contiguous numeric indices from one, with at least four digits and no duplicate indices. Ignore unrelated files. Report the first missing or malformed numbered frame.
- [x] Probe the sequence dimensions with FFprobe. Reject inconsistent sizes or unreadable frames. Pass `-framerate` and `-start_number 1` before the `%04d.png` input.
- [x] Print frame count, dimensions, rate, expected duration and destination. Create missing output directories and encode to a unique sibling file retaining the destination extension.
- [x] Check native exit codes and output validity before publishing. Honour overwrite protection at publication, remove temporary files on failure and return a non-zero exit code.

**Stage 1 results** — Windows PowerShell 5.1 and FFmpeg 8.1.1 validated all 17 panda frames at 1024×1024 for each destination format. Disposable fixtures covered fractional FPS, paths with spaces and brackets, invalid options, missing and duplicate numbers, damaged PNGs and mismatched dimensions. A synthetic GIF verified temporary output cleanup, overwrite protection and replacement after success. PowerShell 7 remains untested. The script currently stops after validation. Stage 2 will connect the export helper to WebP.

### Stage 2 — Export transparent animated WebP first

- [x] Deliver the first working conversion using `-c:v libwebp_anim -pix_fmt bgra -lossless 1`. Bypass compositing for transparent WebP.
- [x] Pass the WebP muxer loop count explicitly. Accept zero through 65,535 total plays. Verify one play and infinite playback.
- [x] Check animation timing in milliseconds, including the final frame delay. Allow encoders to merge identical consecutive frames when the displayed duration is preserved.
- [x] Explain how to obtain a build with `libwebp_anim` if missing. Never silently discard alpha or substitute another format.

**Stage 2 results** — The 30 FPS panda export measured 85,322 bytes. All 17 decoded frames matched the PNGs pixel for pixel in Edge, including 40,493 partially transparent pixels across the sequence. The same comparison passed over white, black, magenta and checkerboard backgrounds. Frame delays were 33 or 34 ms, ending on 33 ms for 566 ms total (566.67 ms nominal). A five-frame 10 FPS test with three identical final frames produced delays of 100, 100 and 300 ms.

FFmpeg 8.1.1 wrote the requested loop counts of 0, 1, 3 and 65,535 to seekable files. Piped output ignored finite loop counts. Inspect the WebP animation chunks and use a browser for decoding because the installed FFprobe could not decode this animated WebP.

**Checkpoint A · Transparency** — Export `renders/panda/panda.webp` at 30 FPS. Compare against the PNGs over white, black, a saturated colour and a checkerboard. Inspect moving outlines for halos, trails and flicker. Pause for user review before Stage 3.

### Stage 3 — Share solid background compositing

- [x] Build an FFmpeg `-filter_complex` graph using a `color` source matching the image dimensions and input rate. Use RGB processing to preserve odd dimensions.
- [x] Overlay the PNGs with straight alpha, RGB output and `shortest=1`. End with the last PNG and preserve the original frame cadence.
- [x] Route WebP with an explicit background through this graph. Use the same graph for GIF and MP4 with the requested colour or the default.
- [x] Test named and hexadecimal colours, partially covered edges and fully transparent corners.

**Stage 3 results** — All 17 panda frames at 30 FPS were opaque after compositing and retained the original 566 ms duration. Edge comparisons against the PNGs matched exactly on white. On `#1a1a1e`, differences were confined to partially covered pixels and measured at most one level per RGB channel. See `renders/panda/panda-dark.webp`. Transparent output remained byte-identical. A 511×513 test retained all four frames at 29.97 FPS. Both GIF and MP4 default graphs ran through FFmpeg's null output. Their encoders follow in Stages 4 and 5.

### Stage 4 — Export animated GIF

- [x] Split the composited stream into palette generation and application branches. Use `palettegen=reserve_transparent=0` and `paletteuse` with Bayer dithering as the starting point.
- [x] Compare Bayer with no dithering on the panda. Prefer stable flat colours and clean moving outlines.
- [x] Translate total plays to GIF repeat counts. Use `-1` for one play, `0` for infinite and one fewer repeat for other positive counts.
- [x] Verify timing at 25 and 30 FPS. Account for GIF's centisecond delays and warn if the requested cadence cannot be represented.

**Stage 4 results** — Chose no dithering for the flat voxel colours. Across the 17 panda frames, undithered RGB PSNR was 81.1 dB against the composited source versus 34.9 dB for Bayer. File size dropped from 589,299 to 356,336 bytes. The GIF loop metadata matched 0, 1 and 3 plays. At 25 FPS all delays were 40 ms. At 30 FPS delays alternated between 30 and 40 ms for 570 ms total. See `renders/panda/panda.gif`.

### Stage 5 — Export MP4

- [x] Use `libx264`, CRF 18, the medium preset, `yuv420p`, `+faststart` and no audio.
- [x] Pad odd dimensions on the right or bottom with the selected background colour before chroma subsampling. Preserve the original image scale.
- [x] Verify a single pass through the sequence at the requested rate in a browser and a desktop video player.

**Stage 5 results** — `renders/panda/panda.mp4` measured 106,325 bytes. Edge played all 17 frames through the end (1024×1024, 30 FPS, 0.566667 seconds). FFplay completed with the SDL dummy video driver. FFprobe confirmed H.264, yuv420p and no audio. The MP4 metadata preceded the media data. A 511×513 input produced 512×514 at 29.97 FPS. Transparent WebP remained byte-identical.

### Stage 6 — Verify and document

| Check | Expected result |
| --- | --- |
| Panda at 30 FPS in all formats | Matching motion, order and duration within format timing precision |
| WebP with and without a colour | Smooth alpha by default, opaque when requested |
| GIF and WebP loop counts 0, 1 and 3 | Infinite, once and three total plays respectively |
| Odd-sized frames | Only MP4 adds padding, at most one pixel per axis |
| Paths with spaces, mixed-case extensions | Correct input and destination under both PowerShell versions |
| Missing, corrupt or mismatched frames | Actionable error identifying the problem |
| Existing output and failed overwrite | Original output preserved, temporary file removed |

- [x] Record FFmpeg and PowerShell versions, commands, output paths, sizes and timing evidence. Use FFprobe where supported and inspect WebP animation chunks and browser playback if decoding support is limited.
- [x] Document the utility alongside the Photographrwr sequence examples in the [README](../../../README.md#export-an-animation-with-photographrwr).
- [x] Present sample outputs for review before committing the implementation.

### Stage 6 results · `1344997`

Windows PowerShell 5.1.26100.10248 and portable PowerShell 7.4.13 produced byte-identical files with FFmpeg and FFprobe 8.1.1. The 17 panda frames measure 1024×1024 at 30 FPS. One pass should last 566.67 ms.

| Review file | Bytes | Duration |
| --- | ---: | ---: |
| `renders/panda/panda.webp` | 85,322 | 566 ms |
| `renders/panda/panda-dark.webp` | 111,116 | 566 ms |
| `renders/panda/panda.gif` | 356,336 | 570 ms |
| `renders/panda/panda.mp4` | 106,325 | 566.67 ms |

Reproduce the comparison in each shell from the repository root.

```powershell
$dir = "target/sequence-review/PS $($PSVersionTable.PSVersion.Major)"
foreach ($ext in 'WeBp', 'GiF', 'Mp4') {
    .\scripts\Convert-Sequence.ps1 renders/panda "$dir/panda.$ext" -Overwrite
    if ($ext -ne 'Mp4') {
        foreach ($n in 1, 3) {
            .\scripts\Convert-Sequence.ps1 renders/panda "$dir/loop$n.$ext" -Loop $n -Overwrite
        }
    }
}
.\scripts\Convert-Sequence.ps1 renders/panda "$dir/dark.WeBp" -Background '#1a1a1e' -Overwrite
```

- FFprobe confirmed GIF and MP4 counts and durations. Comparing decoded 32×32 grayscale thumbnails with the solid-background source matched all 17 frames in order. Both WebP files matched the previously browser-tested exports byte for byte. WebP chunks and GIF metadata confirmed infinite, one-play and three-play settings.
- Mixed-case extensions and spaces in both paths worked. Four 511×513 frames stayed 511×513 in WebP and GIF. MP4 alone grew to 512×514.
- Missing, corrupt and mismatched PNGs and unapproved overwrites were rejected. Injecting an invalid encoded file preserved the destination hash and removed the temporary file in both shells.
- One PowerShell 7 overwrite of a test GIF failed when Windows could not replace the destination. Four subsequent attempts succeeded without changes. Cause unconfirmed.

## Review log

| Checkpoint | Revision | Evidence and decision |
| --- | --- | --- |
| A · Transparent WebP | Stage 2 | `renders/panda/panda.webp` at 30 FPS passed automated comparisons and user visual review. |
| B · GIF, MP4 and final comparison | `1344997` | Automated checks complete. Four panda exports presented for review and the user requested archival. |

## Future possibilities

Consider transparent GIF with an explicit alpha cutoff, lossy WebP quality controls, resizing, ping-pong playback, repeated MP4 sequences and batch conversion after reviewing the first exports.
