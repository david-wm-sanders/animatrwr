# animatrwr — Point-cloud render strategies and a reusable Bevy pipeline

**Status** — Complete · Checkpoint E approved

**Handover** — [Checkpoint E](#5g--document-and-review) approved the private split with OIT required. Publication is deferred until the API and compatibility work below is reviewed. [5F](#5f--verify-isolation-and-parity) verified parity at `638c48f`. Preserve the three 5D one-level RGB differences and 5F stress observations. Use historical package names at the cited revisions.

Can the same animated character run on a device with vertex storage, take advantage of compute on another, and eventually use a full compute rasteriser without changing the host's playback code? Can a static point cloud use that renderer without importing RWR assets or allocating a skeleton?

**Recommendation** — Choose the rendering strategy at runtime from the paths built into the application. Treat multi-draw as a separate submission choice. Use Rust types to describe compatible data layouts, then specialise the GPU pipelines for the layouts actually in use. Keep RWR playback in `bevy_rwr_anim` and shared GPU rendering in `bevy_animated_pointclouds`.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Define the strategy contract](#stage-1--define-the-strategy-contract) | Complete · A approved |
| 2 | [Select and verify billboard paths](#stage-2--select-and-verify-billboard-paths) | Complete · B approved · [7A.3 signed off](plan_00018_voxel_rendering.md#7a3--submit-and-compare-with-e5) |
| Plan 18 · 7A.5 | [Make billboard paths permanent](plan_00018_voxel_rendering.md#7a5--make-billboard-paths-permanent) | Complete · Signed off |
| Plan 18 · Pre-7C.7 | [Opt-in High](#opt-in-high) | [Signed off](plan_00018_voxel_rendering.md#c--verify-and-review) · Auto unchanged |
| 2.5 | [High and Ultra](#stage-25--separate-high-and-ultra) · [Profile selection](#25a--give-ultra-its-own-request) · [Standard on High](#25b--give-high-standard-contours) · [Effects](#25c--qualify-effects-and-fallback) · [Promotion](#25d--review-promotion) | [Review D](#25-results--based-on-1504829) · approved, promotion deferred |
| 2.6 | [Build Ultra into every release](#stage-26--build-ultra-into-every-release) · [Build](#26a--remove-the-build-switch) · [Selection](#26b--keep-selection-explicit) · [Verification](#26c--verify-and-review) | 2.6A–C complete · Signed off |
| 3 | [Prove typed point and pose formats](#stage-3--prove-typed-point-and-pose-formats) · [Plan 25 findings](#stage-10-findings) | Complete · C approved |
| 3A | [Terminology](#3a--name-the-renderer-data) | Approved · `5007676` |
| 3B | [Describe a cloud](#3b--describe-a-cloud) · [1 Inputs](#3b1--define-private-cloud-inputs) · [2 Extraction](#3b2--adapt-rwr-extraction) · [3 Resources](#3b3--retain-geometry-and-optional-poses) · [4 Tests](#3b4--test-validation-and-lifetimes) · [5 Verification](#3b5--verify-renderer-parity) | Approved |
| 3C–D | [Static cloud](#3c--render-a-static-cloud) · [Independent animation](#3d--supply-independent-poses) | Both verified |
| 3E | [Registration](#3e--register-typed-layouts) · [1 Contracts](#3e1--define-format-contracts) · [2 Registry](#3e2--register-layouts) · [3 Handles](#3e3--validate-typed-handles) · [4 Ultra](#3e4--select-ultra-pipelines) · [5 Parity](#3e5--verify-parity) · [6 Review](#3e6--review-the-boundary) | Approved |
| 3F | [WESL](#3f--separate-decoding-and-deformation) | Approved |
| 3G | [Mixed layouts](#3g--render-mixed-layouts) | Approved |
| 3H | [Appearance](#3h--separate-appearance-from-geometry) | Approved |
| 3I | [Qualification](#3i--qualify-the-boundary) | Approved |
| 4 | [Qualify generalised rendering strategies](#stage-4--qualify-generalised-rendering-strategies) · [Conditional transparency research](#resolving-deep-transparent-stacks) | Complete · D approved |
| 4A | [Layout audit](#4a--audit-layout-support) | Complete |
| 4B | [Billboard integration](#4b--extend-the-billboard-path) | Complete |
| 4C | [Admission](#4c--verify-admission-and-fallback) | Complete |
| 4D | [Workloads](#4d--compare-workloads-and-memory) | Complete |
| 4E | [Transparency](#4e--qualify-transparency) | Complete |
| 5 | [Extract a private renderer crate](#stage-5--extract-a-private-renderer-crate) | Complete · E approved |
| 5A | [Audit renderer coupling](#5a--audit-renderer-coupling) | Complete |
| 5B | [Design the public interface](#5b--design-the-public-interface) | Design recorded |
| 5C | [Create the private workspace crate](#5c--create-the-private-workspace-crate) | Complete |
| 5C.1 | [Establish the crate and dependency direction](#5c1--establish-the-crate-and-dependency-direction) | Complete |
| 5C.2 | [Move layout contracts and validation](#5c2--move-layout-contracts-and-validation) | Complete |
| 5C.3 | [Transfer geometry ownership](#5c3--transfer-geometry-ownership) | Complete |
| 5C.4 | [Transfer pose storage and staging](#5c4--transfer-pose-storage-and-staging) | Complete |
| 5C.5 | [Remove renderer dependencies on RWR](#5c5--remove-renderer-dependencies-on-rwr) | Complete |
| 5C.6 | [Move render systems and shaders together](#5c6--move-render-systems-and-shaders-together) | Complete |
| 5C.7 | [Exercise the extension and fallback paths](#5c7--exercise-the-extension-and-fallback-paths) | Complete |
| 5C.8 | [Verify the handoff to standalone examples](#5c8--verify-the-handoff-to-standalone-examples) | Complete |
| 5D | [Prove standalone consumers](#5d--prove-standalone-consumers) | Complete |
| 5E | [Migrate and rename the RWR integration](#5e--migrate-and-rename-the-rwr-integration) | Complete |
| 5F | [Verify isolation and parity](#5f--verify-isolation-and-parity) | Complete |
| 5G | [Document and review](#5g--document-and-review) | Complete · E approved |

Pause at each checkpoint. The original Stage 1 and 2 decisions and dated trials below document their respective revisions. Use this baseline for new work.

## Current architecture baseline

At `585ae94`, the [renderer](../../../crates/bevy_rwr_anim/docs/render-architecture.md) already supports compute rasterisation in every build. The host chooses the profile. Preserve the current RWR paths while proving new inputs.

- [Plan 25](plan_00025_compute_rasterisation.md#checkpoint-e--integration-and-reuse) established separate skinning and projection, Regional 64, adaptive reference allocation where supported and a shared 3 GiB Ultra budget across cameras. Keep fixed allocation on the eight-binding path. Charge replacements and simultaneous captures.
- [Plan 34](../plan_00034_voxel_visibility_optimisation.md#3g--qualify-fades-and-captures) established body-only visibility for High with Standard. Keep the 16 px retention rule and shared adjacent scheduling for compatible 4× MSAA contour windows, including private fades and captures. Preserve the device-limit fallback.
- [Plan 46](plan_00046_enhanced_outlines.md) added selection glow for up to two owners. [Plan 47](plan_00047_multiple_fading_characters.md#stage-7--production-adoption) enabled ordered composition of multiple fading instances on eligible High and Ultra viewer cameras. The glow limit is independent of the number of fading surfaces.
- [Captures](../../../crates/bevy_rwr_anim/docs/render-architecture.md#transparent-photographs) support Standard and optional glow. F12 freezes the subject and its visible effect. Photographrwr defaults to Standard and offers `--glow`. Preserve transparent RGBA, independent camera ownership and completion reporting.

**What 6D.5 established.** [The matched runs](plan_00018_voxel_rendering.md#6d5--compare-direct-and-indirect-submission) reduced 266 draw calls to one with exact image parity. Only the paused headless median improved beyond measured variation. Both builds used compute skinning. Keep indirect submission opt-in until broader measurements justify a change.

## Approved graphics profiles

Match opaque body coverage, colour and depth across paths. Compare outlines against the reference for the selected style. High and Ultra are explicit choices. The profile names imply no guaranteed improvement in frame time.

| Profile | Strategy | How a point reaches the screen | Main trade-off |
| --- | --- | --- | --- |
| Auto | Resolve at startup | Start with the Low path. | Change policy only after reviewing performance, memory and fallback evidence by workload and device. |
| Low | `VertexBillboards` | The vertex shader skins each corner of the surface and outline. The GPU rasterises indexed triangles. | Current default and reference. Repeats transforms, avoids compute dispatch and posed-centre storage. |
| Medium | `ComputeBillboards` | Compute skins the visible union once. Both layers and multiple views read those centres and use the same indexed billboards. | Direct by default. Offer CPU-built indirect separately. Reuses work at a cost of 16 bytes per allocated centre plus mapping and dispatch. |
| High | `ComputeBillboards` with per-voxel visibility | Compute skins and conservatively compacts points into CPU-counted indirect runs. [Stage 2.5](#stage-25--separate-high-and-ultra) draws main-only hardware coverage and Standard contours. | [7C.2 measurements](plan_00018_voxel_rendering.md#7c2c4--verify-parity-and-measure-the-hybrid-path) favour the distant grid on the reference GPU. Close views cost more and frame time did not reliably improve. |
| Ultra | `ComputeRaster` | Compute skins, projects and resolves winning samples per view. A composition pass integrates colour and depth with Bevy. | The [Plan 25 integrated path](plan_00025_compute_rasterisation.md#96b3f--verify-the-viewer-and-lab-bench) uses separate skinning and projection with Standard contours. Adds per-view storage, contention and composition costs. |

The [current renderer](../../../crates/bevy_rwr_anim/docs/render-architecture.md) evaluates animation and bone matrices on the CPU. All strategies can consume that pose. Moving [keyframe sampling and pose evaluation](../plan_00043_voxel_renderer_follow_ups.md#stage-4--evaluate-poses-on-the-gpu) to compute is a separate experiment. A static cloud can skip pose evaluation and skinning entirely.

### Camera colour policy

**Adopted in animatrwr 0.5.1.** [Plan 35](plan_00035_surface_storage.md#camera-adoption-review) records the colour, memory and timing checks on Vulkan and DX12. The [viewer camera](../../../src/plugins/viewer/camera.rs) applies this policy to single view and LAB BENCH at startup.

| Resolved profile | Internal camera colour |
| --- | --- |
| Low, including today’s Auto | Retain 8-bit sRGB. Preserve the low-memory reference. |
| Medium and High | Use linear `Rgba16Float` with 4× MSAA for opaque and fading scenes alike, independent of submission method. Warn and retain sRGB on unsupported adapters in interactive mode. Reject timed runs that would fall back. |
| Ultra | Requires linear `Rgba16Float`, 4× MSAA and sampleable depth for [camera admission](../../../crates/bevy_rwr_anim/docs/render-architecture.md#one-decision-per-camera). |

animatrwr owns the camera settings. Keep the window SDR and PNGs 8-bit RGBA. A temporary compaction bypass or opacity change must leave the camera format stable. Keep `bevy_rwr_anim` compatible with both formats by specialising its pipelines against the host view. Leave camera creation, tone mapping and profile selection to the host.

### Where multi-draw fits

| Submission | Intended use | If unavailable |
| --- | --- | --- |
| Direct indexed | Baseline for both billboard strategies. Classic uses two hardware instances per visible cloud. Standard hardware coverage draws only the body. | Report unsupported if the baseline's own bindings or device limits fail. |
| CPU-built multi-draw indirect | Optional [6D](plan_00018_voxel_rendering.md#stage-6d--cpu-built-multi-draw-indirect) submission for Medium. Consider vertex billboards separately if justified. | Keep the same skinning and submit direct draws. |
| GPU-built commands and counts | [7A](plan_00018_voxel_rendering.md#stage-7a--gpu-built-indirect-commands-and-counts) selects whole characters. Retained as an explicit Medium option for the viewer and LAB BENCH. | Allow direct fallback in the viewer. Strict benchmarks require native counted multi-draw. |
| Compacted indirect | High starts with the CPU’s command count. Compute writes each command’s index count and the list of retained points. | Use unfiltered indirect when possible, then follow the existing viewer fallback policy. |
| Compute dispatch and composition | The full rasteriser has no indexed draw per character. | Multi-draw eligibility has no bearing on this path. |

### Startup interface

Select a path at startup. The following commands work in standard builds today.

```powershell
animatrwr view --graphics low
animatrwr view --graphics medium
animatrwr view --graphics high
animatrwr benchmark --headless --graphics high
animatrwr benchmark --headless --graphics medium --submission indirect
animatrwr benchmark --headless --graphics medium --submission gpu-indirect
animatrwr render shot costume_panda --graphics medium --submission direct -o panda.png
```

- Share `--graphics auto|low|medium|high|ultra` across the viewer, LAB BENCH and Photographrwr. Validate submission choices per profile and command. Ultra requires automatic submission. Keep discovery commands independent.
- Omitted options mean Auto. Auto selects vertex/direct. Medium with automatic submission selects compute/direct. Explicit CPU-built indirect selects ordinary drawing on Medium and compacted drawing on High.
- Keep `gpu-indirect` experimental and limited to `view` and `benchmark`. Low should incur no compute dispatch, scratch allocation or argument upload cost.

### Near-camera fade by profile

[Plan 39](plan_00039_compute_camera_fade.md#39a--retain-the-existing-fade) records the approved rollout. Interactive views now enable proximity by default. Auto follows the resolved renderer. Changing the preference does not promote Auto to a higher profile.

| Path | Current fade |
| --- | --- |
| Low and current Auto | Ordered coverage in the Classic fragment shader. No compute skinning or private attachments. |
| Medium direct and CPU-built indirect | Keep smooth private surfaces. |
| Medium GPU-built indirect | Use ordered coverage. [Smooth blending](../plan_00041_smooth_gpu_indirect_and_model_fades.md#stage-2--smooth-gpu-built-indirect-fading) requires excluding private actors from opaque commands per camera while keeping their posed data. |
| High and Ultra | Render private surfaces for partial actors. Eligible viewer cameras use `MsaaOit` by default for overlap. Without it, simultaneous partial actors require whole-view fallback. Timed benchmarks omit the marker. |

Verify fallback using the actual rendering path. Keep disabled settings, F12, CLI exports and timed benchmarks independent of the new default. The [DX12 GPU-counted issue](plan_00018_voxel_rendering.md#d2--verify-coverage-and-image-parity) remains a separate qualification concern.

### Opt-in High

**Runtime selection in [Pre-7C.7B](plan_00018_voxel_rendering.md#b--select-high-at-runtime).** [Try High](../../../tools/voxel-visibility/README.md#try-high-in-the-viewer) without a feature flag. Only offline research tools require `visibility-probe`. [High with Standard contours](../plan_00034_voxel_visibility_optimisation.md#3c--qualify-and-review) tests the body alone. Classic retains both footprints. [Plan 34](../plan_00034_voxel_visibility_optimisation.md#3e--qualify-the-new-workgroup-order) owns the workgroup order trials for High, Ultra, fades and captures. The [16 px cutoff](../plan_00034_voxel_visibility_optimisation.md#controlled-camera-sweep) conservatively retains large billboards.

**Backends approved in [Pre-7C.7D](plan_00018_voxel_rendering.md#d3--measure-and-decide).** High accepts Vulkan and DX12 with the same 4× MSAA, viewport and device limits. Keep Bevy's adapter selection. Vulkan wins equal rankings. Set `WGPU_BACKEND=dx12` to select DX12 on Windows. High uses CPU-counted indirect runs. The [separate DX12 issue](plan_00018_voxel_rendering.md#d2--verify-coverage-and-image-parity) affects Medium with experimental `gpu-indirect`.

| Request | Behaviour |
| --- | --- |
| `view --graphics high` | Request per-view compaction for single view and interactive LAB BENCH. Automatic submission selects indirect. Explicit `--submission indirect` is equivalent. |
| High with `direct` or `gpu-indirect` | Reject with a valid alternative. Combining 7A’s GPU-counted character list with point compaction is a later experiment. |
| `benchmark --graphics high` | Same submission choices as the viewer. Require compaction for valid timings in windowed and headless runs. Report bypass or fallback explicitly and exclude those samples from High comparisons. |
| F12 and Photographrwr | High draws the subject directly into private camera attachments. Ultra uses a separate compute view. Neither applies proximity fading. |
| F12 and Photographrwr | Keep F12 on verified direct capture with the active skinning method. Leave CLI rendering on existing profiles. |

Keep profile names in animatrwr. Represent compaction as a view-specific option in the plugin and report requested and active paths separately. Distinguish unsupported hardware, temporary fallback, reuse and deliberate close-up bypass. Avoid allocating visibility buffers when disabled. Keep the opaque fast path independent of [surface opacity](plan_00018_voxel_rendering.md#7c7--preview-surface-opacity-in-the-viewer), which needs exact ownership even on a view that skips compaction.

## Stage 2.5 — Separate High and Ultra

**Profile policy.** [The CLI](../../../src/cli/graphics.rs) now requests [the experimental compute camera](../../../src/main.rs) through Ultra. At `1504829` it was selected through Medium direct. **Standard is the minimum outline style for High and Ultra.** Keep Classic on Auto, Low and Medium. The profile selects the default and minimum effect. The plugin keeps surface generation, outline style and submission separate.

**Appearance preferences.** [Plan 40 · 4.5E](plan_00040_viewer_settings.md#45e--appearance-and-nested-toml) owns the viewer controls and nested TOML. Treat visibility, colour and thickness as styling within the selected path. Turning outlines off must not switch High or Ultra to Classic. Preserve Standard width preferences through fallback and keep the renderer independent of configuration files.

| Profile | How visible surfaces are found | Outline | Submission |
| --- | --- | --- | --- |
| Auto / Low | Vertex-skinned hardware billboards | Classic | Direct |
| Medium | Compute-skinned hardware billboards | Classic | Direct, indirect or experimental GPU-counted |
| High | Compute compaction followed by hardware coverage and depth | Standard, optionally Enhanced later | CPU-counted indirect |
| Ultra | Tiled compute rasterisation and per-sample depth selection | Standard, optionally Enhanced later | Compute dispatch and a presentation triangle |

```mermaid
flowchart TD
    P[Shared poses and points] --> M[Medium]
    M --> B[Hardware surface and Classic outline]
    P --> H[High]
    H --> C[Compact possible contributors]
    C --> R[Hardware rasterises main squares]
    P --> U[Ultra]
    U --> T[Compute projects and bins main squares]
    R --> W[Per-sample surface with owner and depth]
    T --> W
    W --> S[Standard contours]
    S --> F[Present colour and depth to Bevy]
```

### 2.5A — Give Ultra its own request

- [x] Add `view --graphics ultra` behind `compute-rasterisation` for single view and interactive LAB BENCH. Give builds without the feature an actionable diagnostic. Leave package commands, Auto and existing submission combinations unchanged. Accept automatic submission only for Ultra. Reject explicit billboard submission overrides before starting Bevy.
- [x] Carry the requested profile into camera setup independently of the ordinary fallback path. Move the [camera marker](../../../src/plugins/viewer/camera.rs) and aggregate 2 GiB budget off the Medium check. Keep the current RGBA16F, sampleable depth and 4× MSAA requirements. Do not run High’s visibility pass ahead of Ultra’s tile lists.
- [x] Test CLI parsing and actual camera routing with the feature off and on. In one enabled build, verify Medium remains on billboards, High still compacts and Ultra alone requests the compute camera. Check warm-up, unsupported adapters, resource limits and recovery using the [raster report](../../../crates/bevy_animated_pointclouds/src/render/raster.rs). Keep the existing High appearance as a migration control until 2.5B lands.

**Review A** — Compare the three routes in the same executable.

```powershell
cargo dev --features compute-rasterisation -- view soldier_cowboy_pink -a running --graphics medium
cargo dev --features compute-rasterisation -- view soldier_cowboy_pink -a running --graphics high
cargo dev --features compute-rasterisation -- view soldier_cowboy_pink -a running --graphics ultra
```

### 2.5B — Give High Standard contours

- [x] Follow [Plan 18 · 7C.7F](plan_00018_voxel_rendering.md#7c7f--standard-outlines-for-high). Reuse the [Standard filter](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) and presentation logic with a hardware-produced surface. Keep the shared code available without the Ultra feature, 64-bit atomics or subgroup operations. Check the ordinary build independently.
- [x] Compare both producers before and after contour generation. Preserve the 1.25–4 px exterior, internal creases, actor-specific ink and [foreground overlap fix](plan_00025_compute_rasterisation.md#96b3f--verify-the-viewer-and-lab-bench). Review motion at silhouette crossings. Isolate hardware edge rounding from errors in depth, identity or width.

**Review B** — Require Standard on every accepted High frame, including when large points bypass pixel testing. Review the cost against the historical two-instance High control. Retain Classic for lower profiles.

### 2.5C — Qualify effects and fallback

- [x] Report requested profile, effective route, active outline and reason separately. A temporary bypass can keep hardware Standard by submitting unfiltered main points. Report bypass separately from successful compaction. If Standard itself is unavailable, downgrade the entire interactive view explicitly to a supported profile and notify on change. Never label Classic output High or Ultra. Strict runs reject any downgrade.
- [x] Check [High proximity](plan_00018_voxel_rendering.md#7c7f--standard-outlines-for-high) and [native Ultra proximity](plan_00039_compute_camera_fade.md) against the same camera sweep. Preserve the Medium F8 controls. Verify per-character fades include ink once, with no outline change at the thresholds. Track unsupported effects explicitly.
- [x] Keep F12, Photographrwr and timed Ultra runs on their existing support boundaries until [9.6C and 9.6D](plan_00025_compute_rasterisation.md#96c--verify-capture-and-export) qualify each use. Reject unsupported CLI combinations. Check that a capture camera cannot change the live route. Update help, README, architecture and benchmark guidance as each profile becomes available.

### 2.5D — Review promotion

[Plan 46 Checkpoint A](plan_00046_enhanced_outlines.md#visual-comparison) approved prototyping an optional per-actor selection glow shared by High and Ultra. Each profile retains its own Standard image reference. Graphics selection, Auto and capture defaults stay unchanged.

- [x] Compare Medium, High and Ultra in the same build on Vulkan and DX12. Use the [benchmark workflow](../../skills/benchmark-lab-bench/SKILL.md) with matched poses, cameras and 4× MSAA. Include a close character, distant and partial grids, overlapping actors, motion, pauses, resizing and fallback. Compare hashes before timing. Report median, p95, memory and actual route separately for each workload.
- [x] Retain the Ultra build gate and the current Auto behaviour for this qualification build.
- [ ] Before promotion, review [same-frame recovery](plan_00025_compute_rasterisation.md#97c--recover-overflow-in-the-same-frame) and [qualification](plan_00025_compute_rasterisation.md#97d--retest-ten-million-points) of the 4× ID pool with a 1 MiB floor capped at worst case. Keep the 64-tile cutoff while qualifying allocation. Assess [selective regional lists](plan_00025_compute_rasterisation.md#97e--bin-oversized-voxels-by-region) separately for close-ups and mixed distances. The [moving proximity review](plan_00039_compute_camera_fade.md#review-log) is complete.
- [ ] At promotion, prefer Ultra for interactive Auto when the device supports the required features and the view fits the resource budget. Respect explicit profiles and provide a supported fallback with a reported reason. Check both capable and constrained devices, including resize and a second proximity surface. Keep capture and benchmark selection independent.
- [x] Adopt [Enhanced glow](plan_00046_enhanced_outlines.md#review-log) as an opt-in effect on High and Ultra.
- [ ] Consider live profile switching separately. A live switch must preserve pose, camera and selection, account for overlapping allocations and wait for a complete replacement route.

**Review D** — Record supported profiles, outstanding limitations and measured trade-offs. This rollout uses the current point format. Generic layouts and crate extraction can proceed separately.

### 2.5 results · based on `1504829`

**A and B.** [Profile resolution](../../../src/cli/graphics.rs) requests a separate camera for Ultra. Medium direct and forced indirect remain Classic even with the feature. High requests [hardware Standard](../../../crates/bevy_animated_pointclouds/src/render/indirect/standard.rs) independently. Its indirect command keeps the even first instance and emits one instance per draw. When compaction is pending the same filter can consume unfiltered main points. A camera that cannot present Standard falls back to ordinary billboards. Strict High samples require both the presentation acknowledgement and complete remapping.

**C.** [Camera selection](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) supports opaque actors, fully hidden actors and one independent proximity surface. The second full-view allocation is charged against Ultra’s 2 GiB limit. Each producer applies the distance factor once to the filtered surface including ink, using premultiplied blending without depth writes. A second partial actor or unsupported manual effect selects the ordinary view. Keep the limits in [Plan 39](plan_00039_compute_camera_fade.md). Medium retains the F8 preview.

**Reproduction.** Release offscreen test executable `F0BB7A52` built with `cargo test --release --locked -p animatrwr --lib --features compute-rasterisation,static-dxc --no-run`. RTX 5070 Ti, driver 617.42, 800 × 600 linear RGBA16F at 4× MSAA. Run the [offscreen probes](../../../src/plugins/viewer/tests/offscreen/colour/raster.rs) individually under [supervision](../../skills/benchmark-lab-bench/SKILL.md) with `--peak-mib 4864 --resize-mib 1024 --reserve-mib 2048 --deadline 300`. Set `RWR_DIR`, a fresh `RWR_CAMERA_OUTPUT` and `RWR_VIEW_PROFILE=medium|classic|high|ultra`. The test-only `classic` control keeps High compaction but removes the Standard marker. Use `--ignored --nocapture --test-threads=1 --exact plugins::viewer::tests::offscreen::colour::raster::raster_<case>`. Local logs and hashes are under `target/profile-27/1504829/`.

- **Images.** `catalogue` and `fade` on all four routes plus `embedded` and `overlap` on High and Ultra produced 200 captures across both APIs. All 46 previous Ultra SHA-256 hashes matched. Medium and compacted Classic matched across 42 pairs. All 4,462 fully covered green foreground pixels survived the panda background on each Standard route and API. Setting explicit half-up palette rounding reduced High versus Ultra differences on the embedded bone-colour frame from 8,520 pixels to one.
- **Capture isolation and motion.** The follow-up `inspect` executable `9EBD25D8` recorded 36 more frames in `inspect.csv`. While a second 320 × 240 direct capture camera was active, only the original camera reported Standard. Both direct members were submitted with zero compaction. Removing that camera restored the same pixels. On each API the High and Ultra pair differed in 365, 311 and 209 pixels with ink disabled at 0, 0.15 and 0.30 s of running. Restoring green foreground and black rear ink reduced the differences to 5, 11 and 14 pixels. These uninked comparisons isolate visible body colour and coverage. They are not a readback of private ID or depth textures.
- **Remaining differences.** At 480,000 pixels per image the High versus Ultra differences were 119 for the cowboy, 15 for the pair, 3,113 for the full grid, and 3,276 Vulkan or 3,277 DX12 for the partial grid. Treat HUD differences separately because the profiles expose different controls. These are final colour comparisons. They cannot alone establish the cause of each coverage or depth discrepancy.
- **Proximity.** On each route the rear-only frame and hidden foreground matched exactly at 12.5 units. At 18.75 the foreground contributed and High reported one private draw while Ultra reported one partial actor and zero billboard submissions. Returning to 25 restored the original frame. The `recovery` probe exercised 800 × 600 → 641 × 479 → 800 × 600 on High and Ultra. A zero Ultra budget forced a single ordinary draw before successful recovery. The initial resize probe requested another admission during timing. Moving resize admission before the timed boundary fixed the supervisor failure.
- **Motion.** The first timing probe incorrectly required constant partial-grid membership. Animated bounds change the visible set. The corrected probe checks a complete current report for each frame and admits changing partial membership. No failed attempt or debug-logging series contributes to the figures below.

**D · Exploratory cost.** After reviewing hashes, run `intervals` separately in forward and reverse profile order with logging at warning level. Each cell gives **median ms / p95 ms / peak allocated MiB**. Average the two run medians and the two p95s from 120 host update intervals per state, and use the higher sampled device allocation. This includes the offscreen host. It does not isolate the filter, measure display FPS or enable the timed Ultra CLI. The full installed catalogue had 274 models.

| API | View | State | Medium | Classic control | High | Ultra |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| Vulkan | single | playing | 1.17 / 1.57 / 88 | 1.87 / 2.20 / 96 | 2.18 / 2.73 / 134 | 1.46 / 1.79 / 126 |
| Vulkan | single | paused | 1.21 / 1.57 / 88 | 1.83 / 2.20 / 96 | 2.07 / 2.47 / 134 | 1.49 / 1.90 / 126 |
| Vulkan | full | playing | 2.07 / 2.67 / 103 | 1.87 / 2.36 / 112 | 2.12 / 2.68 / 150 | 2.09 / 3.31 / 307 |
| Vulkan | full | paused | 2.02 / 2.56 / 103 | 1.86 / 2.39 / 112 | 2.08 / 2.65 / 150 | 2.07 / 3.00 / 307 |
| Vulkan | partial | playing | 1.82 / 2.27 / 103 | 2.08 / 2.63 / 112 | 2.28 / 2.88 / 150 | 2.20 / 2.68 / 247 |
| Vulkan | partial | paused | 1.81 / 2.34 / 103 | 2.11 / 2.69 / 112 | 2.46 / 3.04 / 150 | 2.16 / 2.85 / 246 |
| DX12 | single | playing | 1.52 / 1.92 / 104 | 2.52 / 3.11 / 114 | 2.90 / 3.55 / 156 | 1.91 / 2.38 / 142 |
| DX12 | single | paused | 1.44 / 1.78 / 104 | 2.62 / 3.42 / 114 | 2.73 / 3.35 / 156 | 1.82 / 2.31 / 142 |
| DX12 | full | playing | 2.48 / 3.22 / 118 | 2.51 / 3.79 / 130 | 2.84 / 3.53 / 172 | 2.54 / 3.00 / 323 |
| DX12 | full | paused | 2.61 / 3.25 / 118 | 2.36 / 3.03 / 130 | 2.60 / 3.10 / 172 | 2.44 / 3.15 / 323 |
| DX12 | partial | playing | 2.28 / 3.06 / 118 | 2.67 / 3.26 / 130 | 3.28 / 4.23 / 172 | 2.82 / 3.60 / 264 |
| DX12 | partial | paused | 2.18 / 2.84 / 118 | 2.58 / 3.16 / 130 | 2.84 / 3.44 / 172 | 2.61 / 3.25 / 263 |

**Ordinary High.** Built `cargo build --release --locked --bin animatrwr --features static-dxc` without compute rasterisation. On Vulkan and DX12, supervised `benchmark --headless --preset quick --grid full --skeleton off --package game/vanilla --graphics high` reported native compute-indirect with Standard. Each run recorded 250 playing, 250 paused and 35 transition frames, 137,000 of 137,000 measured members compacted and zero missing or fallback frames.

**Verification limits.** The application library passed 167 non-ignored tests. The CLI passed 32 tests with the feature and 32 without. Formatting, release checks and non-strict Clippy with `--no-deps` passed. The profile comparisons used the feature-enabled executable on one adapter. A real lower-capability adapter, continuous interactive F7 switching and F12 file capture still need separate review. Strict Clippy with dependencies is blocked by existing findings, including `map().unwrap_or_default()` in `rwr_catalog` and fixed-size `chunks_exact` tests in the renderer.

**Where the memory goes.** For the playing full grid, Ultra added 157 MiB on Vulkan and 151 MiB on DX12 relative to High. The largest reservation in [Ultra’s buffer layout](../../../crates/bevy_animated_pointclouds/src/render/raster/layout.rs) is the tile reference list. The catalogue probe reported 577,013 points. Reserving 64 four-byte IDs per point costs 140.9 MiB even when most points touch few tiles. Larger footprints use a shared overflow bin. Sources, posed centres and projected records add 48 bytes per point (26.4 MiB). These are gross capacities. The observed difference also includes High’s own allocations and allocator behaviour. The grid comparison had no private fade surface. For the 1,923-point cowboy the same ID reservation is just 0.47 MiB and Ultra used 8–14 MiB less than High.

**Review D decision.** Retain the gate for now. At promotion the preferred interactive default is Ultra on capable hardware with enough memory. High provides the requested Standard appearance at a cost. Against compacted Classic the full playing grid added 0.25 ms on Vulkan and 0.33 ms on DX12. Its full-view attachments and output added roughly 38–42 MiB. Ultra used 307–323 MiB on that grid and its frame time depended on the workload. Review single view and F7 LAB BENCH transitions interactively before promotion. Keep device coverage beyond this GPU, exact depth and ID readback, larger resolutions, F12 file parity and time-qualified CLI benchmarks as separate follow-ups.

## Stage 2.6 — Build Ultra into every release

**Recommendation · 28 December 2026 · `4400b68`.** Compile the existing rasteriser in ordinary application and plugin builds. Keep Ultra an explicit interactive choice through `--graphics ultra` or settings, with automatic submission only. Keep Auto on Low. Revisit preferring Ultra for eligible Auto views at [2.5D](#25d--review-promotion) after adaptive allocation and wider device qualification. [Plan 25 Stage 10](#stage-10-findings) can proceed independently.

**Evidence.** The [2.5 comparison](#25-results--based-on-1504829) on one RTX 5070 Ti showed a real trade-off. In the playing Vulkan full grid, High and Ultra took 2.12 and 2.09 ms median respectively, with 150 and 307 MiB peak allocated. For one playing character Ultra took 1.46 ms against High’s 2.18 ms. These are offscreen results at 800 × 600. [Plan 39](plan_00039_compute_camera_fade.md#review-log) closed the moving fade review. Neither study establishes an automatic choice for smaller GPUs.

**Build audit at `4400b68`.** `git grep` found 46 Rust lines mentioning the feature across 20 files, including 42 conditional compilation or selection checks. The [root feature](../../../Cargo.toml) forwarded to an empty [plugin feature](../../../crates/bevy_rwr_anim/Cargo.toml). Comparing `cargo metadata --offline --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc` with and without `--features compute-rasterisation` gave the same 377 package IDs. Only the two workspace packages changed enabled features. Measure startup and idle CPU cost separately in 2.6C.

### 2.6A — Remove the build switch

- [x] Record default and feature-enabled controls at the same revision. Follow the [billboard migration](#cargo-migration) and remove both Cargo feature names and their Rust branches together. Old build commands and downstream manifests naming the feature will need updating. Leave `static-dxc` and `visibility-probe` independent.
- [x] Make the [raster API](../../../crates/bevy_rwr_anim/src/lib.rs), status reports and tests available unconditionally. Preserve test-only guards. Audit [shader registration](../../../crates/bevy_animated_pointclouds/src/render/mod.rs), shared High contour imports and asset-only hosts. Check the extra [opacity scan](../../../crates/bevy_rwr_anim/src/point_pool.rs) at point upload and idle extraction and queue work.
- [x] Keep the [per-view admission checks](../../../crates/bevy_animated_pointclouds/src/render/raster.rs). A marked perspective camera needs 4× MSAA, RGBA16F, sampleable depth, subgroups, 64-bit atomics and adequate device limits. The original 2 GiB aggregate allowance rose to [3 GiB for 4K F12](plan_00025_compute_rasterisation.md#97g4--3-gib-ultra-budget). Pipelines queue after admission and scratch is allocated on demand. Verify no Ultra pipeline creation, scratch or dispatch for unmarked views. Preserve adding a camera or changing the budget after plugin startup.

#### 2.6A controls and implementation · `cbf54cd`

Before editing, ran `cargo build --release --locked --bin animatrwr --features static-dxc` and repeated with `--features static-dxc,compute-rasterisation`. Saved the executables, SHA-256 hashes, elapsed times and `view --help` under `target/ultra-27/cbf54cd/`. These are sequential local builds with cached dependencies. Compare binary sizes, not clean build times.

| Windows x64 control | Bytes | Ultra in help | SHA-256 prefix |
| --- | ---: | --- | --- |
| `default.exe` | 118,221,312 | No | `979CB37C5248` |
| `ultra.exe` | 118,565,888 | Yes | `4E072C7CED2A` |

The old feature added 336.5 KiB. This is a baseline for 2.6C. Both Cargo switches were removed without aliases. The application branches and their CLI tests moved together with the plugin so the new ordinary build can actually select Ultra. The old build-specific Fluent notice was removed from both locales. Auto still selects Low.

Point packing now records opacity in the same pass, using source alpha before rounding. A regression test checks that an almost opaque point (0.999) prevents admission without affecting a different allocation on the same page. Asset-only hosts embed the shared shaders without loading them. Render hosts register the shader libraries and inspect camera markers each frame. With no requests, preparation drops any previous view state and returns before reservation. A pipeline already used by Ultra can stay cached after camera removal.

**Verification · 28 December 2026.** Built the release plugin tests with `cargo test --release --locked -p bevy_rwr_anim --features bevy/statically-linked-dxc --lib --no-run`. The ordinary suite passed 299 tests with 227 ignored. Ran `camera_fade_recovery --ignored --nocapture` under the [39C supervisor settings](plan_00039_compute_camera_fade.md#39c-results--based-on-2f8c888) on Vulkan and DX12. Low, High and Ultra matched all six 15-position reference hashes. Each run passed both boundaries and memory recovery. Low and High had no raster pipeline set, routes or pass allocations, so there was no Ultra dispatch. Ultra accepted a camera added after startup, fell back on zero budget, matched the unmarked view and recovered after re-entry. Logs are under `target/ultra-27/cbf54cd/a-*`.

- `cargo test --locked -p animatrwr --lib --bin animatrwr` passed 250 tests with 31 ignored. `cargo test --locked -p bevy_rwr_anim --test playback` passed 14 including the expanded embedded-shader test.
- Workspace formatting, strict plugin library Clippy and `cargo check --locked -p bevy_rwr_anim --all-targets --features visibility-probe` passed. The public `GraphicsProfile::supported()` remains as a deprecated identity method for existing callers. Remove the old feature name from downstream manifests and commands.

### 2.6B — Keep selection explicit

- [x] Remove the [missing-build error](../../../src/cli/graphics.rs), [saved Ultra downgrade](../../../src/plugins/viewer/settings.rs), startup warning and settings menu gates alongside the Cargo branches in 2.6A.
- [x] Verify that a saved Ultra choice takes effect on launch, CLI overrides take precedence and device fallback never overwrites the file. Check the requested and active labels in the settings panel.
- [x] Keep High on hardware Standard, Ultra on compute Standard and explicit Ultra’s existing whole-view fallback with a reported reason. Check [viewer status](../../../src/plugins/viewer/camera.rs) and notices for pending, unsupported and recovered frames. Keep F12 on its compatibility route. Retain the Ultra rejection in timed benchmarks and Photographrwr pending [9.6C–D](plan_00025_compute_rasterisation.md#96c--verify-capture-and-export).
- [x] Update active commands, renderer documentation, examples, the saved Ultra migration note and affected CLI tests. Keep historical commands with their original revisions. The new interactive check is `cargo dev -- view soldier_cowboy_pink -a running --no-settings --graphics ultra`.

#### 2.6B results · based on `d6fe8f5`

**28 December 2026.** A saved Ultra launch selects compute rasterisation. Auto, Low, Medium and High overrides leave the original TOML intact. F10 separates the launch request, the completed frame and the saved preference. Only the active label follows fallback and recovery. The status consumers have read-only access to the reports and no settings write path. High stays labelled High when hardware Standard presents a private fade.

The viewer previously treated every Ultra fallback as pending. The log now tracks reason changes even when the fallback draw path stays the same. Both locales distinguish GPU limits, budget, unsupported views, shader failure, pending and incomplete frames. Brief warm-up stays quiet. Recovery clears the warning. Capture camera tests exclude both Standard camera markers and proximity effects. CLI tests reject Ultra for timed runs and all three export commands.

`cargo test --locked -p animatrwr --lib --bin animatrwr` passed 253 tests with 31 ignored. `cargo fmt --all --check` and `cargo check --locked -p animatrwr --all-targets` passed. Clippy reported no warnings on changed lines. Strict library and binary Clippy stopped on existing warnings in [pixel validation](../../../src/plugins/photographrwr/capture.rs#L386) and [capture setup](../../../src/plugins/photographrwr/mod.rs#L99). These checks used temporary settings, synthetic reports and camera components. Live GPU qualification and interactive review remain in 2.6C.

### 2.6C — Verify and review

- [x] Compare ordinary builds with the previous feature build for Ultra and with the previous default build for other profiles. Check locked builds, tests, formatting and Clippy, including standalone plugin, diagnostics and Windows static DXC. Record binary size, startup and idle costs separately from per-view GPU measurements.
- [x] Follow the [supervised workflow](../../skills/benchmark-lab-bench/SKILL.md). Compare existing hashes first on Vulkan and DX12. Cover an unmarked camera, solo and grid views, overlap, proximity, resize, two cameras, removal and re-entry. Exercise missing capabilities and a zero budget. Require complete fallback, no double draw and successful recovery via `VoxelRasterReport::matches_request()`. Report any hardware gaps.
- [x] Ask for interactive review of explicit and saved Ultra, switching to LAB BENCH with X, near-camera travel and F12. Confirm Low, Medium and High still work on their existing paths, including High’s F7 visibility controls.
- [x] Recheck the corrected F7 counts with `cargo dev -- view soldier_cowboy_pink -a running --no-settings --graphics high`. Toggle F7 to show counts, press X and leave part of the playing grid offscreen. Confirm the counts keep updating without pausing.
- [x] Reproduce the separate close-range warning with a fading cowboy in front of the panda. Check the submitted draw paths independently of F7.
- [x] Verify opaque-only counts during a fade, a notice when only fading characters remain and recovery when the camera moves away.

#### 2.6C results · `63fbe4a`

**Builds.** Repeated the 2.6A release command with `--features static-dxc`. The first link attempts failed with LNK1104. Retried with [Plan 25’s ATL directory](plan_00025_compute_rasterisation.md#35a-results) on the build process’s `LIB` path. The ordinary Windows x64 executable (`4DC6140EC952`) exposes Ultra in help and occupies 118,492,672 bytes, 265 KiB above the old default and 71.5 KiB below the old Ultra build. This comparison includes 2.6B’s viewer and translation edits. Both control hashes still matched their recorded digests.

**Locked checks.** Workspace formatting, all-target checking and tests passed (691 passed, 269 ignored). Checked the application with `static-dxc,visibility-probe` and the plugin with `visibility-probe` across all targets. Standalone plugin library tests passed 299 with 227 ignored. Catalogue tests without default features passed 21 with three ignored. Strict plugin library Clippy with `--no-deps` passed. The two [repository Clippy checks](../../../README.md#rust-and-clippy-checks) remain blocked by existing diagnostics, including assertions in hollowrwr and rwr_data, unused lint expectations in bevy_rwr_assets and `map().unwrap_or_default()` in rwr_catalog. The diagnostics build passed non-strict Clippy with warnings.

**Plugin · 28 December 2026.** RTX 5070 Ti, driver 617.42, Vulkan and DX12. The [39C sweep](plan_00039_compute_camera_fade.md#39c-results--based-on-2f8c888) matched all eight 15-position BLAKE3 hashes for Low, Medium direct, High and Ultra. A second partial character forced whole-view fallback. The zero-budget image matched the unmarked view and native rendering recovered.

Repeated [Plan 25’s plugin checks](plan_00025_compute_rasterisation.md#96b3d--connect-the-standalone-plugin) and [camera lifetimes](plan_00025_compute_rasterisation.md#96b3e--verify-camera-and-resource-lifetimes) using the ordinary 2.6A release test binary. Withholding packed atomics and subgroups independently produced one fallback draw, zero composites and the unmarked image. Both backends passed marker removal, asynchronous startup, resource recreation and simultaneous camera growth. The lifetime cases peaked 992 MiB above idle on Vulkan and 952 MiB on DX12. Both returned to zero live raster views.

For the offset cowboy, all eight 1080p hashes matched [the original camera manifest](../ref/plan_00025_96b3_camera.csv). The eight 320 × 180 hashes differed. Replaying just these cases on the retained Plan 39 feature build reproduced all eight candidate hashes. The difference predates removal of the Cargo feature. Preserve both reference sets.

**Viewer images.** Built the offscreen fixtures with `cargo test --release --locked -p animatrwr --lib --features static-dxc --no-run`. Used the [2.5 comparison](#25-results--based-on-1504829) at 800 × 600 with 4× MSAA and HDR on both APIs. Covered Medium, High and Ultra in solo, mixed, full, partial and restored views, plus High and Ultra proximity, overlap, embedded fallback, capture isolation, resize and budget recovery. Of 194 images, 50 matched the earlier manifest. The intervening changes include the 1 px exterior minimum and 15–30 unit fade. Replayed every group with differences against the `cbf54cd` build with `static-dxc,compute-rasterisation`. All 164 replayed images matched byte for byte, including all 144 differences. The SHA-256 inventory is in `experiments/ultra-27/63fbe4a/captures.csv`. Logs are under `target/ultra-27/63fbe4a/`. Missing capabilities were simulated on one physical adapter.

**Interactive review and F7.** The user confirmed explicit and saved Ultra, near-camera travel, X, F12, F10 and profile switching. On High, F7 changed mode but stayed on “Sampling visibility”. [The counter](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/live.rs) expected two instances per command. [The scan](../../../crates/bevy_animated_pointclouds/src/render/indirect/hybrid.rs) now passes its layer count into the asynchronous readback. Standard draws the body once and Classic draws twice. Tests cover both and reject mismatched commands.

The [playing partial grid test](../../../tests/voxel_submission/interactive.rs) ran under supervision on Vulkan and DX12 with `cargo test --locked --features static-dxc --test voxel_submission --no-run` and the executable filtered to `playing_partial_grid --ignored --nocapture`. On the final build the visible count varied between 120 and 127 characters across 120 observed frames per backend. Vulkan produced eight distinct readings and DX12 nine, with zero missing frames. Formatting, strict plugin library Clippy, workspace all-target checks and all 691 workspace tests passed again. The user confirmed the sampling fix in High and reported “Visibility unavailable · fallback” when approaching a character in LAB BENCH. Investigate this separately.

**Close-range F7 follow-up · `199162d`.** At 22.5 units, the supervised Vulkan viewer submitted the fading cowboy as a private surface and compacted the opaque panda. Both commands completed with no reported issue. F7 required every character to use the same indirect path, so it displayed “Fallback”. The same warning appeared with only the cowboy visible. The 16 px cutoff concerns individual large billboards and did not cause this warning.

The user chose opaque counts with a fade exclusion and a dedicated notice for fade-only views. Keep strict path checks for benchmarks. Invalidate the sampled count when the view enters or leaves a fade. The [offscreen regression](../../../src/plugins/viewer/tests/offscreen/colour/raster.rs) ran under supervision with `RWR_VIEW_PROFILE=high`, `RWR_CAMERA_HDR=1` and `raster_fade_visibility --ignored --nocapture` on the static DXC application library test binary. Both backends agreed at each step. Logs are under `target/ultra-27/199162d/`.

| Camera and characters | High F7 result |
| --- | --- |
| 35 units, cowboy and panda | 3,905 retained / 4,837 submitted |
| 22.5 units, fading cowboy and opaque panda | 2,517 retained / 2,914 submitted · Fading characters excluded |
| 22.5 units, fading cowboy alone | Only fading characters visible |
| 10 units, hidden cowboy alone | 0 retained / 0 submitted |
| Return to 35 units with both | Original counts restored |

The user confirmed the close-range fix in the viewer. The application and plugin library suites passed 213 and 299 tests respectively. Workspace formatting, all-target checking and strict plugin library Clippy passed. The existing workspace lint findings above remain open.

**Startup and idle overhead.** Compared the release executables at `cbf54cd` and `63fbe4a` with F7 off. Ran four alternating pairs of supervised Vulkan `benchmark --preset standard --grid full --headless --package game/vanilla --skeleton off --graphics low --submission direct` launches. Here Ultra is idle while Low renders 274 models. Measured from process launch to the first supervisor timing request, before the first frame. Sampled aggregate Windows process CPU time across 348–461 steady paused frames per run.

| Median of four runs | Previous default | Ordinary build |
| --- | ---: | ---: |
| Startup wall time | 865 ms | 878 ms |
| Startup CPU time | 844 ms | 836 ms |
| Paused CPU time per frame | 1.52 ms | 1.62 ms |

The first launch of each executable took about 1.4 s. Paused CPU samples spanned 1.44–1.65 ms and 1.34–1.73 ms respectively. These whole-process samples cannot isolate the cost of checking camera markers. In a separate `Compare-LabBench.ps1 -Supervised -RenderPath vertex-direct -Preset quick -Pairs 4` run, median frame deltas were −0.191 ms playing and −0.015 ms paused, within the A/A variation of 0.230 and 0.262 ms. No clear frame-time regression or speedup. See `low-ab/summary.csv` and `cpu-*/cpu.json` under the local results directory.

**Active views.** Both default builds completed supervised full-grid Quick benchmarks for Medium and High on both APIs. Compared Ultra with the previous feature build separately using `raster_intervals` at 800 × 600. Each cell below averages two run medians in opposite build order, 120 offscreen host updates per state. Times include the host. Peak device allocations matched across builds to 0.1 MiB in every state. These measurements precede the diagnostic-only F7 correction.

| API and scene | Playing ms, feature → ordinary | Paused ms, feature → ordinary | Peak allocation |
| --- | ---: | ---: | ---: |
| Vulkan solo | 1.450 → 1.484 | 1.459 → 1.408 | 125.6 MiB |
| Vulkan full | 1.971 → 1.985 | 2.104 → 1.894 | 306.6 MiB |
| Vulkan partial | 2.083 → 2.164 | 2.014 → 1.997 | 247.2 MiB |
| DX12 solo | 1.739 → 1.722 | 1.617 → 1.675 | 142.4 MiB |
| DX12 full | 2.301 → 2.311 | 2.166 → 2.172 | 323.1 MiB |
| DX12 partial | 2.488 → 2.608 | 2.243 → 2.266 | 263.8 MiB |

Recheck moving partial grids during performance qualification. The two-run increases of 0.081 ms on Vulkan and 0.120 ms on DX12 warrant a longer paired comparison with an A/A control before attributing them to the build change.

**Review 2.6 signed off** — Retain unconditional build availability with explicit Ultra and Auto on Low. [Renderer research cleanup](plan_00042_renderer_research_cleanup.md) is complete. Keep Auto promotion, strict Ultra timings, native exports and a separate renderer crate as independent decisions.

## Stage 1 — Define the strategy contract

- [x] Keep existing `VoxelAnimPlugin` hosts working. Sketch a separate `VoxelRenderPreferences` resource with independent strategy and submission choices. Preserve [`VoxelRenderSettings`](../../../crates/bevy_rwr_anim/src/appearance.rs) for skinning bypass and bone colours. Map CLI profiles in animatrwr. Keep Clap, profile labels and UI out of the plugin.
- [x] Specify how to compile all three verified paths into a standard animatrwr build. Document the original standalone vertex-only build and the subsequent [Cargo migration](#cargo-migration).
- [x] Compare a device-wide preference with optional view overrides for diagnostics and offscreen captures. Start with one host preference, resolve view constraints separately and keep the strategy stable during a sequence. Defer live switching and automatic workload heuristics.
- [x] Separate **requested**, **available** and **active** paths. Report the effective strategy, submission mode and fallback reason on changes and in benchmark metadata. For strict comparisons, wait for warm-up with a timeout and fail clearly if the requested path cannot run. Exclude fallback frames from claims about that path.
- [x] Define which guarantees every path must honour. Include animation time, frozen F12 poses, visibility, point colours, outlines, depth, MSAA and transparent PNG edges. If an effect only exists on one path, make unsupported behaviour explicit.

### Startup and public API

**Design at `aac2e80`.** [7B.3](plan_00018_voxel_rendering.md#7b3--measure-and-review) found no repeatable benefit from compute on the RTX 5070 Ti. The grid retained 9 MB of centres after exit. Start Auto on vertex/direct even when all features and device capabilities are available. Keep profile names and Auto policy in animatrwr. The plugin only needs a concrete request.

Keep [`VoxelAnimPlugin`](../../../crates/bevy_rwr_anim/src/lib.rs) as a unit plugin. In the following API sketch, the constructor rejects vertex + indirect with a typed error before Bevy starts. Keep the fields private so struct literals cannot bypass validation. Device support is a separate check.

```rust
pub enum VoxelRenderStrategy { VertexBillboards, ComputeBillboards }
pub enum VoxelSubmission { Direct, CpuIndirect }
pub enum VoxelFallback { Allow, RequireRequested }

#[derive(Resource)]
pub struct VoxelRenderPreferences {
    strategy: VoxelRenderStrategy,
    submission: VoxelSubmission,
    fallback: VoxelFallback,
}

// Standalone host opting into CPU-built indirect draws.
let preferences = VoxelRenderPreferences::try_new(
    VoxelRenderStrategy::ComputeBillboards,
    VoxelSubmission::CpuIndirect,
    VoxelFallback::Allow,
)?;
app.insert_resource(preferences).add_plugins(VoxelAnimPlugin);
```

- `Default` requests vertex/direct with fallback allowed. Initialise only if absent in the private render plugin. Snapshot preferences at plugin setup, before the first GPU resource initialisation. Leave `VoxelPlaybackPlugin`, spawn calls, `VoxelRenderSettings` and rotation settings independent. Expose the new types at the crate root.
- Add shared graphics arguments in [the CLI](../../../src/cli/common.rs). Preserve the user's original choices in application metadata. Insert preferences before [windowed or offscreen viewer setup](../../../src/main.rs) and [Photographrwr startup](../../../src/plugins/photographrwr/shutdown.rs). Keep existing headless entry points as defaulting wrappers around a configurable entry point. Leave package commands GPU-free.

| Requested graphics | Submission auto or direct | Submission indirect |
| --- | --- | --- |
| Omitted, auto or low | Vertex/direct | Reject and suggest `--graphics medium --submission indirect` |
| Medium | Compute/direct | Compute/CPU-indirect |

### Cargo migration

**`bevy_voxel_anim` 0.5.0.** [Plan 18 · 7A.5](plan_00018_voxel_rendering.md#7a5--make-billboard-paths-permanent) supersedes the standalone build decision at Checkpoint A. All four paths compile together. Remove the two Cargo feature names below and any match arm for `VoxelRenderIssue::NotCompiled`. The default remains vertex/direct. For compute or indirect draws, set [startup preferences](../../../crates/bevy_rwr_anim/docs/render-architecture.md#where-skinning-runs) before adding the plugin. Device capabilities, camera restrictions and fallback policy still apply.

**Historical Stage 2 build matrix · 0.4.0 before GPU-built submission.** The [plugin manifest](../../../crates/bevy_rwr_anim/Cargo.toml) kept the original feature names during the transition to runtime selection.

| Build | Compiled capabilities | Stage 2 selection |
| --- | --- | --- |
| Standard [animatrwr dependency](../../../Cargo.toml) | Enable `experimental-multi-draw` on `bevy_voxel_anim` to include all three paths | Default invocation stays vertex/direct. Use the flags above for experiments. |
| Standalone plugin without features | Vertex/direct | No host changes. Check separately with `cargo test --locked -p bevy_voxel_anim --no-default-features` to avoid application feature unification. |
| Standalone with `experimental-compute-skinning` | Adds compute/direct | Insert compute/direct preferences before adding the plugin. |
| Standalone with `experimental-multi-draw` | Adds both compute paths | Insert compute/CPU-indirect preferences as above. |

**Stage 2 behaviour change.** Features enabled code without selecting it. Cargo can unify features across unrelated dependants, so inferring host intent from a feature would make Auto unreliable. Keep previous two-binary reports readable.

Gate work at [registration](../../../crates/bevy_animated_pointclouds/src/render/mod.rs), [pipeline creation](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs), [queueing](../../../crates/bevy_animated_pointclouds/src/render/queue.rs) and [submission](../../../crates/bevy_animated_pointclouds/src/render/draw.rs). The compiled draw command currently requires compute resources even when it will draw directly. Use a vertex-only draw command or optional state for disabled paths. Low must never queue posed pipelines, allocate centre buffers or dispatch. Compute/direct skips indirect lookups, grouping and uploads. Test these invariants in the all-features application.

### Device and view selection

A single global path is simple but misses camera restrictions. Fully independent camera strategies could duplicate skinning work and make F12 disagree with the viewer. **Use one startup preference per host and resolve eligibility per view.** Share a single posed-centre union when needed. Defer public per-camera overrides, live changes and automatic tuning.

1. Resolve compiled paths against the enabled render device. Check [vertex storage and row limits](../../../crates/bevy_animated_pointclouds/src/render/instances.rs), [compute and centre limits](../../../crates/bevy_animated_pointclouds/src/render/skinning.rs) and [indirect support](../../../crates/bevy_animated_pointclouds/src/render/indirect.rs). Report native, possible emulation or direct-only. CPU-counted indirect permits possible emulation with that label. Re-evaluate on device recreation and invalidate old bindings, prepared batches and reports.
2. Check the current visible union, page and pose bindings, dispatch limits and each view's pipeline, target format and MSAA. `NoIndirectDrawing` rules out indirect for that view alone. A changed camera must not downgrade unrelated views. If union preparation fails, discard the whole stale or incomplete result.
3. When fallback is allowed, prefer compute/direct over vertex/direct after an indirect failure. Use vertex/direct only if its own inputs and pipeline are ready. Missing shared assets stay pending. Report a terminal error if no supported path remains. A partially submitted run cannot be replayed safely. Record actual mixed frames and never draw a submitted member twice.

```mermaid
flowchart TD
    A[Host preference and compiled strategies] --> B{Device, format and view supported?}
    B -->|No| C[Try a compatible fallback or report a strict failure]
    B -->|Yes| D{Resources ready for this frame?}
    D -->|No| E[Wait for strict capture or use a complete fallback]
    D -->|Yes| F{Rendering strategy}
    F -->|Billboards| G[Vertex or compute skinning]
    G --> H[Choose eligible direct or indirect submission]
    F -->|Compute raster| I[Resolve samples and compose this view]
    H --> J[Record the actual path]
    I --> J
```

### Evidence from each rendered view

| State | Owner and meaning |
| --- | --- |
| Requested | The host retains the original flags and the concrete preferences, even after fallback. |
| Available | The render world reports compiled paths, enabled device features, limits and per-view restrictions. Distinguish permanently unavailable, temporarily pending and ready. |
| Active | Record what the render commands actually submitted for the view. Count logical members under vertex/direct, compute/direct and compute/CPU-indirect. Record missing draws, API calls, dispatch versus reuse and a typed reason for any deviation. |

Publish a small read-only `VoxelRenderStatus` resource in the main world. Match each completed report to its camera, device generation and extracted frame. Transfer the previous render's results during extraction, as [capture readiness](../../../src/plugins/photographrwr/capture.rs) already does. Count direct draws after submission and indirect members once at the leader. Compare against expected visible billboards per view, including ones skipped before submission. Distinguish empty, incomplete and mixed frames. An empty view cannot prove a path was used.

Use typed reasons such as missing feature, device limit, view restriction, pipeline pending or failed, missing binding and argument overflow. Log changes only. Keep localisation and user feedback in animatrwr. Preserve underlying errors where available. Avoid per-draw logging and per-frame CPU readback of GPU buffers.

| Consumer | Acceptance and recovery |
| --- | --- |
| Viewer and interactive LAB BENCH | Allow fallback. Suppress transient startup notices. Show one localised notification when a downgrade persists or a capability is missing. Deduplicate by effective path and cause. |
| Timed LAB BENCH | Require the resolved path even for Auto. Warm up before sampling. Tag reports by phase and frame so render lag cannot credit a previous phase. Reject missing, partial, mixed or fallback samples and drain outstanding reports before success. Keep transition windows intact and report failures separately. |
| CLI photographs | Require the resolved path before readback. Extend [capture acknowledgement](../../../crates/bevy_rwr_anim/src/snapshot.rs) to match the current view, billboard, frame and actual path. Verify the captured frame itself before writing. Pin that path through a sequence or catalogue. A skeleton-only export has no voxel draw and reports the path as inapplicable. |
| F12 | Freeze the live pose, appearance and effective skinning path. Resolve submission for the capture camera separately, allowing direct instead of indirect. Wait or report failure if the frozen strategy cannot render. Preserve the live scene. |

Fail permanent incompatibilities immediately. For pending resources, enforce a 30-second readiness limit within the existing [benchmark watchdog](../../../src/main.rs) and [capture deadlines](../../../src/plugins/photographrwr/shutdown.rs). Never extend these deadlines on each retry. A failed strict run returns a non-zero status and identifies the request, actual path if known and reason.

Keep the timing CSV intact. Add English metadata with the requested profile and submission, resolved and observed paths, indirect support, fallback and missing counts per phase. Update [the report parser](../../../scripts/benchmark/Report.ps1) to reject invalid comparisons even when capability logs look correct. Keep A/A and A/B controls matched on workload, verify both requested and observed differences and retain the old parser for historical reports.

### Shared rendering guarantees

- Sample the same CPU pose at the same animation time, including blends, bypass, independent characters sharing a model and frozen snapshots. Preserve pose and character slot identity across sparse tables and pooled pages.
- Respect animated bounds, camera layers, per-view visibility and depth-tie ordering. Produce the surface and outline once, using two billboard layers for Classic or one main surface followed by screen-space contours for Standard. Keep point and bone colours, widths, depth bias, depth writes, MSAA, transparent edges and UI exclusions consistent.
- Compare each migrated path against its own pre-migration images first. Cross-check all eight scenes, F12 and transparent exports. Keep exact comparisons. The [7B.3](plan_00018_voxel_rendering.md#7b3--measure-and-review) side-view pixel at (203, 216) is a known discrepancy to investigate, never a blanket tolerance. Report unsupported effects explicitly.

**Checkpoint A · Approved** — All five design decisions are signed off. Stage 2 implements and verifies the contract.

| Decision | Approved policy |
| --- | --- |
| What ships? | One application binary with vertex/direct, compute/direct and compute/CPU-indirect. Retain an optional minimal vertex-only build for standalone plugin users. |
| What starts? | Auto selects vertex/direct. Keep indirect opt-in. Collect evidence before promoting either optimisation automatically. |
| When can users select a path? | Choose the profile and independent `--submission` setting at startup. Defer live switching. |
| What happens when a path is unavailable? | In the viewer, fall back from indirect to direct, then from compute to vertex if supported. Show one notification explaining the fallback. For explicit benchmark and CLI export requests, wait through bounded warmup, then fail on unavailable or mixed paths. |
| How are captures handled? | Keep the selected strategy stable across a sequence. F12 follows the live pose and effective strategy, with submission resolved for the capture view. |

## Stage 2 — Select and verify billboard paths

- [x] Add `VoxelRenderPreferences` without changing `VoxelAnimPlugin` construction. Test default vertex/direct selection and rejection of vertex/indirect. Apply the [Cargo migration](#cargo-migration) so features control availability independently of startup preferences.
- [x] Extract a small, testable selection function from the existing [compute limits](../../../crates/bevy_animated_pointclouds/src/render/skinning.rs) and [dispatch checks](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs). Test synthetic capabilities as well as available adapters. Vertex billboards still need vertex-stage storage and sufficient binding sizes. Avoid promising universal low-end support.
- [x] Exercise each path from one binary, plus a minimal standalone plugin build. Verify that unselected paths allocate no optional buffers or issue work. Check missing compute, workgroup and storage limits, oversized visible unions, delayed pipeline readiness, missing bindings and device recreation. Never consume a partially prepared or stale set of centres.
- [x] Apply the [6D eligibility rules](plan_00018_voxel_rendering.md#6d1--check-indirect-draw-eligibility) per view. Distinguish direct-only, possible emulation and guaranteed native support. Honour `NoIndirectDrawing`. Keep direct compute billboards available when batching fails.
- [x] Preserve the mapping from character slot to point range and pose, independently of command order. Test sparse slots, multiple pages, two characters sharing a model at different times, simultaneous cameras and live plus frozen poses. Check each visible character contributes exactly once per view.
- [x] Wire the agreed startup flags into all three hosts. Test defaults, incompatible combinations and fallback reasons. Confirm that the viewer still works without arguments and package commands need no renderer.
- [x] Publish read-only `VoxelRenderStatus` reports per view. Test viewer fallback notifications, strict benchmark and export failures, the 30-second readiness limit and [matching the actual submitted frame](#evidence-from-each-rendered-view).
- [x] Extend [benchmark reports](../../../scripts/benchmark/Report.ps1) and [comparison controls](../../../scripts/Compare-LabBench.ps1) for same-binary A/B runs. Record requested and actual paths, allow only the declared difference, and reject unexpected fallback during sampling. Retain the current two-binary workflow and test rejection cases.
- [x] Reuse [LAB BENCH](../../skills/benchmark-lab-bench/SKILL.md) and [Photographrwr](../../skills/photographrwr/SKILL.md) checks. Compare each path with its pre-migration counterpart. Check the eight outline scenes, F12 and transparent exports. Record playing and paused timings, peak storage, submissions, build cost and real versus simulated hardware coverage.

**Checkpoint B · Approved** — Keep Auto on vertex/direct and retain both compute paths as startup options. Use this submission contract for [Plan 18, 7A](plan_00018_voxel_rendering.md#stage-7a--gpu-built-indirect-commands-and-counts) before continuing the remaining research.

### Stage 2 evidence · Working tree based on `9a88d13`

**Startup.** [Graphics flags](../../../src/cli/graphics.rs) resolve before starting Bevy. The standard binary includes all three paths. [Startup preferences](../../../crates/bevy_rwr_anim/src/strategy.rs) are independent of feature unification. A standalone plugin can still compile without either feature. [Camera reports](../../../crates/bevy_animated_pointclouds/src/render/status.rs) count recorded commands and logical members against visible billboards. These are CPU submission counts. They cannot prove GPU completion or driver behaviour.

**Adapter and workload.** Windows, Vulkan, RTX 5070 Ti, NVIDIA 617.42, native multi-draw support. Used `game/vanilla`, `running`, 266 models and 562,442 points, local transport 150°–175°, 800 × 600, 4× MSAA and no skeleton. Rebuild with `cargo build --release --locked -p animatrwr --bin animatrwr --example outline_references`. The first incremental release build took 4 min 10 s with concurrent test builds. Its application binary grew from 92.17 MB to 92.36 MB relative to the saved vertex build. These are local observations, not a clean build comparison.

**Submission.** Each Standard run verified 500 playing, 500 paused and 105 transition frames. No sampled or transition frame fell back or missed a visible member. The table counts calls and work for the 1,000 steady frames only. Extra storage covers the peak logical buffer payload in the single-camera grid, excluding allocator overhead. All paths shared 4,696,144 bytes of point and index payload.

| Strategy | Logical members | Calls | Dispatches / reused frames | Additional storage |
| --- | ---: | ---: | ---: | ---: |
| Vertex/direct | 266,000 | 266,000 | 0 / 0 | 0 |
| Compute/direct | 266,000 | 266,000 | 500 / 500 | 9.004 MB |
| Compute/indirect | 266,000 | 1,000 | 500 / 500 | 9.010 MB |

Separate Quick traces confirmed no centre allocation on Low. Both compute paths reached 562,442 centres at 16 bytes each, plus 266 jobs and offsets at 20 bytes combined per character. Only indirect uploaded the additional 5,320 bytes of indexed arguments. Empty bookkeeping resources can still exist when their GPU work is disabled.

**Timings.** Ran [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) with `-Preset standard -Pairs 4` for each row. Each comparison used eight A/A processes then eight A/B processes in alternating order. Use `-Baseline` and `-Candidate` for the saved vertex build against Auto. For the other rows supply the same new binary once and set `-BaselinePath` and `-CandidatePath`. Local evidence is under `target/render-selection/9a88d13/{overhead,vc,ci}/`. Values are median paired changes in frame time, B minus A, followed by the largest absolute A/A difference. Positive is slower.

| A → B | Playing change / noise | Paused change / noise |
| --- | ---: | ---: |
| Saved vertex → Auto | +0.0295 / 0.101 ms | −0.0005 / 0.042 ms |
| Vertex/direct → compute/direct | +0.081 / 0.054 ms | +0.001 / 0.037 ms |
| Compute/direct → compute/indirect | −0.007 / 0.061 ms | +0.022 / 0.116 ms |

Compute/direct took longer while playing in all four pairs. The other differences were within control variation. Keep Auto on vertex/direct. The reduced call count alone does not justify automatic promotion. These results cover one headless full-grid workload. The timings preceded the final diagnostic logging and F12 readiness refinements.

**Images.** Ran `outline_references --output <dir>` with each explicit path and used `--compare` against the [7B.3](plan_00018_voxel_rendering.md#7b3--measure-and-review) vertex and compute references and the [6D.5](plan_00018_voxel_rendering.md#6d5--compare-direct-and-indirect-submission) indirect references. All 24 same-path comparisons were exact. Both compute versions matched each other. Vertex versus compute retained the single side-view difference at (203, 216), maximum channel change 9. Its cause remains open and the comparator still rejects it. Each `render shot soldier_agent_female -a running -t 0.1 -s 512x512` export matched its own transparent reference byte for byte. All three `render sequence costume_panda -a running --fps 12 -s 256x256` exports produced the same seven frames.

**Verification and limitations.** The adapter-backed suite passed 14 plugin checks, including new device resources, temporary pipeline loss and missing bindings. A separate test compared direct and indirect images on the moving and culled grid using `NoIndirectDrawing`. Both F12 tests and five headless export checks passed. Requiring an active path at keypress initially broke early F12 requests. Freeze the pose immediately, use the available strategy while the first draw is pending and check the actual capture before accepting the pixels. Skeleton-only exports report `voxel_path=n/a`.

Reduced storage and workgroup limits, absent compute, incomplete reports, fallback notifications, device generation changes during sampling and deadlines were tested synthetically. The device test initialised two devices in succession. It did not induce driver loss. No physical low-end or emulating adapter was available. [Offline report fixtures](../../../scripts/benchmark/Test-Report.ps1) exercise legacy data, explicit paths, wrong requests, incomplete reports, invalid counts and fallback.

**Interactive regression checklist.** Run `cargo dev`, `cargo dev -- view --graphics medium` and `cargo dev -- view --graphics medium --submission indirect`. In each, inspect animation, outlines and F12 in single view, then enter and leave LAB BENCH with X.

**Automated checks.** Passed `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, `cargo test --workspace --locked` (337 passed), both [strict Clippy checks](../../../README.md#rust-and-clippy-checks) and `scripts/benchmark/Test-Report.ps1`. The standalone vertex-only test run passed 68 checks and the compute-only all-target build passed. The final release binary also completed a one-pair Quick partial-grid comparison with 86,348 indirect members in 500 calls. Use this as a culling smoke check only.

## Stage 3 — Prove typed point and pose formats

The approved work has three objectives.

1. **Independent inputs (3A–D).** Draw a static cloud and independently animated instances without game discovery, model XML, clips or viewer systems.
2. **One renderer (3E–H).** Prove compatible formats can share a view, depth competition, contours and ordered transparency. Specialise only the work that depends on the source format.
3. **A usable Rust boundary (3I).** Compare the typed interface with a private enum using the same fixtures. Decide what another host can safely supply.

### Stage 10 findings

**[Plan 25 Checkpoint E](plan_00025_compute_rasterisation.md#checkpoint-e--integration-and-reuse) · Handover approved.** Ultra now ships as an explicit option. Enhanced outlines and High visibility now provide the controls for the [fixtures](#fixtures-and-checks). Use the [integrated measurements](plan_00025_compute_rasterisation.md#96d--measure-the-integrated-route) and [capture and budget limits](plan_00025_compute_rasterisation.md#97g4--production-verification) as controls. When comparing staged and fused skinning, report camera attachment bytes separately from compute scratch. Revisit Auto only with representative hardware and frame-time tails.

**Deferred experiments from Plan 25.** Revisit [analytical coverage](plan_00025_compute_rasterisation.md#stage-4e--analytical-coverage-for-screen-aligned-billboards), [full-precision effects](plan_00025_compute_rasterisation.md#b--optional-full-precision-storage) or [distance-based reduction](plan_00025_compute_rasterisation.md#7e--explore-distance-based-reduction) if a new format needs them. Profile before reopening [local sharing](plan_00025_compute_rasterisation.md#6e--test-local-sharing-and-selective-caching), [binning](plan_00025_compute_rasterisation.md#binning-experiments) or [candidate caching](plan_00025_compute_rasterisation.md#8d7--f--cache-candidate-batches). Keep [larger stress tiers](plan_00025_compute_rasterisation.md#8e--probe-higher-tiers-where-safe) deferred.

**[Plan 25 · Stage 10](plan_00025_compute_rasterisation.md#stage-10--evaluate-a-reusable-renderer) · Source review at `4400b68`.** Keep the first boundary private inside `bevy_voxel_anim`. A host should supply already validated data and retain the resources until the last consuming frame completes. The renderer should own GPU preparation and view composition.

| Boundary | Smallest proposed input or output | Current constraint |
| --- | --- | --- |
| Point data | Immutable page, range, layout and optional chunk origin | [VoxelPoint8](../../../crates/bevy_animated_pointclouds/src/shaders/formats/voxel8.wesl) packs three −256…255 coordinates, five bone bits and linear RGBA8. A chunk origin extends world reach while retaining integer precision within a chunk. Fractional local positions need a scale or a different decoder. |
| Animation | Optional pose page, layout and slot per instance | [Pose](../../../crates/bevy_rwr_anim/src/poses.rs) uses 17 matrices. A separate 32-matrix stride fits the same five-bit indices. A 64-bone layout needs wider addressing. A static cloud should omit pose storage and skinning. |
| Instance | Stable identity for depth ties, transform, conservative bounds, appearance and point range | [Partitioning](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) consumes billboard entities, cloud instance rows, opaque source points and layout-specific page groups. It validates slots against the concrete pose stride. |
| View | Projection, viewport, sample count, depth input, effects and shared budget | Preserve all-or-nothing camera ownership, per-view fallback and replacement accounting. Partial actors have independent passes with ordered composition on eligible cameras. |
| Output | Composed colour, depth and completion report for that camera and frame | [Presentation](../../../crates/bevy_animated_pointclouds/src/render/raster/pass.rs) runs inside Bevy. Keep winner textures and scratch private. Expose intermediate textures only when another consumer needs them. |

### 3A — Name the renderer data

Start with a behavioural baseline and a mechanical rename. Keep character terminology in RWR playback, viewer UI and examples about characters. Preserve public API names, diagnostics consumed by tooling and historical measurements.

| Current internal name | Proposed name | Meaning |
| --- | --- | --- |
| `Character` | `GpuCloudInstance` | Packed 64-byte transform, point offset, appearance and pose reference |
| `CharacterTable` | `CloudInstanceTable` | Render-entity mapping, reusable rows, dirty writes and GPU binding |
| `CharacterDraw` | `CloudDrawBinding` | Bound table, hardware instance range and pose slot for a draw |
| `CharacterSlot` | `CloudInstanceSlot` | Index into the instance table where that is its actual role |
| `render/characters.rs` | `render/instances.rs` | Table implementation and associated tests |

- [x] Trace [extraction](../../../crates/bevy_animated_pointclouds/src/render/mod.rs), the [table](../../../crates/bevy_animated_pointclouds/src/render/instances.rs), [Ultra preparation](../../../crates/bevy_animated_pointclouds/src/render/raster/pass.rs), Rust/WESL mirrors, diagnostic shaders, tests, docs and the crate guide. Check each slot's meaning before renaming it.
- [x] Distinguish stable host identity, recyclable instance row, pose page and slot, Classic hardware instance index, camera-local draw index and winner rank. Ultra reads extracted rows to build its own draw records. Two Classic hardware instances still represent one logical cloud.
- [x] Preserve row packing, shader offsets, binding numbers, stable tie order, free-slot reuse, dirty-range merging and frozen snapshots. Compare layout tests and existing image hashes before changing representation.
- [x] Inventory the 17-matrix assumptions in asset validation, CPU bounds and pose evaluation, [pose storage](../../../crates/bevy_rwr_anim/src/poses.rs), `MeshTag`, [vertex skinning](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl), [compute skinning](../../../crates/bevy_animated_pointclouds/src/skin_centres.wesl), Ultra admission and capture. Separate matrix stride from palette size, packed flag offsets and the five-bit bone index in each point.

**Review 3A** — Confirm the rename preserves the GPU contract. Keep 17 as the RWR compatibility limit. [Plan 20](../plan_00020_extended_voxel_rigs.md#pose-table-design) owns extended loading, CPU playback, bounds and public migration. [3D](#3d--supply-independent-poses) tests the renderer side with supplied matrices. Feed its results back to Plan 20 before implementing production tables there.

#### 3A inventory

The [slot guide](../../../crates/bevy_rwr_anim/docs/render-architecture.md#which-slot-identifies-a-cloud) distinguishes host identity, storage, pose and per-view addressing. The private `CloudDrawBinding` supplies the table binding, hardware instance range and pose slot. The public visibility probe’s `CharacterDraw` is a distinct diagnostic record. Preserve that API, the CPU culling fixture and RWR terminology outside the renderer.

| Boundary | Current dependency | Implication for 3B–D |
| --- | --- | --- |
| [RWR model](../../../crates/bevy_rwr_assets/src/model.rs) and [cache](../../../crates/bevy_rwr_anim/src/cache.rs) | Prefix validation, retained sticks and rest arrays use `MAX_BONES`. | Keep 17 for RWR. Supply synthetic matrices directly in 3D. |
| [Playback](../../../crates/bevy_rwr_anim/src/components.rs), [bounds](../../../crates/bevy_rwr_anim/src/bounds.rs) and [culling](../../../crates/bevy_rwr_anim/src/animation/culling.rs) | Bone and skin arrays, per-bone boxes and conservative offsets assume the same capacity. | Require conservative bounds from the fixture. Plan 20 must extend all three before admitting larger RWR rigs. |
| [Packing](../../../crates/bevy_rwr_anim/src/point_buffer.rs) and [colour](../../../crates/bevy_animated_pointclouds/src/shaders/common/colour.wesl) | Five bits encode indices 0–31. The palette has explicit colours for 0–15 and defaults to white. F7’s modulo 17 is a colour cycle. | Validate actual rig length before packing. Use distinct transforms to check bones 16, 17 and 31. Decide extended debug colours separately. |
| [Pose upload](../../../crates/bevy_rwr_anim/src/poses.rs) and [capture](../../../crates/bevy_rwr_anim/src/snapshot.rs) | `MeshTag` carries the local pose slot. A snapshot reads one typed row and rebinds it at slot zero. | Retain the page and stride through capture. Make the pose input optional for static geometry. |
| [Bindings](../../../crates/bevy_animated_pointclouds/src/render/bindings.rs), [draw](../../../crates/bevy_animated_pointclouds/src/render/draw.rs) and [Ultra admission](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) | Range checks use the 1,088-byte Rust pose. At 3A Ultra expected a shared page pair. See 3G for the grouped path. Both vertex and compute skinning index arrays of 17 matrices. | Match the bound page to its shader stride and range checks. Test slot one in both tables. The 16-bit pose slot, palette flag at bit 16 and bias shift of 17 stay unchanged. |

#### 3A verification · working tree over `5f3653e`

- `cargo test --release --locked -p bevy_voxel_anim --lib --features bevy/statically-linked-dxc` via the built test executable passed 304 tests with 148 ignored by default. The [two-row check](../../../crates/bevy_rwr_anim/src/render/instances/tests.rs) compares encoded bytes, shader fields and the 64-byte read-only binding. On Vulkan and DX12, explicitly ran the five `gpu_instance_table_` tests and two skinning tests covering frozen poses and recycled visibility slots. All seven passed on each backend.
- Reused [Plan 34’s comparisons](../plan_00034_voxel_visibility_optimisation.md#3g--qualify-fades-and-captures) with fresh static-DXC release builds. Local `target/typed-point-and-pose/5f3653e/3a/verify.py` ran `library`, `viewer` and `photos` separately. All 60 supervised jobs passed across Vulkan and DX12. The 58 decoded PNGs (Low Classic, High and Ultra F12 and CLI) and 28 raw viewer frames matched their respective references. No interactive review or performance measurements.
- `cargo fmt --all --check`, strict library Clippy with and without `visibility-probe`, `cargo check --locked -p bevy_voxel_anim --tests --features visibility-probe` and `git diff --check` passed. The optional probe test build was compile-only.

### 3B — Describe a cloud

Use a temporary, borrowed description during extraction. Keep the public plugin API, existing ECS ownership, 64-byte GPU row and rendering algorithms unchanged. Static drawing belongs to 3C and the 32-matrix trial to 3D.

#### 3B.1 — Define private cloud inputs

- [x] Sketch `CloudInput<'a>` with immutable geometry and range, deformation, transform and appearance. Identify where the stable owner and conservative bounds come from. Reuse Bevy’s existing transform, visibility and bounds data without duplicating persistent components.
- [x] Use a private enum to distinguish static geometry from an explicit pose page and local slot. Start with `VoxelPoint8` and the current 17-matrix layout. Keep camera state out of geometry and layout metadata outside `GpuCloudInstance`.

**3B.1 results · `c40bee4` plus prototype.** [CloudInput](../../../crates/bevy_animated_pointclouds/src/render/input.rs) borrows the allocation, transform and resolved appearance. The caller retains entity identity and Bevy supplies visibility using existing bounds. Static and matrix slot zero produced identical packed rows for the same allocation. Keep the deformation variant and page available independently for binding selection. Slot one matched the existing packer.

`cargo test --locked -p bevy_voxel_anim --lib` passed 305 tests with 148 ignored. `cargo fmt --all --check` and `cargo clippy --locked -p bevy_voxel_anim --lib --tests -- -D warnings` passed. No live rendering changed. GPU parity remains scheduled for 3B.5.

#### 3B.2 — Adapt RWR extraction

- [x] Map [existing draws](../../../crates/bevy_animated_pointclouds/src/render/extract.rs), `BillboardBuffers`, `MeshTag` and `SkinnedUniforms` into the description. Preserve live outline overrides, frozen appearance and pose selection.
- [x] Pack validated inputs into the existing instance row. Keep rows across temporary culling and clear stale draws when inputs disappear. A missing required pose remains an invalid animated draw. Only explicitly static inputs may omit a pose.

**3B.2 results · working tree over `c40bee4`.** [Extraction](../../../crates/bevy_animated_pointclouds/src/render/extract.rs) checks the point count and converts `MeshTag` to `u16` without truncation. [CloudInput](../../../crates/bevy_animated_pointclouds/src/render/input.rs) validates the selected row against its matrix page before packing. Only the fixture constructs static inputs. Existing buffer retention, visibility and bind group requests remain in place.

The [extraction tests](../../../crates/bevy_rwr_anim/src/render/extract/tests.rs) cover live versus frozen outline settings, slots 8 and 65,536 on an eight-row page, loss of the pose asset, point-count mismatch and temporary culling. `cargo test --locked -p bevy_voxel_anim --lib` passed 306 tests with 148 ignored. Formatting and strict library and test Clippy passed. Image comparisons remain scheduled for 3B.5.

#### 3B.3 — Retain geometry and optional poses

- [x] Separate borrowed inputs from resources retained by the render world. Keep strong ownership of the exact [point allocation](../../../crates/bevy_rwr_anim/src/point_pool.rs) and any selected pose page through the last consuming frame, including reload and capture readback.
- [x] Preserve binding reuse for current page pairs. Track layout and binding requirements during preparation. Route unsupported combinations through existing per-view fallback or explicit failure. Avoid dummy pose buffers.

**3B.3 results · working tree over `9cf0a89`.** [RetainedCloud](../../../crates/bevy_animated_pointclouds/src/render/input.rs) pins the allocation alone for static inputs or moves the animated pair into the existing public `BillboardBuffers` component. The animated conversion rejects static inputs explicitly. [Preparation](../../../crates/bevy_animated_pointclouds/src/render/bindings.rs) names the Voxel8/Matrix17 page requirements and reuses groups by resident GPU buffer IDs. [Frozen captures](../../../crates/bevy_rwr_anim/src/snapshot.rs) still own their allocation and independent pose page. The new test dropped the source, released both consumers in turn and observed offset reuse with a new revision only after the final release.

`cargo fmt --all --check`, `cargo clippy --locked -p bevy_voxel_anim --lib --tests -- -D warnings` and `cargo test --locked -p bevy_voxel_anim --lib` passed (307 passed, 148 ignored). Reran `gpu_bindings_follow_live_pairs_across_culling_and_device_replacement` separately with `--ignored --test-threads=1` and it passed. Full image comparisons remain in 3B.5.

#### 3B.4 — Test validation and lifetimes

- [x] Check format, alignment, range arithmetic, point counts and bone indices at upload or binding. Classify source opacity before quantisation. Test invalid bounds, mismatched layouts, missing pages and out-of-range slots with typed errors. Reuse validated metadata during extraction without rescanning source points.
- [x] Cover temporary invisibility, removal, slot and offset reuse, buffer growth, reload and a frozen capture surviving its source. Check that static descriptions need no pose and malformed animated inputs cannot reuse stale bindings.

**3B.4 results · working tree over `fa89f5f`.** [CloudInput](../../../crates/bevy_animated_pointclouds/src/render/input.rs) checks the point page stride and exclusive range end, finite transform, pose alignment, capacity and initialised rows. A fallible cast prevents malformed pose bytes from panicking during extraction. Existing upload checks validate bones and classify opacity before packing. The checks establish byte compatibility only. Future formats with identical strides still need explicit layout identity.

[Extraction tests](../../../crates/bevy_rwr_anim/src/render/extract/tests.rs) verified that corrupting either page clears the draw and instance row and repairing it restores both. [Playback](../../../crates/bevy_rwr_anim/tests/playback.rs) spawned a frozen draw after reload, source removal and eviction, checked its original allocation and independent pose, then verified buffer release. Existing tests covered visibility, reused slots, invalid bones and bounds.

`cargo fmt --all --check` and `cargo clippy --locked -p bevy_voxel_anim --lib --tests -- -D warnings` passed. `cargo test --locked -p bevy_voxel_anim --lib --test playback` passed 309 library and 15 integration tests, with 148 ignored. The separate `gpu_growth_reuse_and_device_recreation` run with `--ignored --test-threads=1` passed.

#### 3B.5 — Verify renderer parity

- [x] Repeat the [3A checks](#3a-inventory) against `5007676` on Vulkan and DX12. Compare approved hashes first. Exercise Low, Medium, High and Ultra, including visibility, fades, glow, F12 and CLI exports. Record actual paths and any skips.
- [x] Compare allocations, uploaded bytes and dirty writes for shared, paused and moving instances. Confirm unchanged vanilla strides and no new per-frame geometry copies. Record commands, results and remaining RWR dependencies before Review 3B.

**3B.5 instance checks · `5e93a20` plus a test.** The [two-actor regression](../../../crates/bevy_rwr_anim/src/render/instances/tests.rs) compares each borrowed row byte for byte with the direct packer used at `5007676`. Both actors retain the same allocation and pose page with independent slots. The production write planner gives the following instance payloads. These exclude pose uploads, allocator overhead and driver traffic.

| Two actors sharing geometry | Writes | Bytes |
| --- | ---: | ---: |
| Initial rows | 1 | 128 |
| Paused, unchanged | 0 | 0 |
| One transform changes | 1 | 64 |
| Both transforms change | 1 | 128 |

On both revisions, the five `gpu_instance_table_` tests checked GPU contents, reuse, growth and recovery. The two skinning tests checked shared geometry with a frozen pose and sparse visibility with recycled slots. All seven passed on each API with `WGPU_BACKEND=vulkan` and `dx12`, using `--ignored --test-threads=1`. The 129-point fixture shares one body allocation across two live draws and a photo with its own pose page. Point, pose and instance strides remain 8, 1,088 and 64 bytes. Extraction clones the allocation lease and pose handle without copying model records. The [3A inventory](#3a-inventory) still applies, including RWR bone validation, bounds, palette and 17-matrix skinning.

**3B.5 image checks.** Reused the 3A working-tree captures recorded under `5f3653e/3a` for the change committed as `5007676`. Hashed the existing files before comparison. All 60 original supervised cases passed on the new build across Vulkan and DX12. All 58 decoded PNGs and 28 raw viewer frames matched by relative path and SHA-256. All 42 shared index allocation log entries matched. Each of the four fade-stack checks reproduced all 19 winner reports.

| Profile | Verified paths |
| --- | --- |
| Low | Vertex-direct Classic shot |
| Medium | Compute-direct Classic shot, added because 3A had no Medium image. Both builds matched on each API for `soldier_cowboy_pink`, `running` at 0.2 s, 320 × 240, target `0,28,0`, distance 100. |
| High | Compact indirect, compute-direct bypass and private opacity surfaces in the viewer. Compute-direct Standard capture. |
| Ultra | Compute rasterisation with Standard after pipeline warm-up. Verified recovery, fading and selection glow. |

High and Ultra covered Standard and glowing F12, shots, sequences and catalogues. The first DX12 viewer peaks rose by 2.06 MiB on High and 7.06 MiB on Ultra. Repeated the selection/fade workload in ABBA order with the saved and fresh host binaries. All 56 repeat frames matched. Ultra peaked at 181.00–181.13 MiB for A and 180.94 MiB for B. High measured 191.75–191.94 MiB for A and 189.81–192.44 MiB for B. No consistent increase reproduced. These are whole-device wgpu allocator reports for the test app. Vulkan peaks differed by less than 2 KiB.

**Reproduction.** Built the static-DXC release library as in 3A, plus `cargo test --release --locked -p animatrwr --lib --features static-dxc --no-run` and `cargo build --release --locked --bin animatrwr --features static-dxc`. Local `target/typed-point-and-pose/5e93a20/3b5/` contains `verify.py` (run separately with `library`, `viewer`, `photos`), `compare.py` (baseline, comparison and Medium) and `repeat.py` (DX12). Release library passed 309 tests before adding the CPU regression. The final debug library passed 310. Both ignored 148 by default. Workspace formatting and strict crate Clippy passed, including a library run with `visibility-probe`. Probe tests were compile-only. No interactive checks or timings.

**Review 3B** — Approved keeping borrowed geometry, optional deformation, transform and resolved appearance private. Retain only the exact allocation and any required pose page beyond extraction. Leave identity, bounds and visibility with the host.

### 3C — Render a static cloud

- [x] With `PositionColour` as the second format, compare a private `PointAllocation<P>` with separate typed allocations. Test reuse of pooling, range recycling, revision tracking and device recovery. Keep offsets in the correct record units for 8-byte and 16-byte pages. Preserve the existing public allocation API and measure any extra copying or storage.
- [x] Build a standalone Bevy example with a procedural coloured torus and a small, independently checkable set of fractional points. Use `PositionColour` with three local `f32` coordinates and one packed linear RGBA8 word, 16 bytes total. Start with opaque input and a uniform point width.
- [x] Start on **Ultra**. Project directly from source positions. Verify no skeleton, identity pose row, pose binding, pose upload, skinning dispatch or intermediate skinned centres for the static fixture. Report the actual route so billboard fallback cannot pass this check.
- [x] Add **Low** as an independent hardware reference. Compare body coverage, depth and colour against known positions, including viewport edges and an occluding wall. Check Classic and Standard outlines against their own controls. Exercise Ultra selection glow and teardown.

**3C findings · base `fc4fa69`** — Share the allocation and upload algorithms through `Lease<P>`, `Pool<P>` and `PageUploads<P>`. Separate typed pages keep offsets in records. The existing `PointAllocation` name selects the 8-byte format. The 3,584-point torus uses 56 KiB each for the original retained box and GPU page, compared with 28 KiB each at 8 bytes. Pointer identity confirmed no additional retained copy. Direct projection avoids 56 KiB of posed centres and 32 bytes of job data.

The standalone `bevy_voxel_anim/examples/static_cloud.rs` example installs the animation plugin but supplies no skeleton or pose. Ultra reported direct static projection without fallback, pose or centre bindings, jobs or skinning work. Teardown released the point asset and view resources. Scope is one opaque static draw per Ultra view. Low is an independent fixed-camera hardware reference using CPU-expanded indexed quads. A production Low adapter and mixed clouds remain open.

**Verification** — All 20 supervised captures passed on an RTX 5070 Ti, driver 617.42, at 320 × 256 with 4× MSAA, camera Z 8 and 90° FOV. Vulkan and DX12 matched byte for byte in all ten cases. Low and Ultra matched exactly without outlines for the torus and six fractional probes, including edge clipping, overlapping points and partial wall occlusion. Classic changed 3,088 torus pixels and Standard changed 1,733 relative to the body. Glow changed 11,552 relative to Standard.

`cargo test --locked -p bevy_voxel_anim --lib --test playback` passed 310 library and 15 playback tests with 148 ignored. With `--lib --features static-cloud`, 311 passed and 149 were ignored. Separate release checks passed on both APIs for GPU growth, range reuse, device recreation, static page recovery and the animated plugin fixture (`RWR_VIEW_WIDTH=320`, `RWR_VIEW_HDR=1`). Formatting and strict crate Clippy passed with and without the feature, including the example. No interactive review or performance claim.

Reproduce from the workspace root with a fresh output directory for each case. Use `low` or `ultra`, `probes` or `torus`, and `body`, `outline` or Ultra-only `glow`. Local captures are under `target/typed-point-and-pose/fc4fa69/3c/`.

```powershell
cargo build --release --locked -p bevy_voxel_anim --example static_cloud --features static-cloud,bevy/statically-linked-dxc
python -B tools/gpu-benchmark/supervise.py --case static-ultra-torus-glow --backend vulkan --output target/3c-repeat/guard --peak-mib 1024 --resize-mib 0 --reserve-mib 2048 --deadline 100 -- target/release/examples/static_cloud.exe ultra torus glow target/3c-repeat/image.rgba
```

<details>
<summary>3C raw RGBA8 SHA-256 values for both backends</summary>

```text
low-probes-body         d2f124dc83bbedbd1a5aa10e9747c0d46894d4a2d45d70263c7b594eb876866a
low-probes-outline      e598451ef73213fcd1d404e34b6fe6992dc396202d7ae42c3b3dcacc8b9a3a7c
low-torus-body          9a7c844b2f7bdeda62c309a7b88061c7a4e7e21135a4b479a10eca3091c22925
low-torus-outline       52bedb9e10e4a8dea4a75acec263d38d25528c04d0fd6b6d328dc07631c12a40
ultra-probes-body       d2f124dc83bbedbd1a5aa10e9747c0d46894d4a2d45d70263c7b594eb876866a
ultra-probes-glow       de5057fb600212670b952ff071ebf11df2f6ddcccedd4ef01f9a945b8c8cbfa7
ultra-probes-outline    c61099e1940feec1cd7c8a7783d5beb29584d5adc3718374b52716292050512c
ultra-torus-body        9a7c844b2f7bdeda62c309a7b88061c7a4e7e21135a4b479a10eca3091c22925
ultra-torus-glow        75fd7244949c35ece1f68d7553bf31de6c2325eb825e19c59b6918f4e6d5b497
ultra-torus-outline     d07ecf6d0db5cc4176d5dfc0208f1c236dccfed6b0c7484964c1482911e97aab
```
</details>

**3C palette follow-up (base `47e7fd9`)**

- [x] Replace both index ramps with periodic hue and brightness in `torus`. Add `solid` for a uniform purple control using identical geometry. Use the command above with either shape. The original torus hashes apply to the example at `47e7fd9` only. Probes are unchanged.
- [x] Repeat the five torus cases per palette and backend. All 20 supervised captures passed, including recovery. Vulkan matched DX12 and Low matched Ultra for bodies. All foreground masks (pixels differing from the background) matched the corresponding original captures. At (106, 52), Ultra outline and glow both changed from `#80D1BE` to `#A645D7` for the gradient and `#7F00BE` for solid. The pale ticks disappeared without shader changes. Formatting and strict example Clippy passed.

<details>
<summary>Periodic and solid raw RGBA8 SHA-256 values for both backends</summary>

```text
low-solid-body         fb8e62c2b9ee4852a2cd3191d52d771f532939edf3fd07496f1e947259d87beb
low-solid-outline      27b5be1d303510a7310275597ed803834672ba7080f64f9293eee283ed9a6c7f
low-torus-body         c08a8ba996f7cd5512acfb6432c5fcc4b7ddde75b72e0890ca61dc365d0aa628
low-torus-outline      04daff1b9ec9813a26542b2fc1f9e0c92d5a6b85fecfdc1f09eee9d43cfec96e
ultra-solid-body       fb8e62c2b9ee4852a2cd3191d52d771f532939edf3fd07496f1e947259d87beb
ultra-solid-glow       015ad65077452b592a24293e25273ec1618b7b13cc91cd6c23056d7c36a8c5e8
ultra-solid-outline    bd125b39f8aa0aded01def75f5dd9793318d2425c37c4575525d83f402627071
ultra-torus-body       c08a8ba996f7cd5512acfb6432c5fcc4b7ddde75b72e0890ca61dc365d0aa628
ultra-torus-glow       cb55db12c2a5a76a00eecd10035f7c4c95765c1cffa933a2a0d44266f8a4d5e3
ultra-torus-outline    6093834b3cc1ddaf2334da97cd0f3a8fbcbeaacbe4ed7e1f2c652aaa1558e099
```

</details>

### 3D — Supply independent poses

- [x] Drive a segmented arm with externally supplied matrices. Share one immutable packed point range between stationary, moving, paused and independently timed instances. Change one pose at a time and compare GPU positions to a CPU reference. Confirm unchanged slots stay clean.
- [x] Add a separate 32-matrix page using the same eight-byte point decoder. Use bones 0, 16, 17 and 31 with distinguishable motions. Verify slots zero and one in **both** tables, including the second row where a wrong stride becomes visible. Test the layouts separately before combining them in 3G.
- [x] Address poses by page, stride and local 16-bit slot. Bound each table by device limits. Never allocate the larger page in a vanilla-only scene. Test slot recycling, growth and a frozen old pose during a switch between 17 and 18 active matrices. Reject out-of-rig indices, including 32, before packing.
- [x] Measure the two page sizes and independent upload costs. Do not widen the vanilla table or change the asset loader for this trial. Five bits address 32 matrices. Defer 64 bones until a wider point format is justified.

**3D results · base `a649c2e`** — The supervised arm fixture in `bevy_voxel_anim/src/render/raster/independent.rs` supplies final matrices and instance rows directly to Ultra. It exercises real pooled geometry, skinning jobs, projection and composition. The test host replaces normal input admission. It creates no RWR skeleton. The 32-matrix route is test-only.

Four arms share 72 packed points (576 bytes). Slots 0 and 2 hold rest and paused poses. Slots 1 and 3 move in separate steps. Each frame checked 288 local GPU centres against CPU transforms within 0.00001 units per component. Only the changing actor's image region differed. All three 512 × 192 HDR, 4× MSAA frames matched exactly across the two layouts and both backends. Separate runs used bones 0/5/11/16 and 0/16/17/31. Mixed layouts in one camera remain for 3G.

| Layout | Four live rows | One changed row | Vulkan enqueue | DX12 enqueue |
| --- | ---: | ---: | ---: | ---: |
| Matrix17 | 4,352 B | 1,088 B | 3.1 µs | 8.5 µs |
| Matrix32 | 8,192 B | 2,048 B | 2.6 µs | 11.5 µs |

Unchanged rows wrote zero bytes. Times are diagnostic medians of 101 host comparison and enqueue calls per page in one test run. Submission and GPU waits ran outside the timer. Avoid ranking the layouts by these timings. The separate buffer test froze a copy before switching to 18 active matrices, recycled slot zero in both tables, grew both to four rows and verified exact GPU contents. Device binding and buffer limits cap rows at 65,536. No extended allocation preceded the switch.

**Verification** — Formatting, strict crate Clippy, 312 library and 15 playback tests passed. Of 152 ignored library tests, four were run explicitly on both APIs. The initial arm pilot lacked a raster budget and the first direct buffer check lacked a completed frame between guard boundaries. Both were corrected and rerun. All eight review runs recovered on RTX 5070 Ti driver 617.42, peaking 188–335 MiB above the first idle reading. Local evidence under `target/typed-point-and-pose/a649c2e/3d/review-*`.

Run `cargo test --locked -p bevy_voxel_anim --lib --test playback --features static-cloud,bevy/statically-linked-dxc`. Use the resulting library test executable for each backend. Set `RWR_ARM_DIR` to a fresh existing directory for raw captures. Substitute `arm32` and `switch_pages` for `arm17`. Also run `render::raster::tests::plugin::verify_bevy_plugin` with `RWR_VIEW_WIDTH=320` and `RWR_VIEW_HDR=1`.

```powershell
python -B tools/gpu-benchmark/supervise.py --case arm17 --backend vulkan --output target/3d-repeat/guard --peak-mib 1024 --resize-mib 0 --reserve-mib 2048 --deadline 100 -- $testExe --ignored --exact render::raster::independent::arm17 --nocapture
```

The rebuilt 3C Ultra torus with glow also matched its saved hash on both backends. The following raw RGBA8 SHA-256 values cover either arm layout on either backend.

```text
initial     bb9be376520fbd3421376451503a6319afb650083ebf20ec83536be3adf6d46c
moving      5b66608e167af980d981976e8bd4a72216289021156b355c2dd461f614be5633
independent aa1892910668d83bcf164b43d2df2ab8b807ee57a45b155e99bc1e1ec7d88cbb
```

### 3E — Register typed layouts

#### 3E.1 — Define format contracts

- [x] Define private `PointFormat`, `PoseFormat` and `CloudLayout` traits. Explicitly pair packed points with 17 or 32 matrices and position/colour points with no pose. Keep runtime strategy separate.

#### 3E.2 — Register layouts

- [x] Register each supported pair once in one renderer plugin and schedule. Assign compact IDs. Test duplicate registration, invalid pairs and missing shaders without partially registering a layout.

#### 3E.3 — Validate typed handles

- [x] Bind typed geometry and poses before erasing their types. Check the highest referenced bone against the actual rig. Prove compatible 17- and 32-matrix draws share the same immutable allocation with no duplicate upload.

#### 3E.4 — Select Ultra pipelines

- [x] Carry the layout ID into Ultra and specialise only the dependent stages. Cache by layout and relevant strategy state. Keep actor identity, buffers and slots out of pipeline keys. Preserve device recreation and fallback.

#### 3E.5 — Verify parity

- [x] Compare 3C torus and 3D arm hashes on Vulkan and DX12 and check ordinary RWR rendering against the enum baseline. Recheck clean rows, growth, frozen poses and teardown.

**3E verification · base `c6423c6`** — All 34 candidate jobs passed and recovered on the RTX 5070 Ti, driver 617.42, static DXC. Peak board usage rose 181–316 MiB above each first idle sample. Reuse the 3C and 3D supervisor commands and budgets. Local evidence is under `target/typed-point-and-pose/c6423c6/3e/` with `enum-*` and `registry-*` prefixes.

| Cases across Vulkan and DX12 | Result |
| --- | --- |
| 3C Ultra, gradient and solid torus plus probes, body/outline/glow | 18 exact SHA-256 matches including teardown |
| 3D arms, two layouts and three states | 12 exact SHA-256 matches and CPU centre checks |
| `tests::plugin::verify_bevy_plugin_camera`, running pink cowboy, 320 × 180 HDR with 4× MSAA | Eight exact BLAKE3 matches to the pre-change executable, including the opaque wall and transparent panel behind and in front |
| `independent::switch_pages`, `pipelines::tests::shared_stages`, `tests::plugin::verify_bevy_plugin`, `tests::plugin::verify_bevy_plugin_fallback`, `tests::plugin::lifetime::verify_bevy_plugin_recovery` | Both APIs passed. Withhold features with `RWR_STRATEGY_DISABLE=all` only for fallback. Recovery simulates GPU resource recreation. |

Prefix test names with `render::raster::`. Set `RWR_DIR` to the installed game for the cowboy. Use `RWR_VIEW_WIDTH=320` and `RWR_VIEW_HDR=1`. Formatting and strict library/test Clippy passed with default features and with the 3D features. Default library tests passed 313 with 152 ignored. The 3D configuration passed 314 with 153 ignored. Both passed 15 playback tests. Eight ignored tests ran separately per API.

```text
clean  1cf527cb86c658dfb2482132ae89374310cec2b980c28404a03df54d5937385c
opaque 1268344361b47991c21618a35a5c63da94ce65418745d6d70d07ef183d49edbc
rear   71b46cbccfba7d6bc5314aa7a22a3d6ddd67d20ead884f704a70c72ba6562243
front  80e48e1b967c2392c4916733edfbcef9f72daeda27e4f73bbcc14952298c4359
```

#### 3E.6 — Review the boundary

- [x] Review complexity, resource sharing, compilation costs and extensibility. Recommend retaining the private registry before 3F. Mixed-layout views remain in 3G.

**Review 3E** — The existing plugin installs one immutable registry per render world. The typed handle borrows the existing point lease at binding. Packing caches the required matrix count once. RWR still checks the actual skeleton before packing. The shared-range test binds one allocation to both layouts and observes one pending upload. A compact ID stays local to the registry. Pipeline selection also keys on adaptive capacity and routing, with no per-actor specialisation.

Bevy queues new IDs on each direct pipeline request. The additional stage cache shares matching shaders, entry points, flags and bindings across layouts. Both APIs reported ten initial adaptive kernels, one additional Matrix32 skinning kernel and one additional static projector. The two presentation pipelines are shared. This measures queued variants only. Cold compilation time and frame performance remain unmeasured.

The trade-off is more validation code and two cache lookups during initial specialisation. Keep the three built-ins closed for now. Unknown shader paths fail registration before ID allocation. This checks the embedded module allowlist, while real shader compilation is covered by the GPU cases. Matrix32 remains test-only and static inputs require `static-cloud`. 3F should separate the decoder contract from the current built-in shader choices before exposing any registration API.

#### Candidate Rust interface

Use a tuple as a convenient name for an explicitly supported pair. A shorter `PointCloudPipeline` name also suits clouds without voxels or bones. Give the pair responsibility for the GPU contract. Keep runtime choices such as direct versus indirect out of the type parameters. The following is a design sketch with placeholder types.

```rust
app.add_plugins(PointCloudRenderPlugin)
    .register_cloud_layout::<Vanilla>()
    .register_cloud_layout::<Extended>()
    .register_cloud_layout::<StaticCloud>();
```

Here each alias names the layout itself. The plugin can specialise a private pipeline for that layout.

```rust
use std::marker::PhantomData;

trait CloudLayout: Send + Sync + 'static {
    type Point: PointFormat;
    type Pose: PoseFormat;
    const DESCRIPTOR: LayoutDescriptor;
}

struct PointCloudPipeline<L: CloudLayout>(PhantomData<L>);

impl CloudLayout for (VoxelPoint8, MatrixPose<17>) {
    type Point = VoxelPoint8;
    type Pose = MatrixPose<17>;
    const DESCRIPTOR: LayoutDescriptor = PACKED_17;
}

type Vanilla = (VoxelPoint8, MatrixPose<17>);
type Extended = (VoxelPoint8, MatrixPose<32>);
type StaticCloud = (PositionColour, NoPose);
```

The last two layout pairs need their own implementations. Avoid an unrestricted blanket implementation for every pair. A downstream crate cannot implement a foreign trait for a tuple of its own types under Rust's orphan rules. Let it define a local marker such as `struct SurveyCloud;` and implement `CloudLayout` for that marker. The associated types then describe its point and pose representations.

| Option | Benefit | Cost |
| --- | --- | --- |
| One fixed GPU format with runtime tags | Few pipelines and simple pooling | Wastes space on small records or adds branching and decoding. |
| Generic pipeline and Bevy systems for every combination | Strong typing throughout | More compiled code, duplicated scheduling and awkward mixed-format views. |
| Typed registration with a shared runtime renderer | Validate approved pairs at registration and batch compatible draws across the scene | Requires an explicit layout registry, binding checks and shader tests. |

**Preferred trial** — Register each layout once and return a typed handle such as `CloudHandle<L>`. Require matching `L::Point` and `L::Pose` inputs before converting to GPU buffers. At extraction, retain a compact layout ID with validated ranges. One render schedule can then process mixed clouds. Specialise pipelines by layout, strategy and relevant view state. Group work by actual bound resources. Keep entity identity and individual pose slots out of the pipeline key.

### 3F — Separate decoding and deformation

#### Rust registration of WESL modules

Build on [Plan 25 · Modular shader foundations](plan_00025_compute_rasterisation.md#stage-0--modular-shader-foundations). Could a host supply a new point decoder or pose implementation while reusing projection, coverage, depth competition and composition?

Extend the sketch above with module paths owned by each format. These identify WESL libraries. The approved `CloudLayout` pair still owns the bindings and compatible entry points.

```rust
trait PointFormat {
    const DECODE_MODULE: &'static str;
}

trait PoseFormat {
    const SKIN_MODULE: Option<&'static str>;
}
```

- [x] At registration, resolve the libraries and retain their shader handles. Start with explicit WESL entry points that import the selected functions. Rust selects a compatible entry point when specialising the pipeline. A module path alone cannot change a compiled import.
- [x] Reuse the packed decoder across 17- and 32-matrix layouts. Let `NoPose` select a static entry point with no skinning import or pose binding. Verify each combination against the existing fixtures.
- [x] Test missing imports and incompatible bindings. Measure compile time and cached variants. Compare generated roots or a custom resolver only if built-in wrappers become difficult to maintain. Reserve a downstream `SurveyCloud` shader trial for a future extension.

#### 3F results · based on `638b897`

The [registry](../../../crates/bevy_animated_pointclouds/src/render/registry.rs) keeps strong shader handles by embedded path. Both matrix layouts share the 8-byte decoder and posed projector. The static projector in `shaders/raster/project_static.wesl` imports only the 16-byte position and colour decoder and the common footprint module. Both projectors emit the same `Candidate` and owner records.

`cargo test --locked -p bevy_voxel_anim --lib --test playback` passed 330 tests with 152 ignored. Adding `--features static-cloud,bevy/statically-linked-dxc` passed 331 with 153 ignored. Strict Clippy passed for both configurations and `cargo fmt --all --check` passed.

The static entry compiled with both packed decoding and skinning absent. Removing its own decoder failed as expected. Naga reflection checked reachable bindings, detected a deliberately moved point binding, and confirmed 8/16-byte points and 1,088/2,048-byte poses.

Repeated the 3E supervised fixtures under `target/typed-point-and-pose/638b897/3f/`. All 34 jobs exited and recovered. All 38 hashes matched across both APIs, including 12 arm captures, 18 static controls and eight cowboy views. The shared-stage check now waits for all pipelines to compile.

| API | Vanilla compute | With Matrix32 | With static | Shared presentation | Queue to ready |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 10 | 11 | 12 | 2 | 664 ms |
| DX12 | 10 | 11 | 12 | 2 | 457 ms |

These single startup observations include Bevy updates, shader processing, driver work and 10 ms polling. Driver caches were uncontrolled. Use them only to confirm readiness. No frame-time comparison was made.

**Recommendation** — Keep explicit entry points and the private allowlist through 3G. Matrix32 remains test-only and static input requires `static-cloud`. Downstream imports and arbitrary host layouts still need a separate trial.

### 3G — Render mixed layouts

**Approved approach A + C** — Group decoding, optional skinning and projection by compatible layout and bound pages. Write disjoint ranges of one candidate buffer for the opaque pass. Keep [projected candidates](../../../crates/bevy_animated_pointclouds/src/shaders/raster/footprint.wesl) internal so formats can evolve independently of tiling and composition.

```mermaid
flowchart TD
    A[Packed points and 17 matrices] --> D[Skin and project]
    B[Packed points and 32 matrices] --> E[Skin and project]
    C[Static positions and colour] --> F[Project directly]
    D --> G[Projected candidates with stable ranks]
    E --> G
    F --> G
    G --> H[Shared opaque bins and sample winners]
    G --> I[Independent private surfaces for fades]
    H --> J[Standard contours and selected glow]
    I --> J
    J --> K[Ordered composition against scene depth]
```

- [x] Replace the [single page-pair assumption](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) experimentally. Assign ranks in stable owner and local point order **before** grouping. Verify that grouping by layout, buffer or upload order cannot change exact-depth ties. Preserve the single-layout fast path.
- [x] Define candidate coverage, depth, colour, owner lookup and invalid records. Ensure downstream shading, selection and overflow recovery can resolve a winner without assuming the original packed decoder. Exercise Regional 64, fixed and adaptive capacity, forced overflow and whole-view fallback.
- [x] Combine compatible opaque work through shared tile lists and depth competition. For fading clouds retain one nearest surface per instance and sample. Apply opacity once and order all contributions across layouts in the same compositor. An opaque winner alone cannot recover a second transparent surface. Keep existing private passes where necessary.
- [x] Cross static and moving clouds in front of a wall. Include overlapping 17- and 32-matrix actors, equal depths, reversed registration and draw order, opaque-only, one fade, several fades, all fading and selected owners. Compare sample ownership, depth and composited pixels to a reference with known order. Exercise partial coverage, camera movement and replacement of a page mid-capture.
- [x] Record dispatches, candidate bytes, private scratch and frame time against homogeneous scenes of equal size. Compare separate complete passes only as a control. Defer widening every source point or branching per point on its layout.

#### 3G results · based on `12cc7ef`

**Grouping.** The camera sorts by main entity, then assigns each opaque draw a range in local point order. Only its skinning jobs and projection ranges move into groups keyed by layout ID, point buffer and optional pose buffer. Exact binding lengths exclude alignment gaps. One page pair bypasses grouping. Each additional page enters the view budget, including old pages retained during replacement. Private passes reuse screen planes across page changes.

**Candidate contract.** A rank addresses a 24-byte record with half-open XY bounds in 1/256 px units, reverse-Z depth bits and linear RGBA8. Empty rectangles cover no samples, irrespective of colour. An 8-byte parallel entry identifies the draw and resolved colour. All groups finish projection before the common Regional 64 lists, sample competition, overflow recovery and Standard contours. Higher rank wins exact ties. Each fading owner retains an independent nearest surface and applies opacity once in composition.

**Fixture.** Build with `cargo test --locked -p bevy_voxel_anim --lib --features static-cloud,bevy/statically-linked-dxc --no-run`. Run `render::raster::mixed::three_layouts` with `--ignored --exact` under the [GPU supervisor](../../skills/benchmark-lab-bench/SKILL.md) on Vulkan and DX12. Use a 1,024 MiB peak estimate, 2,048 MiB reserve and 100 s deadline. Local logs are under `target/typed-point-and-pose/12cc7ef/3g-final/`.

- Compared four overlapping 169-point clouds at 256 × 256, HDR, 4× MSAA. Two shared a Matrix17 page, one used Matrix32 slot zero and one used static extraction. The test host supplied packed pages directly. The control used Matrix17 throughout. Reversed registry IDs, upload order and producer dispatches preserved the reference. CPU rectangle traversal matched opaque depth and rank at all 262,144 samples, including partial pixels and exact ties.
- Matrix 31 moved through the static plane against a matrix 16 reference. Checked live pose page replacement, camera movement, wall occlusion, fixed and adaptive lists, forced overflow and whole-view budget rejection. Rejection releases Ultra ownership. The static fixture has no ordinary billboard renderer, so the fallback image check remains the vanilla control.
- Zero through four fades and a selected fading static owner matched the homogeneous control byte for byte. The independent four-surface CPU sort saw up to 38,487 tied samples and differed by at most one 8-bit channel value on each API. The private winner atlas used 8 MiB. The first development run timed out because the fixture used vertex preferences. It now installs the compute surface provider. The arm check now maps entity-sorted centres back to their original pose slots.

**Serial smoke timings.** Four warm-ups then 31 drained updates per block on an RTX 5070 Ti. The two entries are block medians in ms. Used ABBA for opaque and BAAB for fading, with captures outside timing. These are small dev-build checks. They cannot establish a throughput advantage.

| Work per view | Raster compute dispatches | Candidates | View reservation | Vulkan ms | DX12 ms |
| --- | ---: | ---: | ---: | --- | --- |
| One opaque layout | 9 | 16,224 B | 9,918,488 B | 1.574 / 1.627 | 2.207 / 2.449 |
| Three opaque layouts | 12 | 16,224 B | 9,918,488 B | 1.651 / 1.581 | 2.184 / 2.633 |
| Four private surfaces, one layout | 33 | 16,224 B | 9,956,336 B | 2.327 / 2.385 | 3.138 / 2.844 |
| Four private surfaces, three layouts | 32 | 16,224 B | 9,953,616 B | 2.217 / 2.273 | 2.836 / 2.802 |

Reservations include the camera estimate and raster scratch, excluding source pages and the separate OIT atlas. Dispatch counts exclude presentation and OIT. The private rows are the separate-pass control and include transparency work. No duplicate opaque compositor was introduced.

**Verification.** All 36 final supervised jobs passed and recovered. The 12 arm, eight cowboy and 18 release static controls matched the recorded hashes. Repeated the 3F commands. Default tests passed 330 with 152 ignored, extended tests passed 331 with 154 ignored. The supervised runs exercised selected ignored tests separately. Strict Clippy passed in both configurations and workspace formatting passed. No interactive review or large-scene timing was performed.

**Recommendation** — Retain grouped producers and one opaque resolve. Keep the 32-matrix path test-only and static inputs behind `static-cloud`. Approved before 3H. Host registration stays private.

### 3H — Separate appearance from geometry

#### Per-point effects

Use [Plan 25 · 6B.5](plan_00025_compute_rasterisation.md#6b5--evaluate-per-point-effects-during-projection) as prior evidence for evaluating height-based appearance during projection. Keep the RWR palette, skeleton overlays and model-specific proximity policy in the adapter or host. Pass the resulting style and opacity to the renderer.

- [x] Distinguish source alpha before packing, instance opacity and per-point effects. Test a value just below one that rounds to 255. Current opaque admission must reject unsupported source transparency. A working instance fade alone does not qualify arbitrary point alpha.
- [x] Check tint and height fade on static and animated inputs. Specify bind, posed or world coordinates and optional inputs explicitly. Reject a bone-dependent effect for `NoPose`. Keep coverage, depth, ownership and composition under renderer control.
- [x] Evaluate shared appearance once per point where possible. Compile an effects-free WESL variant. Keep time, intensity, identity and colour out of pipeline keys. Check live toggles, variant readiness, transparent captures and frozen F12 effects. Keep candidate precision and direct-traversal fallback internal.

#### 3H results · based on `db919d0`

**Contract.** The private `PointEffect` in `render/raster/appearance.rs` takes a linear RGB multiplier in [0, 1] and an optional finite, increasing height interval. Static points use local Y. Animated points use skinned local Y before the world transform. Height opacity is one below the interval, zero above and follows reversed smoothstep between them. A bone palette requires pose input. Neither effect changes coverage, rank or depth.

**Execution.** The [Ultra renderer](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) applies the effect once in the [projection shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/footprint.wesl) and keeps the existing RGBA8 candidates for tiled and direct recovery. Tint alone shares the opaque pass. A height band requires an independent surface even at full instance opacity. Only the nearest point contributes, exterior ink follows surface opacity and the compositor applies instance opacity once. Multiple private surfaces require the existing OIT host. The effect variant adds 2,304 bytes of contour workgroup storage. The ordinary variant compiles without this scratch space or the appearance calculation. One Boolean selects the variant per pass. Ultra checks pipeline readiness before taking ownership of the view. Changing tint, band values or actor identity needs no new shader key.

**Checks.** Repeat the 3G supervised commands with `render::raster::mixed::point_appearance` and `render::raster::mixed::frozen_appearance`. Evidence under `target/typed-point-and-pose/db919d0/3h/`.

- Both APIs matched the 17-matrix control across static, 17- and 32-matrix layouts. Half tint preserved raw depth and ranks, including a matching image after forced overflow. One through four height bands matched, including four-surface CPU replay and combined camera opacity.
- Moving one bone by two units raised the centre from Y = 0 to Y = 2. Its alpha dropped from 127–128 to 66 out of 255 while the other panels stayed at 127–128. Moving the band fully below the panels removed all ink. Removing effects restored the original pixels without growing the warmed pipeline set.
- A frozen transparent cowboy matched the live effect byte for byte after the live actor reverted. The fixture exercised the snapshot and capture path used by F12. A source alpha of 0.999 rounds to byte 255 but still disqualified the opaque input. Invalid bands, invalid tint and a bone palette without a pose failed validation.

**Verification.** `cargo fmt --all --check`, strict plugin Clippy with `--lib --tests -- -D warnings` and `cargo test --locked -p bevy_voxel_anim --lib --test playback` passed. Default ran 316 library and 15 playback tests (152 ignored). With `--features static-cloud,bevy/statically-linked-dxc` the counts were 317 and 15 (156 ignored). Separately, all 40 supervised jobs completed with recovery. Eight cowboy, 12 arm and 18 release static hashes matched the prior controls.

**Recommendation.** Carry the private Ultra variant into 3I. Keep arbitrary source alpha unsupported. The tests covered frozen transparent output through the renderer, leaving interactive F12, combined glow with height fade and other profiles for qualification. No timing claim or public effect API.

### 3I — Qualify the boundary

#### Fixtures and checks

| Fixture | What it proves |
| --- | --- |
| Packed voxel + 17 matrices | Preserve the [8-byte record](../../../crates/bevy_rwr_anim/src/point_buffer.rs), 1,088-byte pose row, existing images and plugin API. |
| Same point + 32 matrices | Follow [Plan 00020](../plan_00020_extended_voxel_rigs.md#pose-table-design). Separate 2,048-byte rows and shader strides. Both tables can own slot zero. |
| Static floating-point positions and colour + `NoPose` | Render a non-RWR cloud without allocating a dummy skeleton, pose buffer or skinning dispatch. |
| Mixed scene | Static and both animated layouts share a camera, with independent ownership, pose addresses and opacity. |

- [x] Verify descriptor stride, alignment, packing, colour space, pose addressing and optional bindings against the compiled shaders. Share decode logic across strategies. Check actual rig indices, buffer lengths and offsets at upload. Rust type bounds alone cannot verify shader layout or input values.
- [x] Test boundary values, malformed pairs and a CPU/GPU decode round trip. Reject a packed 64-bone pairing. Confirm a wider format never silently truncates or widens the vanilla pages.
- [x] Render mixed formats in one view. Exercise buffer growth, reload across layouts, eviction, snapshot lifetime and incompatible shader variants. Measure pipeline count, compile time and memory before expanding the supported combinations.
- [x] On Vulkan and DX12, verify Ultra and Low fixtures on the requested routes. Run existing RWR controls on all profiles, including High visibility, simultaneous viewer and capture, transparent PNGs, partial fades and glow. Compare approved hashes first. Record ignored and unsupported cases separately.
- [x] Compare the enum and typed versions using the same inputs. Record host code, invalid combinations rejected before upload, build time, shader variants, per-frame CPU cost, GPU allocations and timings. Include a vanilla-only run. Record revisions, commands and durable evidence in the review log.

#### 3I results · based on `bac784c`

**Decision for Checkpoint C.** Retain the private typed handles and registry-local IDs. The host can bind a lease only to the point type and pose type declared by the layout. A fixed enum needs an explicit runtime match for each valid pair and assumes a known registration order in the comparison below. Both can feed the same renderer. Keep public registration, arbitrary shader imports and extraction out of this decision.

**Boundary checks.** The [shader contract test](../../../crates/bevy_animated_pointclouds/src/render/raster/pipelines.rs) now checks Naga's element alignment and natural array stride against each compiled binding. Pages start at byte zero. Packed and static points advance by 8 and 16 bytes. Matrix rows advance by 1,088 or 2,048 bytes. A packed coordinate of (−256, 255, −1) on bone 16 reached (−253, 251, 4) with and without visibility masking. The arm checks include bone 31. Static inputs omit pose and centre bindings. Linear RGBA8 and the same position decoder remain shared where applicable.

- The [registry](../../../crates/bevy_animated_pointclouds/src/render/registry.rs) rejects duplicate layouts, missing modules and the packed 64-matrix pair. The adapter checks active indices before packing. Binding checks the required count, local slot and page length. A type alone cannot validate those values.
- Repeated layout switches on the same entities, live pose-page replacement, reversed registration and producer order, growth, range reuse, eviction after the last snapshot and simulated resource recreation. The fixtures exercise page replacement, not arbitrary downstream shader hot reload.
- **Found and fixed a capture defect.** A frozen height-faded draw used the opaque glow owner. The live and frozen images agreed until glow was enabled. The [regression](../../../crates/bevy_rwr_anim/src/render/raster/mixed.rs) failed on Vulkan and the supervisor recovered. [Frozen glow](../../../crates/bevy_animated_pointclouds/src/render/glow.rs) now follows the private render entity and its opacity. With live effects removed, the transparent photograph matched the original live image byte for byte with and without glow on both APIs.

**Image checks.** The 3B.5 release controls on Vulkan and DX12 matched 60 decoded PNGs and 28 raw frames, including Low and Medium Classic shots, High compaction and Ultra, simultaneous viewer and F12, glow, sequences and catalogues. All eight F12 PNGs contained transparent, intermediate and opaque pixels. All four stacks matched all 19 reports each. The 12 Low static captures matched the latest 3C hashes. The 3H results supply the other 18 Ultra static references. The release controls cover the approved 3H paths. The new private fade plus frozen glow case ran directly in the corrected plugin test build.

**Selector experiment.** In an ignored copy of the workspace, compared typed lookup with a private three-case enum choosing fixed IDs for Vanilla, Extended and Static. Both used the same validated descriptors, kernels and mixed fixture. Held registration order fixed for the enum and tested reversed order separately on the typed implementation. The enum substitutes only host selection and binding, so this isolates the difference after registration. It cannot measure the compile cost of removing all generic code. Dev test rebuilds after warming dependencies took 47.42 s enum and 47.99 s typed, one observation each during other verification.

| API | Selector | Pipeline readiness | 17 only | Mixed opaque | Mixed four fades |
| --- | --- | ---: | ---: | ---: | ---: |
| Vulkan | Enum | 656 ms | 1.617 / 1.623 | 1.455 / 1.460 | 1.730 / 1.736 |
| Vulkan | Typed | 608 ms | 1.410 / 1.418 | 1.390 / 1.396 | 1.660 / 1.683 |
| DX12 | Enum | 1,050 ms | 1.520 / 1.521 | 1.462 / 1.463 | 2.056 / 2.057 |
| DX12 | Typed | 1,155 ms | 1.413 / 1.414 | 1.416 / 1.417 | 2.003 / 2.004 |

Times are host update / drained frame in ms. The host interval can include GPU waits. No isolated shader timestamps. Used the 3G workload at 256 × 256, four warm-ups then 31 updates per block, enum–typed–typed–enum per API. Each cell summarises four block medians. Drained ranges overlapped in every pairing. Pipeline readiness includes asset loading and cache state, one launch per variant. No speed advantage established.

Both selectors queued 10 adaptive compute kernels initially and 12 with both other layouts, plus two shared presentation pipelines. All eight vanilla-only cowboy viewport hashes per selector matched. Both reserved 16,224 candidate bytes and 9,918,488 private bytes for the opaque view. The mixed four-fade view reserved 9,953,616 private bytes plus the 8 MiB winner atlas. Adding a layout still requires renderer-owned shader validation. RWR discovery, palette and playback remain outside the generic boundary. Low supports the independent static control. Matrix32 and mixed-layout qualification remain Ultra experiments.

**Reproduction.** From `bac784c` plus the 3I changes, use the 3H formatting, lint and test commands. Default passed 316 library and 15 playback tests (152 ignored). Static-cloud with static DXC passed 317 and 15 (156 ignored). Separately ran ten small GPU tests per backend with `WGPU_BACKEND` set explicitly and `--ignored --test-threads=1`. Filters were `gpu_instance_table_`, `gpu_growth_reuse`, `gpu_static_page_recovers`, `standalone_skinning_decodes`, `gpu_skinning_tracks_shared` and `masked_jobs_follow_sparse`.

- Reused the 3B.5 release commands and local `verify.py library viewer`, `verify.py photos` and `compare.py` with the Medium control added. Used the 3C Low example commands and 3G–H extended test commands for the 12 arm hashes, layout switches, mixed views, effects and recovery. No interactive viewer checks.
- Local evidence in `target/typed-point-and-pose/bac784c/3i/` includes `build.py warm enum typed` and `ab.py`. The latter wraps `shared_stages`, `verify_bevy_plugin_camera` and `three_layouts` with the 3G supervisor settings. The private comparison copy under `experiments/cloud-boundary-27/` is disposable. Use the measurements above after cleanup.
- 104 successful supervised jobs with both boundaries and recovery, plus the separate pre-fix failure with recovery. Peak whole-board growth over each initial sample ranged from 165 to 560 MiB on the RTX 5070 Ti. This is independent of the allocation figures above.

**Checkpoint C** — Decide whether typed registration improves safety or extension enough to retain it. Identify remaining RWR coupling and unsupported combinations. Review any public registration or shader API separately before committing to compatibility guarantees.

## Stage 4 — Qualify generalised rendering strategies

Ultra already ships. Qualify each additional layout against the [current baseline](#current-architecture-baseline). Keep changes to Auto and any comparison of fused versus separate skinning independent of this decision.

**Approved design goal — declare each point format once.** For a new point format that uses an existing deformation model, the author should normally supply one typed layout declaration and one WESL decoder. Medium and High should consume the same registered layouts as Ultra. Reuse decoding, deformation and compatible projection maths in Low’s vertex path too. Each strategy retains control of execution, intermediate storage and rasterisation. Static layouts should need no pose page or skinning dispatch.

### 4A — Audit layout support

- [x] Map requests to verified routes and identify unsupported combinations and fallback limits.
- [x] Trace `PositionColour + NoPose` through registration, upload, shader bindings and submission. Separate a reference image from a supported renderer path.

**Baseline at `9ce9dd2`.** The [3I controls](#3i--qualify-the-boundary) cover Vulkan and DX12. “Unavailable” means no complete plugin path exists today. The experimental columns describe fixtures, not CLI choices for those formats.

| Requested profile | Packed + Matrix17 | Packed + Matrix32 | PositionColour + NoPose | All three together |
| --- | --- | --- | --- | --- |
| Low | Vertex skinning, direct indexed Classic | Unavailable | CPU-built mesh reference only | Unavailable |
| Medium | Compute skinning, direct Classic by default, indirect optional | Unavailable | Unavailable | Unavailable |
| High | Compute skinning, compacted indirect hardware coverage and Standard contours. Direct Standard for supported captures | Unavailable | Unavailable | Unavailable |
| Ultra | Staged compute skinning and compute rasterisation | Test-only separate pose page | Feature-gated static projector, no skinning | Test-only grouped projection, shared opaque winners and independent fading surfaces |

**Where the paths diverge**

1. [Registration](../../../crates/bevy_animated_pointclouds/src/render/registry.rs) declares the point decoder, pose contract and entry shader, installs the built-in pair and checks its module paths and stride against a closed match. [Asset registration](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) embeds the decoder and projector. Another format currently needs edits in both places.
2. [Static extraction](../../../crates/bevy_animated_pointclouds/src/render/static_cloud.rs) retains a typed lease, validates finite positions and opaque packed colour for Ultra, uploads pages and supplies an instance row without a pose. [Ultra groups](../../../crates/bevy_animated_pointclouds/src/render/raster/groups.rs) skip skin jobs for these pages. The [projector](../../../crates/bevy_animated_pointclouds/src/shaders/raster/project_static.wesl) imports the position decoder and shared footprint functions. Its [bindings](../../../crates/bevy_animated_pointclouds/src/render/raster/pipelines.rs) use draws, points, records, ranges and sources at 0, 2, 3, 19 and 20. Animated projection additionally reads centres at 1. Reuse this wiring for another compatible layout.
3. The [Low example](../../../crates/bevy_rwr_anim/examples/static_cloud.rs) expands points to a mesh for a fixed camera. The [billboard path](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) imports the packed decoder and skinning library. Group 3 always reads packed points at 0 and either poses at 1 or centres and offsets at 1 and 2. [Binding preparation](../../../crates/bevy_animated_pointclouds/src/render/bindings.rs) and [drawing](../../../crates/bevy_animated_pointclouds/src/render/draw.rs) require a point and pose pair. Missing buffers can skip a draw. Ultra rejection therefore cannot guarantee a complete mixed billboard image.
4. [Compute dispatch](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs) validates Matrix17 strides and binds packed points, poses, jobs and centres. [Skinning](../../../crates/bevy_animated_pointclouds/src/skin_centres.wesl) already shares the packed decoder and deformation maths with Low. Extend selection of the layout and binding shape here. Keep hardware clip-space expansion and Ultra sample rectangles separate.
5. [High compaction](../../../crates/bevy_animated_pointclouds/src/render/indirect/hybrid.rs) consumes shared centre ranges, requires one view and pipeline across runs and admits at most 512 jobs. [Standard](../../../crates/bevy_animated_pointclouds/src/render/indirect/standard.rs) separately requires slot < 65,535 and at most 65,536 points per draw. The [quad index](../../../crates/bevy_animated_pointclouds/src/render/shared_index_buffer.rs) changes width above 16,384 points. Neither a wider index nor ordinary indirect submission proves High coverage.

**Fallback.** Ultra requires a supported perspective Core3d camera, sampleable depth, RGBA16F, 4× MSAA, subgroups, 64-bit atomics, adequate storage and ready pipelines. Missing capability, pending uploads or insufficient budget can return the view to ordinary drawing. For Matrix17, allow compatible direct paths where policy permits. For mixed inputs, require complete camera admission or an explicit unsupported result before claiming success. Check High compaction and Standard status separately. Per-point height effects currently have Ultra evidence only.

**Verification correction.** A shared Cargo target reused the 3I timing executable for the final debug checks. That copy deliberately omitted reversed registry order. Rebuilt the workspace binary after refreshing the timestamp on `mixed.rs`, checked its SHA-256 changed from `67056417…` to `D461446E…` and confirmed no timing markers remained. Use distinct target directories for future source copies.

- `cargo test --locked -p bevy_voxel_anim --lib --features static-cloud,bevy/statically-linked-dxc` passed 317 tests, 156 ignored by default. All 13 focused input, registry, binding, index and admission tests passed separately.
- Repeated the ten 3I device checks per backend and 14 supervised jobs across both APIs using the 3G commands. Mixed layouts with reversed registration, point effects, frozen glow, both arms, page switching and recovery passed. All 12 arm hashes matched and all guards recovered. Logs under `target/typed-point-and-pose/9ce9dd2/4a/`. Retain the 3I selector timing comparison separately. No fresh release exports or interactive checks in 4A.

### 4B — Extend the billboard path

- [x] Review moving the private layout contract above the strategy modules. Reuse the existing IDs and typed leases. Keep shader and binding specialisation local to each strategy.
- [x] Start with a static Low draw using the existing shared index buffer, instance table and point page. Omit pose resources and skin jobs. Compare against the independent mesh at the fixed camera, then move the camera and test an animated neighbour.
- [x] Reuse the static draw alongside compute-skinned Medium draws. For High, compare reading static centres directly from source pages with caching them once per allocation. Preserve shared depth and owner ordering across compatible runs. Verify the same input on each supported path and explain remaining format-specific wiring at Checkpoint D.

#### 4B results against `093de9b`

[Registration](../../../crates/bevy_animated_pointclouds/src/render/registry.rs) and [static extraction](../../../crates/bevy_animated_pointclouds/src/render/static_cloud.rs) now sit above the strategies. The experimental `static-cloud` feature keeps the typed 16-byte lease, checks the no-pose layout once during extraction and shares the instance table. The former Low mesh control is available as `reference`.

| Route | How the same opaque cloud draws |
| --- | --- |
| Low | [Vertex variant](../../../crates/bevy_animated_pointclouds/src/render/static_draw.rs) reads the same position and colour decoder as Ultra. One point binding, shared index prefix, no pose binding or compute work. |
| Medium | [Prepare](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs) caches static local positions in the shared centre buffer. Only animated batches dispatch skinning. |
| High | The same centres participate in visibility and compaction alongside animated neighbours. A page change splits a draw run while retaining common depth, original point numbers and Standard owners. |
| Ultra | Continues to project from source pages without static skin jobs. |

**High choice.** Direct reads save 16 bytes per cached point. High currently binds one centre buffer for visibility and shares its range starts with the compacted remap. Source pages can each start at zero and their fourth word is colour, where visibility expects homogeneous 1. Direct mixed reads would require page-specific bindings or dispatches, separate source and remap addresses and shared depth arbitration across them. Retain cached positions for now. This is an architectural comparison. Only the cached High path was implemented and verified. Compare costs in 4D before claiming a speed advantage.

The cache uploads from the retained CPU lease when a slot, allocation, range or backing buffer changes. Repeated instances still need separate ranges. The [posed vertex shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) uses bit 31 of its private offset to select the second 8-byte pair for static colour. Visibility offsets remain untagged. This two-format shortcut and the CPU position conversion are still format-specific. Revisit a common decoder contract before opening registration to callers.

**Checks.** Local evidence under `target/typed-point-and-pose/093de9b/4b/`. No timing, interactive viewer or fresh export claims.

- Built `cargo build --locked -p bevy_voxel_anim --example static_cloud --features static-cloud,bevy/statically-linked-dxc`. Used the 3C supervisor settings with `<low|medium|high|ultra> <torus|solid|probes> <body|outline> image.rgba` at 320 by 256 on Vulkan and DX12. All 48 SHA-256 comparisons matched. Low and Medium used the 3I mesh controls and High and Ultra used 3H Ultra. Repeated all eight torus outlines after separating extraction and requiring active Standard on High. Static-only views reported no skinning.
- Supervised the three [neighbour tests](../../../crates/bevy_rwr_anim/src/render/raster/mixed.rs) on both APIs. Moved a green probe in front of, behind and beside the running cowboy, changed pose and translated the camera. High required both draws compacted and Standard active. The first Low fixture placed the probe at x = 26 where the moving silhouette changed 14 green pixels. At x = 40 the separate pose check stays clear of the arm. The intentional overlap test remains.
- Both APIs also passed the 3A/3I camera, recovery, three-layout, point effect and frozen appearance controls and ten small GPU tests each using the 3I filters. Default Vulkan recovery passed separately.
- `cargo fmt --all --check`, strict plugin Clippy and `cargo test --locked -p bevy_voxel_anim --lib --test playback` passed. Default ran 316 library and 15 playback tests with 152 ignored. Static-cloud with static DXC ran 317 and 15 with 159 ignored. GPU checks above ran separately.

### 4C — Verify admission and fallback

- [x] Preserve Classic’s two footprints and depth bias. Standard and Enhanced use body coverage followed by contours. Verify High’s retention rule and the shared filter, selection ownership, moving fade windows, F12 and Photographrwr. Check High’s 16-bit point and owner fields independently of quad index width. Test a cloud too large for High without silently truncating it.
- [x] Admit each camera as a unit. Check device limits, pipeline readiness, sampleable depth, 4× MSAA, styles, supported material inputs and pending uploads. Require a complete compatible fallback or an explicit failure. Keep strict timings and exports honest about the selected path.

#### 4C results against `1cfb64e`

- [Camera admission](../../../crates/bevy_animated_pointclouds/src/render/static_draw.rs) checks the complete visible billboard set on hardware cameras containing experimental static draws. It checks both vertex variants as needed, resident pages, valid instance rows and index prefixes. A pending page or pipeline reports `Pending`. Unsupported static input such as a bone palette reports `Incomplete`. With no complete draw available, the camera withholds the voxel layer, including private fades. Ordinary animated-only cameras skip the extra scan.
- The [mixed regression](../../../crates/bevy_rwr_anim/src/render/raster/mixed/admission.rs) removes a resident static page, restores it, toggles an invalid palette and restores the material. Low, Medium and High reported zero of two draws during rejection and reproduced the original frame byte for byte on recovery. The test withdraws a GPU resource deterministically. It does not depend on real upload latency.
- A one-byte Ultra budget, disabled MSAA and depth without texture binding each returned the two-cloud view to Medium. Each fallback matched its corresponding billboard control. Restoring the camera recovered the Ultra image. With packed atomics and subgroups withheld, the separate plugin fixture reported `Device` and matched Low.
- [Hardware Standard](../../../crates/bevy_animated_pointclouds/src/render/indirect/standard.rs) reserves owner zero and stores `slot + 1` in the upper 16 bits. Slots 0 through 65,534 and local point numbers 0 through 65,535 fit. Index width changes after 16,384 quads. With only the final point visible, 65,536 points used compacted Standard, 65,537 used a complete unfiltered Classic indirect draw, and 65,536 restored Standard. All three showed the last green point. The owner-slot boundary was checked numerically. A successful indirect submission alone cannot certify Standard or compaction.
- Supervised Vulkan and DX12 on the RTX 5070 Ti. From the 4B static DXC test build ran `owner_boundary`, all three `*_neighbours`, `verify_bevy_plugin_fallback` with `RWR_STRATEGY_DISABLE=all`, `frozen_appearance` and `three_layouts`. Also ran `standard_visibility` and `visibility_layers` per backend. Compaction preserved the one-sample gap, depth ties, near-plane and cutoff cases. Standard uses only body coverage, so changing Classic width and depth bias left the samples unchanged.
- Repeated the 3B.5 release builds and the 3I `verify.py library`, `verify.py viewer`, `verify.py photos` and `compare.py` workflow in `target/typed-point-and-pose/1cfb64e/4c/`. All 60 decoded PNG and 28 raw frame hashes matched. Coverage included Classic shots, Standard and glow F12, moving selection and fade windows, sequences and catalogues. All 62 release jobs and 18 final additional supervised cases recovered. The 15 focused benchmark, F12 and CLI contract tests passed with 10 ignored. No interactive review.
- Workspace formatting, strict plugin Clippy and the 4B test commands passed. Default ran 317 library and 15 playback tests with 152 ignored. Static-cloud with static DXC ran 318 and 15 with 160 ignored. Also linted the library with `static-cloud,visibility-probe`. The supervised cases above are separate from these counts.

**4D measurement lead.** Relative to 3I, the maximum reported `peak_bytes` across the seven High selection-fade frames increased by 2.27 MiB on Vulkan and 0.19 MiB on DX12. Ultra was within 0.07 MiB on both. These release controls used animated inputs without the static feature. Repeat under matched conditions before drawing conclusions about allocation or performance.

### 4D — Compare workloads and memory

- [x] Compare single clouds, full and partial grids, overlapping fades, mixed layouts, high occlusion and simultaneous captures. Include [resolution-aware storage](plan_00035_surface_storage.md#stage-6--resolution-aware-winner-budgets), compact winners, per-view scratch, shared pages and replacement peaks. Preserve [independent surface winners](../../../crates/bevy_rwr_anim/docs/render-architecture.md#surface-opacity-contract) through recovery. Keep stress tiers separate from gameplay decisions.

#### 4D results against `988e984`

**Production grids.** Reused the 3I and 4C release binaries without `static-cloud` (SHA-256 prefixes `83DAE0AD5CB0` and `EB01628E93F6`). Ran `scripts/Compare-LabBench.ps1` with both builds, `-Supervised -Backend vulkan -Pairs 2 -Preset quick -PeakMiB 3072 -ResizeMiB 512`, each combination of `-Grid full|partial` and `-RenderPath compact-indirect|compute-raster`. All 32 serial headless processes completed on an RTX 5070 Ti, driver 617.42, with 274 vanilla models running. Local reports under `target/typed-point-and-pose/988e984/4d/`.

| Path and grid | Playing change / A/A spread (ms) | Paused change / A/A spread (ms) |
| --- | ---: | ---: |
| High full | +0.189 / 0.069 | +0.194 / 0.199 |
| High partial | +0.197 / 0.518 | -0.049 / 0.272 |
| Ultra full | -0.213 / 0.108 | -0.106 / 0.367 |
| Ultra partial | +0.003 / 0.210 | +0.021 / 0.207 |

Values are median paired changes in frame medians and largest absolute control changes. Both full playing pairs moved in the same direction for each path, but the harness rated full-grid results inconclusive and partial grids exploratory. These binaries span multiple revisions. Avoid attributing the differences to one change or changing defaults on these short runs.

**Selection fade.** Repeated the 4C `raster_selection_fade` control twice per profile and API. All 56 raw frames matched. High Vulkan allocator peaks were 177,051,536 and 177,050,208 bytes against 177,050,352 in 3I. DX12 peaks were 201,981,952 and 201,195,520 against 201,195,520. The original Vulkan increase did not persist. This is the maximum sampled wgpu device allocation, including unrelated resources. It cannot isolate a buffer or driver residency.

**Paired views.** The supervised `mixed::workloads::paired_views` release test uses a 256 by 256 camera, four warm updates and 31 serial updates with a device drain. Each slab contains 1,024 static points. A fully covered second slab shares the page at a different offset and leaves every pixel unchanged. Move the front slab aside and add the 1,923-point running cowboy at a fixed pose. Compare both camera images and require the original after closing the second. These concurrent offscreen cameras test shared resources independently of 4C's F12 checks.

| Profile | Single / covered / mixed / two cameras, Vulkan (ms) | Same order, DX12 (ms) |
| --- | --- | --- |
| Medium | 0.864 / 0.790 / 0.774 / 1.140 | 1.151 / 1.045 / 1.164 / 1.707 |
| High | 1.050 / 1.020 / 1.137 / 1.157 | 2.023 / 1.385 / 1.531 / 1.676 |
| Ultra | 0.948 / 1.138 / 1.020 / 1.691 | 1.341 / 1.420 / 1.532 / 2.477 |

- The first High test incorrectly expected two concurrent compacted views and timed out. The supervisor recovered. Both corrected runs verified ordinary submissions with Standard off for the pair and compacted Standard restored afterwards. High owns one remap. Its pair timing includes that fallback.
- Medium and High centre capacity rose from 16,384 to 32,768 to 63,536 bytes and stayed there for the second camera. `cache_static` skips rewriting a retained slot when the output, page, allocation revision and destination match. The test measures capacity, not write frequency or isolated cache savings. Ultra reads static points directly but the app still held a 63,536-byte billboard buffer in the mixed case. Ultra private raster reservations went from 10.41 to 20.83 MiB and back.
- `three_layouts` matched the single-layout reference through four independent fades and crossing. Four-fade mixed medians ranged from 1.58 to 1.68 ms Vulkan and 2.16 to 2.33 ms DX12, against 1.42 to 1.46 and 2.25 to 2.26 ms respectively. These small samples do not establish a general format penalty.

**Overlap and storage.** Ran the 4C host's `raster::fades::cost` with case `<high|ultra>-1080-trial-<0|2|9>` and ten actors. Each entry below is one 121-frame series after settling. Changing fade count also changes the opaque workload. The nine-fade case is a stress test.

| Profile | Vulkan median, 0 / 2 / 9 fades (ms) | DX12 median (ms) | Nine fades above own opaque allocation, Vulkan / DX12 |
| --- | --- | --- | --- |
| High | 4.02 / 3.71 / 4.25 | 5.79 / 4.52 / 4.94 | 89 / 92 MiB |
| Ultra | 3.22 / 4.15 / 5.58 | 4.00 / 4.83 / 6.91 | 95 / 105 MiB |

One High Vulkan two-fade entry took 40.45 ms. Keep this separate from sustained costs and repeat before diagnosing startup.

- `verify_capacity` checked nine independent fades. Compact winner pages and metadata used 8.16 MiB dense and 2.13 MiB sparse. Ultra charged 9.66 MiB during second-view replacement, settled at 7.06 MiB and returned to 2.13 MiB. Both APIs restored the image through camera release and budget rejection.
- `capture_and_resize_admission` models a live view plus frozen pose sharing the same point page. Adaptive single / paired reservations were 294 / 587 MiB at 1080p, 522 / 1,043 MiB at 1440p and 1,173 / 2,346 MiB at 4K. The 1440p to 4K live replacement charged 1,694 MiB. These are admission calculations, not measured peak VRAM. Keep the 3 GiB Ultra budget. Million-point preflight remains separate from viewer evidence.

**Verification.** Built with `cargo test --locked --release -p bevy_voxel_anim --lib --features static-cloud,bevy/statically-linked-dxc --no-run`. The release binary passed 318 tests with 161 ignored by default. Ran the named GPU filters separately using `tools/gpu-benchmark/supervise.py`, `RWR_VIEW_PROFILE`, one test thread, Vulkan and DX12, 3,072 MiB peak, 512 MiB resize, 2,048 MiB reserve and 240 s deadline. All 32 final offscreen jobs recovered. Formatting and strict crate Clippy passed. No interactive check or windowed performance claim.

**Recommendation.** Retain the existing cache and per-view admission rules. Investigate the full-grid High signal with longer paired runs if considering a performance change. Keep multi-camera High fallback explicit in 4E.

### 4E — Qualify transparency

**Capability boundary.** [Unified transparency](plan_00037_unified_transparency.md) is required to promise correct intersections with participating transparent meshes. It does not block Stage 3, opaque compute, cloud-only fades or evaluating extraction. A reusable pipeline can expose these independently. Keep the renderer’s internal winner stride and mesh capture strategy out of the host’s point and pose types.

**Plan 37 · Checkpoint D approved.** [Plan 37 · 4G](plan_00037_unified_transparency.md#4g-results--3f921cf-plus-trial) supports testing opt-in 4× RGBA16F views with explicitly participating, unlit constant-colour alpha triangles. Keep ordinary and cloud-only routes independent. Reject an incomplete mixed result on overflow or unsupported inputs. Ordinary blending is a degraded fallback for intersections (4/12 probes). The 4K crossing fixture took 6.37 ms Vulkan and 6.58 ms DX12 per serial frame, with a projected view charge of 1,208 MiB. Require separate evidence for textures, lighting, moving bounds or broad glass coverage before enabling a graphics preset.

- [x] Distinguish opaque, independently fading cloud and mixed mesh support per view. Require [Plan 37’s crossing checks](plan_00037_unified_transparency.md#stage-4--bound-cost-and-verify-integration) before advertising mixed mesh ordering. Record unsupported combinations explicitly.

#### 4E results against `27838f3`

| Camera route | Verified scope | Limit |
| --- | --- | --- |
| Low and GPU-counted indirect | Opaque draws and ordered camera dithering for animated actors | No per-sample transparency ordering guarantee |
| Medium direct and CPU-counted indirect | Opaque draws and private surface blending for a single animated fade | No mixed mesh qualification |
| High | Opaque static and animated neighbours. Independent animated fades with participating glass | One live indirect remap. Two live High cameras fall back together. No static fade claim |
| Ultra | Opaque and fading animated actors. The experimental static, Matrix17 and Matrix32 fixture also crosses a participating pane | Matrix32 uses injected test pages. No general public layout registration |
| F12 and Photographrwr | Single frozen subject and transparent background | Separate capture path. No proximity fade or mixed scene claim |

**Intersection evidence.** The [hardware control](../../../crates/bevy_rwr_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit/live.rs) and [compute control](../../../crates/bevy_rwr_anim/src/render/raster/tests/ghosts/check.rs) each passed 12/12 transparent and 12/12 opaque probes across Vulkan and DX12. Their RGBA bytes agreed for every matching probe. The tilted pane crosses two arms at x = 102, 128 and 154 in a 256 by 256 frame viewed from both directions. The ordinary 4/12 result above is historical.

The [typed regression](../../../crates/bevy_rwr_anim/src/render/raster/mixed.rs) now moves the extended cloud and pane through three other fading surfaces. The pane lay between winners at 31,268 and 35,134 samples respectively on both backends. Each mixed image matched the homogeneous control exactly. The [CPU check](../../../crates/bevy_rwr_anim/src/render/raster/fades/tests.rs) now projects pane depth from each fixture's eye position. Independently sorting saved winners and the pane reproduced each final pixel within one 8-bit channel value. Removing glass restored the cloud-only image.

High and Ultra also passed the viewer pair and nine-actor stack. With nine surfaces plus glass, 25,619 samples required replay and 4,260 placed glass between clouds. Overflow discarded the overlay and restoring capacity reproduced the reference. The live controls checked unsupported mesh, preparation failure and recovery. All 20 guarded processes exited successfully and recovered.

**Reproduction.** Use the 4D release and supervisor commands with `RWR_CAMERA_HDR=1` for the legacy controls. Run ignored filters `oit::live::intersections` (case `oit-wall`), `oit::live::changes` (`oit-live`) and `verify_bevy_ghosts` on both APIs. The first two report serial completion and zero timeouts without timing boundaries. Compare the `intersection` rows by blend, eye and x. Run `verify_fade_stack` and the 4C host's `oit_pair_overlap` on High and Ultra, then `three_layouts` on Ultra. The rebuilt test binary repeated both stack profiles and the new crossing. Evidence under `target/typed-point-and-pose/27838f3/4e/`. Renderer release tests passed 318 with 161 ignored by default. All 25 MSAA OIT library tests, formatting and strict renderer Clippy passed. No interactive review.

**Approved scope.** Keep [mesh participation](../../../crates/bevy_msaa_oit/src/lib.rs) explicit on full-target 4× HDR cameras with CPU-readable triangle geometry and unlit, untextured constant-colour alpha blending. Require camera and completed render diagnostics. Preparation rejection can leave ordinary draws with degraded ordering. Overflow rejects the participant overlay. Do not promise correct intersections for unmarked meshes, lighting, textures, arbitrary viewports or other sample counts. Keep 4C fallback and 4D budgets, leave Auto unchanged and assess extraction separately.

**Checkpoint D approved** — Retain the verified layout and strategy combinations, fallbacks and resource limits. Defer broader mesh support and changes to Auto. The following refinement and research notes do not gate this review.

### Standard outline refinements

Follow [Plan 40’s review order](plan_00040_viewer_settings.md#standard-outline-refinements-before-the-appearance-tab) before exposing new controls. The [shared filter](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) serves both hardware and compute winners. [Opaque presentation](../../../crates/bevy_animated_pointclouds/src/render/standard.rs) writes depth and colour without blending. Previously a faint exterior band with nonzero alpha could therefore become solid black against the sky.

- [x] Compute a smooth crease strength per actor at 40% for projected voxel widths up to 1 px and 100% from 4 px onwards. Apply it to the interior colour mix only.
- [x] Represent fractional exterior width with a stable 4× MSAA mask. At 1.25 px the outermost band should claim one sample out of four wherever all four source samples are present. Reject uncovered candidates before they take depth or hide another actor. Apply character opacity separately and once.
- [x] Verify integer and fractional widths, rear colour and depth, an opaque wall, interior colour and both shader variants. Keep Classic and the independent surface research controls unchanged.
- [x] The user preferred the revised outlines. Retain 25% of projected width and the 1–4 px clamp.

**Deferred tuning.** Use [Plan 40’s Appearance tab](plan_00040_viewer_settings.md#45e--appearance-and-nested-toml) to compare High and Ultra at matched middle and far distances. Try a 1.125 px floor and 20% scaling independently before combining them. With opaque ink and full source coverage, the current inclusive 4× MSAA threshold gives 1.125 px and 1.25 px the same exterior mask. A true halfway exterior would need finer coverage, for example by varying the weight of the last sample. Internal crease contrast can already differ between those widths.

**Checks on top of `2fc48d1`.** The [interface test](../../../crates/bevy_rwr_anim/src/render/raster/tests/effects.rs) validates both shader variants and the [synthetic test](../../../crates/bevy_rwr_anim/src/render/raster/tests/coverage/standard.rs) runs the Ultra filter on a 16×16 block. With opaque ink and full source coverage, widths of 1, 1.25, 1.5, 1.75 and 2 px covered 0, 1, 2, 3 and 4 samples in the second band. The other samples kept their original colour and depth. An opaque wall blocked the outline. A white crease with black ink retained 80% of its linear intensity at distance and 50% at full contrast with the same 1 px exterior. The [presentation shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/camera.wesl) discards empty samples and applies fade opacity once. The fixture stops before presentation.

`cargo test --locked -p bevy_voxel_anim --lib -j 1` passed 293 tests with 219 ignored. Run `cargo test --locked -p bevy_voxel_anim --lib -j 1 -- standard_coverage_preserves_unclaimed_colour_and_depth --ignored` separately. It passed with `WGPU_BACKEND=vulkan` and `WGPU_BACKEND=dx12`. Formatting and `cargo check --locked -p animatrwr --features compute-rasterisation` passed. Plugin test Clippy reported 41 warnings outside the changed code.

### Resolving deep transparent stacks

**Conditional research.** [Plan 47](plan_00047_multiple_fading_characters.md#future-research--deep-stacks) records the adopted cloud path and potential follow-ups. Reopen only for measured problems with deep stacks or new contributor types.

Retain both references from the [matched storage comparison](plan_00025_compute_rasterisation.md#94f4-results). Use stored winners for deep stacks and on-demand replay under memory pressure. Check moving Vulkan p95 alongside storage. Defer direct replay writes.

Apply the [no fixed layer limit](../../../crates/bevy_rwr_anim/docs/render-architecture.md#surface-opacity-contract) to every strategy offering exact ordinary transparency. Keep local array sizes and capture layouts private. Follow [Plan 37’s approved coverage rules](plan_00037_unified_transparency.md#4d--coverage-masks-and-depth-reconstruction) across strategies. The [four-depth candidate](plan_00037_unified_transparency.md#optional-follow-up--four-exact-depths) is an internal storage experiment after tile batching. A host can request exact composition and constrain memory without choosing a layer count.

[Plan 25 · 9.4E](plan_00025_compute_rasterisation.md#94e-results) verified the eight-key network with exact replay and compared nearest-first traversal. Retain far-to-near replay as the reference. The [A → C → D experiments](plan_00025_compute_rasterisation.md#94e-follow-up--reduce-repeated-traversal) run before 9.4F. Keep the strategies internal to the renderer.

- [x] **A · Portable replay.** [Eight keys per scan](plan_00025_compute_rasterisation.md#94e1-results) gave the lowest median GPU time on both backends for all tested deep stacks. Both widths preserved stable ties and exact overflow. Review A approved eight keys for both sides of C.
- [x] **C · Dedicated overflow pass.** [The batch-local queue](plan_00025_compute_rasterisation.md#94e2-results) preserved all images and recovered inline on exhaustion. Inline eight-key replay was faster across all 36 GPU cases. Keep this trial opt-in on devices supporting indirect compute. Review C approved this queue as the control for D.
- [x] **D · Cooperative replay.** [One wave per queued sample](plan_00025_compute_rasterisation.md#94e3-results) accelerated the deepest consumer on Vulkan and DX12. Only one of 36 GPU comparisons beat inline replay and its whole update did not improve. Review D approved inline eight-key replay for 9.4F. Both queue consumers remain experimental.

**Future B and E.** Revisit wider local sorts if most overflows are shallow, or contiguous fragment ranges if linked reads limit cooperative traversal. Both must retain exact recovery beyond their working capacity.

**Nearest-first reference.** Select the nearest remaining contribution by depth and the reverse of the reference tie order. Start with `C = 0` and transmittance `T = 1`. Add `T × premultiplied_rgb` to `C`, then update `T *= 1 − alpha`. Finish over the scene with `C + T × scene_rgb` and `1 − T + T × scene_alpha` for premultiplied scene colour. Stop early only when remaining contributions are provably hidden. Treat a nonzero transmittance cutoff as an approximate control.

- [ ] **Tile-local compute.** Compare [Plan 25’s tiled rasteriser](plan_00025_compute_rasterisation.md#94--investigate-overlapping-transparency) with [Plan 37’s captured lists](plan_00037_unified_transparency.md#deep-mesh-stacks). Bin, rasterise and resolve in batches so compute-generated contributions can stay local or be regenerated on overflow. Select each cloud’s surface before applying alpha. Hardware meshes still need capture unless their fragments can also be generated on demand. Measure peak storage and replay cost separately.
- [ ] **Standard neighbourhood reuse.** Follow [Plan 25 · 9.4F.3A–C](plan_00025_compute_rasterisation.md#94f3a--bound-the-standard-neighbourhood-cache) before scaling on-demand winners. Keep the cache internal to mixed compute resolve. Share raw depths within one workgroup and sample, retain exact direct reads for every miss and preserve independent cloud opacity. The slot count must never limit transparent layers.
- [ ] **Resolve scheduling.** Use [Plan 25 · D.5D](plan_00025_compute_rasterisation.md#94d5d--fewer-resolve-dispatches) to compare fewer, larger batches against padded direct resolve. Keep the batch size and dispatch choice internal to each strategy. Recheck the trade-off when compute replaces hardware mesh capture, since that changes fragment lifetimes and scratch storage.

## Stage 5 — Extract a private renderer crate

**Decision after Checkpoint D.** Pursue a private workspace crate with `publish = false`, subject to the coupling audit. Use the [Stage 4 results](#4e--qualify-transparency) at `8ce631c` as the starting baseline. Prove an independent consumer before renaming the integration crate. Publication requires a later decision.

| Owner | Responsibilities |
| --- | --- |
| `bevy_animated_pointclouds` | Static and animated point formats, generic pose storage, GPU pages, instance records, visibility, strategy selection, shading, rasterisation, contours, glow and independent surface winners |
| `bevy_rwr_anim` (formerly `bevy_voxel_anim`) | RWR assets, playback, blending, pose evaluation, animated bounds, model cache, bone colours and snapshot preparation |
| `bevy_msaa_oit` | Participating mesh capture, shared transparency ordering and resolve. Keep this crate independent of point clouds |
| Host application | Cameras, device preferences, controls, diagnostics policy, benchmarks and export requests |

### 5A — Audit renderer coupling

- [x] Trace normal, feature-gated, example and test dependencies from the [plugin exports](../../../crates/bevy_rwr_anim/src/lib.rs) through extraction, rendering and capture. Classify each dependency as move, adapt or retain. Identify any dependency cycles before moving files.
- [x] Inventory [layout registration](../../../crates/bevy_animated_pointclouds/src/render/registry.rs), [input validation](../../../crates/bevy_animated_pointclouds/src/render/input.rs), [pose storage](../../../crates/bevy_rwr_anim/src/poses.rs), hard-coded matrix counts, RWR asset types, embedded WESL paths, scheduling sets and capture acknowledgements. Include fallback paths and fixtures.
- [x] Review the proposed ownership split against [Plan 25 Stage 10](plan_00025_compute_rasterisation.md#stage-10--evaluate-a-reusable-renderer). Record the smallest viable handoff and any blocking dependencies. Resolve architectural conflicts before 5C.

#### 5A findings at `837d4ff`

**Proceed to 5B.** The current Cargo graph has no reverse edge from OIT or the asset crate into animation. Moving `render/` wholesale would create one. The renderer still reads the adapter's cache, skeleton and pose types. Break those dependencies before moving their callers. Keep a single implementation of the GPU paths and retain the existing plugin as the host entry point during migration.

##### Dependency inventory

Audited [Cargo.toml](../../../crates/bevy_rwr_anim/Cargo.toml), Rust and WESL sources, tests, examples and host call sites. Reproduce the graph from the workspace root with `cargo metadata --locked --offline --format-version=1 --no-deps` and `cargo tree --locked --offline -p bevy_voxel_anim -e normal,build,dev` at default and with `--all-features`. The manifest has no direct build dependencies.

| Area | Disposition | Evidence and handoff |
| --- | --- | --- |
| Normal dependencies | Split | Move Bevy render integration, bytemuck, half and renderer errors using thiserror with their uses. Keep `bevy_rwr_assets → rwr_data` in the adapter. Keep `bevy_msaa_oit` independent of both clouds and RWR. Its dependency on `gpu_benchmark` is development-only. |
| Features | Split | Keep `parallel-playback` with RWR evaluation. Move `visibility-probe` instrumentation with rendering and forward the host flag. The `static-cloud` example enables Bevy window and log features. Isolate example needs from headless consumers. Preserve feature-off builds. |
| Examples and tests | Split | Keep playback examples, arm assets, integration tests and installed vanilla fixtures with RWR. The [torus](../../../crates/bevy_rwr_anim/examples/static_cloud.rs) still installs both plugins. Port its procedural scene. Move synthetic layout, pool, shader and compositor tests with their code. Keep WESL, Naga, wgpu, blake3, gizmos and the GPU harness as development tools only where required. |
| Host | Retain | The app already imports assets, animation and OIT directly. A source scan found 227 occurrences of `bevy_voxel_anim` in 58 Rust files under `src/`, including tests. Re-export existing public renderer types through the integration while migrating. Review downstream imports separately from the package rename. |

##### Renderer boundary

| Area | Disposition | Required change |
| --- | --- | --- |
| [Plugin](../../../crates/bevy_rwr_anim/src/lib.rs) and [schedules](../../../crates/bevy_rwr_anim/src/schedule.rs) | Retain orchestration, move render installation | The full plugin installs rendering before playback. Playback uses that fact to select preparation. Keep asset loading, pending roots, clocks, completion events, pose selection, animated bounds and debug controls in the adapter. Allow renderer-only, playback-only and full hosts, including hosts without `RenderApp`. Register render resources once even when the host installs the renderer first. |
| [Geometry cache](../../../crates/bevy_rwr_anim/src/cache.rs), [packing](../../../crates/bevy_rwr_anim/src/point_buffer.rs) and [pool](../../../crates/bevy_rwr_anim/src/point_pool.rs) | Adapt | Keep asset invalidation, model bounds and conversion from RWR points upstream. Move the validated packed record, generic pools, leases and dirty uploads downstream. Today `extract` reads `cache.pool` and [index reporting](../../../crates/bevy_animated_pointclouds/src/render/shared_index_buffer.rs) writes back into the cache. Give the renderer its own pool resource and publish capacity statistics for the adapter to read. Preserve revision checks on reused ranges and classify opacity before rounding alpha. |
| [Pose table](../../../crates/bevy_rwr_anim/src/poses.rs) and [staging](../../../crates/bevy_rwr_anim/src/poses/staging.rs) | Adapt | Move typed row allocation, device limits, dirty range writes and slot retirement to the renderer. Keep `SkeletonData`, serial and parallel sampling and 17-matrix specialisation upstream. Preserve changed-row filtering and safe recycling. The child's `MeshTag` is a page-local slot, unsuitable as a stable identity. |
| [Registry](../../../crates/bevy_animated_pointclouds/src/render/registry.rs), [inputs](../../../crates/bevy_animated_pointclouds/src/render/input.rs) and [extraction](../../../crates/bevy_animated_pointclouds/src/render/extract.rs) | Adapt | Generic row validation exists. The registry still matches a closed tuple of decoder, stride, deformation, matrix count and shader. Ordinary extraction constructs `Matrix17`, while static draws have [separate extraction](../../../crates/bevy_animated_pointclouds/src/render/static_cloud.rs). Let a typed provider bind a lease and optional row, then erase the type behind a validated renderer handle. Keep registry indices private. |
| Hardware and compute | Move after specialisation | [Bindings](../../../crates/bevy_animated_pointclouds/src/render/bindings.rs), [draw checks](../../../crates/bevy_animated_pointclouds/src/render/draw.rs) and [skinning](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs) rely on a fixed pose stride. [Ultra](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) requests `Vanilla` and uses the asset crate's bone limit. Carry layout identity through validation, pipeline and binding caches, batching and fallback. Keep instance rows, projected candidates, visibility, indirect submission, contours and private winners internal. |
| Appearance and identity | Adapt | [Manual fades](../../../crates/bevy_animated_pointclouds/src/render/surface.rs) query skeleton roots and [glow](../../../crates/bevy_animated_pointclouds/src/render/glow.rs) searches children. Resolve the owner and draw explicitly so a standalone cloud need not mimic an RWR hierarchy. Supply optional local fade geometry from [model bounds](../../../crates/bevy_rwr_anim/src/proximity.rs). Keep bone selection upstream and preserve the renderer's per-camera distance, depth, opacity and glow rules. |
| [Snapshots](../../../crates/bevy_rwr_anim/src/snapshot.rs) and [status](../../../crates/bevy_animated_pointclouds/src/render/status.rs) | Adapt | Keep root lookup and F12 policy upstream. Freeze the leased range, typed pose row, transform and resolved effects independently of the live slot. Move draw acknowledgement with the renderer. Preserve [F12](../../../src/plugins/viewer/photo.rs) and [Photographrwr](../../../src/plugins/photographrwr/capture.rs) checks for the requested camera, draw, style and completed route. A plain draw cannot confirm a glow request. |

##### Decisions needed before moving code

1. **Keep the type boundary legal in Rust.** Have the renderer implement supported built-in pairs itself. The adapter can alias `(VoxelPoint8, MatrixPose<17>)`, but a type alias cannot make a foreign tuple local for a trait implementation. Use the [approved 5B layout design](#5b--design-the-public-interface) for built-ins and custom providers. Keep unsupported pairs rejected. [Matrix32](../../../crates/bevy_animated_pointclouds/src/skin_centres.wesl) has a shader variant, but registration is test-only and the [vertex shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) still declares 17. Never reinterpret a 32-matrix row as 17 matrices on fallback.
2. **Move shader registration and imports together.** Under the crate's `src/`, 11 Rust files contain 20 `embedded://bevy_voxel_anim/` references and 14 WESL files contain 39 `bevy_voxel_anim::` references, including fixtures. Update [embedding](../../../crates/bevy_animated_pointclouds/src/render/mod.rs), path checks, conditional modules, diagnostics and the [offline resolver](../../../crates/bevy_rwr_anim/src/render/test_support/shader.rs) in the same move. Distinguish pose stride from unrelated 17-valued bit offsets, palette indices and contour sentinels.
3. **Keep test dependencies one-way.** The typed crossing fixture currently calls helpers that also load RWR actors. Separate procedural reference checks from asset-backed cases. Keep cross-crate regressions in the adapter or host. Adding the adapter as a renderer dev dependency would defeat the independent-consumer check even if Cargo accepted the graph.
4. **Preserve ordering.** Configure device limits and evict stale assets before draw creation. Evaluate poses before staging in `UploadMaterials`. Update bounds after transform propagation and before visibility checks. Keep page growth and pending writes ahead of admission, and extraction readers after `VoxelStatusPublished`. Preserve whole-camera fallback, the one-remap High constraint and aggregate Ultra capture budgets.

**Smallest proposed handoff.** Register each supported layout once. Supply a retained immutable point range, optional typed pose binding with active count, stable owner and draw identity, transform, conservative local bounds and resolved appearance. Add optional fade geometry and effects only as needed. Return typed allocation failures, per-view status, aggregate statistics and capture completion. The adapter should never need to construct a bind group or copy unchanged model points per frame.

**Plan 25 follow-through.** Keep the [Stage 10 baseline](plan_00025_compute_rasterisation.md#stage-10--evaluate-a-reusable-renderer) and [4D budgets](#4d--compare-workloads-and-memory). In 5D require a static-only consumer without pose resources and two independently animated non-RWR instances. In 5F compare the private crate with the existing module using the same hardware and capture settings. The current graph proves neither standalone use nor runtime parity. Those checks remain open.

### 5B — Design the public interface

| API level | What a consumer supplies |
| --- | --- |
| Basic | Points, transform and optional appearance using a built-in layout. Static bounds are automatic. |
| Animated | A compatible pose, active matrix count, deformation choice and updated conservative bounds |
| Advanced | Custom point layout, validation, WESL decoder and optional deformation module |

#### Approved API direction

| Decision | Initial design | What to verify |
| --- | --- | --- |
| Geometry | Make `Assets<PointCloud<L>>` and a `PointCloud3d` handle the primary interface. Pool immutable geometry internally. | Instances share one upload. Replacing or removing an asset keeps outstanding draws and frozen captures valid until their leases retire. Reserve direct GPU inputs for later. |
| Poses | Accept a simple pose component and a bulk submission path into the same renderer-owned typed tables. | Preserve dirty-row staging and avoid a second full matrix copy. Define which source owns each instance and how stale or conflicting submissions fail. |
| Appearance | Put point size and tint in `CloudAppearance`. Compose optional outline, glow and opacity components. | Keep packed GPU rows private. Verify defaults, live changes, effect removal and capture. The adapter resolves RWR bone colours and skeleton overlays. |
| Bounds | Derive local bounds once per static geometry revision. Accept dynamic or conservative animation-wide bounds from animated consumers. | Ensure displaced points remain visible at frustum edges. If no safe bound exists, avoid rest-pose culling. |
| Strategies | Set a global renderer default and allow camera overrides in the design. Keep graphics profile names and Auto policy in the host. | Define precedence, strict rejection and fallback for unsupported view combinations. Preserve High's single live remap and Ultra's aggregate budget. |
| Extensions | Design for custom decoding and deformation. Prove a consumer-defined point decoder with existing deformation first. | Validate layout, shader inputs and fallback compatibility before exposing arbitrary external WESL. |
| Composition | Investigate a default-enabled `oit` feature making `bevy_msaa_oit` optional. Leave mesh participation explicit per camera and entity. | Compare opaque, solo fade, overlapping clouds and participating glass with the feature on and off. Document available routes and diagnostics. |
| Compatibility | Preserve the high-level playback and spawning API through `bevy_rwr_anim`. | Audit uses of `BillboardBuffers`, `BillboardDraw`, `VoxelBindGroups`, `PointAllocation` and `SkinnedUniforms` before deciding which to adapt, re-export or retire. Review breaking changes first. |

**OIT dependency check.** The [current fade provider](../../../crates/bevy_animated_pointclouds/src/render/raster/fades.rs) imports `OitScene`, `ProviderView` and `Standalone` even for cloud-only overlap. Skipping mesh buffer allocation and removing a Cargo dependency are separate tests. Preserve independent surface ordering in default builds. Before making the dependency optional, establish the smallest feature-off path and how it reports unsupported overlap. Avoid silently substituting ordinary blending.

**Basic usage target.** The standalone example should need only a registered layout, generated points and standard Bevy setup. API names remain provisional.

```rust
fn setup(mut commands: Commands, mut clouds: ResMut<Assets<PointCloud<StaticCloud>>>) {
    let torus = clouds.add(PointCloud::try_new(generate_torus()).expect("valid torus"));
    commands.spawn((
        PointCloud3d(torus),
        Transform::default(),
        CloudOutline::default(),
        CloudGlow::default(),
    ));
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0., 0., 10.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}
```

#### 5B interface contract for review

The [approved direction](#approved-api-direction) determines the public responsibilities. The signatures below are proposals for 5C. The Rust trial covers type identity and validation only.

##### Geometry and instance ownership

- [x] Define a fallible asset boundary. `PointCloud::<L>::try_new(points)` takes owned records, validates them once and retains immutable shared storage. Reject empty or oversized ranges, invalid coordinates, malformed records and impossible matrix indices. Derive a conservative local AABB, opacity before quantisation and the highest required matrix count. Custom decoders must supply equivalent CPU metadata. The adapter converts RWR points once when building the asset.
- [x] Bind `PointCloud3d<L>(Handle<PointCloud<L>>)` to the draw entity. Instances sharing the asset reuse a single upload per revision and device. The asset owns the CPU data, the pool owns GPU pages, and extracted draws retain leases. Key content by asset identity and revision. Use a strong reference to the same records for recovery rather than another full CPU copy.
- [x] Define replacement and removal. Prepare a new range before publishing a replacement. A pending or failed revision reports its state and cannot pair new bounds with old points. Removed assets stop future draws. Release old ranges only after extraction, frozen references and queued GPU use are safe. On device recreation invalidate device handles, then repopulate from retained data.
- [x] Use the draw entity as owner by default. The adapter may supply a separate stable root for selection, manual fade and diagnostics. Apply local appearance, optional effects and camera settings before packing private GPU rows. Recompute static bounds on revision or footprint changes. For animated draws accept conservative clip bounds or current posed bounds after evaluation. Without either, disable unsafe frustum rejection.
- [x] Freeze a point lease, an independent copy of the active pose, transform and resolved effects for each capture. Acknowledge only the matching camera request, entity, route and style. Submission and readback are separate. Live despawn, slot recycling or a subsequent capture must not change the frozen draw.

##### Pose submission

Both routes use one renderer-owned table per compatible pose format. The host controls animation time. A static layout requires no pose component, row or dummy matrix.

| | Simple ECS consumer | Bulk adapter |
| --- | --- | --- |
| Input | Attach `CloudPose<N>` containing the active matrix count and a fixed-capacity row. | Mark the draw for external poses. Submit changed rows by draw identity through a short-lived typed writer during pose preparation. |
| Updates | Change detection stages new or edited components. | Resolve the current lease, validate the batch, then write directly into the staging destination. Preserve dirty masks and contiguous uploads without an intermediate component copy. |
| Unchanged frames | Retain the last valid row. | Omitted rows retain their last valid content. Reinitialise new, recycled or recreated destinations even if the source pose was unchanged. |
| Errors | Missing pose on a skinned layout, conflicting writers and poses on static layouts are invalid. | Reject duplicate writes, stale generations and incompatible layouts before publishing. Never expose a raw slot or an uninitialised row. |

- [x] Specify one writer per instance and an explicit ownership change. Changing source invalidates the old binding and requires a full first row. Refresh leases before staging, stage after animation and publish before extraction. The adapter schedules against the renderer's preparation sets. Renderer systems never import `SkeletonData` or playback sets.
- [x] Separate capacity, active count and page length. Require `required <= active <= N`, nonzero active count, complete rows, valid local slot and device binding limits. `MatrixPose<N>` describes storage. `CloudPose<N>` carries the simple consumer's values. The 17- and 32-matrix strides are 1,088 and 2,048 bytes. `VoxelPoint8` can address at most 32 matrices. Keep the 17-matrix choice in the RWR adapter.

Proposed usage for the two input paths, shown separately. The renderer owns the destination in both cases.

```rust
// Simple path. Update the component only when the pose changes.
commands.spawn((PointCloud3d(robot), CloudPose::<32>::try_new(matrices, active)?));

// Bulk path. The adapter opts the child into external submission at spawn.
commands.spawn((PointCloud3d(model), ExternalPose::<17>));
// In the preparation system, submit borrowed rows for changed or newly leased draws.
writer.write_batch(changed_draws)?; // (draw entity, active count, &[Mat4; 17])
```

##### Typed registration and admission

```rust
// bevy_animated_pointclouds
pub type SkinnedVoxels<const N: usize> = (VoxelPoint8, MatrixPose<N>);
pub type StaticCloud = (PositionColour, NoPose);

// bevy_rwr_anim
pub type RwrLayout = SkinnedVoxels<17>;

// Standalone application, during setup
app.add_plugins(AnimatedPointCloudPlugin);
app.try_register_cloud_layout::<StaticCloud>()?;
app.try_register_cloud_layout::<SkinnedVoxels<32>>()?;
```

- [x] Install one renderer per app. Register layouts before renderer initialisation finishes. Validate descriptors before assigning registry-local IDs. Repeating the same type and descriptor should reuse the registration at the plugin boundary. A conflicting descriptor, late registration or missing decoder returns a typed error. Preserve the existing lower-level duplicate check. Keep numeric IDs and pipeline keys private.
- [x] Use a renderer-owned generic implementation for `(VoxelPoint8, MatrixPose<N>)` and an explicit static pair. Consumer-defined marker structs select their point and pose types. Validate all providers through the same contract. Prove a custom decoder against an existing deformation before exposing external deformation shaders. Defer blanket tuple implementations.
- [x] Separate type validity from route availability. Check the source decoder, pose stride, effects, bindings and compiled shader variants for every visible layout. A 24-matrix type can be legal Rust without a working pipeline. A registered 32-matrix raster variant cannot use a 17-matrix vertex fallback. Report unsupported routes and transient pipeline preparation separately.
- [x] A camera override takes precedence over the global request. Apply device and aggregate resource limits after resolving the request. Strict mode rejects the whole unsupported view. Permissive mode may select a compatible whole-view fallback and must report why. Reject when no compatible path exists. Preserve existing High remap limits, Ultra budgets and capture rules. Keep host graphics names and Auto policy outside the renderer.

##### Composition and compatibility

- [x] Trace the feature-off path. At `2a282dd`, `cargo tree --offline --locked -p bevy_voxel_anim --no-default-features -e normal -i bevy_msaa_oit` still includes the direct OIT dependency. Even the [cloud-only resolver](../../../crates/bevy_animated_pointclouds/src/render/raster/fades.rs) uses `ProviderView`, `OitScene`, `Standalone` and `ResolveShader::mixed_source`. A feature switch requires isolating the provider integration.

| View | Default build with OIT available | Proposed minimal build without OIT |
| --- | --- | --- |
| Opaque | Existing eligible path | Same |
| Solo fade without glass | Existing private surface or supported dither | Same, with no mesh buffers |
| Several fading clouds | Independent winners on eligible High and Ultra cameras with OIT enabled | Until an independent resolver is proven, report unsupported overlap. Allow only an explicitly permitted, reported whole-view fallback |
| Participating glass | Explicit camera and mesh opt-in within 4E limits | No mixed ordering claim. Reject a strict mixed request |

**Recommendation for 5C.** Preserve the existing dependency during the initial move. Isolate provider calls behind one internal boundary, then test the default-enabled optional feature without duplicating the resolver. Keep the dependency if removing it breaks default parity. A feature-off build must never silently claim correct overlap.

- [x] Map compatibility. Keep `VoxelAnimPlugin`, `VoxelPlaybackPlugin`, spawning, animation components, `PoseSampler`, completion messages and schedule sets in the RWR integration. Keep snapshot preparation there and delegate submission status to the renderer. Re-export settings and report types needed by existing hosts during migration. Keep errors typed and let the host choose presentation.
- [x] Audit low-level consumers. Four of the five names in the compatibility row occur in six host Rust files, in test contexts. No direct `PointAllocation` reference appeared under `src/`. Preserve access for those tests until equivalent public checks exist. Prefer lease identity and resource statistics to exposing `BillboardBuffers` or `VoxelBindGroups`. Review downstream breakage before removing any public export.

##### Design verification at `2a282dd`

A local Rust 2024 trial in `experiments/cloud-boundary-27/5b-2a282dd/` compiled `layout.rs` as an rlib and `consumer.rs` as a separate test crate using `rustc --test --extern layout=...`. All three tests passed. An alias and raw tuple shared one identity, a local marker with a custom point type registered, and the simulated route table rejected capacities 0 and 33 and unsupported 24/32 paths. Compiling `foreign.rs` separately produced the expected E0117. The trial used a strict duplicate check and simulated decoder names and capabilities. It did not compile a custom WESL shader or prove GPU availability.

Existing controls passed with `cargo test --offline --locked -p bevy_voxel_anim --lib --features static-cloud,bevy/statically-linked-dxc` (318 passed, 161 ignored). Adding `parallel-playback` and filtering to `poses::` gave 8 passed and 3 ignored. These suites cover existing code. The proposed public types and feature-off path still require implementation and integration tests.

### 5C — Create the private workspace crate

**Goal.** Make the existing viewer use one renderer through a thin compatibility layer in `bevy_voxel_anim`. Give [5D](#5d--prove-standalone-consumers) a renderer it can consume independently. Leave the RWR package name and high-level entry points in place until [5E](#5e--migrate-and-rename-the-rwr-integration).

**Migration rule.** Move ownership in one direction, from the adapter to the renderer. Keep one implementation of each path. While the draw systems still live in the adapter, use narrow temporary accessors for the resources they need. List these as they appear and remove them once their consumers move. Keep the [5B contract](#5b-interface-contract-for-review), Auto policy and existing fallback behaviour as controls.

#### 5C.1 — Establish the crate and dependency direction

- [x] Add `crates/bevy_animated_pointclouds` to the workspace with inherited lints, workspace Bevy settings and `publish = false`. Start with only the dependencies used by this step. Add the one-way dependency from `bevy_voxel_anim` for plugin installation. Review the lockfile.
- [x] Introduce `AnimatedPointCloudPlugin` and a single registration owner. Support an app without `RenderApp`. Test installing through the adapter and installing the renderer first, with multiple providers and one set of shared resources. Keep playback-only hosts free of renderer setup.
- [x] Check the new package on its own and inspect `cargo tree -p bevy_animated_pointclouds -e normal,build,dev`. Exclude the adapter, RWR assets, catalogue, discovery and viewer from all three edge kinds. Confirm the host still builds.

#### 5C.2 — Move layout contracts and validation

- [x] Move the packed record, `PositionColour`, `NoPose`, `MatrixPose<N>`, built-in aliases and typed registration errors. Keep RWR coordinate conversion and `RwrLayout = SkinnedVoxels<17>` in the adapter. Separate layout descriptors from GPU pipeline creation.
- [x] Test a downstream marker, tuple alias identity, repeated registrations, conflicting descriptors, missing decoders, invalid capacities and active rig lengths. A rejected registration must leave the registry unchanged.
- [x] Define route capabilities for each layout. Keep Matrix32 experimental. Test a legal type without a shader and a raster-only layout on a vertex fallback. Reject unsupported combinations before binding any page with the wrong stride.

#### 5C.3 — Transfer geometry ownership

- [x] Implement validated `PointCloud<L>` assets and `PointCloud3d<L>` handles over typed pools. Move page growth, dirty uploads and revision tracking. Keep model caching and invalidation upstream. Adapt the existing cache to retain handles and read renderer-owned allocation statistics.
- [x] Verify static bounds, pre-quantisation opacity and required matrix counts. Test shared instances, offset reuse, device limits, asset replacement and removal while extraction or a frozen capture still holds the previous revision.
- [x] Show that unchanged geometry incurs no repeat upload, a replacement uploads once per device, and published draws never mix revisions. Preserve upload ordering after page growth and before view admission.

#### 5C.4 — Transfer pose storage and staging

- [x] Implement the simple component and bulk writer against the same typed page allocator. Keep clocks, skeleton sampling, parallel evaluation and RWR-specific dirty selection in the adapter. Preserve direct writes into staging destinations.
- [x] Test initialisation, omitted rows, duplicate writers, source changes, stale generations, slot recycling and buffer recreation. Cover both 1,088-byte and 2,048-byte strides. Check that static-only scenes allocate no pose rows.
- [x] Verify serial and parallel playback against the same sampled poses. Exercise paused edits, seeking and off-camera re-entry. Compare dirty rows and upload counts against the existing staging controls.

#### 5C.5 — Remove renderer dependencies on RWR

- [x] Introduce a common extracted draw with validated geometry, optional pose, stable owner, transform, bounds, appearance and effects. Support a standalone entity and an RWR root with a draw child. Remove renderer queries for skeletons, model caches and animation clocks.
- [x] Resolve bone colours, fade geometry and frozen snapshot inputs in the adapter. Transfer per-camera requests, status publication and capture acknowledgements to renderer-owned types. Test removal of effects, missing bounds, live despawn during capture and mismatched capture requests.
- [x] Inventory remaining reverse references, private test helpers, feature flags and shader paths against the [5A audit](#5a--audit-renderer-coupling). Move procedural fixtures with their owners and keep asset-backed tests upstream.

**Review before moving the render systems.** Confirm the dependency graph, compatibility surface and ownership changes. List any remaining reason a renderer module would need to import the adapter. Resolve these before 5C.6.

##### Ownership review after 5C.5

Working tree based on `86dd2d2`. The [private renderer](../../../crates/bevy_animated_pointclouds/src/lib.rs) owns CPU contracts and storage. The viewer still reaches the existing render schedule through `VoxelAnimPlugin`. Playback-only hosts do not install the renderer. The renderer can register layouts without a device. A standalone app still needs 5C.6 to draw.

| Boundary | Renderer owns | Adapter retains |
| --- | --- | --- |
| Layouts | Typed records, layout IDs, descriptor validation and route eligibility. Matrix32 remains a raster experiment. | `RwrLayout = SkinnedVoxels<17>`, signed coordinate conversion and the current embedded asset prefix. |
| Geometry | [Immutable assets and residency](../../../crates/bevy_animated_pointclouds/src/geometry.rs), page leases, revisions, dirty uploads and index usage. A frozen lease pins the same records through replacement. | Model handles, cache invalidation, source alpha before rounding, bone boxes and same-update spawn. |
| Poses | [Typed tables](../../../crates/bevy_animated_pointclouds/src/poses.rs), generations, simple component staging and checked bulk submission. Static scenes allocate no pose rows. | Clocks, skeletons, bypass, dirty masks and parallel evaluation. Both existing upload paths keep direct access to the staging destination. |
| Views | [Draw inputs](../../../crates/bevy_animated_pointclouds/src/draw.rs), appearance, effects, camera requests, reports and capture acknowledgements. | Bone palette selection, bind-capsule construction, root to child association and freezing snapshots. |

**5C.6 migration inventory.** No reverse crate dependency is needed. The adapter still installs the render systems and loads the registered shader libraries. Move the registry snapshot, shared indices, upload scheduling, point and pose binding, draw systems and shader roots as one unit. Remove the temporary public bridge to table preparation, leases, GPU records and status publication where possible. Keep the existing compact 17-matrix binding isolated from the experimental 32-matrix route. Preserve the early rejection of a vertex fallback for raster-only layouts.

- The source scan found 11 Rust files and 14 WESL files with the old embedded prefix or module namespace. Include offline resolvers and import tests. Recheck the snapshot timing for providers registered after the adapter. The custom decoder proof is still 5C.7.
- Under `src/render`, 37 Rust files mention RWR assets, skeleton data or the model cache, including nested tests. Asset-backed fixtures stay upstream. The live surface query no longer reads skeletons and index accounting publishes renderer statistics. Move shader-only helpers with the passes. Keep `static-cloud` and `visibility-probe` wired through the adapter. The two parallel playback references under render are in playback tests.
- Keep the current OIT dependency for the move. Recheck standalone handle admission, pose readiness, camera fallback and frozen captures before removing the bridges. The new component and bulk inputs have CPU coverage. Their standalone GPU rendering remains unverified.

**Verification.** `cargo tree --locked -p bevy_animated_pointclouds -e normal,build,dev` showed no workspace integration dependencies. The lockfile adds one local package and one adapter edge. The standalone check caught a logging feature supplied implicitly by the example build. Declaring Bevy logging explicitly fixed it.

```powershell
cargo fmt --all --check
cargo check --locked -p bevy_animated_pointclouds
cargo check --locked -p bevy_voxel_anim --tests --no-default-features
cargo check --locked -p bevy_voxel_anim --all-features --all-targets
cargo check --locked -p animatrwr --all-targets
cargo clippy --locked -p bevy_voxel_anim -p bevy_animated_pointclouds --lib --tests --features static-cloud,parallel-playback,bevy/statically-linked-dxc -- -D warnings
cargo test --locked -p bevy_voxel_anim -p bevy_animated_pointclouds --lib --tests --features static-cloud,parallel-playback,bevy/statically-linked-dxc
```

All passed. 13 renderer tests, 314 adapter unit tests and 17 integration tests passed. 164 ignored. Controls covered pause, seek, off-camera re-entry, dirty rows, slot reuse, live despawn with a frozen capture, effect removal without bounds and incorrect capture identity. No interactive viewer, GPU trials or image comparisons in this review. Reserve those for the render handoff.

#### 5C.6 — Move render systems and shaders together

- [x] Transfer the coupled render systems and their registration to the new crate. Include shared indices and instance data, billboard and indirect paths, visibility, Ultra, Standard contours, glow, private surfaces, diagnostics and status. Keep the existing plugin as the integration entry point. Avoid simultaneous registration of old and new systems.
- [x] Update embedded asset paths, WESL imports, shader libraries, offline resolvers and feature-gated diagnostics in the same change. Preserve shader logic and the common projected candidate. Check shader loading with default and diagnostic features, plus registration without a render device.
- [x] Retain `bevy_msaa_oit` during this move as proposed in 5B. Isolate provider calls and preserve [Plan 37’s composition boundary](plan_00037_unified_transparency.md#stage-5--reusable-bevy-plugin-and-upstream-review). Leave optionality to 5F. Remove temporary accessors once both sides of each call live in the renderer.

##### 5C.6 verification

Working tree based on `9e3a307`. [AnimatedPointCloudPlugin](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) owns render registration. Layout providers share CPU resources and the renderer takes its registry snapshot at plugin finish, after providers have built. [VoxelAnimPlugin](../../../crates/bevy_rwr_anim/src/lib.rs) installs or reuses that renderer. Playback alone stays independent. The renderer now writes its own reports directly. The adapter still uses low-level lease, pose and draw APIs for cache, staging, snapshots and private tests.

The adapter unit harness compiles the same render sources with its private fixture modules. This keeps asset-backed probes upstream without exposing their internals. [Standalone registration](../../../crates/bevy_animated_pointclouds/tests/registration.rs) and [adapter integration](../../../crates/bevy_rwr_anim/tests/playback.rs) exercise the ordinary plugin. All 49 WESL and WGSL sources matched the baseline after normalising the import namespace and one comment. The lockfile adds the renderer’s OIT edge. The adapter keeps OIT as a test dependency.

```powershell
cargo tree --locked -p bevy_animated_pointclouds --all-features -e normal,build,dev
cargo check --locked -p bevy_animated_pointclouds
cargo check --locked -p bevy_voxel_anim --no-default-features --tests
cargo check --locked -p bevy_voxel_anim --all-features --all-targets
cargo check --locked -p animatrwr --all-targets
cargo fmt --all --check
cargo clippy --locked -p bevy_voxel_anim -p bevy_animated_pointclouds --lib --tests --features static-cloud,parallel-playback,visibility-probe,bevy/statically-linked-dxc -- -D warnings
cargo test --locked -p bevy_voxel_anim -p bevy_animated_pointclouds --lib --tests --features static-cloud,parallel-playback,bevy/statically-linked-dxc
cargo test --locked -p bevy_voxel_anim --test playback --features bevy/statically-linked-dxc
cargo test --locked -p bevy_voxel_anim --test playback --features visibility-probe,bevy/statically-linked-dxc
```

All passed. The combined run passed 345 tests and ignored 164. Both additional playback runs passed 16 tests each, including [shader loading](../../../crates/bevy_animated_pointclouds/src/shader_assets.rs) without a render device. No RWR dependency appeared in the renderer tree. GPU execution, image comparisons and interactive review remain unverified in this step.

#### 5C.7 — Exercise the extension and fallback paths

- [x] Run a consumer-defined marker through a real WESL decoder with existing deformation. Use the same registration path as the built-ins. Test missing modules, mismatched layouts and unsupported camera combinations. Keep arbitrary external shaders experimental.
- [x] Compare opaque, fading and overlapping clouds with [4E](#4e--qualify-transparency) on supported routes. Include a participating pane, whole-view rejection and recovery. Verify a cloud-only view allocates no mesh fragment buffers and a mesh-only build has no point-cloud dependency.
- [x] Confirm global defaults, camera overrides, the single live High remap and independent Ultra views. Check the requested route and frozen style through readback, including F12 while the live camera changes.

##### 5C.7 verification

Working tree based on `f8e9d44`. The [consumer marker](../../../crates/bevy_rwr_anim/src/render/skinning/dispatch/tests/standalone/consumer.rs) registers through `try_register_cloud_layout`. Its [two-word decoder](../../../crates/bevy_rwr_anim/src/render/skinning/dispatch/tests/standalone/quarter.wesl) reads three signed byte coordinates in quarter units and a bone byte. The ordinary 17-matrix deformation moved point `(-31.75, 16.75, -0.25)` by `(3, -4, 5)` on bone 16. Both masked and unmasked GPU readbacks returned `(-28.75, 12.75, 4.75, 1)` on Vulkan and DX12.

Keep `decoder-probe` opt-in and enabled only by the adapter's development dependency here. The isolated WESL resolver substitutes the registered source at the existing decoder import. The new format cannot claim a live vertex, compute or raster camera. This proves custom decoding with the current ABI. Arbitrary record strides, live external modules and custom deformation still need a design. The first trial's direct queue submission produced no completed Bevy frame between supervisor boundaries. Moving both dispatches inside Update fixed the accounting.

| Control | Evidence on both APIs |
| --- | --- |
| 4E hardware and compute intersections | All 12 RGBA probes per path and backend matched `27838f3`, including both eye directions and transparent and opaque controls. |
| Overlap and rejection | All 19 stack rows per profile and backend and seven mixed-layout rows per backend matched 4E. Nine fading actors plus glass caused 25,619 replays and 4,260 samples with glass between winners. Rejection and recovery restored the reference. |
| [OIT ownership](../../../crates/bevy_rwr_anim/src/render/raster/fades/tests.rs) | No retained mesh output for the cloud-only pair. Adding a participating pane produced one. [Mesh admission](../../../crates/bevy_msaa_oit/src/render.rs) returns before fragment allocation when there are no mesh IDs. The standalone OIT dependency tree contains neither cloud crate. |
| [Paired live cameras](../../../crates/bevy_rwr_anim/src/render/raster/mixed/workloads.rs) | High fell back together for two cameras and restored compacted Standard on return to one. Ultra composed both independently and matched the single-view pixels. |
| [F12](../../../src/plugins/viewer/photo.rs) | Vanilla pink cowboy running at 0.2 s, 320 × 240. Moving the live camera 12 units and changing its glow during capture preserved the original High and Ultra glow pixels on both APIs. Decoded RGBA SHA-256 `8aa76fe74c7199392b03d2c916c36077311297bf3d043b15d86cc8f4da216180`. Standard control `787e28e80f277468784e08a9591251cb2f6b2e35926e73ae147bba9728789636`. |

The [lifetime regression](../../../crates/bevy_rwr_anim/src/render/raster/tests/plugin/lifetime.rs) initially expected a new output after point and pose page replacement. [Pass installation](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) preserves same-size planes. The revised assertion requires reuse for A and a distinct output for B. The next run found that the one-byte resize test also double-counted adaptive IDs and feedback. Deduct those retained bytes from each replacement using the [allocation audit](../../../crates/bevy_rwr_anim/src/render/raster/audit.rs). The corrected budget rejected one view for one frame, recovered both and released the resources after teardown. No production budget change.

**Reproduction.** Build with `cargo test --locked --release -p bevy_voxel_anim --lib --features static-cloud,bevy/statically-linked-dxc --no-run` and `cargo test --release --locked -p animatrwr --lib --features static-dxc --no-run`. Follow the [4E controls](#4e--qualify-transparency) with `tools/gpu-benchmark/supervise.py`, one ignored test per process, `--peak-mib 3072 --resize-mib 512 --reserve-mib 2048 --deadline 240`. Use `RWR_VIEW_PROFILE` for each camera and `RWR_CAMERA_HDR=1` for the legacy controls. Add `consumer_decoder_readback`, `frozen_appearance`, `low_neighbours`, `medium_neighbours`, `high_neighbours`, `paired_views` and `verify_bevy_plugin_lifetimes`. Run `f12_standard_reference` and `f12_glow_reference` in the host with separate `RWR_CAMERA_OUTPUT` directories and the installed vanilla package. Hash decoded RGBA with FFmpeg. Local evidence in `target/typed-point-and-pose/f8e9d44/5c7/`. These are correctness checks only.

On the RTX 5070 Ti, 48 supervised runs passed across both APIs. All 51 attempts recovered, including the three rejected trials described above. Maximum observed board growth over idle among accepted runs was 991 MiB. Formatting, strict renderer and adapter Clippy, standalone and host checks passed. The combined renderer and adapter test run passed 346 with 165 ignored by default. All 25 mesh OIT tests passed. No interactive viewer review.

#### 5C.8 — Verify the handoff to standalone examples

- [x] Run focused tests after each ownership change. At handoff run formatting, strict Clippy, both library suites, playback integration and host checks. Inspect default, minimal and relevant feature combinations separately. Record commands, revisions, ignored checks and remaining compatibility exports.
- [x] Use the GPU supervisor and hash-first workflow for representative Low, Medium, High and Ultra captures. Compare with the [4C controls](#4c--verify-admission-and-fallback) and record unresolved differences. Reserve the full workload and memory comparison for 5F.
- [x] Review the public API from a consumer's perspective. Confirm no RWR dependencies or duplicated renderer systems and identify any blockers to the three procedural examples. Keep the RWR rename and any public export removals for 5E review.

##### Handoff checks · `210c379`

Formatting, strict Clippy and the builds below passed. The combined run passed 346 tests including 16 playback checks. It ignored 165 adapter library tests. The separate minimal run repeated all 14 renderer tests without the adapter. No interactive viewer check or performance claim. Leave the full workload and memory comparison for 5F.

```powershell
cargo fmt --all --check
cargo tree --locked -p bevy_animated_pointclouds --all-features -e normal,build,dev
cargo check --locked -p bevy_animated_pointclouds
cargo check --locked -p bevy_animated_pointclouds --all-features --all-targets
cargo check --locked -p bevy_voxel_anim --no-default-features --tests
cargo check --locked -p bevy_voxel_anim --no-default-features
cargo check --locked -p bevy_voxel_anim --all-features --all-targets
cargo check --locked -p animatrwr --all-targets
cargo check --locked -p animatrwr --no-default-features
cargo clippy --locked -p bevy_animated_pointclouds -p bevy_voxel_anim --all-features --all-targets -- -D warnings
cargo clippy --locked -p bevy_voxel_anim -p bevy_animated_pointclouds --lib --tests --features static-cloud,parallel-playback,bevy/statically-linked-dxc -- -D warnings
cargo test --locked -p bevy_voxel_anim -p bevy_animated_pointclouds --lib --tests --features static-cloud,parallel-playback,bevy/statically-linked-dxc
cargo test --locked -p bevy_animated_pointclouds --no-default-features --tests --lib
cargo build --release --locked --bin animatrwr --features static-dxc
cargo test --release --locked -p animatrwr --lib --features static-dxc --no-run
```

All 40 SHA-256 comparisons matched the saved `1cfb64e/4c/jobs` outputs on the RTX 5070 Ti. Compared decoded RGBA for PNGs and exact bytes for raw frames. No reference images were regenerated.

| Profiles on Vulkan and DX12 | Control | Matches |
| --- | --- | ---: |
| Low and Medium | Classic `render shot soldier_cowboy_pink -a running -t 0.2 --size 320x240 --target 0,28,0 --distance 100 --graphics <profile> -o shot.png` | 4 PNG |
| High and Ultra | `f12_standard_reference` and `f12_glow_reference` | 8 PNG |
| High and Ultra | `raster_selection_fade`, seven frames per combination | 28 raw |

Local `target/typed-point-and-pose/210c379/5c8/run.py` used `host` and `cli` with the 4C supervisor settings (3,072 MiB peak, 512 MiB resize, 2,048 MiB reserve, 240 s deadline). One DX12 Ultra Standard attempt stopped before capture when telemetry stalled during compilation. The supervisor loop exceeded its 1 s sampling limit before the first frame. Board use peaked 181 MiB above idle and recovered. The logs do not identify the delayed operation. Kept its logs, waited for builds to finish and ran `retry cli` with unchanged guards. All 16 accepted jobs passed both boundaries and recovery.

##### Standalone API review · `210c379`

The isolated all-feature Cargo tree contains only the renderer and `bevy_msaa_oit` from this workspace, including development and build edges. The adapter [installation test](../../../crates/bevy_rwr_anim/tests/playback.rs) counts one renderer with or without prior host installation. CPU playback alone installs none. Private adapter tests still compile renderer sources for fixture access. Production has one implementation. Keep `BillboardBuffers`, `BillboardDraw`, `VoxelBindGroups`, `PointAllocation`, cache, snapshot and spawning exports through the 5E review.

| Consumer | Available now | Missing from the ordinary app path |
| --- | --- | --- |
| Torus | [Typed assets and leases](../../../crates/bevy_animated_pointclouds/src/geometry.rs), optional [static rendering](../../../crates/bevy_animated_pointclouds/src/render/static_cloud.rs) | Connect `PointCloud3d<StaticCloud>` to drawing without manually maintaining the separate static geometry pool. |
| Robot | Layout registration, [pose staging](../../../crates/bevy_animated_pointclouds/src/staging.rs) and a 32-matrix shader variant | [Page upload](../../../crates/bevy_animated_pointclouds/src/render/upload.rs) reads `SkinnedVoxels<17>`. [Draw deformation](../../../crates/bevy_animated_pointclouds/src/draw.rs) accepts only static or 17 matrices. Prove a live draw driven by matrix 31. |
| Mixed | One registry, shared render paths and per-view status | Submit both typed sources together with independent poses and stable owners. Verify complete-camera fallback for unsupported combinations. |

**Recommendation for 5D.** First connect prepared handles and poses to the existing renderer once per registered layout. Exercise this through the examples without importing hidden modules or creating a second renderer. The [render registry](../../../crates/bevy_animated_pointclouds/src/render/registry.rs) takes a snapshot at plugin finish. Reject new layouts after that boundary with a typed error and test that rejection leaves both registries unchanged. The existing [registration test](../../../crates/bevy_animated_pointclouds/tests/registration.rs) covers providers added before finish only.

**Exit review approved.** Start with typed submission in [5D](#5d--prove-standalone-consumers). Checkpoint E remains the final decision on retaining the split.

### 5D — Prove standalone consumers

- [x] Freeze registration at finish and connect typed leases and host poses to one renderer.
- [x] Verify static, animated and mixed submissions against captures and reported routes on Vulkan and DX12.

Build these procedural examples under `crates/bevy_animated_pointclouds/examples/` without game assets, viewer code or RWR dependencies, including development dependencies.

| Example | Evidence |
| --- | --- |
| `static_cloud.rs` | A coloured torus using the basic API with no pose allocation |
| `animated_cloud.rs` | An articulated robot driven by the host with an independent 32-matrix pose. Exercise matrix 31 |
| `mixed_clouds.rs` | The torus and independently timed robots share one renderer. Check depth crossings, overlapping fades, Standard contours, Enhanced glow and strategy selection on supported paths |

- [x] Build and run the examples independently of workspace feature unification. Compare supported routes and verify explicit fallback or rejection elsewhere. Confirm the renderer installs once.
- [x] Inspect the Cargo graph before migrating RWR. Record any renderer internals the examples had to access and simplify the interface where possible.

##### Standalone consumers · based on `3002389`

[Typed submission](../../../crates/bevy_animated_pointclouds/src/render/submission.rs) publishes current leases before visibility and retains the existing per-camera projection, depth selection, contours and composition. Static handles and legacy direct allocations use separate upload cursors because each pool numbers revisions independently. The 32-matrix route reads the active pose length and slot, validates the page at admission and keeps that page out of the 17-matrix billboard fallback. When an extended member needs Ultra, withhold a partial hardware replay. The [contract tests](../../../crates/bevy_animated_pointclouds/tests/registration.rs) cover registration closure, point packing limits and explicit rejection of vertex and compute-billboard routes for 32 matrices.

- [Torus](../../../crates/bevy_animated_pointclouds/examples/static_cloud.rs) uses a typed asset without a pose. The target name `typed_static_cloud` avoids a collision with the old adapter example.
- [Robot](../../../crates/bevy_animated_pointclouds/examples/animated_cloud.rs) drives joint 31, then restores its original pose. The public `VoxelPoint8::try_new` constructor keeps packing details out of the example.
- [Mixed](../../../crates/bevy_animated_pointclouds/examples/mixed_clouds.rs) shares one robot handle between two entities, steps their poses independently and reverses their depth order. The torus remains opaque. Verify two private fades, then glow on the first robot. Frames are deterministic host-selected samples.
- The [shared host](../../../crates/bevy_animated_pointclouds/examples/common/mod.rs) adds the renderer once and uses public names only. It still configures the static plugin, camera flags, OIT and `SkinnedUniforms` explicitly. The isolated all-feature dependency tree includes `bevy_msaa_oit` and the development-only `gpu_benchmark` harness, with no RWR or viewer crate. The workspace package remains private.


**Verification.** Ran the [5C.8 checks](#handoff-checks--210c379) for formatting, all-feature strict Clippy, combined tests, host targets, minimal adapter, and isolated renderer tests and dependency tree. Also ran `cargo check --locked -p bevy_animated_pointclouds --no-default-features --all-targets`. Combined tests passed 348, including 16 playback checks, with 165 ignored. The isolated renderer passed 16 of those tests. Separate Vulkan regressions passed all five `photographrwr_`, both `f12_preserves_pose` and the `f12_preserves_frozen_ranges` checks using `cargo test --locked -p animatrwr` with the binary or library target and `-- --ignored --test-threads=1`. Formatting and strict all-target Clippy passed. The plan helper retained its 33 existing findings and one review.

```powershell
cargo build --release --locked -p bevy_animated_pointclouds --features static-cloud,bevy/statically-linked-dxc --examples
```

Use `tools/gpu-benchmark/supervise.py` with the 5C.8 limits and `target/release/examples/<name>.exe <profile> <output-dir>`. Local `target/typed-point-and-pose/3002389/5d/final/run.py` takes `<backend>-<name>-<profile>` arguments. All 12 final jobs on the RTX 5070 Ti completed both boundaries and recovered. Compared raw 320 × 256 RGBA8 SHA-256 values first, then checked nonmatching bytes. The initial three Vulkan pilots also passed.

| Example | Vulkan vs DX12 |
| --- | --- |
| `typed_static_cloud` | Low and Medium matched the periodic Low outline control `04daff1b…`. High and Ultra matched the Ultra control `6093834b…`. |
| `animated_cloud` · Ultra | All three frames matched. Raising the arm changed the image and restoring the pose reproduced the first frame exactly. |
| `mixed_clouds` · Ultra | Opaque crossing matched. Fades, glow and reversed depth differed at 48, 51 and 48 of 81,920 pixels. Maximum RGB difference was one 8-bit level, with identical alpha. Keep separate backend hashes. |

<details>
<summary>Standalone Ultra reference hashes for new poses and overlaps</summary>

```text
robot-down       both    64cbf3b0a0e76df49705fa6da9b8ae0c877489e3c277678e40b21cb893b10248
robot-restored   both    64cbf3b0a0e76df49705fa6da9b8ae0c877489e3c277678e40b21cb893b10248
robot-up         both    169c68c88497b6ef40c3a2fc186614b1eaab9da08d45f83c7a7dc2d48f6ad98e
crossing         both    11167f7db5466576036476f390f774f447cdcc391791a4ce7a86b4e408201e5c
fades            vulkan  ebadd15ceedef0e84aeccce419d61af853db7e65de9b326ca15acd4f42f5d8c5
fades            dx12    8db9c0ee536ae110777234d607bcfed99391e51d2ce7c9d27c81d322c727b7f4
glow             vulkan  7d7394f1c3a4cc0f84e8ef118f28ad57bb9f1ad42e0fe1974c34877a1699de78
glow             dx12    e605374166397413b3b761569b26ab16ba3f97148ab2db11366b7fcd75f0bca9
reversed         vulkan  9655daecc754c2adac87608b6b0dd3e5e4fb86798f1b5b42bc0a2c09e8023416
reversed         dx12    e0fee106d0e7ac00a570a3c928cea49258b299ed44aebce857218e8a8f3d25fd
```

</details>

**Review before 5E.** Recommend proceeding to the compatibility audit before the separate rename. Keep the live 32-matrix bridge limited to `CloudPose<32>` and Ultra for now. The 17-matrix adapter retains its existing draw path. Bulk external pose submission, custom decoders and a uniform public appearance API still need live consumer coverage. The examples use conservative visibility without a culling box. The asset stores static centre bounds, but automatic padded culling and host-supplied posed bounds deserve a separate check. No interactive viewer run or performance comparison here.

### 5E — Migrate and rename the RWR integration

- [x] Finalise the 5C compatibility layer for playback, model caching, bounds, pose uploads, bone colours and snapshots after the 5D consumer review. Preserve host scheduling, capture completion and existing behaviour. Document any compatibility exports and migration steps.
- [x] Once the independent consumer works, rename `bevy_voxel_anim` to `bevy_rwr_anim` in a separate mechanical commit. Update workspace manifests, lockfile, imports, embedded paths, examples, scripts, guides, skills and active links. Preserve historical evidence.

#### Compatibility audit · `4557978`

Keep the [adapter schedule](../../../crates/bevy_rwr_anim/src/schedule.rs), its 17-matrix specialisation and the [compatibility exports](../../../docs/workspace-migration.md#rwr-playback-and-point-cloud-rendering). Pose uploads and bone colour updates remain in `UploadMaterials`. Bounds still follow transform propagation before visibility. The model cache and frozen snapshot retain renderer-owned point leases. The viewer, capture code and shared-index integration tests still consume these APIs. No export removal, shader namespace change or additional renderer installation is needed. At `4557978`, the standalone versus rendered completion test and all 16 playback integration tests passed with `static-cloud,parallel-playback,bevy/statically-linked-dxc`. Keep the package rename mechanical.

#### Rename verification · based on `7c3a885`

All 243 tracked adapter files moved to `crates/bevy_rwr_anim`. Version 0.5.7 and feature names are unchanged. Update downstream imports and Cargo selectors using the [migration guide](../../../docs/workspace-migration.md#rwr-playback-and-point-cloud-rendering). Embedded paths and WESL imports already use `bevy_animated_pointclouds`. Keep old revision commands, pinned links, patches and the 490 ignored research files in the former package's local `target/` intact. Live relative links follow the move.

```powershell
cargo fmt --all --check
cargo check --locked --workspace --all-targets --all-features
cargo check --locked -p animatrwr --no-default-features
cargo check --locked -p bevy_rwr_anim --no-default-features --tests
cargo clippy --locked -p bevy_rwr_anim -p bevy_animated_pointclouds --all-features --all-targets -- -D warnings
cargo test --locked -p bevy_rwr_anim -p bevy_animated_pointclouds --lib --tests --features static-cloud,parallel-playback,bevy/statically-linked-dxc
cargo test --locked -p bevy_rwr_anim --doc
cargo test --locked -p animatrwr --lib --bins
cargo tree --locked -p bevy_animated_pointclouds --all-features -e normal,build,dev
```

All passed. Libraries and integration tests passed 348 with 165 ignored. All five adapter doctests passed. Host tests passed 271 with 47 ignored. Renderer dependencies still exclude RWR and the viewer. Plan checks retain 33 existing findings and one review. No interactive or GPU parity run during the rename.

### 5F — Verify isolation and parity

- [x] Check the 5B composition matrix in isolated builds with and without the proposed OIT feature. Inspect normal dependencies and verify diagnostics for unsupported combinations. Record any remaining dependency before claiming optionality.
- [x] Check `cargo tree` including normal, build and development dependencies. Test minimal and default features and the combined workspace. Exclude RWR loading, animation clocks, viewer settings and CLI packages from the renderer.
- [x] Repeat the [4C admission checks](#4c--verify-admission-and-fallback), [4D workload comparisons](#4d--compare-workloads-and-memory) and [4E transparency controls](#4e--qualify-transparency) on Vulkan and DX12. Compare approved hashes first. Include all four profiles, mixed layouts, fallback recovery, F12 and Photographrwr.
- [x] Compare performance and memory against matched pre-extraction builds, including shared allocations, per-view scratch, pose uploads and replacement peaks. Record regressions and unsupported cases separately. Keep Auto unchanged.

#### 5F results · `638c48f`

**Isolation.** Ran `cargo tree --locked -p bevy_animated_pointclouds -e normal,build,dev` with default, `--no-default-features` and `--all-features`. All three exclude RWR loading, playback, viewer settings and the CLI. `gpu_benchmark` is development-only. Default and minimal `cargo test --locked -p bevy_animated_pointclouds` each passed 13 unit and three integration tests with none ignored. `cargo test --locked --workspace --lib` passed 604 with 195 ignored. `cargo check --locked --workspace --all-features --all-targets` passed.

**Keep OIT required.** In a standalone copy of the unchanged library, declare `bevy_msaa_oit` optional and enable `oit = ["dep:bevy_msaa_oit"]` by default. `cargo check --offline --lib` passed. With `--no-default-features` the dependency disappeared from the tree and compilation failed at [the provider import](../../../crates/bevy_animated_pointclouds/src/render/raster/fades.rs#L26) with E0433. This blocks all four [5B cases](#5b--design-the-public-interface) before camera admission. No feature-off runtime or diagnostic is available. Ordinary views and solo fades can omit the scene plugin. Overlap still needs the shared resolver even without glass. Revisit a dependency switch only with explicit unsupported-view handling and a tested provider boundary.

**Reproduction.** Used the RTX 5070 Ti, driver 617.42 and 274 vanilla models. Built the release viewer and host tests with `static-dxc` and the adapter release tests with `bevy/statically-linked-dxc`, both with and without `static-cloud` for the adapter. The static adapter suite passed 314 with 162 ignored by default. Replayed the named [4C](#4c--verify-admission-and-fallback), [4D](#4d--compare-workloads-and-memory) and [4E](#4e--qualify-transparency) fixtures separately under `tools/gpu-benchmark/supervise.py` on both APIs, serially with a 3,072 MiB peak, 512 MiB resize, 2,048 MiB reserve and 240 s deadline. Local logs under `target/typed-point-and-pose/638c48f/5f/`.

- All 112 final offscreen processes passed and recovered. Two earlier Vulkan fallback setups failed and recovered. The first lacked the width and the second used SDR. Use `RWR_VIEW_WIDTH=320`, `RWR_VIEW_HDR=1` and `RWR_STRATEGY_DISABLE=all` for the disabled-device test. It reported device rejection and matched Low. The live OIT controls report completed frames without benchmark timing boundaries.
- All 60 decoded PNG and 28 raw RGBA hashes matched `1cfb64e` on their respective APIs. Coverage includes Classic Low and Medium, High and Ultra Standard and glow F12, Photographrwr shots, catalogues and sequences, plus seven moving selection/fade frames per API and advanced profile. Admission, owner limits, missing pages, visibility, recovery, split dispatch and frozen appearance passed.
- All 48 intersection rows matched `27838f3` across High, Ultra and both APIs. Three layouts reproduced the homogeneous control, with glass between winners at 31,268 and 35,134 samples. The nine-cloud stack replayed 25,619 samples with glass between clouds at 4,260. Unsupported meshes, overflow and restoration passed. Retain the existing 4E material limits and the [5D](#5d--prove-standalone-consumers) one-level cross-API differences.

**Storage and paired views.** Compared with `988e984`. All 46 capacity records matched, including the Ultra resize charge of 9.66 MiB settling at 7.06 MiB then 2.13 MiB. Centre and private capacities matched in all 30 paired-view observations. Adding a second camera kept the 63,536-byte centre buffer and doubled Ultra private scratch from 10.41 to 20.83 MiB. High still falls back for its second view. Total paired allocations differed by at most 1,488 bytes. [Pose staging](../../../crates/bevy_rwr_anim/src/poses/staging.rs) changed field access to methods. Slot reuse, unchanged rows, late edits and buffer replacement passed. These checks cover upload behaviour without measuring transfer bandwidth.

| 1080p median with 0 / 2 / 9 fades (ms) | Vulkan | DX12 |
| --- | --- | --- |
| High | 4.05 / 3.89 / 4.14 | 4.66 / 4.41 / 4.87 |
| Ultra | 3.30 / 4.05 / 5.53 | 3.88 / 4.54 / 7.14 |

One 121-frame series each. DX12 Ultra nine-fade stress rose from 6.91 to 7.14 ms and peak allocation rose by 2.50 MiB. High Vulkan two-fade median rose from 3.71 to 3.89 ms, with entry at 5.53 ms versus the previous 40.45 ms outlier. These historical comparisons need paired repeats before attribution. Across the four selection/fade controls, the largest peak increase was 64 KiB.

**Matched production grids.** Used `scripts/Compare-LabBench.ps1 -Supervised -Pairs 2 -Preset quick -PeakMiB 3072 -ResizeMiB 512`, full and partial grids, `compact-indirect` and `compute-raster` on each backend. Compared the retained 4C release `EB01628E93F6` with `0719AC3A488F` (SHA-256 prefixes) at 800 × 600, 4× MSAA, running. Each cell is the median paired change / largest absolute same-build change in ms. Positive values mean slower after extraction.

| Grid | Vulkan playing | Vulkan paused | DX12 playing | DX12 paused |
| --- | ---: | ---: | ---: | ---: |
| High full | +0.011 / 0.063 | −0.042 / 0.136 | −0.133 / 0.232 | −0.058 / 0.207 |
| High partial | +0.343 / 0.277 | +0.407 / 0.289 | +0.106 / 0.168 | +0.033 / 0.197 |
| Ultra full | +0.035 / 0.073 | +0.103 / 0.150 | +0.028 / 0.186 | +0.077 / 0.482 |
| Ultra partial | +0.098 / 0.366 | +0.076 / 0.270 | −0.064 / 0.205 | −0.140 / 0.085 |

The initial High partial Vulkan slowdown did not reproduce above noise with `-Pairs 4`. Playing measured +0.055 / 0.204 ms and paused +0.076 / 0.221 ms. Treat the DX12 Ultra partial paused improvement as exploratory too. All 80 processes reported 577,013 cached points and 4,812,712 bytes including one 196,608-byte shared index buffer. Auto remains unchanged. No interactive or windowed performance claim.

### 5G — Document and review

- [x] Add crate-local `AGENTS.md`, a short architecture guide and a minimal getting-started example. Document layout compatibility, resource lifetimes, binding limits, shader registration and unsupported combinations.
- [x] Review the public surface against all three example apps and the RWR adapter. Identify further work needed for API stability, versioning, shader compatibility and publication.

#### 5G review · `c3542d7` plus documentation

See the [agent guide](../../../crates/bevy_animated_pointclouds/AGENTS.md), [renderer architecture](../../../crates/bevy_animated_pointclouds/README.md) and [compile-checked quick start](../../../crates/bevy_animated_pointclouds/src/lib.rs).

| Consumer | Useful interface | Remaining coupling |
| --- | --- | --- |
| [Static torus](../../../crates/bevy_animated_pointclouds/examples/static_cloud.rs) | Asset, handle, appearance and transform across all four profiles | Needs a feature and a second plugin. Keep opaque-only until static fades are qualified. |
| [Animated robot](../../../crates/bevy_animated_pointclouds/examples/animated_cloud.rs) | Register `SkinnedVoxels<32>` once and replace `CloudPose<32>` per instance | Ultra only. [Extraction](../../../crates/bevy_animated_pointclouds/src/render/submission.rs) requires the component even with a staged external row. |
| [Mixed scene](../../../crates/bevy_animated_pointclouds/examples/mixed_clouds.rs) | One renderer, shared handles, independent transforms, poses, fades and glow | The [host](../../../crates/bevy_animated_pointclouds/examples/common/mod.rs) coordinates preferences, camera markers, OIT, depth and status checks. |
| [RWR adapter](../../../crates/bevy_rwr_anim/src/lib.rs) | Existing plugin, `RwrLayout`, playback and snapshots | Owns 17-matrix draw publication, uses hidden pool and pose APIs and constructs billboard buffers for [frozen poses](../../../crates/bevy_rwr_anim/src/snapshot.rs). Private GPU tests still depend on this harness. |

**Checkpoint E approved.** Retain both workspace crates and keep `publish = false`. The three example apps use the renderer without RWR. The [5F checks](#5f--verify-isolation-and-parity) support keeping the split and the OIT dependency. Maintain one copy of the shaders. No strategy or Auto changes.

**Before a public release**

1. Define a small supported import set for registration, assets, poses, styling, camera policy and status. All-feature Rustdoc currently lists 36 root structs alone, including buffer and binding internals. Move adapter access behind a documented integration boundary, retain compatibility aliases during migration and test a downstream app without hidden imports.
2. Qualify standalone 17-matrix publication and bulk-only poses, including missing and recycled rows. Provide a camera setup helper that preserves per-camera overrides and explicit fallback diagnostics. Keep unsupported routes visible.
3. Version the CPU layout and WESL interface together. Test record stride, entry points, imports and binding requirements against supported Bevy versions. Keep custom decoder probes experimental until a live camera passes these checks.
4. Separate renderer-only GPU fixtures from adapter regressions. Review public API diffs, dependency publication including OIT, package contents and semver policy before publishing either crate. Broader mesh support remains separate.

**Verification.** `cargo fmt --all --check`, `cargo test --locked -p bevy_animated_pointclouds` (13 unit, three integration, one compile-only doctest, none ignored), `cargo check --locked -p bevy_animated_pointclouds --examples --features static-cloud`, strict all-feature all-target Clippy and all-feature `cargo doc --no-deps` with warnings denied passed for the renderer. Reused 5D and 5F GPU evidence for documentation-only changes. No new interactive runs.

Publication and broader mesh support remain separate decisions.

## Future research

These are independent follow-ups. None is required for Checkpoint C.

- **Renderer extensions.** Revisit GPU-derived animated bounds, explicit shared poses for synchronised crowds and direct GPU allocations. After the decoder proof, consider weighted skinning, wind, procedural animation, morphs and particle simulations. Treat destructible terrain as a separate test of editable geometry, partial uploads and bounds invalidation.
- **Composition.** Consider a separate plugin connected through a shared provider interface if the optional OIT feature leaves too much coupling.

- **Large scenes.** Test chunk-local origins, conservative spatial bounds, projected-density level of detail, incremental uploads, residency and eviction.
- **New data sources.** Investigate GPU-produced buffers without CPU readback, synchronisation and ownership across frames. Explore procedural deformation, morph targets and wider points for 64-bone rigs.
- **Appearance and coverage.** Compare circular, oriented and elliptical splats. Test HDR point colours without widening vanilla records. Revisit external WESL registration when a downstream format needs it.
- **Policy.** Revisit Auto with representative hardware, memory and frame-time tails. Keep renderer extraction independent of this choice.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| Planning · Graphics profiles | [6D.5](plan_00018_voxel_rendering.md#6d5--compare-direct-and-indirect-submission) · `5ed8f5a` | User approved the profiles, initial defaults, independent submission, build options, fallback policy and startup-only selection. Implementation and verification remain pending. |
| A · Strategy contract | `aac2e80` · Reviewed plugin registration, queue, draw commands, benchmark phases and capture acknowledgement against [7B.3](plan_00018_voxel_rendering.md#7b3--measure-and-review). | Approved separate startup preferences, availability-only Cargo features, host-wide selection with per-view constraints, read-only status reports and viewer fallback with strict timed runs and CLI exports. |
| B · Billboard selection | [Stage 2 results](#stage-2-evidence--working-tree-based-on-9a88d13) · Three paths, native multi-draw, same-path image parity | User signed off. Retain Auto on vertex/direct with compute and indirect opt-in. Resume Plan 18 at 7A.1. |
| 2.5 · Profile rollout | `1504829` · Medium hosts the opt-in prototype. High uses compacted Classic billboards. | Move compute rasterisation to Ultra. Require Standard or better on High and Ultra. See the [profile comparison](#25-results--based-on-1504829). Review D approved. Keep Ultra opt-in for now and prefer it for eligible interactive Auto views at promotion. |
| 2.6 · Build availability | [Build audit](#stage-26--build-ultra-into-every-release) at `4400b68` and [qualification](#26c-results--63fbe4a) at `63fbe4a` plus F7 fix | Approved the scope on 28 December 2026. Signed off after the two F7 fixes through `7b73f89`. Keep Ultra available in all builds, selected explicitly, with Auto on Low. |
| Stage 3 direction | `585ae94` · Review of Plans 20, 25, 34, 46 and 47 | Approved 3A–I. Start privately with Ultra then Low, one renderer, typed layout registration and specialised projection into shared candidates. Defer 64 bones. |
| 3A · Renderer names | [Inventory and verification](#3a-inventory) · `5007676` | Approved. Retain the packed row, adapt RWR through borrowed inputs in 3B and investigate generic point allocations in 3C. |
| 3B · Cloud inputs | [Verification](#3b5--verify-renderer-parity) · `5e93a20` plus regression test | Approved. Keep CloudInput and RetainedCloud private. Leave identity, bounds and visibility with the host. |
| 3C · Static cloud | [Results](#3c--render-a-static-cloud) | Recommend keeping the per-format pools and static projector. |
| C · Typed layouts | [3I results](#3i--qualify-the-boundary) on `bac784c` plus private capture fix | Approved. Retain private typed handles and closed built-ins. Keep Matrix32 experimental and defer public registration. Qualify strategies separately in Stage 4. |
| D · Generalised strategies | [4E results](#4e--qualify-transparency) and 4A through 4D | Approved. Keep 4C fallbacks and 4D budgets, explicit mesh participation, private registration and experimental Matrix32. Evaluate extraction in Stage 5. |
| Stage 5 direction | [Extraction plan](#stage-5--extract-a-private-renderer-crate) after `8ce631c` | Approved private workspace extraction subject to 5A. Prove standalone consumers before renaming the adapter. Defer publication. |
| 5A · Coupling audit | [Source and Cargo review](#5a--audit-renderer-coupling) at `837d4ff` | Recommend 5B. Resolve pool ownership, pose specialisation, entity mapping and shader paths before moving code. |
| 5B · Layout design | [Built-ins and custom markers](#5b--design-the-public-interface) | Approved B + C, including `SkinnedVoxels<N>`, `StaticCloud` and `RwrLayout = SkinnedVoxels<17>`. Defer D. |
| 5B · API direction | [Approved choices](#approved-api-direction) | Asset-first geometry, component and bulk poses, optional effects, automatic static bounds and camera overrides. Prove decoding first, investigate optional OIT and preserve high-level APIs. |
| 5B · Interface contract | [Design and CPU trial](#5b-interface-contract-for-review) at `2a282dd` | Design recorded at `ab5bc04`. Proposed OIT isolation check in 5F. |
| 5C.5 · Ownership | [CPU and dependency checks](#ownership-review-after-5c5) based on `86dd2d2` | Approved. Move the systems and shaders together in 5C.6. |
| E · Crate boundary | [5G consumer review](#5g--document-and-review) and [5F parity](#5f--verify-isolation-and-parity) | Approved. Keep both crates private and OIT required. Defer publication and broader mesh support. |
