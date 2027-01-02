# animatrwr — Extended voxel rigs and mounted characters

**Status** — Direction approved · Stage 1 next · Prototype on Ultra

**The shot we want** — The pink cowboy gallops past the camera on an original voxel horse, swinging his invisible lasso. His hips follow the saddle, his shoulders turn and his hat stays on. Start with a moving skeleton so we can judge the gait before building the horse.

**Handover** — At `be9454d`, [Plan 27](archive/plan_00027_point_cloud_render_strategies.md#5g--document-and-review) has delivered the renderer split. Start with the compatibility checks below. The first visual review is a side-on skeleton walk, followed by the voxel silhouette. No prototype horse, mounted clip or attachment system has been implemented yet. Keep installed files read-only.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Compatibility and fixture boundaries](#stage-1--compatibility-and-fixture-boundaries) | Next · Checkpoint A |
| 2 | [Horse skeleton and transparent reference frames](#stage-2--horse-skeleton-and-transparent-reference-frames) | Pending |
| 3 | [Gait and first voxel horse](#stage-3--gait-and-first-voxel-horse) | Pending · Checkpoint B |
| 4 | [Horse and cowboy in one view](#stage-4--horse-and-cowboy-in-one-view) | Pending |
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

- [ ] Establish controls with the [standalone robot](../../crates/bevy_animated_pointclouds/examples/animated_cloud.rs) and vanilla `soldier_cowboy_pink`. Check the [5D hashes](archive/plan_00027_point_cloud_render_strategies.md#5d--prove-standalone-consumers) first. Record revision, features, adapter, camera and commands. Confirm one renderer plugin per app and explicit failure on unsupported routes.
- [ ] Define a parent-first hierarchy with named joints, local rest transforms, inverse binds, socket offsets and independently sampled clips. Reject cycles, missing parents, invalid transforms and duplicate names. Distinguish render joints from markers and sockets.
- [ ] Test active counts 17, 18, 31 and 32. Exercise joints 0, 16, 17 and 31 where valid, both coordinate extremes and invalid bindings. Reject 33 joints and index 32 explicitly. Preserve vanilla point bytes and the existing missing-stick and prefix tests.

**Checkpoint A** — Agree on axes, scale, test host and the skeleton drawing approach. No loader or public crate changes required to begin.

## Stage 2 — Horse skeleton and transparent reference frames

- [ ] Start with 29 deforming joints. Allow three for pelvis, spine and chest, two for neck, two for head and jaw, two ears, four segments per leg and four tail segments. Mark hoof contacts, withers and saddle separately. Revise proportions after viewing the silhouette.
- [ ] Draw a standing side view, front view and three-quarter view with colour-coded near and far legs, joint axes, hoof markers and ground line. Check leg bends, saddle orientation and deliberate roll. Preview several walk poses before making voxels.
- [ ] Share joint positions and segment pairs between interactive [gizmos](../../src/plugins/viewer/debug.rs) and a transparent offscreen export. [Photographrwr](../../src/plugins/photographrwr/sticks.rs) uses solid mesh geometry for stills. Test alpha and depth explicitly before relying on gizmos in captures. Keep renderer-independent drawing data and a palette beyond 17 bones.
- [ ] When suitable horse footage is available, record its source, frame rate and contact frames. Match side, framing, ground, scale and phase. Overlay transparent skeleton PNGs on reference frames and show a side-by-side loop. Use one alignment per shot so per-frame fitting cannot hide sliding. If footage is unavailable, review the grid and foot trails alone.

## Stage 3 — Gait and first voxel horse

- [ ] Evaluate local quaternion rotations and translations down the hierarchy. Compose parent and local transforms, then multiply by inverse binds for skinning. Verify bind identity, lengths, last-joint motion and a deliberate twist with an off-axis marker. Avoid inferring horse roll from endpoints.
- [ ] Start with idle breathing and a walk. Mark hoof plant and release events, measure world-space slip during stance and match forward travel to stride. Check weight transfer, head and pelvis motion, loop velocity and seeking. Compare normal speed, slow motion and a contact sheet.
- [ ] After reviewing the skeleton loop, build an original RWR-inspired voxel horse with a readable mane, muzzle, hooves, tail and saddle. Use rigid single-joint bindings. Compare clean, skeleton-only and overlaid frames for gaps and intersections, especially knees and hocks.

**Checkpoint B** — Review the walk and proportions before refining the artwork. Confirm the saddle stays usable throughout a full stride.

## Stage 4 — Horse and cowboy in one view

- [ ] Put an unmounted vanilla cowboy beside the horse. Use the adapter plugin and register the extended layout once. Verify the requested Ultra camera actually composes both draws. [Registration alone](../../crates/bevy_animated_pointclouds/src/registry.rs) cannot guarantee delivery.
- [ ] Pause, seek and move each independently. Compare to single-actor controls. Exercise overlapping local slot IDs, shared horse geometry with independent poses, despawn, respawn, asset replacement and two cameras. Confirm no cross-table writes or stale frames. Compare Vulkan and DX12 where available.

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

The original local clip XML has SHA-256 `0EEE3D4FD002EBAC50211A49694CD7048FBEBADCE7B612C67769A296D66F8F06`. The vanilla cowboy model has SHA-256 `FA18D6F432ACAF5DD2C67B44461D52CB710C64E61C770C047479F69D628BE21D`. Recover the ignored clip before claiming an exact reuse.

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
| Direction · `be9454d` | User approved the standalone prototype, skeleton-first review, hierarchical rotations, mounting and group effects. Retain the [Plan 27](archive/plan_00027_point_cloud_render_strategies.md) renderer. Stages remain unstarted. |
| A · Contracts | Pending |
| B · Motion and art | Pending |
| C · Mounting | Pending |
| D · Effects | Pending |
| E · Adoption | Pending |
