# animatrwr — Extended voxel rigs and mounted characters

**Status** — Stage 4A.1 motion approved · Walking lasso next

**Handover** — Use [`weaponless_walking`](#4a1--unarmed-locomotion) as the unmounted baseline. Try the walking lasso separately in 4A.2 before 4B. Keep the pink cowboy for the mounted lasso scene. [Contour research](plan_00043_voxel_renderer_follow_ups.md#5a--interior-contours) can proceed independently. Keep installed files read-only.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Compatibility and fixture boundaries](#stage-1--compatibility-and-fixture-boundaries) | Complete · A approved |
| 2 | [Horse skeleton and transparent reference frames](#stage-2--horse-skeleton-and-transparent-reference-frames) | Walk reviewed |
| 3 | [Gait and first voxel horse](#stage-3--gait-and-first-voxel-horse) | Complete · B approved · 3C gait with 3E tail lag |
| 4 | [Horse and cowboy in one view](#stage-4--horse-and-cowboy-in-one-view) | 4A.1 motion approved · 4A.2 next |
| 5 | [Sockets and a seated rider](#stage-5--sockets-and-a-seated-rider) | Pending · Checkpoint C |
| 6 | [Gait synchronisation and lasso](#stage-6--gait-synchronisation-and-lasso) | Pending |
| 7 | [Visibility, group effects and captures](#stage-7--visibility-group-effects-and-captures) | Pending · Checkpoint D |
| 8 | [Review shared CPU evaluation](#stage-8--review-shared-cpu-evaluation) | Conditional |
| 9 | [Evaluate billboard support](#stage-9--evaluate-billboard-support) | Conditional |
| 10 | [Showcase and adoption review](#stage-10--showcase-and-adoption-review) | Pending · Checkpoint E |

Pause for joint review at each checkpoint. Keep stages 8 and 9 independent of the showcase. Record a decision to defer either if the prototype already meets its goals.

## Architecture decisions

- **Preserve RWR1.** Keep the 17-stick compatibility path, [prefix validation and first-binding behaviour](../../crates/bevy_rwr_assets/src/model.rs), existing catalogue and playback defaults. No extended loading switch or global `MAX_BONES` increase. The [source parser](../../crates/rwr_data/src/model.rs) accepting additional sticks says nothing about game support.
- **Prototype first (D → C).** Start with a standalone experimental Bevy host and a procedural horse provider. Use generic Rust helpers selectively (B) where two providers share a real operation. Consider extraction in Stage 8. Leave the name open to avoid confusing a future rig evaluator with `bevy_animated_pointclouds`.
- **Keep responsibilities separate.** The horse provider owns its hierarchy, gait and CPU transforms. [bevy_rwr_anim](../../crates/bevy_rwr_anim/src/lib.rs) owns the unchanged humanoid rig and its particle animation. The host owns sockets, clock coordination and group membership. The [renderer](../../crates/bevy_animated_pointclouds/README.md) consumes typed points, poses, transforms and appearance. Give it no horse, saddle or RWR semantics.

```mermaid
flowchart LR
    Gait[Horse clip and phase] --> FK[Parent-relative joint transforms]
    FK --> Horse[32-matrix horse pose]
    FK --> Seat[Saddle socket before inverse bind]
    Seat --> Root[Rider root]
    Clip[Seated pose and lasso] --> Rider[17-matrix RWR pose]
    Root --> Draw[Rider draw]
    Rider --> Draw
    Horse --> View[One Ultra view]
    Draw --> View
```

### Pose table design

[Independent rows](archive/plan_00027_point_cloud_render_strategies.md#3d--supply-independent-poses) and [standalone consumers](archive/plan_00027_point_cloud_render_strategies.md#5d--prove-standalone-consumers) already exist. Reuse them. The remaining proof is a real RWR actor and a separately driven extended rig together through public entry points.

| Provider | Point and pose contract | Publication |
| --- | --- | --- |
| Cowboy | `RwrLayout = SkinnedVoxels<17>`, 1,088 bytes per row | Adapter owns draw children, slots and uploads |
| Horse | `SkinnedVoxels<32>`, 2,048 bytes per row even with 29 active joints | Register before app finish. Use [PointCloud3d and CloudPose](../../crates/bevy_animated_pointclouds/examples/common/robot.rs) on Ultra |

[Eight-byte points](../../crates/bevy_animated_pointclouds/src/formats.rs) carry three signed coordinates (−256…255), a five-bit joint index (0…31) and linear RGBA8. Validate against the active count. Use opaque source points for the extended draw. A slot is local to its pose table. Both tables may own slot zero. Preserve device binding limits, independent reuse and upload sizes. A mounted pair never needs a 49-matrix row.

## Stage 1 — Compatibility and fixture boundaries

- [x] Establish controls with the [standalone robot](../../crates/bevy_animated_pointclouds/examples/animated_cloud.rs) and vanilla `soldier_cowboy_pink`. Check the [5D hashes](archive/plan_00027_point_cloud_render_strategies.md#5d--prove-standalone-consumers) first. Record revision, features, adapter, camera and commands. Confirm one renderer plugin per app and explicit failure on unsupported routes.
- [x] Define a parent-first hierarchy with named joints, local rest transforms, inverse binds, socket offsets and independently sampled clips. Reject cycles, missing parents, invalid transforms and duplicate names. Distinguish render joints from markers and sockets.
- [x] Test active counts 17, 18, 31 and 32. Exercise joints 0, 16, 17 and 31 where valid, both coordinate extremes and invalid bindings. Reject 33 joints and index 32 explicitly. Preserve vanilla point bytes and the existing missing-stick and prefix tests.

### Stage 1 results · `0f8f54b`

**Controls.** On the local RTX 5070 Ti, checked saved 5D robot and 5F cowboy hashes before launching fresh supervised Vulkan and DX12 runs. All four processes completed both boundaries and recovered. All eight new images matched. These are retained static-DXC release executables, not fresh builds. Their SHA-256 prefixes are `2fdf47fa35e9` (robot) and `0719ac3a488f` (viewer). From 5F revision `638c48f` to this branch the crate source diff is documentation only. The robot and cowboy ran separately. Mixed GPU delivery remains Stage 4.

| Ultra control | Camera and command arguments | SHA-256 on both APIs |
| --- | --- | --- |
| `animated_cloud` with `static-cloud,bevy/statically-linked-dxc` | `ultra <output>`, 320 × 256, eye (0, 0, 8), 90° vertical FOV, HDR, 4× MSAA | [5D raw RGBA](archive/plan_00027_point_cloud_render_strategies.md#5d--prove-standalone-consumers) down and restored `64cbf3b0a0e7…`, raised `169c68c88497…` |
| `animatrwr` with `static-dxc` | `render shot soldier_cowboy_pink -t 0.2 -a running --size 320x240 --target 0,28,0 --distance 100 --graphics ultra --glow -o <shot.png>`, default angles | Decoded RGBA `8aa76fe74c7199392b03d2c916c36077311297bf3d043b15d86cc8f4da216180` |

Use `tools/gpu-benchmark/supervise.py` with cases `animated_cloud` and `shot`, peak 3,072 MiB, resize 512 MiB, reserve 2,048 MiB and deadline 240 s. Local guards, images and `controls.py` live under `target/extended-rigs/0f8f54b/stage1/`. Use a fresh output directory for repeats.

**CPU proof.** The isolated `experiments/extended-rigs-20` Rust package uses the renderer and Bevy directly. The adapter and RWR assets are test dependencies. Its fixture requires one root, unique names and earlier parents, so missing parents, cycles and forward references fail. A clip samples parent-relative translation and quaternion rotation from explicit seconds and period. Model-space transforms drive markers and sockets. Multiplying by inverse rest transforms produces a separate `CloudPose<32>`. A 32-joint chain with a socket and marker still uses only 32 matrices.

- Five fixture tests passed including the installed cowboy. Checked both plugin orders with one renderer, both raster layouts, explicit rejection of vertex and compute billboard routes for 32, active limits 17/18/31/32, distinct joint translations, bind identity, negative-time wrapping, rotated socket and marker positions, and malformed inputs. The 1,923 vanilla packed records agreed with the adapter’s packing formula using the same colour conversion. No change to the loader.
- Focused workspace tests passed 11 validation, six model, three registry and two adapter point-buffer tests. No ignored tests in the selected runs. Fixture formatting and strict Clippy passed. No horse art, gait, editor or game compatibility claim.

**Replay.** The [fixture patch](ref/plan_00020_stage1.patch) restores the ignored Rust sources into an empty experiment directory. Skip the first two commands on an existing checkout with the fixture and lockfile. Set `COWBOY_XML` to the installed vanilla model before including the machine-local test.

```powershell
git apply .agent/plans/ref/plan_00020_stage1.patch
Copy-Item Cargo.lock experiments/extended-rigs-20/Cargo.lock
$m = 'experiments/extended-rigs-20/Cargo.toml'
$env:CARGO_TARGET_DIR = (Resolve-Path target).Path
$env:COWBOY_XML = Join-Path $env:RWR_DIR 'media/packages/vanilla/models/soldier_cowboy_pink.xml'
cargo test --manifest-path $m --lib -- --include-ignored
cargo fmt --manifest-path $m --check
cargo clippy --locked --manifest-path $m --all-targets -- -D warnings
cargo test --locked -p rwr_data --test validation
cargo test --locked -p bevy_rwr_assets --lib model::
cargo test --locked -p bevy_animated_pointclouds --test registration
cargo test --locked -p bevy_rwr_anim --lib point_buffer::
```

**Checkpoint A approved.** Match the [humanoid axes](../skills/hand-author-rwr-animations/references/vanilla-humanoid.md) with +Y up, +Z forward and +X to the animal’s left. Use one unit per voxel and the cowboy at scale one as a reference. Start around 50 units at the withers and tune the side silhouette together. Extend the isolated host with Bevy gizmos for live review and transparent mesh sticks for deterministic captures, both using one list of segments and markers. Review a standing skeleton from three angles before posing the walk.

## Stage 2 — Horse skeleton and transparent reference frames

- [x] Start with 29 deforming joints. Allow three for pelvis, spine and chest, two for neck, two for head and jaw, two ears, four segments per leg and four tail segments. Mark hoof contacts, withers and saddle separately.
- [x] Draw a standing side view, front view and three-quarter view with colour-coded near and far legs, joint axes, hoof markers and ground line. Check leg bends, saddle orientation and deliberate roll.
- [x] Review the standing proportions with the user. Keep the current size relative to the cowboy.
- [x] Mirror the neutral leg lengths and stagger the stance through joint rotations. Test paired lengths and grounded contacts, then preview several walk poses before making voxels.
- [x] Share joint positions and segment pairs between interactive [gizmos](../../src/plugins/viewer/debug.rs) and a transparent offscreen export. [Photographrwr](../../src/plugins/photographrwr/sticks.rs) uses solid mesh geometry for stills. Test alpha and depth explicitly before relying on gizmos in captures. Keep renderer-independent drawing data and a palette beyond 17 bones.
- [x] Review a moving ground grid and hoof trails without external footage.
- [ ] Optional follow-up when suitable horse footage is available, record its source, frame rate and contact frames. Match side, framing, ground, scale and phase. Overlay transparent skeleton PNGs on reference frames and show a side-by-side loop. Use one alignment per shot so per-frame fitting cannot hide sliding.

### Standing review

At `10f4148` plus the [Stage 2 fixture](ref/plan_00020_stage2.patch), the horse stands 50 units at the withers and 69 at the ear tips. The saddle socket sits at (0, 50, 0) above the back. Gold dots mark the four contacts, withers and saddle. Socket axes use red for left, green for up and blue for forward. The turquoise left legs and blue right legs are staggered for inspection. Recheck bilateral segment lengths before gait work. The cowboy uses the original vanilla points in rest pose, facing the camera throughout. The straight-on front view hides the hind legs behind the forelegs.

**Proportions review** — The user accepted the visual scale. Use the [University of Minnesota side and front checks](https://extension.umn.edu/agriculture/animals-and-livestock/horse/conformation-of-the-horse) as drawing guides. Judge shoulder-to-buttock length against the 50-unit height once the body silhouette exists. Keep the saddle provisional until the seated rider review. The first standing fixture offset the legs in rest space, giving hip-to-stifle lengths of about 13.65 and 15.31 units. The walk fixture below corrects this.

**Initial standing evidence** — Six tests passed including the installed model, grounded hooves and a deliberate 0.25 rad back roll. Formatting and strict Clippy passed. The supervised Vulkan capture exited successfully and recovered. The clean 1600 × 840 side PNG has 37,812 opaque and 4,661 partially covered pixels. Near-side turquoise won at the overlapping shoulder and elbow (600, 380 and 660, 470). The same segments fed a separate offscreen gizmo frame. The review sheet uses solid sticks. No interactive viewer change or footage comparison yet.

### Walk review

At `10f4148` plus the updated Stage 2 patch, paired legs share mirrored rest offsets. Joint rotations stagger the standing pose. The walk uses a 30-unit stride over 1.2 s. Left hind, left fore, right hind and right fore touch down at 0, 0.30, 0.60 and 0.90 s. Each stays down for 0.75 s. A planar two-link solve places the upper limbs given the cannon angle and hoof path. Neck nod, tail swing and vertical body movement are provisional. The user approved refining lateral weight transfer and shoulder motion next. No reference footage, idle, voxel horse or rider yet.

The 961-sample test measured worst world-space stance drift of 0.000011 units or less, with saddle height 48.98–49.78. It checks lengths, ground clearance, loop position and wrapped seeking. Seven tests passed including the installed model, plus formatting and strict Clippy. The supervised Vulkan run exited 0 and recovered. Both 800 × 600 WebPs contain 48 frames, verified at 25 and 100 ms per frame. Review `walk-40.webp`, `walk-10.webp` and `contacts.png` in `target/extended-rigs/10f4148/stage2/walk/`. The four footprint rows follow touchdown order. Gold indicates stance and coloured dotted arcs show recent swing.

**Replay** — After the Stage 1 restore and environment setup, apply the incremental patch once. Use a fresh output directory. Review `review.png`, the three full-size views and their transparent `-alpha.png` counterparts.

```powershell
git apply .agent/plans/ref/plan_00020_stage2.patch
cargo test --manifest-path $m --all-targets -- --include-ignored
cargo fmt --manifest-path $m --check
cargo clippy --locked --manifest-path $m --all-targets -- -D warnings
cargo build --locked --manifest-path $m --example standing
$d = 'target/extended-rigs/10f4148/stage2/walk'
New-Item -ItemType Directory -Force $d
python -B tools/gpu-benchmark/supervise.py --case horse-walk --backend vulkan --peak-mib 3072 --resize-mib 512 --reserve-mib 2048 --deadline 240 --output "$d/guard" -- target/debug/examples/standing.exe $d
if ($LASTEXITCODE -eq 0) {
    & ./experiments/extended-rigs-20/Review.ps1 $d
    & ./experiments/extended-rigs-20/Walk.ps1 $d
}
```

## Stage 3 — Gait and first voxel horse

- [x] Evaluate local quaternion rotations and translations down the hierarchy. Compose parent and local transforms, then multiply by inverse binds for skinning. Verify bind identity, lengths, last-joint motion and a deliberate twist with an off-axis marker. Avoid inferring horse roll from endpoints.
- [x] Refine lateral weight transfer and shoulder motion against the Stage 2 walk. Recheck hoof slip and saddle travel from the side and inspect sway from the front.
- [x] Add idle breathing and verify the refined walk. Mark hoof plant and release events, measure world-space slip during stance and match forward travel to stride. Check weight transfer, head and pelvis motion, loop velocity and seeking. Compare normal speed, slow motion and a contact sheet.
- [x] After reviewing the skeleton loop, build an original RWR-inspired voxel horse with a readable mane, muzzle, hooves, tail and saddle. Use rigid single-joint bindings. Compare clean, skeleton-only and overlaid frames for gaps and intersections, especially knees and hocks.

### Stage 3 results · `7c92295` plus [horse fixture](ref/plan_00020_stage3.patch)

The bay horse uses 21,131 opaque points across all 29 active joints. The host requests the public Ultra raster route and checks that one opaque cloud matches the request at capture. The saddle, blanket and stirrups follow the back. A narrower upper thigh corrected a visible overlap with the blanket on the forward swing. Check the sock edges, shoulder and haunch creases during review. The marker at seat height stays between the raised saddle ends. Rider clearance awaits Stage 5.

The walk adds lateral sway and shoulder yaw and roll. Each leg solves in a tilted plane to keep hoof targets fixed. Over 961 samples, worst planted marker drift stayed below 0.000018 units compared with 0.000011 in Stage 2. Saddle height stayed at 48.98–49.78, lateral excursion was ±1.15 and the socket stayed upright. The stride remains 30 units over 1.2 seconds. The idle breathes over three seconds. These are stylised motions without a footage match.

Eight tests passed including the installed cowboy check. Checked bind identity, off-axis socket roll, tail motion, paired lengths, planted and idle feet, wrapped seeking, seam velocity by finite differences and all 29 bindings. Formatting and strict Clippy passed. Both serial Vulkan runs recovered normally. Seven WebPs contain 48 frames each. Review `coat/angle.webp`, `coat/horse.webp`, `coat/horse-slow.webp`, `coat/idle.webp`, `coat/overlay.webp` and `rig/frames{,-slow}.webp`. The overlay composites separately rendered matched perspective frames. The paired side and front stick views use orthographic cameras.

**Replay** — Follow the Stage 1 environment instructions. Restore Stage 1 and Stage 2 once before applying Stage 3. Use fresh run directories. Run the rig conversion before the coat conversion for the overlay.

```powershell
git apply .agent/plans/ref/plan_00020_stage3.patch
cargo fmt --manifest-path $m --check
cargo test --locked --manifest-path $m --all-targets -- --include-ignored
cargo clippy --locked --manifest-path $m --all-targets -- -D warnings
cargo build --locked --manifest-path $m --example standing
$root = 'target/extended-rigs/7c92295/review'
foreach ($mode in 'rig','coat') {
    $d = "$root/$mode"
    New-Item -ItemType Directory -Force $d
    $extra = @()
    $case = 'horse-walk'
    if ($mode -eq 'coat') {
        $extra = @('ultra')
        $case = 'horse-ultra'
    }
    python -B tools/gpu-benchmark/supervise.py --case $case --backend vulkan --peak-mib 3072 --resize-mib 512 --reserve-mib 2048 --deadline 240 --output "$d/guard" -- target/debug/examples/standing.exe $d @extra
    if ($LASTEXITCODE) { throw 'Review GPU supervisor evidence before continuing' }
    & ./experiments/extended-rigs-20/Preview.ps1 $d
}
```

### Hind-leg review

- [x] Compare phase-matched side and three-quarter views. The first horse showed a patch of rump below a broken crease as the near leg came forward. In the original false-colour side view at frame 43, the pelvis (purple) was visible within the left thigh (orange). The [Ultra contour shader](../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) looks for a depth step of at least 2.5 units within the same cloud. It has no anatomical boundary signal.
- [x] Narrow the fixed pelvis, broaden the moving thigh and shade the inside of both hind legs and the flank fold. The revised horse has 21,093 points. The shared renderer is unchanged. The rump now reads as a more continuous mass, though the crease can still break. If this persists across models, compare soft depth contrast with artist-defined contour groups. Avoid drawing every joint boundary or darkening all single-voxel steps.
- [x] Spread hind-hoof travel over the existing swing using a flatter velocity curve, reduce toe curl and rebalance the cannon angle. Keep the 1.2 s cycle, 30-unit stride, forelegs and touchdown schedule. At 960 intervals per stride the peak forward speeds relative to the body changed as follows. Both sides agreed within 0.01 units/s.

| Landmark | Original (units/s) | Revised (units/s) |
| --- | ---: | ---: |
| Stifle | 77.5 | 61.3 |
| Hock | 90.6 | 61.9 |
| Fetlock | 87.6 | 68.2 |
| Hoof | 75.0 | 58.3 |

Worst world-space planted marker drift remained below 0.000018 units. Nine tests passed including the new swing speed check, plus formatting and strict Clippy. The first refined skeleton run stopped after a telemetry stall and recovered. Only the fresh supervised retry and successful Ultra capture supplied the comparison. See `target/extended-rigs/7c92295/refined/coat/compare.webp` (original left, revised right), `horse.webp`, `angle.webp`, `overlay.webp` and `../rig-retry/frames.webp`.

**Replay** — Keep the original Stage 3 outputs. Apply [the incremental walk patch](ref/plan_00020_stage3_walk.patch) after Stage 3 and repeat its checks and captures with a fresh root. Pass `-Baseline target/extended-rigs/7c92295/review/coat` to the coat preview script to include the comparison. Use `-Rig rig-retry` only when replaying the recorded retry directory. The host accepts `ultra regions` in place of `ultra` for eight joint-coloured poses per camera in a separate supervised run.

### 3A — Reference comparison

- [x] Use the [revised gait](#hind-leg-review) as the control. The supplied photo shows a mounted horse facing right with one foreleg reaching forward. Mirror the camera direction, estimate near and far limbs and find the closest visible contacts. Align once to the ground and a visible body landmark. The crop, rider and unknown camera angle limit precision. One still can suggest a pose discrepancy but cannot establish swing timing or locate the hidden hip joint.
- [x] First test whether the hind leg **sits too high** or the **stifle reaches too far forward**. Mark the hip, stifle (forward-facing knee), hock (rearward bend), fetlock and hoof on side and three-quarter views. Compare stifle height above ground, forward reach relative to the hip, hock angle and hoof clearance in units of withers height. Mark uncertain landmarks. Check against [walking hindlimb kinematics](https://pubmed.ncbi.nlm.nih.gov/11191608/) and [pelvic limb anatomy](https://pmc.ncbi.nlm.nih.gov/articles/PMC2408980/).
- [x] Compare the skeleton, joint-colour map and clean silhouette at matching phases. Test a lower hip, less forward stifle excursion and a reshaped haunch separately against the unchanged control. Keep the 30-unit stride, 1.2 s period and contact schedule fixed. Check both sides and full extension for unreachable targets. Review the comparison before choosing a change. If the apparent bend comes from the silhouette, keep the joint motion.
- [x] For timing, use published measurements or cleared footage over one full stride. Compare peak flexion and hoof paths at equal phase. Keep frame 43 as the [contour regression case](plan_00043_voxel_renderer_follow_ups.md#5a--interior-contours) even if another pose matches the photo better.

**Reference permissions** — Keep the supplied photo for visual review only. No dataset or external artwork is bundled. Continue with independently authored motion. Before downloading, fitting, retargeting or redistributing third-party material, record the source, version, licence, intended use and any attribution, commercial-use or share-alike obligations for the proposed outputs. Review unclear permissions together first.

- [Vienna Horse Data Collection](https://horse.informatik.uni-bonn.de/vhdc-home.html) lists CC BY-SA 3.0. Review the specific sequence and implications for any adapted motion before use.
- [PFERD paper](https://www.nature.com/articles/s41597-024-03312-1) and [project licences](https://github.com/jeremy431/pferd#license) distinguish the dataset, hSMAL model and tools. The [dataset terms](https://dataverse.harvard.edu/dataset.xhtml?persistentId=doi:10.7910/DVN/2EXONE&selectTab=termsTab&version=1.0) remain unverified. Keep the dataset on hold.

### 3A results

At `5a0ef86` plus the [3A patch](ref/plan_00020_stage3a.patch), five separate Ultra runs within one supervised capture used the same 30-unit stride, 1.2 s period, contact schedule and cameras. No change was adopted. The side and three-quarter sheets face right. Rows show the coat, projected joint centres (near turquoise, far blue), then regions (near thigh orange, lower leg turquoise, pelvis purple). Read the joint markers from hip through stifle, hock and fetlock to toe.

**Photo alignment.** Estimate ground at y 575, croup at (205, 24) and hoof x positions 104, 299, 616, 862 in the supplied still. Use the same 551 px per 48.5 model units and croup z −16 throughout. The advanced hind foot appears nearer but limb depth and loaded contacts are uncertain. Match by sorting each pair along the ground. The closest control sample was index 10/48 (0.25 s), effectively tied with the opposite side half a cycle later. The near hind and far fore are planted in the chosen view. The other toes are 1.65 and 0.61 units above ground. Projected x positions 102, 218, 587, 746 leave a large 73 px RMS discrepancy. The photo shows a wider spread, especially at the leading forefoot. Treat this as a pose comparison only. The hidden hip, exact stifle position, speed, perspective and effect of the rider remain unknown.

| Isolated change | Stifle height / forward reach at index 10 (% withers) | Hock angle | Peak reach (units) | Peak height (units) | Peak hock / stifle flexion (% swing) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Control | 59.8 / 20.1 | 142.2° | 12.84 | 33.51 | 27.8 / 50.3 |
| Hip 2 units lower | 60.1 / 19.7 | 143.1° | 12.15 | 34.02 | 24.2 / 50.3 |
| Stifle 2 units rearward | 59.2 / 16.4 | 147.2° | 11.40 | 33.00 | 31.7 / 50.3 |
| Reshaped haunch | 59.8 / 20.1 | 142.2° | 12.84 | 33.51 | 27.8 / 50.3 |
| Half hind lift | 59.8 / 20.1 | 142.2° | 12.21 | 32.48 | 21.7 / 50.6 |

Hip and stifle edits change bind proportions and their attached artwork. The shape trial changes only the fixed croup and moving haunch. It softens the detached patch at frame 43 but gives the thigh a rounder edge. **Recommendation** — Keep hip height. Review the rearward stifle first. It reduces peak reach by 11% and brings the two flexion peaks closer. Test a smaller toe lift with that change only after review. Recheck the haunch independently. The control bends the stifle through early stance then extends towards release. [Hodson et al.](https://pubmed.ncbi.nlm.nih.gov/11191608/) describe flexion beginning beyond midstance and coordination with the hock in swing. Investigate that phase difference before treating any variant as anatomical.

[Jobst et al., Table 6](https://pub.epsilon.slu.se/id/document/20434245#page=6) report a forward-walk median hind hoof elevation of 3.75% of withers height at 54.6% of swing. The control toe reaches 8% at 50%, the half-lift trial 4% at 50%. Halving lift increases the gap between hock and stifle peaks. A model contact point and a measured hoof marker differ. No motion dataset was used. This is a full-cycle comparison against published summaries, without a measured frame-by-frame trajectory.

**Replay.** Restore the earlier patches in order, apply `git apply .agent/plans/ref/plan_00020_stage3a.patch` and repeat the Stage 3 build and test commands. Use a fresh directory. The initial supervisor stopped on a telemetry stall and recovered. The replacement retained all 48 side frames and sampled angle and region views at indices 10, 34, 39 and 42. Vulkan exited 0 and recovered. Ten tests passed including both sides at 961 samples per variant, reachability, ground clearance and stance drift below 0.0001 units. Formatting, strict Clippy and clean patch replay passed.

```powershell
$d = 'target/extended-rigs/5a0ef86/3a-review'
New-Item -ItemType Directory -Force $d
python -B tools/gpu-benchmark/supervise.py --case horse-reference --backend vulkan --peak-mib 3072 --resize-mib 512 --reserve-mib 2048 --deadline 240 --output "$d/guard" -- target/debug/examples/standing.exe $d ultra study
if ($LASTEXITCODE) { throw 'Review supervisor evidence before continuing' }
python -B experiments/extended-rigs-20/Compare.py $d
if ($LASTEXITCODE) { throw 'Comparison failed' }
& ./scripts/Convert-Sequence.ps1 -InputDir "$d/frames" -Output "$d/review.webp" -Fps 16
```

### Pre-3B — Combined walk

- [x] Combine the approved rearward stifle (−2 units) with 2.5 units of hind-hoof lift. Preserve hip height, stride and contacts.
- [x] Compare both haunch shapes on the combined gait. Investigate closer hock and stifle coordination, checking swing speed and ground contact.
- [x] Review matched captures before choosing the baseline for pelvic rotation.

**Results at `e18f755` plus the [comparison patch](ref/plan_00020_pre3b.patch).** The five columns in the slow review show the control, both approved changes together, then that combination with the revised haunch, timing or both. The timing variant removes the extra 0.11 rad swing bend of the lower hind leg. The revised haunch broadens the moving thigh and reduces the fixed croup.

| Walk | Peak stifle reach / height (units) | Peak hock → stifle flexion gap | Peak stifle / hock speed (units/s) |
| --- | --- | --- | --- |
| Control | 12.84 / 33.51 | 101 ms | 70.1 / 70.3 |
| Combined | 10.83 / 32.20 | 100 ms | 65.0 / 65.8 |
| Combined + Timing | 10.49 / 31.80 | 46 ms | 59.2 / 57.9 |

Speeds use successive left joint positions in model space over the full 1.2 s cycle at 800 Hz. Timing brings the bends closer together while preserving the combined hoof path. Haunch changes affect geometry only. I favour **Combined + Timing**. The broader thigh softens the upper leg boundary in forward swing, especially around index 42. This is a visual preference. The photo alone cannot establish correct joint motion.

**Replay.** Apply the comparison patch after 3A, rebuild and repeat its commands with a fresh output directory, `--case horse-combined` and `ultra combined`. Local evidence under `target/extended-rigs/e18f755/pre3b/` includes `review.webp` (five crops at 16 FPS), `side-42.png`, `angle-42.png`, `trace.csv` and a supplementary `walk.webp` (40 FPS control, timing, timing with reshaped haunch). Vulkan exited 0 and recovered. All 48 side and four angled clean control frames matched 3A byte for byte. Ten tests passed with none skipped, including 961 samples per side and stance drift below 0.0001 units. Strict Clippy, formatting and fresh patch replay passed. Approved Combined + Timing with the original haunch as the new default.

### 3B–3E — Refine the walk in order

Use one change per comparison. Retain the accepted result as the next control. Keep each only if it improves the walk in motion and preserves stable contacts, loop continuity and direct seeking.

- [x] **3B · Pelvis.** Add small alternating yaw, roll and pitch relative to the support legs. Compare side, rear and overhead motion. Measure socket orientation and travel. Keep the upright baseline as a control and revise its exact upright test only if intentional tilt is accepted.

**3B comparison** — At `e18f755` apply the [pelvis patch](ref/plan_00020_stage3b.patch) after pre-3B. Repeat the Stage 3 build and supervised 3A commands using a fresh directory, `--case horse-pelvis` and `ultra pelvis`. Encode with `python -B experiments/extended-rigs-20/Pelvis.py $d`. Local `target/extended-rigs/e18f755/3b/review.webp` shows the upright walk above the approved pelvic motion at 40 FPS, from side, rear and overhead. All 48 upright side frames match pre-3B Timed byte for byte.

The trial advances the landing hip and lowers the swing side. The back carries 40% of pelvic rotation and the chest keeps its original orientation. At 961 samples, peak absolute saddle yaw, pitch and roll were 1.08°, 0.30° and 0.83°. Side travel grew from 2.30 to 3.41 units, vertical travel from 0.80 to 0.87 and fore–aft travel from zero to 0.09. Maximum planted toe drift across four feet stayed below 0.00002 units. Vulkan exited 0 and recovered. All ten tests passed, none skipped. Formatting and strict Clippy passed.

**3B approved** — Retain pelvic rotation in the default walk and keep the upright variant as a comparison and test control. Check lateral saddle motion again with a rider in Stage 5.

- [x] **3C · Shoulder.** Test scapular glide along the ribcage through reach and support. Distinguish the sliding shoulder attachment from rigid limb lengths. Inspect chest gaps, foreleg reach and saddle clearance.

**3C comparison** — At `2f09df9` apply the [shoulder patch](ref/plan_00020_stage3c.patch) after 3B. Repeat the Stage 3 build and supervised 3A capture with a fresh directory, `--case horse-shoulder` and `ultra shoulder`. Run `python -B experiments/extended-rigs-20/Shoulder.py $d`. Local `target/extended-rigs/2f09df9/3c/review.webp` pairs the approved control above the trial in side, front and three-quarter views at 40 FPS.

Each shoulder follows a chest-local ellipse, ±1.5 units along the body and ±0.30 vertically, reaching furthest forward 75 ms after contact. Only the attachment slides. The leg solve uses the displaced origin and keeps rigid segments. Across 961 phases the elbow shifted by up to 1.42 units. The front hoof transforms matched within 0.0001, maximum stance drift was below 0.00002 and saddle transforms matched exactly. Minimum shoulder joint to saddle socket distance was 22.23 units. This is a centre distance, not a rider collision test.

Vulkan exited 0 and recovered. All 48 side controls matched 3B byte for byte. Neither walk exposed background in the side chest crop (raw x 630–759, y 320–419) across the cycle. Inspected front and oblique frames showed no obvious separation or blanket interference. Eleven tests passed with none skipped. Formatting and strict Clippy passed.

**3C approved** — Retain shoulder glide as the default and keep the fixed attachment as a control.

- [x] **3D · Fetlocks.** Test compression under load and recovery at toe-off. Lock the contact point, check hoof penetration and preserve the revised hind swing speed.

**3D comparison** — At `2f09df9` apply the approved 3C patch then the [fetlock patch](ref/plan_00020_stage3d.patch). Repeat the Stage 3 build and supervised 3A capture with a fresh output directory, `--case horse-fetlock` and `ultra load`. Encode with `python -B experiments/extended-rigs-20/Fetlock.py $d`. Local `target/extended-rigs/2f09df9/3d/review.webp` shows 48 phases at 16 FPS, shoulder glide above the compression trial.

A squared sine over stance rotates the lower foot up to 0.12 rad around the planted toe and eases back to zero at toe-off. Across 961 samples per limb the joint dropped 0.395 units, planted drift stayed below 0.000016 units and the lowest hoof voxel centre stayed 0.634 units above ground. Centre height does not guarantee billboard edge clearance. The saddle was identical. Left hind peak forward speeds for stifle, hock, fetlock and toe stayed at 56.55, 52.94, 68.15 and 58.34 units/s. All 144 control frames matched 3C byte for byte. Vulkan exited 0 and recovered. Twelve tests passed, none skipped. Formatting and strict Clippy passed.

**3D decision** — Keep 3C for now. At peak load (indices 15 and 27) the shared binding tilts the whole hoof about 6.9° and lifts the front of the sole. The subtle joint movement is less convincing than a flat planted hoof. Revisit independent hoof orientation if the binding budget changes. Four additional hoof joints would take this rig from 29 to 33.

- [x] **3E · Secondary motion.** Try ear flicks, then tail lag, then optional mane motion. Keep phase sampling deterministic. Check the 29-of-32 joint budget before adding bindings.

**3E comparison** — At `f2d51f4` apply the [secondary motion patch](ref/plan_00020_stage3e.patch) after 3D. Repeat the Stage 3 build and supervised 3A capture with a fresh directory, `--case horse-details` and `ultra details`. Encode with `python -B experiments/extended-rigs-20/Details.py $d`. Local `target/extended-rigs/f2d51f4/3e/review.webp` shows the 3C walk, then ear flicks, then both ear flicks and revised tail lag. All three use 29 joints.

- The review cues one flick at 0.24 s. The second ear follows 0.11 s later with 56% amplitude. Peak tip displacements were 3.83 and 2.16 units. The cue uses elapsed seconds independently of wrapped gait time. Only the demonstration repeats it every 1.2 s.
- The control already has a travelling tail wave. The trial softens the base, delays the outer joints and reduces lateral tip travel from 17.23 to 13.26 units. Peak displacement relative to the control was 4.45 units.
- Defer optional independent mane movement. The three existing sections already follow chest, neck and crest. Driving each separately would consume all three spare bindings.

Across 961 phases, the ear cue changed only ear transforms and tail revision changed only tail transforms. Saddle and feet remained identical. Loop and direct sampling checks passed. All 96 front and side controls matched 3C byte for byte. There was no 3C rear capture. The older 3B rear view predates shoulder glide and differed in rows 421–703. Vulkan exited 0 and recovered. All 13 tests passed, none skipped. Formatting and strict Clippy passed.

**3E approved** — The default walk uses revised tail lag. Ear flicks require an explicit cue. Keep the mane as authored. The comparison retains the original 3C control. Next compare the unmounted cowboy beside the horse.

**Checkpoint B approved** — Keep the first Ultra horse and revised walk as the baseline for the paired scene. Follow up on hind-leg placement and gait in 3A–3E. Recheck planted feet and saddle travel after each change. Rider clearance remains a Stage 5 check. Keep trot and gallop for Stage 6.

## Stage 4 — Horse and cowboy in one view

- [x] **4A · Scale.** Put the unmodified vanilla `soldier_cowboy_yellow` beside the horse for the first unmounted comparison. Use the installed XML and capture a matching solo control. Keep `soldier_cowboy_pink` for the later lasso scene. Use the adapter plugin and register the extended layout once. Verify the requested Ultra camera actually composes both draws. [Registration alone](../../crates/bevy_animated_pointclouds/src/registry.rs) cannot guarantee delivery.
- [x] **4A.1 · Unarmed locomotion.** Compare the yellow cowboy's vanilla `running, no weapon?` with `running, no weapon, 60` and `weaponless_walking`. Preserve the horse, scale, framing and native clip speeds. Verify the original walking control and isolated views.
- [ ] **4A.2 · Walking lasso.** Try the walking lower body with the original invisible lasso upper-body motion in a separate experiment. Keep both sources intact.
- [ ] **4B · Independent playback.** Pause, seek and move each independently. Compare to single-actor controls. Cross the silhouettes in both depth orders and inspect contours. Exercise overlapping local slot IDs and confirm no cross-table writes.
- [ ] **4C · Lifecycle.** Exercise shared horse geometry with independent poses, despawn, respawn, asset replacement and two cameras. Check for stale frames. Compare Vulkan and DX12 where available.

**4A results** — At `dc445e2` plus the [4A patch](ref/plan_00020_stage4a.patch) the adapter and extended provider shared one renderer and one Ultra camera. The installed yellow cowboy (1,923 points, 17 matrices) and bay horse (20,979 points, 29 active joints in a 32-matrix row) both use unit scale. The camera faces each lineup from 365 units away at 0.24 rad vertical FOV. Each angle restages the pair across the image at equal camera depth for scale review. Both walk in place. The vanilla `walking` clip holds the arms forward without a weapon. The horse uses the approved 3E tail without ear cues.

Vulkan on the RTX 5070 Ti composed both actors with zero billboard fallback in all 288 paired frames. At indices 0, 17 and 47 in each view the combined images matched the two isolated renders pixel for pixel. Across the 96 frames per view the horse repeated every 48 frames and cowboy every 32, exactly two and three cycles in 2.4 s. The supervisor recovered after pilot and full runs. Thirteen tests passed including the yellow model, none skipped. Strict Clippy and formatting passed. DX12 remains for 4C.

**Scale review** — Keep native scale provisionally. The saddle socket at about 49 units sits below the hat (peak centre height 55.52). Check seated reach and stirrup clearance in Stage 5. Local `side.webp`, `front.webp` and `angle.webp` are 960 × 504 at 40 FPS.

**Replay** — Apply through 3E then 4A. Use the Stage 3 environment and a fresh output directory. The yellow XML SHA-256 is `1F7B3448E800D82B82ACCD353027B52DB227F26C3B53F53EDD77B6AD7403B656`.

```powershell
$env:COWBOY_XML = Join-Path $env:RWR_DIR 'media/packages/vanilla/models/soldier_cowboy_yellow.xml'
$m = 'experiments/extended-rigs-20/Cargo.toml'
cargo build --offline --locked --manifest-path $m --example standing
if ($LASTEXITCODE) { throw 'Build failed' }
$d = 'target/extended-rigs/dc445e2/4a'
New-Item -ItemType Directory $d -ErrorAction Stop
python -B tools/gpu-benchmark/supervise.py --case horse-pair --backend vulkan --peak-mib 3072 --resize-mib 512 --reserve-mib 2048 --deadline 240 --output "$d/guard" -- target/debug/examples/standing.exe $d ultra pair
if ($LASTEXITCODE) { throw 'Review supervisor evidence' }
python -B experiments/extended-rigs-20/Pair.py $d
```

Sequence SHA-256 over concatenated lowercase hex hashes of ordered raw paired RGBA frames, 1600 × 840. Run `Pair.py $d --verify-only` to check without encoding.

```text
side   631903f04a8dc3dbaf6c1c18d8ec8add9c91046452c69adccbbcd2bb684c285d
front  d762cd5b9f1ec4e4c8ce2566b8965253a18a52ced9ac7e4b1d0bfb42a807ca35
angle  d318805bfdc67e06fdc4b45d809b8fe7d8958e3bfb4246806810b566d4e01cc9
```

### 4A.1 — Unarmed locomotion

At `9751281` with the [4A.1 patch](ref/plan_00020_stage4a1.patch), the yellow cowboy uses three existing clips from vanilla `soldier_animations.xml` (SHA-256 `781B5499250074A1C36BAEC32046AEE3DFE16E56EB4E15AB9E0B885AFB77D06C`). Both runs take 0.5625 s per stride at the nominal 1.6× speed. At 40 FPS two strides occupy exactly 45 frames. The 48-frame horse and 32-frame walks share an 18 s loop with the runs.

**Review** — Open `target/captures/extended-rigs/9751281/4a1/review.html` locally. Switch clips, camera or playback speed and drag to pause. The page repeats verified, disjoint image regions. Only the first 96 frames per view were rendered together. This comparison cannot test occlusion. The first run brings the hands together in front of the chest. Run 60 has a clearer alternating swing. The user chose `weaponless_walking` beside the horse. It relaxes the arms and preserves the original walking cadence.

**Verification** — All three 4A hashes matched before capture. On Vulkan all 864 paired frames used Ultra and retained the original horse pixels. All 27 spot checks matched their solo controls. All three supervisor runs reached both boundaries, exited 0 and recovered. Sampled peak growth was 697, 615 and 636 MiB respectively. Thirteen fixture tests passed with none skipped, including the yellow model. Formatting, strict Clippy and clean patch replay passed. Checked the default comparison in headless Edge. DX12 remains for 4C.

**Replay** — Use the 4A environment, example build and retained walking frames. Apply the incremental patch before rebuilding. Set a fresh output root for repeats.

```powershell
$root = 'target/captures/extended-rigs/9751281/4a1'
foreach ($variant in 'run','run60','walk-free') {
    $d = "$root/$variant"
    New-Item -ItemType Directory -Path $d -ErrorAction Stop
    python -B tools/gpu-benchmark/supervise.py --case "horse-$variant" --backend vulkan --peak-mib 3072 --resize-mib 512 --reserve-mib 2048 --deadline 240 --output "$d/guard" -- target/debug/examples/standing.exe $d ultra pair $variant
    if ($LASTEXITCODE) { throw 'Review supervisor evidence' }
    $opts = @('--verify-only')
    if ($variant -ne 'walk-free') { $opts += '--run' }
    python -B experiments/extended-rigs-20/Pair.py $d @opts
    if ($LASTEXITCODE) { throw 'Check paired renders' }
}
python -B experiments/extended-rigs-20/Locomotion.py target/extended-rigs/dc445e2/4a $root
```

Sequence SHA-256 as in 4A, in side, front and three-quarter order.

```text
run        06c6fae169ee853f61a80cb8153b977f398d8e387e3f8a94cd638ad73cb0c7a9
           ae95509d6a245b6582c524937dedaa6c301013479fab8638fed127b35208b09f
           fd532e7bcc0915517cf9250701cc5494f9d8c068d388369f394a34e416dbdaf3
run60      195f1ae091b7219e19fcbda187e004b37b546948d09213381589dfb6f4328e8a
           4d56dde582a34ec1693e9fe9525d24a2c6acd9dc2cdfc5d48d3e24c96d1a2f2c
           02cfb9f4af0973e781c677a020bb4dd1e79920bf67c06d86ffb682b3d7312bd6
walk-free  c4190771d4ba808cf8602bb8edb853eefac4808d22576b5cb38ac97c470af2a4
           5a430342fa82cfeea4802a101fa806f6429f18c7aa5c3176f0285bcac4982051
           c0c149cf430ab2e1aea542933b74fada3e35334a9f44a46e7d349a2b5920af39
```

## Stage 5 — Sockets and a seated rider

### What the cowboy XML tells us

Read-only inspection at `be9454d` found the following in vanilla `soldier_cowboy_pink.xml`. The indices below refer to particle order in the file. XML IDs and stick indices use separate numbering.

| Particle indices | Names | `bodyAreaHint` |
| --- | --- | --- |
| 0–7 | Head, neck, shoulders, elbows and hands | 2 |
| 8–14 | Midspine, hips, knees and feet | 1 |

[The parser](../../crates/rwr_data/src/xml.rs) retains an optional integer. Sticks 6 and 9 connect midspine to the shoulders across this split. The pattern suggests a useful mask for seated aiming. Whether RWR applies these hints in vehicles, and where it pivots, remain unverified.

- [ ] Compare hints across humanoids and inspect `sit 1`, `sit 2`, `passenger atv` and `passenger, boat` in vanilla `soldier_animations.xml`. Trace how metadata survives asset conversion. Test explicit mapping as the control. Missing, unknown or inconsistent hints must preserve ordinary playback and allow an explicit rider mask.
- [ ] Implement host-side named sockets. Compute `horse_world × animated_bone × socket_local × rider_offset` using the model-space bone **before** inverse binding. Align a rider pelvis anchor to the seat. Apply the parent transform once. Schedule from fresh poses before transform propagation and draw extraction. Test rapid turns for one-frame lag.
- [ ] Start with a fixed seated pose, then turn upper particles around the seated midspine in rider space before rebuilding stick transforms. Preserve hip and leg positions relative to the saddle. Check the two crossing sticks, arm reach and waist continuity. Compare against rotating the entire rider.
- [ ] Prove reuse with a head socket and an original wizard hat or helmet on a suitable bare-headed model. Avoid duplicating the cowboy’s existing hat. Reject attachment cycles and handle missing sockets, despawn and dismount without losing the rider.

**Checkpoint C** — Review saddle contact, independent torso turn, socket reuse and the simplest viable metadata path.

## Stage 6 — Gait synchronisation and lasso

- [ ] **A · Independent clocks.** Let the horse carry the seated rider. Exercise rider idle and lasso while the horse walks, stops and turns.
- [ ] **B · Shared gait phase.** Add trot and gallop with appropriate contacts and suspension. Drive rider posting or forward lean from normalised gait phase with a tunable offset. Keep lasso time independent. Check transitions, repeated loops, reverse sampling, mount and dismount.
- [ ] Reuse the original `invisible_lasso` clip under `experiments/animation-authoring/pink-cowboy/` as an upper-body reference. Rebase its motion around the seated torso. Keep the standing clip and cowboy model intact. Follow the [authoring workflow](../skills/hand-author-rwr-animations/SKILL.md) for any new RWR clip. Review the hand orbit from above and clearance from hat, ears and reins. No rope geometry.
- [ ] Reserve **C · Procedural secondary motion** for later. Compare damped lean, inertia and foot or hand constraints only if phase synchronisation leaves visible problems.

The original local clip XML has SHA-256 `0EEE3D4FD002EBAC50211A49694CD7048FBEBADCE7B612C67769A296D66F8F06`. The vanilla `soldier_cowboy_pink` model has SHA-256 `FA18D6F432ACAF5DD2C67B44461D52CB710C64E61C770C047479F69D628BE21D`. Recover the ignored clip before claiming an exact reuse.

## Stage 7 — Visibility, group effects and captures

- [ ] Keep required parent poses fresh even when only the rider or a hat is visible. Start with always-evaluated dependencies. The [current culling optimisation](../../crates/bevy_rwr_anim/src/animation/culling.rs) targets unparented roots. Test edge-of-view motion, pause, camera cuts, two cameras and detaching. Consider conservative group bounds before per-cloud culling.
- [ ] Prefer one selection glow around the combined silhouette and one near-camera fade factor for horse, rider and equipment. Compare independent effects against a stable group identity. Test a camera near the rider but far from the horse centre. Review distance policy and avoid a glow seam across the saddle.
- [ ] Preserve separate cloud owners, depth, internal contours and transparent surface winners. A shared fade factor can still accumulate opacity at overlaps. Compare that result with fading an already composed group once. Check an unrelated actor or pane between horse and rider before accepting any flattening.
- [ ] Freeze both poses, attachment transforms and effect state at one instant. Export a transparent group still and synchronised sequence from the experiment. Assess F12 and Photographrwr integration separately. Compare with the [capture workflow](../skills/photographrwr/SKILL.md) for the cowboy alone.

**Checkpoint D** — Review silhouette, fade behaviour and temporal stability. Decide what belongs in the renderer and what remains host policy.

## Stage 8 — Review shared CPU evaluation

- [ ] Compare both providers’ bind composition, sampling, bounds, socket lookup and pose validation. Extract only operations with demonstrated reuse. Keep particle interpolation and local transport separate from hierarchical joint rotation.
- [ ] Choose between small Rust helpers and a dedicated evaluation crate. Review naming, dependencies, tests and public surface before introducing another package.

## Stage 9 — Evaluate billboard support

- [ ] Decide whether the demonstration needs Low, Medium or High. Qualify 32-matrix vertex and compute variants separately, including pose stride, bindings, outlines, fades and whole-view fallback. Never bind an extended row to a 17-matrix shader.
- [ ] Use [current controls](archive/plan_00027_point_cloud_render_strategies.md#5f--verify-isolation-and-parity) for vanilla parity. Measure mixed-scene costs, paused uploads, page replacement and per-view scratch only where a change warrants it.

## Stage 10 — Showcase and adoption review

- [ ] Present the galloping cowboy loop, a clean side view, a three-quarter tracking shot and a skeleton comparison. Include a short slow-motion pass through hoof contact and the lasso passing the hat. Record verified limitations and reproduction commands.
- [ ] Review compatibility, maintenance cost and performance. Decide separately on viewer integration, reusable attachments and authoring workflows. Keep the demonstration independent of gameplay systems.

**Checkpoint E** — Choose what to retain. Archive only after review and approval.

## Future possibilities

- Investigate strict extended RWR-style XML and glTF as separate providers. Define explicit hierarchy and roll when importing particle data. For glTF, address joint order, inverse binds, coordinate conversion and weighted influences before claiming compatibility.
- Reuse sockets for weapons, backpacks, flags, vehicle seats, turret operators and passengers. Explore nested groups and independent selection.
- If [GPU pose evaluation](plan_00043_voxel_renderer_follow_ups.md#stage-4--evaluate-poses-on-the-gpu) proceeds, preserve typed table ownership and a CPU-accessible socket path. Defer more than 32 joints per cloud. A sixth joint bit would exceed the current 64-bit point payload.

## Review log

| Review | Evidence and decision |
| --- | --- |
| Direction · `be9454d` | User approved the standalone prototype, skeleton-first review, hierarchical rotations, mounting and group effects. Retain the [Plan 27](archive/plan_00027_point_cloud_render_strategies.md) renderer. Initial scope approved. |
| A · Contracts | Approved RWR axes, one unit per voxel, initial 50-unit withers height, standalone Bevy host, live gizmos and transparent mesh captures. |
| B · Motion and art | Approved the first Ultra horse and revised swing. Retain the [hind-leg review](#hind-leg-review) as the baseline. Compare hind-leg placement first, then pelvis, shoulder, fetlocks and secondary motion. |
| C · Mounting | Pending |
| D · Effects | Pending |
| E · Adoption | Pending |
