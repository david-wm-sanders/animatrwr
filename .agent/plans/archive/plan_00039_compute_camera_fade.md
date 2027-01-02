# animatrwr — Near-camera fading across graphics profiles

> **Historical commands.** Use `8a0f4b2` for the original standalone camera fade check. See the [4B inventory](../ref/plan_00042_renderer_inventory.md#stage-4b-retirements).

**Status** — Complete · Signed off and archived 28 December 2026 · Baseline `51d549b`

Make nearby characters and their ink fade together by default in single view and interactive LAB BENCH. Keep each profile's rendering strategy, preserve explicit opt-outs and leave captures and timed runs alone. The [embedded setting](../../../assets/settings.default.toml) now enables fading on all profiles.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| [39A](#39a--retain-the-existing-fade) | Accept the shared curve and native fade scope | Approved |
| [39B](#39b--add-ordered-dithering) | Low, current Auto and GPU-built indirect draws | Renderer verified |
| [39C](#39c--verify-visibility-and-recovery) | Verify each path and fallback | Complete · 11 supervised cases |
| [39D](#39d--enable-the-viewer-default) | Settings, overrides and documentation | Complete |
| [39E](#39e--review-in-the-viewer) | Focused visual and cost review | Approved · High prewarming verified |

## 39A — Retain the existing fade

- [x] Keep the [tested curve](#shared-1530-unit-range) and [Plan 40 controls](plan_00040_viewer_settings.md). Measure distance from the camera to each transformed vertical bind axis. Use one factor per character per view. The defaults hide the whole character at 15 units, reach half strength at 22.5 and restore it at 30. The 65-unit grid normally keeps these bands separate.
- [x] Keep a single private mid-fade actor per Standard view. Retain the full-view implementation and existing fallback for unsupported combinations. The [moving comparisons](#first-moving-comparison--a3e016f-plus-the-probe) found near-plane clipping, with no evidence that deeper voxels lost the fade.

| Effective path | Target behaviour |
| --- | --- |
| Auto | Follow the resolved path. Today [Auto selects Low](../../../src/cli/graphics.rs). Leave profile selection unchanged. |
| Low · vertex direct | Dither Classic body and outline together without compute or a private surface. |
| Medium · direct or CPU-built indirect | Keep the existing independent surface and smooth blend. |
| Medium · experimental GPU-built indirect | Reuse Low's dither in the posed billboard shader. Keep GPU draw submission active. |
| High | Keep hardware Standard with a private surface for one partial character. |
| Ultra · compute build | Keep compute Standard with one private surface within the existing budget. |

## 39B — Add ordered dithering

- [x] Share the [capsule calculation](../../../crates/bevy_voxel_anim/src/proximity.rs) with a [lightweight per-camera path](../../../crates/bevy_animated_pointclouds/src/render/dither.rs). Supply per-view factors to both billboard variants without modifying shared pose or character data. Keep the disabled path cheap and capture cameras unaffected.
- [x] Start with a small Bayer threshold matrix in the [billboard fragment shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl). Compare physical pixel coordinates and the character factor before writing colour or depth. All overlapping voxels and both Classic instances must agree on each hole. Keep the pattern stable across frames. Fully hidden writes nothing and fully opaque keeps the original coverage.
- [x] Test quarter, half and three-quarter coverage over complete matrix periods. Verify opaque neighbours show through holes, with no exposed interior voxels or floating outlines. Consider explicit MSAA sample masks only if the pattern is distracting.

**Why include GPU-built indirect?** It already skins in compute. [Registration](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) only installs private surfaces for ordinary compute direct and indirect. [CPU-built runs](../../../crates/bevy_animated_pointclouds/src/render/indirect.rs) exclude diverted actors. The [GPU draw builder](../../../crates/bevy_animated_pointclouds/src/render/indirect/gpu.rs) and [command shader](../../../crates/bevy_animated_pointclouds/src/voxel_commands.wesl) currently use camera visibility without a separate exclusion for private surfaces. Blending a second copy over an opaque one would leave the character solid. Dithering keeps the existing command list and trades smoothness for a smaller change. This is an implementation choice, not a hardware restriction.

### 39B results · Based on `4bef12d`

The plugin prewarms the dither variants for cameras with `VoxelCameraFade`. While a variant compiles, the ordinary opaque pipeline remains available. When any actor is near, the camera uploads two identical floats per character slot, 8 bytes in total per slot. The body and outline read these at the existing instance indices. Neither the shared character table nor the GPU command format changes. Fully hidden dithered actors still count as submissions, but write no colour or depth. Cameras with no nearby actors use the original shaders and skip the upload.

The [offscreen test](../../../crates/bevy_voxel_anim/src/render/surface/tests/proximity.rs) holds the paused cowboy at 22.5 units in front of a unit-scale panda. Vary the distance range to keep the projection fixed. Compare each resolved pixel with opaque and rear-only controls captured on that same path. For pixels where the controls differ, require one consistent answer for each physical pixel position modulo four. Changing the profile can change opaque colours, so compare each route to its own controls.

**Verification · 28 December 2026.** Built with `cargo test --release --locked -p bevy_voxel_anim --lib --no-run`. Ran `camera_dither_coverage --ignored --nocapture` with the GPU supervisor, cases `dither-low` and `dither-gpu`, at 192 × 192 with 4× MSAA. The peak allowance was 3,072 MiB with 2,048 MiB reserved and no resize. All three final runs recovered with both boundaries recorded under `target/fade-39/4bef12d/final-*`.

| Reported submission | Backend | Covered positions out of 16 | Result |
| --- | --- | --- | --- |
| Vertex direct | Vulkan and DX12 | 0, 4, 8, 12, 16 | All pixels matched the expected control and removing the marker restored the opaque frame. |
| GPU-counted indirect | Vulkan | 0, 4, 8, 12, 16 | Same checks passed with GPU submission active. |

All ten Vulkan image hashes matched their respective pilot runs. DX12 GPU-counted submission remains excluded under [Plan 18](plan_00018_voxel_rendering.md#d2--verify-coverage-and-image-parity). No performance claim or interactive grain assessment yet. The CLI and F10 restrictions remain until 39D.

`cargo test --locked -p bevy_voxel_anim --lib` passed 295 tests with 220 ignored. Workspace formatting, the plugin's compute-rasterisation test build check and strict library Clippy passed. Strict all-target Clippy still reports 41 findings in unchanged test code.

## 39C — Verify visibility and recovery

- [x] Replay a short approach, sideways crossing and retreat on each route. Use a unit-scale rear actor. Check body and ink against rear-only and opaque controls at the endpoints. Use the existing linear blend check for smooth fades and spatial coverage for dithering. Verify the active path, including GPU-counted submission where supported.
- [x] Exercise an all-hidden view, restored visibility, and two cameras with different distances to the same actor. Check stale winners, depth, occluders and duplicate submissions. Retain shared work needed by the second camera.
- [x] Force two simultaneous partial actors, a budget refusal, renderer fallback and recovery. Check that every visible actor appears once. Exercise F8 with proximity on Medium direct and confirm a single application of the distance factor. Keep the [known DX12 GPU-counted issue](plan_00018_voxel_rendering.md#d2--verify-coverage-and-image-parity) separate from verified results.

### 39C results · Based on `2f8c888`

The [recovery fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests/proximity/recovery.rs) replays 15 camera positions against a paused vanilla pink cowboy and a unit-scale panda 65 units behind it. It requests the image on the first update at each position. Compare with rear-only and opaque controls on the same route, then require identical images on returning to the same position. Dithered holes must match the physical 4×4 threshold pattern. Decode smooth-fade RGB into linear light and retain the 0.015 per-channel limit from Stage 1.

**Vulkan pilot.** All six routes passed after correcting an inverted sRGB conversion in the test. The hidden-only image matched an empty view. A second camera still saw the character unchanged, then both views reproduced their original images. Dithered draws still submit and discard pixels. Smooth routes exclude fully hidden actors. Check the expected counts separately.

With both characters in range, hiding either changed the image and restoring it reproduced the pair. High dropped Standard, Ultra reported `Subject`, and both returned to their original single-fade images. With a zero budget, Ultra reported `Budget` and produced the same image as explicitly disabling compute rasterisation. Restoring 2 GiB recovered the native frame. These checks cover whole-view fallback. Exact intersection ordering remains future work.

**Release verification.** Built with `cargo test --release --locked -p bevy_voxel_anim --features compute-rasterisation,bevy/statically-linked-dxc --lib --no-run`. Ran `camera_fade_recovery --ignored --nocapture` through the GPU supervisor at 192 × 192 with 4× MSAA. All 11 cases passed, recorded both boundaries and recovered within the guard limits. The supervisor allowed 3,072 MiB peak, 256 MiB for replacement and 2,048 MiB reserve. Logs and BLAKE3 sweep hashes are under `target/fade-39/2f8c888/final-*`.

| Supervisor cases | Vulkan | DX12 | Largest RGB error in linear light |
| --- | --- | --- | --- |
| `fade-low` | Pass | Pass | Exact dither mask |
| `fade-gpu` | Pass | Excluded per Plan 18 | Exact dither mask |
| `fade-medium`, `fade-indirect` | Pass | Pass | 0.00727 or less |
| `fade-high`, `fade-ultra` | Pass | Pass | 0.00734 or less |

Medium direct and CPU indirect produced the same sweep hash on both APIs. Low, High and Ultra differed across APIs while passing their respective image controls. On Medium direct, 50% F8 opacity combined with a 50% camera fade exactly matched 25% F8 opacity alone. The boots-to-hat sweep had a peak error of 0.00546 or less on both APIs.

The release plugin suite passed 298 tests with 226 ignored. `cargo fmt --all --check` passed. Strict Clippy still reports 41 findings in unrelated tests and none in the proximity fixture. Viewer settings remain unchanged until 39D. Interactive review and timings follow in 39E.

## 39D — Enable the viewer default

- [x] Set `camera.near_camera_fade = true` in [embedded defaults](../../../assets/settings.default.toml). Preserve saved false values and custom distances. Missing or reset settings inherit the new default. Keep `--near-camera-fade=false` authoritative for one launch, including during preview.
- [x] Align [CLI validation](../../../src/cli/view.rs), [settings resolution](../../../src/plugins/viewer/settings.rs), startup warnings and [F10 availability](../../../src/plugins/viewer/ui/tools/menu/settings/widgets.rs) with actual support. Test default Auto, Low, GPU-indirect, explicit flags, old files, Apply, Cancel and reset. Update help, both locales where needed and the README.
- [x] Verify F12, Photographrwr and timed benchmarks remain independent of viewer proximity. Run focused tests in ordinary and compute builds. Keep Auto promotion separate.

### 39D results · Based on `d655a25`

The [interactive host](../../../src/main.rs) applies the 15–30 unit fade to the viewer camera by default. Auto still selects Low. Missing and commented settings inherit the new default. Explicit false values and custom distances survive loading. Resetting just the toggle restores fading and leaves the range alone. F10 preview and Apply honour the launch override while saving only the user's edits. Cancel restores the original marker and range. The obsolete unsupported-profile warning was removed from startup and both locales.

The [CLI tests](../../../src/cli/tests.rs) exercise graphics selection, launch precedence and old profiles. Windowed and headless benchmark requests skip the settings lookup and install no viewer preferences. The [capture test](../../../src/plugins/photographrwr/capture.rs) checks creation and reuse of the independent F12 and Photographrwr cameras without a fade marker or range. These are configuration and camera checks. Image-level verification remains recorded under [39C](#39c-results--based-on-2f8c888).

**Checks · 28 December 2026.** `cargo test --locked -p animatrwr --lib --bin animatrwr` passed 250 tests with 23 ignored. Adding `--features compute-rasterisation` passed 250 with 31 ignored. A stale plugin artifact initially lacked two exports. Refreshing its Cargo fingerprint allowed the ordinary command to rebuild and pass. `cargo fmt --all --check` and `cargo check --locked -p animatrwr --all-targets` passed. Strict application Clippy (`--all-targets --no-deps -- -D warnings`) reports 19 findings on unchanged lines. Interactive assessment and cost measurements remain with 39E.

## 39E — Review in the viewer

- [x] Extend the [39C fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests/proximity/recovery/cost.rs) with supervised, paired measurements. Keep readbacks and allocation inspection outside timing.
- [x] Compare each route's 39C sweep hash and the 800 × 600 controls before measuring. Verify the hidden-only camera and restored character.
- [x] Use the [benchmark workflow](../../skills/benchmark-lab-bench/SKILL.md) to check first-frame spikes, stationary cost and private allocations at the thresholds. Record backend and any unverified combinations.
- [x] Prewarm High's Standard outline pipelines while the character is opaque. Make the first solo fade fail the regression test if Standard drops out.
- [x] Repeat the High check on Vulkan and DX12 and compare the solo and paired image hashes with 39E.
- [x] Review in single view and interactive LAB BENCH (`X`). Compare normal and Shift travel, dark outlines, visible grain and any popping. Watch the first solo fade on High for a brief change in outline style. Repeat with `--near-camera-fade=false` as the control. Use a fresh settings profile or `--no-settings` for the default check.

```powershell
cargo dev -- view soldier_cowboy_pink -a running --no-settings
cargo dev -- view soldier_cowboy_pink -a running --no-settings --near-camera-fade=false
cargo dev -- view soldier_cowboy_pink -a running --no-settings --graphics medium
cargo dev -- view soldier_cowboy_pink -a running --no-settings --graphics medium --submission gpu-indirect
cargo dev -- view soldier_cowboy_pink -a running --no-settings --graphics high
cargo dev --features compute-rasterisation -- view soldier_cowboy_pink -a running --no-settings --graphics ultra
```

**Sign-off** — Review the default across profiles before closing. Keep follow-up optimisations independent of adoption.

### 39E measurement method

Use the release test executable from the 39C build command. Supply `RWR_DIR` and set `RWR_FADE_SWEEP_HASH` to the verified 15-position BLAKE3 digest for the **same route and API** from `camera_fade_recovery`. Run `camera_fade_cost --ignored --nocapture` through the supervisor with the same case and budget. The ordinary timed benchmark ignores viewer proximity, so this comparison uses its serial GPU wait in a dedicated fixture.

After the 192 × 192 reference check, repeat the 800 × 600 fade twice. Compare all eight hashes, both opaque endpoints against disabled fading, and the hidden endpoint against the rear-only or empty view. Use the same paused pose and HDR target with 4× MSAA for every route. This isolates the draw paths while Low normally uses sRGB in the viewer.

Each round alternates the order of the solo and paired scenes. Run fade off, on, on, off for each scene, with ten warm-up updates per run. Move from 32 to 29.5, 22.5, 15.5 and 15 units, then back through 15.5 and 29.5 to 30. Four rounds give eight first updates and 200 stationary samples at each stop per setting. Measure serial wall time through GPU completion. These short steps exercise warmed transitions and do not predict interactive FPS or cold pipeline creation.

### 39E results · Based on `0e9c35f`

**28 December 2026 · RTX 5070 Ti · driver 617.42.** All 11 supported route/API combinations reproduced their 39C hashes and both sets of 800 × 600 controls. The cowboy alone disappeared completely. With the panda present, the hidden frame matched the panda alone. All successful runs reached both sampling boundaries, completed 6,976 updates between them including warm-up, and recovered. The supervisor allowed 3,072 MiB peak plus 256 MiB for replacement and reserved 2,048 MiB. Whole-board peak growth ranged from 180 to 573 MiB. DX12 GPU-counted indirect remains excluded under [Plan 18](plan_00018_voxel_rendering.md#d2--verify-coverage-and-image-parity).

**Two characters at 22.5 units.** The cowboy is half visible over the opaque panda. Times are milliseconds per drained update. Off and On are stationary medians. Δ is the median of eight paired differences, with the median relative change and count of slower pairs. Noise is the median absolute difference between the two Off medians in each round. Entry shows median first-frame time at 29.5 units, off → on.

| API | Route | Off | On | On p95 | Δ (ms / % / slower) | Noise | Entry |
| --- | --- | ---: | ---: | ---: | --- | ---: | --- |
| Vulkan | Low | 0.901 | 0.987 | 1.287 | +0.099 / 11.3% / 7 of 8 | 0.029 | 0.951 → 0.973 |
| Vulkan | Medium direct | 0.911 | 1.006 | 1.298 | +0.113 / 13.2% / 6 of 8 | 0.128 | 0.945 → 1.319 |
| Vulkan | CPU indirect | 0.941 | 1.022 | 1.423 | +0.117 / 12.5% / 7 of 8 | 0.074 | 0.904 → 1.539 |
| Vulkan | GPU indirect | 0.958 | 1.034 | 1.315 | +0.105 / 11.8% / 6 of 8 | 0.084 | 1.117 → 1.077 |
| Vulkan | High | 1.988 | 2.159 | 2.712 | +0.177 / 8.9% / 7 of 8 | 0.124 | 1.924 → 2.312 |
| Vulkan | Ultra | 1.585 | 1.883 | 2.339 | +0.325 / 21.2% / 7 of 8 | 0.215 | 1.621 → 2.176 |
| DX12 | Low | 1.050 | 1.129 | 1.522 | +0.100 / 9.8% / 7 of 8 | 0.049 | 1.009 → 1.126 |
| DX12 | Medium direct | 1.046 | 1.154 | 1.512 | +0.116 / 11.1% / 8 of 8 | 0.034 | 1.064 → 1.313 |
| DX12 | CPU indirect | 1.080 | 1.214 | 1.678 | +0.150 / 13.8% / 7 of 8 | 0.021 | 1.117 → 1.389 |
| DX12 | High | 2.495 | 2.635 | 3.233 | +0.147 / 5.9% / 8 of 8 | 0.036 | 2.474 → 2.783 |
| DX12 | Ultra | 1.752 | 2.130 | 2.645 | +0.370 / 21.7% / 8 of 8 | 0.107 | 1.731 → 2.660 |

- **Outside the band**, paired differences at 32 units ranged from −0.060 to +0.038 ms, within each route's noise. The Vulkan Medium midpoint also falls within its noise. Treat small differences as indicative.
- **With only the cowboy**, Ultra's midpoint changed by −0.024 ms on Vulkan and +0.027 ms on DX12. Fully hiding him saved 0.697 and 0.744 ms respectively. Low still submits hidden geometry and added 0.089 and 0.037 ms respectively. Across both scenes the largest median first-frame increase was 0.929 ms on DX12 Ultra entering the band with the panda present. The slowest individual threshold update with fading enabled was 3.144 ms on Vulkan GPU indirect.
- **High startup.** The initial Vulkan attempt stopped before timing because a solo fade used the direct surface route. With no opaque draw, High queued a separate pipeline. The revised fixture counted two direct frames before the first Standard report on both APIs (6.94 ms Vulkan, 8.16 ms DX12 including report latency). Warmed samples required Standard for every nonempty High view. See the [prewarming follow-up](#high-pipeline-prewarming).
- **Allocations.** Low and GPU indirect retained a 16-byte dither buffer for two slots. Smooth paths allocated a 14.65 MiB owner/depth pair only while partially visible. Texture IDs stayed stable within the band and changed on re-entry. Ultra's compute scratch went from 38.11 MiB to 74.82 MiB for the pair, an increase of 51.36 MiB including those textures. Solo Ultra stayed at 37.27 MiB of scratch until hidden, then dropped to zero. These are logical resources, excluding driver overhead and shared inputs. Investigate deferring ordinary surface attachments while Standard owns the view, preserving same-frame fallback.

**Decision.** Retain the default after viewer sign-off. The measured scope is one or two paused characters at 800 × 600. No full-grid, windowed or higher-resolution timing claim. Local logs and raw intervals are under `target/fade-39/0e9c35f/review-*`. Use `warmed-vulkan-fade-high` in place of the interrupted High run. Only the High warm-up changed between the two release builds. Formatting and 298 ordinary release plugin tests passed (227 ignored). Strict plugin test Clippy still reports 41 existing findings.

### High pipeline prewarming

Based on `4304315`. [High](../../../crates/bevy_animated_pointclouds/src/render/indirect/standard.rs) prepares both Standard owner pipelines from the camera's mesh pipeline key. The last opaque draw can leave the group without changing that key. The solo fade reuses the ordinary owner already prepared alongside the compacted owner. Visibility previews retain their separate shader variants.

The [39E test](../../../crates/bevy_voxel_anim/src/render/surface/tests/proximity/recovery/cost.rs) checks Standard with the cowboy alone at 32 units, moves straight to 22.5 and checks the first fade frame when its status is published on the next update. Initial camera startup still allows fallback while pipelines compile.

**28 December 2026.** Both supervised `fade-high` runs kept Standard on the first solo fade frame, down from two fallback frames on each API. Vulkan and DX12 each reproduced their 39C sweep and all 16 corresponding 800 × 600 hashes from 39E. Both completed 256 sample rows and passed memory recovery. Logs are under `target/fade-39/4304315/prewarm-*`. The release plugin suite passed 298 tests with 227 ignored. Workspace formatting and strict library Clippy with `compute-rasterisation` passed. The user subsequently signed off on 39E.

## Original investigation and evidence

The original compute investigation below records the opt-in behaviour at the tested revisions. The fast track above replaces its remaining delivery stages.

## Baseline at `4c76419`

- The original review command enabled Medium compute rasterisation. Without the proximity flag the camera can cross individual billboards abruptly. The [F8 opacity preview](../../../src/plugins/viewer/opacity.rs) is a separate single-view effect. It cannot exercise LAB BENCH proximity.
- The [viewer](../../../src/main.rs) installs `VoxelCameraFade` on request. [Raster extraction](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) at that revision excluded the camera whenever the marker is present, even when no actor is close. The [billboard implementation](../../../crates/bevy_animated_pointclouds/src/render/surface.rs) already computes per-view factors. Testing the flag alone cannot prove that compute performed the fade.
- [Plan 18 · 7C.7E](plan_00018_voxel_rendering.md#7c7e--near-camera-surface-fade) established the distance curve. [Plan 25 · 9.3](plan_00025_compute_rasterisation.md#93-results) proved a single private compute surface in a test adapter. That renderer used one shared opaque winner per sample. Applying alpha after that selection would lose the rear character.

## Plan 27 integration

At `1504829` plus the profile split, [the offscreen fade probe](../../../src/plugins/viewer/tests/offscreen/colour/raster.rs) exercised Medium, the historical compacted Classic control, High and Ultra on Vulkan and DX12. Each 800 × 600 view used the paused pink cowboy over a panda. The camera sampled 25, 18.75, 12.5 and 25 units from the bind axis. On both Standard routes the rear actor alone exactly reproduced the hidden frame and the final opaque capture matched the first. Ultra kept the shared opaque surface and charged a separate full-view reservation for a partial actor. The midpoint reported one private actor and no billboard draws. This verifies the pilot, leaving continuous sweeps, bounded scratch, manual effects and intersections for this plan's checkpoints.

### Interactive review · `a3e016f`

The user reported pronounced pop-in and pop-out in Ultra while passing close to a character in LAB BENCH. In the supplied screenshot the foreground partly reveals the character behind it, yet nearby layers look fully opaque. The original fade felt smoother. The screenshot alone cannot establish which actor owns those samples or whether the active route changed. Keep Checkpoint A open.

**What we checked.** The [original test](../../../src/plugins/viewer/tests/offscreen/colour/raster.rs) settled at three distances. Comparing saved `mid.rgba` pixels under `target/profile-27/1504829/final-*-fade-*/images/` found 94 differing pixels out of 480,000 between High and Ultra on each API. On Vulkan, Medium, High and Ultra all produced green ink at RGB (16, 188, 19) over (26, 26, 31), consistent with 50% opacity in linear colour. This checks one settled blend. It cannot establish continuity during movement.

**Two mechanisms to separate.** [Projection](../../../crates/bevy_animated_pointclouds/src/shaders/raster/footprint.wesl) rejects a whole square when its centre crosses the near plane. A protruding limb can reach that plane while the bind axis remains farther away. The next surface can then win abruptly. [Presentation](../../../crates/bevy_animated_pointclouds/src/shaders/raster/camera.wesl) applies the same character factor to each winning sample. If a replacement from the same character really becomes fully opaque mid-fade, investigate classification, fallback and duplicate opaque draws before tuning the distance curve.

### How one fade works

The limit applies to characters with **opacity strictly between zero and one** in the same camera. Cropping, occlusion and the number of opaque neighbours do not count towards it. The [camera distance](../../../crates/bevy_voxel_anim/src/proximity.rs) runs to a vertical segment fixed to the bind skeleton. This keeps a running arm from driving opacity.

Remove the fading character before selecting opaque winners. Otherwise it can win a sample and discard the panda behind it before we apply opacity. Both routes follow the [independent surface rule](../../../crates/bevy_voxel_anim/docs/render-architecture.md).

| Route | How the private surface is produced |
| --- | --- |
| [High](../../../crates/bevy_animated_pointclouds/src/render/indirect/standard.rs) | Present opaque neighbours first. Reuse the multisample attachments for a direct main-only hardware draw of the fading character and filter its own Standard contours. |
| [Ultra](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) | Reserve a second full-view compute pass for the fading character within the 2 GiB budget. Keep the background colour and depth available while computing the character’s own nearest voxels and contours. |

Apply the same factor to the winning surface and its ink once per MSAA sample. A second mid-fade character requires ordering the two surfaces at each sample. Until Stage 4, route that view through ordinary billboards.

```mermaid
flowchart TD
    V[Visible draws per camera] --> C{Proximity opacity}
    C -->|Zero| H[Skip for this view]
    C -->|Fully opaque| O[Shared opaque colour and depth]
    C -->|Partial| N{How many mid-fade actors?}
    N -->|One| P[Private winners and Standard contours]
    N -->|Two or more| X[Fallback for the entire view]
    P --> F[Apply opacity once to surface and ink]
    O --> B[Depth-test and blend per sample]
    F --> B
    B --> R[Resolve MSAA]
```

### 1 — Reproduce and set the reference

- [x] Compare the paused cowboy over the panda with proximity enabled on Medium, compacted Classic, High and Ultra. Record submissions at the endpoints and midpoint. Keep F8 off.
- [x] Replay the same continuous approach, sideways pass and retreat in Medium direct, High and Ultra with `--near-camera-fade` and F8 off. Start with a paused, outstretched character over a contrasting rear actor. Repeat in motion and at normal grid travel speed. Record every frame without settling between positions. Use the live view because F12 uses a separate camera.
- [x] Record camera position, distance to the bind axis, expected opacity, effective route, opaque/private membership, near-plane depth and the predicted foreground winner at the optical axis. Compare the entire frame with matched background-only and opaque controls in linear colour.
- [ ] If further differences suggest incorrect ownership, read back the affected GPU actor and point IDs. CPU centre-ray predictions cannot identify the exact four MSAA winners.
- [x] Compare 12.5–25 with 16–30 units in Ultra. Keep the outer distance below half the 65-unit grid spacing. Preserve one opacity per character.
- [x] Repeat the matched Ultra comparison with proximity disabled to isolate near-plane clipping.
- [x] Adapt the approach from [the existing fade test](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/fade.rs) and the [billboard controls](../../../crates/bevy_voxel_anim/src/render/surface/tests/proximity.rs). Check entry and exit, side approaches, feet, torso, head and a stationary camera during playback. Include a large model and an outstretched arm. Record whether the near plane clips either before the capsule can hide the character.

#### First moving comparison · `a3e016f` plus the probe

All 36 saved static reference hashes matched `target/profile-27/1504829/captures.csv`. The first Vulkan pilot replayed 122 positions on each profile, including a paused approach and retreat, a sideways crossing and a running approach and retreat. Each used three matching images per position (rear only, ordinary opaque pair, proximity on). The camera moved 80 units/s at 60 Hz over the same vanilla cowboy and panda. At 18.33 units on approach, six cowboy points were behind the near plane and measured opacity was 45.0%. The predicted winner on the optical axis was still point 857. This establishes clipping somewhere on the rig, but does not show that the six points covered a visible pixel.

The linear RGB comparison used `rear + opacity × (opaque − rear)`. No pixel exceeded 0.015 absolute error in any channel across the three pilot sweeps. The tolerance accommodates conversion back from 8-bit sRGB. The one-frame publication delay in the route reports matched the observed changes in foreground membership. Local pilot logs and statistics are under `target/fade-39/a3e016f/baseline-*-vulkan/`.

#### Hand crossing and range comparison

The [moving regression](../../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) uses the real offscreen LAB BENCH camera with no F8 effect. In addition to the walking path, pause `running` at 0.2 s and aim along −Z through the frontmost point. Move by 0.125 units per frame. Finish with the camera stationary while the pose advances. Compare rear-only, opaque and fading passes at identical camera positions and pose times.

| Frame | Distance to bind axis | Nearest centre depth | Predicted centre point | Current opacity | Trial opacity |
| --- | ---: | ---: | ---: | ---: | ---: |
| 146 | 21.316 | 0.1625 | 1606 | 78.9% | 32.2% |
| 147 | 21.204 | 0.0375 | 1496 | 78.1% | 31.1% |
| 150 | 20.866 | −0.3375 | 1495 | 74.3% | 28.0% |

The first centre crossed the 0.1 near plane. Its replacement at frame 147 lay at depth 0.4049. Both voxels were similarly coloured, so a change of winner alone did not create a large colour jump. At that frame the orange hand filled the viewport, with the rear panda still visible through it. Medium and High also measured 78.1% opacity. The replacement retained the foreground fade.

- The extended runs used 187 camera samples per case. Vulkan covered all three profiles and the earlier Ultra curve. DX12 repeated both Ultra curves. All six cases passed the same 0.015 linear RGB tolerance. Opaque and rear controls matched byte-for-byte between curves. Across APIs, fading differences were at most one 8-bit step per channel. No Ultra report indicated a fallback.
- The earlier curve improves rear visibility near the hand. At 18.75 units it also reduces the stationary torso from 50% to about 10% opacity. This is a substantial change throughout the grid. This comparison used the original 12.5–25 curve as the baseline.
- The standalone [local comparison](../../../target/fade-39/a3e016f/review.html) includes the six Vulkan views. Scrub the approach around frames 9–14 and compare the near-plane crossing around 146–150. Local cases `reach-*` and `early-*` contain the baseline and experimental results. The trial executable `32293A38` used a temporary `CameraCapsule::opacity` substitution of 16 and 30 for the two endpoints. No runtime switch ships.

#### Large-rig control and visible pop

The final route adds two passes through the lowest and highest regions of the character. It checks 253 frames per mode and reads each image by its submission index. With the production curve, the cowboy reproduced all 561 original Vulkan images in the shared part of the route. Both foreground models passed the linear RGB check. An aimed crossing yielded the following results on Ultra.

| Model | Frontmost point | Lower body | Upper body |
| --- | ---: | ---: | ---: |
| Pink cowboy | 78.1% | 0% | 3.1% |
| Snowman | 100% | 0% | 95.4% |

These are measured opacities on the first sampled frame after the targeted centre passes the 0.1 near plane. Both models have the same bind axis, but the snowman reaches about 29.6 units forward. The 16–30 trial would still give nearly 100% opacity at that distance. This last value is a prediction from the curve.

**Reproduction.** Open the [local snowman comparison](../../../target/fade-39/a3e016f/snowman.html) at frames 9 and 10. The paused character stays fixed while the eye moves from 21 to 19.67 units from the axis. Predicted centre winner 1159 was at depth 0.965, then behind the near plane. Point 3063 took over at depth 6.641. The opaque control at pixel (400, 300) changed from RGB (238, 238, 238) to (69, 69, 180). The actual faded pixel went from (211, 211, 211) to (59, 59, 146). Both Ultra frames had one private surface, two composed members and zero billboards. The background stayed visible. This reproduces a pop without a return to full opacity. The exact subject, pose and camera path in the original screenshot are unknown.

**Profile cross-check.** High reproduced both Ultra centre pixel values. Medium direct produced (210, 210, 210) and (53, 53, 144) at the same two positions. All three Vulkan runs passed the 253-frame blend check. The transition occurs on the older billboard path too. This does not rule out additional issues specific to the original scene.

**Speed also matters.** At the [default grid speed](../../../src/plugins/viewer/camera.rs) a straight approach traverses the current band in 156 ms, or 52 ms with Shift. The trial moves the transition earlier, but only extends those times to 175 ms and 58 ms. Increasing travel speed with the wheel shortens both intervals further.

**Repeat the test.** Follow [Plan 27’s supervised offscreen setup](../plan_00027_point_cloud_render_strategies.md#25-results--based-on-1504829). Build with `cargo test --release --locked -p animatrwr --lib --features compute-rasterisation,static-dxc --no-run`. Use `plugins::viewer::tests::offscreen::colour::raster::sweep::moving_fade` as the exact ignored test. Set `RWR_FADE_MODEL` to `soldier_cowboy_pink` or `soldier_snowman`. Use a fresh `RWR_CAMERA_OUTPUT` for each case. Allow about 1.36 GiB of raw captures per run. Compare the same profile, model and backend separately. These are diagnostic captures, not performance runs.

**Verification.** RTX 5070 Ti, driver 617.42, 800 × 600, 4× MSAA. All 13 supervised runs recovered, with at most 489 MiB sampled board growth above idle. The last four production-curve controls used `D82B52A1` (Ultra cowboy and snowman) and `06B0DD86` (Medium and High snowman). The final callback extraction passed formatting and release Clippy with `--no-deps`. Existing warnings remain outside the new module. Local hashes are in `sweeps.json` and `controls.json` under `target/fade-39/a3e016f/`.

**Panda comparison caveat.** The [paired test](../../../src/plugins/viewer/tests/offscreen/colour/raster.rs) doubles the rear panda’s transform scale. Its voxel centres spread apart while the [billboard width](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) stays at 1.5 world units. This can expose gaps and internal contours even in the rear-only image. The [normal LAB BENCH grid](../../../src/plugins/viewer/stress_test.rs) uses translation alone. Use a unit-scale panda for future visual comparisons and move it closer if more overlap is needed. Keep the existing captures as blend controls.

#### Shared 15–30 unit range

The user found Ultra improved but Medium still felt slightly smoother. Use the same `smoothstep(15, 30, distance)` for Medium, High and Ultra. At this revision the effect was opt-in through `--near-camera-fade`. At the default grid walking speed the band takes about 188 ms to cross head-on, or 63 ms with Shift. The outer radius leaves five units between adjacent fade regions at the standard 65-unit grid spacing. Long protrusions can still clip before the character disappears.

- [x] Update the shared distance curve, endpoint and midpoint assertions, the moving test and viewer documentation.
- [x] Verify the fade on Medium, High and Ultra, including fully hidden and restored opaque frames. Release test build `24246648` on Vulkan at 800 × 600 with 4× MSAA passed `raster_fade` for all three profiles. At 15 units the image matched the rear-only control. The foreground contributed at 22.5 and returning to 30 reproduced the original opaque image. Medium direct and Ultra also passed `sweep::moving_fade` across 253 positions each with the updated linear RGB reference. All five supervised cases recovered. See `target/fade-39/a3e016f/range15-*`. The earlier HTML viewers retain their original comparison curves.

The smoothness review concluded in [39E](#39e--review-in-the-viewer). [39C](#39c--verify-visibility-and-recovery) covers hidden membership, multiple cameras, two partial actors and fallback. Retain the supported single-fade paths documented in [Plan 27](../plan_00027_point_cloud_render_strategies.md#25-results--based-on-1504829).

## Future work

- [Smooth GPU-built indirect fading](../plan_00041_smooth_gpu_indirect_and_model_fades.md#stage-2--smooth-gpu-built-indirect-fading) continues in Plan 41.
- [ ] Bound private work to projected coverage plus a four-pixel contour margin. Use the full viewport when the near plane cuts those bounds. Compare results against full-view rendering over clear colour, walls and another character. Revisit concurrent views, replacement peaks, resize and teardown under [3A admission](plan_00025_compute_rasterisation.md#96b3a--calculate-resource-requirements).
- [ ] Extend native composition to overlapping fades and transparent meshes with [independent storage](plan_00035_surface_storage.md) and [shared ordering](plan_00037_unified_transparency.md). Two half-opacity actors over a wall should contribute 50%, 25% and 25% in linear colour at full coverage. Preserve posed height for manual sweeps.
- [Model-specific fade distances](../plan_00041_smooth_gpu_indirect_and_model_fades.md#stage-3--model-specific-fade-distances) continue in Plan 41.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| 39A · Scope | [Interactive review](#interactive-review--a3e016f) and [moving controls](#shared-1530-unit-range) · Settings integrated at `51d549b` | Approved 28 December 2026. Retain 15–30 units, one private Standard fade and explicit fallback. Add ordered dithering before changing the embedded default. |
| 39E · Default adoption | [Supervised comparisons](#39e-results--based-on-0e9c35f) · 11 routes across Vulkan and DX12 · [High prewarming](#high-pipeline-prewarming) at `937cb95` | User signed off on 28 December 2026. Keep near-camera fading enabled by default with the shared 15–30 unit range and profile-specific rendering. |
