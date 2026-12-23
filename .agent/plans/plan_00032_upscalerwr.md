# upscalerwr — Train a texture upscaler for Running With Rifles

**Status** — Proposed · Stage 1 next · Planning baseline `99c2628`

Can a small model trained in Rust make vanilla textures clearer at twice their original resolution while keeping RWR’s painted style, markings and material behaviour? Start with a reviewed set of colour textures. Build the training and inference pipeline in [Burn](https://docs.rs/burn/latest/burn/) and use [`image`](https://docs.rs/image/latest/image/) for PNGs and pixel buffers.

**First experiment** — Train on deliberately reduced copies of existing artwork. See whether the model can recover the originals on unseen asset families, then inspect what it does to genuinely low-resolution textures. Prioritise our own model. A compatible pretrained model is an optional comparison and fine-tuning experiment.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Resource inventory and exclusions](#stage-1--resource-inventory-and-exclusions) | Next · A |
| 2 | [Standalone tool and export manifest](#stage-2--standalone-tool-and-export-manifest) | Pending |
| 3 | [Synthetic training pairs](#stage-3--synthetic-training-pairs) | Pending · B |
| 4 | [First native Burn model](#stage-4--first-native-burn-model) | Pending |
| 5 | [Training and visual comparisons](#stage-5--training-and-visual-comparisons) | Pending · C |
| 6 | [Texture-specific processing](#stage-6--texture-specific-processing) | Pending |
| 7 | [Pretrained comparison and fine-tuning](#stage-7--pretrained-comparison-and-fine-tuning) | Optional |
| 8 | [Package export and in-game review](#stage-8--package-export-and-in-game-review) | Pending · D |
| 9 | [Verification and documentation](#stage-9--verification-and-documentation) | Pending |

Pause at each lettered checkpoint. Record the revision, commands, dataset and model identifiers, evidence and decisions below. Revisit later stages as the experiments narrow the scope.

## What the installed package tells us

A read-only inventory on 18 December 2026 found **2,142 PNGs** under `media/packages/vanilla/`. These are observations from one installation. Use synthetic fixtures for portable tests.

| Directory | PNGs | Initial exclusions | Remaining for classification |
| --- | ---: | --- | ---: |
| `textures/` | 1,520 | 714 names beginning with `hud_` | 806 |
| `maps/` | 592 | 19 named `map.png` and 119 beginning with `terrain` | 454 |
| `fonts/` | 30 | Outside the proposed scope | 0 |
| **Total** | **2,142** | | **1,260** |

Only explicitly selected, reviewed textures are eligible. For example, `mapview_frame.png` passes the filename filters but may be drawn at its pixel dimensions. Leave it out until its use is understood. Of the 1,520 texture PNGs, 1,469 have 8-bit RGBA headers. A header tells us neither how many pixels are transparent nor what the shader does with alpha.

### One resource name can have several originals

The user reports that a map can override a default texture by name. Preserve the same paths in the output so the game can keep making that choice. A byte-level SHA-256 comparison found 31 names shared between direct `textures/` defaults and map files after the three filename exclusions. Of 177 corresponding map files, 21 matched their default exactly and 156 differed in bytes.

| Example | Observed files | Expected treatment if approved for the same processing |
| --- | --- | --- |
| `pavement.png` | The default and seven maps match. Maps 5 and 14 share a second version. | Two model runs, ten output paths. Verify the two versions remain distinct. |
| `dirt.png` | The default differs from all 17 map files. Nine maps share one version, two share another and six have individual versions. | Nine model runs, 18 output paths. Never distribute the default over every map. |

These counts use file bytes. Different PNG encodings can hold the same pixels. Start with exact-byte reuse. Consider decoded-pixel reuse later only if dimensions, channel interpretation, colour metadata and processing settings also match.

## Stage 1 — Resource inventory and exclusions

- [ ] Trace representative dependencies from materials, shaders and map definitions to PNG paths. Confirm map precedence, case handling, nested directories and what happens when a map has no override. Keep ambiguous resolutions visible in the report.
- [ ] Apply case-insensitive exclusions to each **source path before grouping**. Exclude the exact basename `map.png` anywhere, all basenames beginning with `hud_` anywhere and all basenames beginning with `terrain` at any depth below `maps/`. These resources can control display dimensions, ground splats or height. Never include them in training, inference or export.
- [ ] Restrict the initial scope to `textures/` and `maps/`. Record path, dimensions, PNG type, alpha usage, digest, likely material role and evidence for inclusion or exclusion. Flag unknown roles, native-size graphics, packed channels, atlases and unsupported formats for review.
- [ ] Propose an initial set of opaque vehicle and building colour textures. Check UV islands and shader usage first. Include a small override family for export tests, even if its material needs separate research.

**Checkpoint A** — Review the selection and collision report together. Agree which assets can train the first model, which can receive a 2× export and which stay untouched. A name match alone grants no permission to process a file.

## Stage 2 — Standalone tool and export manifest

- [ ] Add `tools/upscalerwr/` alongside [hollowrwr](../../tools/hollowrwr/). Use Clap subcommands, workspace lints and [typed errors](../../docs/architecture.md#error-handling). Keep the tool independent of Bevy. Start with PNG support in `image` and feature-gate Burn inference and training. Verify ordinary `cargo dev` builds do not pull in Burn.
- [ ] Implement `inspect` and a dry-run manifest first. Keep resource names, original package-relative paths and unique processing jobs separate. Selecting a resource should show its default and every map variant. Report excluded or unresolved siblings before export. Never create an override for a map that inherited the default.
- [ ] Key reuse by source digest, processing recipe, model/checkpoint identity, scale, strength and any boundary or region settings. Write one result to every approved path for that job. Two different resource names with identical bytes can still serve different purposes.
- [ ] Test with small synthetic packages covering identical copies, different overrides, map-only names, missing defaults, mixed case, exclusions sharing an allowed digest and output path collisions. Refuse paths escaping the source or destination and any output inside installed assets.

```mermaid
flowchart TD
    Scan[Inventory vanilla PNG paths] --> Filter{Excluded or unapproved?}
    Filter -->|Yes| Skip[Report reason and leave untouched]
    Filter -->|No| Family[Collect approved paths by resource name]
    Family --> Jobs[Group by content and processing settings]
    Jobs --> Model[Run Burn once per unique job]
    Model --> Verify[Validate dimensions and channels]
    Verify --> Publish[Publish a copy at each original relative path]
```

## Stage 3 — Synthetic training pairs

- [ ] Split whole asset families into training, validation and final test sets **before cropping**. Keep exact duplicates, map variants, related UV layouts and intact/damaged pairs together. Record the seed and source hashes. Count independent families as well as patches.
- [ ] Start with 128 × 128 reference patches from reviewed artwork and derive aligned 64 × 64 inputs. Compare simple downsampling with mild blur followed by downsampling. Inspect edges, shading and lettering before increasing degradation complexity. Avoid artificial JPEG damage unless evidence supports it.
- [ ] Define one colour-space and normalisation contract for training and inference. Respect [the resize function’s assumptions](https://docs.rs/image/0.25.10/image/imageops/fn.resize.html) about linear light and premultiplied alpha for colour imagery. Keep data channels separate. Conventional filters serve only to construct pairs, supply a reference or support the network internally.
- [ ] Generate a contact sheet of inputs and targets. Keep local data and model records under `experiments/upscalerwr/` and rebuildable comparisons under `target/upscalerwr/`. Keep game artwork out of Git.

**Checkpoint B** — Do the reduced samples resemble genuine small textures? Review the family split and paired crops. If too few independent examples survive, narrow the task or source more suitable training material.

## Stage 4 — First native Burn model

Start with a small convolutional network at 2×. The design combines [sub-pixel upscaling](https://arxiv.org/abs/1609.05158) with [residual learning](https://arxiv.org/abs/1707.02921). These are starting points for our own architecture.

| Approach | What it learns | Trade-off |
| --- | --- | --- |
| Direct sub-pixel CNN | Predict all four RGB pixels for each input pixel | Compact first experiment. Must also reproduce existing colour and shading. |
| **Residual CNN with pixel shuffle** | Predict a correction to a fixed 2× colour reconstruction | Lets us control added detail. The network must learn to correct any flaws in the reconstruction. |
| Deeper residual network | Learn from a larger neighbourhood | May resolve broader patterns. Costs more memory and may overfit a small dataset. |
| Adversarial or generative enhancement | Produce plausible new surface detail | Can invent lettering, seams and wear. Defer unless the artistic goal changes. |

```mermaid
flowchart LR
    Input[Low-resolution RGB] --> Conv[3×3 convolution]
    Conv --> Blocks[Four residual blocks]
    Blocks --> Detail[12 output channels]
    Detail --> Shuffle[Rearrange to 2× RGB]
    Shuffle --> Strength[Scale predicted detail]
    Input --> Base[Fixed 2× reconstruction]
    Strength --> Add[Add and clamp for export]
    Base --> Add
    Add --> Output[High-resolution colour]
```

- [ ] Try 32 feature channels and four blocks as a starting budget. Keep most computation at input resolution. For 2× RGB, rearrange 12 channels into four RGB samples per input pixel. Verify the channel order with an asymmetric test pattern.
- [ ] Train the residual model at full strength using mean absolute error on the reconstructed image. Expose a bounded strength control at inference. At zero the correction vanishes. At one the entire prediction contributes. Keep alpha outside the first model.
- [ ] Prove the training loop can overfit a tiny batch. Check gradients, output dimensions, finite predictions and save/reload agreement before a long run. Begin with Burn’s WGPU backend and a small CPU correctness test. Explore CUDA only if useful.

### Future kernel research

Read Victor Podlozhnyuk’s [Image Convolution with CUDA](https://developer.download.nvidia.com/assets/cuda/files/convolutionSeparable.pdf) (NVIDIA, 2007) alongside [Plan 33’s tiled filtering experiment](archive/plan_00033_screen_space_outlines.md#stage-4--compare-tiling-and-separable-dilation). Revisit cooperative tile loading, halo reuse and intermediate writes if profiling identifies a bottleneck in Burn inference, texture preprocessing or another image model.

Start with a known separable blur for synthetic training pairs. Compare tiled and whole-image results at texture boundaries with the correct wrap or padding rules. For learned models, size the halo for the full receptive field and check tile seams. A learned 3 × 3 kernel may require its full two-dimensional weights. Treat a factorised model as a separate quality and training experiment.

## Stage 5 — Training and visual comparisons

- [ ] Train on the agreed split. Record model configuration, learning rate, optimiser, seed, device, duration, peak memory and best validation checkpoint. Keep the final test set out of model selection.
- [ ] Compare held-out reconstructions with their known targets and a fixed resize reference. Report error and PSNR in a declared colour space, plus per-family results. Inspect matched crops for ringing, colour drift, checkerboards and invented detail. Compare direct prediction or an edge loss only if the first results justify it.
- [ ] Try the trained model on genuine low-resolution inputs at several strengths. Compare equal-size previews and game-scale views. Without a high-resolution original, label new detail as a prediction. Measure 2× inference time and memory on representative dimensions.

**Checkpoint C** — Choose the model and strength by visual fidelity and held-out evidence. Retain the native model as a candidate only if the added detail helps at useful viewing distances. Decide whether a pretrained comparison is worthwhile.

## Stage 6 — Texture-specific processing

| Role | Experiment | Reject if |
| --- | --- | --- |
| Repeating colour texture | Wrap context around opposite edges. Review a 3 × 3 tiled preview. | Seams appear or repeat spacing changes. |
| Cutout or translucent colour | Predict colour separately. Preserve alpha coverage and check compositing over light and dark backgrounds. | Halos, missing foliage or altered silhouettes appear. |
| Atlas or UV islands | Process known regions with appropriate padding. Keep their normalised coordinates and gutters. | Adjacent artwork bleeds into a region. |
| Packed data, masks or normal maps | Keep excluded until the channel contract and a dedicated method are verified. | Filtering mixes unrelated channels or changes material behaviour. |

- [ ] Use the installed `materials/weave.material` wrap setting, `building.cg` cutout channel weights and `terrain.cg` alpha blending as examples to trace. Map-local `terrain*` files stay excluded regardless of role.
- [ ] For large images, process overlapping patches with enough surrounding context for the network and reconstruction filter. Crop to the valid interior. Compare against whole-image inference at tile edges, corners and odd dimensions.

## Stage 7 — Pretrained comparison and fine-tuning

- [ ] Look for a texture-aware 2× model with documented preprocessing, weights and terms permitting the intended experiment. Skip this stage if no suitable model exists. Keep [`burn-onnx`](https://burn.dev/books/burn/onnx-import.html) optional.
- [ ] Check operators, tensor shapes, scale, channel order and numerical agreement with a reference inference result. An ONNX export can be optimised for inference. Verify that the imported weights are trainable and the required operations support gradients.
- [ ] If compatible, initialise from imported weights, train the output layers first, then consider unfreezing more layers at a lower learning rate. Start fresh optimiser state unless a matching training checkpoint exists. Compare unchanged, fine-tuned and native models on the same held-out families.

## Stage 8 — Package export and in-game review

- [ ] Revalidate the manifest against current source hashes and resolve all output collisions before running inference. Write to a fresh separate tree, preserve original paths and case, refuse overwrites and publish completed PNGs safely. Report failures and incomplete families explicitly.
- [ ] Reconcile source paths, skipped paths, unique jobs and actual outputs. Verify that duplicate overrides receive identical results, distinct variants retain their own artwork and excluded files are absent. Leave the installation and Workshop untouched.
- [ ] Check representative assets in a separate test package. Compare a map that inherits the default with maps that override it. Inspect close up and at normal gameplay zoom, including mip transitions, seams, markings and alpha edges. Measure package size and loading impact. Doubling both axes quadruples the texel count.

**Checkpoint D** — Review in-game evidence and the export report together. Decide which texture families are ready, which require more work and whether 4× merits a separate experiment.

## Stage 9 — Verification and documentation

- [ ] Test the CLI, exclusion rules, manifest reproducibility, source preservation, output safety, model compatibility and tiled inference with portable fixtures. Exercise training and inference feature combinations. Run the [workspace checks](../../README.md#rust-and-clippy-checks).
- [ ] Document supported roles, model provenance, limitations, hardware requirements and reproducible commands. Review permissions before distributing any game-derived data, model weights or texture packs.

### Proposed CLI

Illustrative commands for a future build. The manifest records approved paths and processing settings. Model files need matching architecture and preprocessing metadata.

```powershell
upscalerwr inspect ./vanilla --manifest ./inventory.json
upscalerwr prepare ./approved.json --scale 2 --output ./dataset
upscalerwr train ./dataset --output ./models/rwr-2x
upscalerwr compare ./approved.json --model ./models/rwr-2x --output ./review
upscalerwr upscale ./approved.json --model ./models/rwr-2x --strength 0.75 --dry-run
upscalerwr upscale ./approved.json --model ./models/rwr-2x --strength 0.75 --output ./upscaled/vanilla
```

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Texture selection | | |
| B · Training pairs | | |
| C · Native model | | |
| D · In-game review | | |
