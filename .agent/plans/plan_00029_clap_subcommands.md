# animatrwr — Organise the CLI around Clap subcommands

**Status** — Interface agreed · Stage 1 next · Target `animatrwr 0.5.0` · Planning baseline `284a413`

Make each task discoverable through its own help page. Replace the [flat mode flags](../../src/cli.rs) with typed commands. Keep bare `animatrwr` and `cargo dev` opening the interactive viewer. Verify the migration before adding startup poses and camera presets.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [CLI contract and migration inventory](#stage-1--cli-contract-and-migration-inventory) | Next · A |
| 2 | [Shared arguments and module structure](#stage-2--shared-arguments-and-module-structure) | Pending |
| 3 | [Viewer and benchmark](#stage-3--viewer-and-benchmark) | Pending |
| 4 | [Package commands](#stage-4--package-commands) | Pending |
| 5 | [Photographrwr commands](#stage-5--photographrwr-commands) | Pending · B |
| 6 | [Viewer startup pose](#stage-6--viewer-startup-pose) | Pending |
| 7 | [Camera presets and resolution](#stage-7--camera-presets-and-resolution) | Pending · C |
| 8 | [Documentation and migration guide](#stage-8--documentation-and-migration-guide) | Pending |
| 9 | [Final verification and release](#stage-9--final-verification-and-release) | Pending · D |

Pause at each lettered checkpoint. Record the revision, commands, findings and decisions in the review log. Keep workspace library APIs unchanged.

## Agreed interface

**Option B · Group by feature and task.** Nest commands where the required inputs or output type change. Keep presets and overlays as options. The following sketches describe the intended help hierarchy.

```text
animatrwr [OPTIONS] [COMMAND]
  view [MODEL]                  Open the interactive viewer (default)
  benchmark                     Run LAB BENCH measurements (aliases: bench, lab)
  packages                      Discover and validate installed packages
    list                        List packages and local animation availability
    check <KEY>                 Validate one package and animation pairing
    check-all                   Check all local pairings
  render                        Export transparent PNGs with Photographrwr
    shot <MODEL>                Capture a single pose
    sequence <MODEL>            Save numbered frames
    catalogue                   Capture every compatible model
```

Keep root help short. Give each command relevant examples, defaults and option groups. Bare `render` and `packages` should explain their available tasks. Reserve `-v` for possible verbosity controls.

### Migration from 0.4.3

Arguments below follow the executable name. Remove legacy mode flags in 0.5.0. Keep viewer shorthand for options such as `cargo dev -- --window-size 800x600 --language en-XA`. Require explicit `view` for a positional model so a misspelled command cannot launch the viewer.

| Today | 0.5.0 |
| --- | --- |
| No arguments | No arguments or `view` |
| `--window-size 1280x720 --language en-GB` | Same, or prefix with `view` |
| `--list-packages` | `packages list` |
| `--check-package --package game/vanilla.winter --animations-from game/vanilla` | `packages check game/vanilla.winter --animations-from game/vanilla` |
| `--check-all-packages` | `packages check-all` |
| `--benchmark --standard --partial-grid` | `benchmark --preset standard --grid partial` |
| `--benchmark --sticks` | `lab --skeleton overlay` |
| `--render --model soldier_agent_female --animation running --time 0.35 --output agent.png` | `render shot soldier_agent_female -a running -t 0.35 -o agent.png` |
| `--render --model costume_panda --animation running --sequence --fps 30 --output frames` | `render sequence costume_panda -a running --fps 30 -o frames` |
| `--render --all-models --output catalogue` | `render catalogue -o catalogue` |
| `--render --model costume_panda --sticks-only --joint-markers --width 800 --height 600 --output rig.png` | `render shot costume_panda --skeleton only --joint-markers -s 800x600 -o rig.png` |

### Option ownership

| Scope | Arguments and defaults |
| --- | --- |
| Global discovery | `--rwr-dir`, repeatable `--workshop-dir` and `--asset-root`. Accept before and after nested commands. |
| Viewer, benchmark and render | `-p/--package`, `--animations-from`, `--rotation` and `--transport-range`. Preserve explicit pairing rules, vanilla selection and local transport at 150–175°. |
| Viewer | Optional model, `-a/--animation`, `-t/--time`, `--paused`, `--window-size`, `--show-rot-cycle` and `--language`. Default to fullscreen. |
| Benchmark | `--preset quick\|standard`, `--grid full\|partial`, `--skeleton off\|overlay` and `--language`. Default to Quick, full grid and no skeleton. |
| Package checks | Only `packages check` takes a positional package key and optional `--animations-from`. Keep batch selection explicit. |
| All render tasks | Required `-o/--output`, optional `--overwrite`, `-a/--animation` (default `still`), `-s/--size` (default `1024x1024`), camera options, `--skeleton off\|overlay\|only` (default off) and `--joint-markers` with a visible skeleton. |
| Render differences | Shot and catalogue accept `-t/--time` in playback seconds, default 0. Only sequence accepts `--fps`, defaulting to authored keys. Shot takes a PNG filename. Sequence and catalogue take directories. |

## Stage 1 — CLI contract and migration inventory

- [x] Agree the command tree, aliases, short flags, viewer shorthand, clean migration, separate enhancement stages and 0.5.0 milestone.
- [ ] Capture current help, defaults, diagnostics, exit codes and representative package and benchmark output. Inventory [binary fixtures](../../src/main.rs), [package tests](../../tests/package_commands.rs), scripts, docs, skills and user-facing advice embedded in Rust.
- [ ] Sketch root, `view`, `benchmark`, `packages check` and `render sequence` help. Compare missing output, unknown commands, misplaced viewer arguments, `sequence --time` and missing package keys. Include a migration hint for retired mode flags where practical.

**Checkpoint A** — Review the help sketches, compatibility cases and migration inventory before replacing the parser.

## Stage 2 — Shared arguments and module structure

- [ ] Keep [`src/cli.rs`](../../src/cli.rs) as the root parser. Split `common.rs`, `view.rs`, `benchmark.rs`, `packages.rs`, `render.rs` and `tests.rs` under `src/cli/`. Keep execution in [main](../../src/main.rs) and [package reporting](../../src/packages.rs).
- [ ] Use Clap’s [derive API](https://docs.rs/clap/latest/clap/_derive/index.html) for nested `Subcommand` enums, shared `Args` and command-specific `ValueEnum` types. Reserve [global options](https://docs.rs/clap/latest/clap/struct.Arg.html#method.global) for discovery. Keep Clap types in the binary.
- [ ] Reuse existing parsers for names, dimensions, roots, rotation and camera values. Preserve OS-native paths, negative angles and signed targets. Use [typed errors](../../docs/architecture.md#error-handling) where validation needs context. Test the command tree with Clap’s debug assertions.
- [ ] Build and test the new command groups alongside the current entry point until Stage 5 can switch dispatch in one buildable change. Avoid shipping two public syntaxes.

## Stage 3 — Viewer and benchmark

- [ ] Normalise no command and explicit `view` to the same viewer request. Preserve bare viewer options, embedded fallback and strict explicit package handling. Reject options that belong to a different command.
- [ ] Expose `bench` and `lab` as visible aliases for `benchmark`. Map the enums to the existing benchmark preset, grid view and green skeleton overlay. Preserve the fixed window, timing and CSV schema. Test all three spellings, including rejection of `--skeleton only`.

## Stage 4 — Package commands

- [ ] Replace inventory booleans with `list`, `check <KEY>` and `check-all`. Keep package commands independent of window, GPU and asset server setup.
- [ ] Compare tab-separated inventory, compatibility summaries, rejection details and exit codes with Stage 1. Exercise repeated roots, explicit animation libraries and missing or ambiguous keys.

## Stage 5 — Photographrwr commands

- [ ] Convert each task into the existing [`PhotoRequest` and `Sampling`](../../src/plugins/photographrwr/runtime.rs). Require a `PathBuf` for output so conversion can drop the current `expect`. Validate file versus directory, overwrite protection, numeric ranges and skeleton options before rendering.
- [ ] Preserve windowless capture, automatic framing, authored keys, fixed-rate sampling and catalogue behaviour. Verify matching requests with existing camera values before introducing presets. Keep dimensions testable during the transition to `--size`.
- [ ] Switch the entry point to one match on the validated command. Remove the flat mode parser. Migrate executable tests and diagnostics, including [sampling advice](../../src/plugins/photographrwr/sampling.rs). Reject retired flags before discovery.

**Checkpoint B** — Compare equivalent requests, output and failure behaviour with the baseline before implementing new startup and camera features.

## Stage 6 — Viewer startup pose

```powershell
animatrwr view costume_panda -a running --paused --time 0.35
animatrwr view -a running
animatrwr view --paused
animatrwr view costume_panda -t 0.35
```

- [ ] Allow each override independently. Preserve [preferred model and clip selection](../../src/plugins/viewer/catalog.rs) for omitted values. Reuse [catalogue lookup](../../crates/rwr_catalog/src/lib.rs) for model stems, exact relative XML paths, clip names and numeric aliases. Report missing, ambiguous or incompatible explicit selections without silently choosing a different character.
- [ ] Resolve once when the intended catalogue is ready. Retain the requested settings while the embedded demo is temporary. Test automatic fallback when no installation is available. Keep subsequent picker selections, package changes and grid transitions independent of the startup request.
- [ ] Use [initial playback state](../../crates/bevy_voxel_anim/src/spawn.rs) and match [Photographrwr timing](../../src/plugins/photographrwr/sampling.rs). Apply clip speed once, wrap loops and clamp one-shots. Check the first visible pose, pause, resume and end states. Compare a paused viewer pose against `render shot` at the same time.

## Stage 7 — Camera presets and resolution

- [ ] Replace render `--width` and `--height` with `-s/--size WIDTHxHEIGHT`. Share dimension parsing with viewer `--window-size`. Keep window and output dimensions independent.
- [ ] Add `--camera` to all render tasks. Start with the preset, then override explicitly supplied axes regardless of argument order. Distinguish an omitted angle from an explicit zero. Keep roll at zero unless supplied and preserve all current fitting, target, distance, FOV, zoom and padding controls.

| Preset | Yaw | Pitch | View from |
| --- | ---: | ---: | --- |
| `front` (default) | 0° | 0° | +Z |
| `back` | 180° | 0° | −Z |
| `left` | 90° | 0° | +X, character’s left in vanilla bind pose |
| `right` | −90° | 0° | −X, character’s right in vanilla bind pose |
| `top` | 0° | 90° | +Y |
| `oblique` | 45° | 35.264° | Elevated three-quarter perspective |

- [ ] Check [orientation](../../src/plugins/photographrwr/camera.rs) against explicit angles, including top at 90°, `--camera oblique --pitch 0` and portrait and landscape images. Confirm fixed sequence framing and per-model catalogue fitting. Reserve true isometric views for future orthographic projection.

**Checkpoint C** — Review startup and camera examples together. Use `cargo dev -- view costume_panda -a running --paused -t 0.35` and matched headless samples. Leave interactive checks to the user.

## Stage 8 — Documentation and migration guide

- [ ] Publish the old-to-new table in the [README](../../README.md). Update the [viewer guide](../../docs/viewer-development.md), [benchmark](../skills/benchmark-lab-bench/SKILL.md), [Photographrwr](../skills/photographrwr/SKILL.md), [hand-authoring](../skills/hand-author-rwr-animations/SKILL.md) and [worked example](../skills/hand-author-rwr-animations/references/wave-v02.md). Review scripts and active plans. Preserve historical commands alongside recorded revisions.
- [ ] Move PowerShell package argument arrays after the relevant command. Adapt `--package` to a positional key for `packages check`. Check examples with quoted paths, repeated roots, negative targets and Cargo’s `--` separator.

## Stage 9 — Final verification and release

- [ ] Run the [workspace checks](../../README.md#rust-and-clippy-checks), parser tests and binary fixtures. Verify help and successful commands exit 0, runtime failures exit 1 and usage errors exit 2. Compare package reports, benchmark CSV, render paths and diagnostics against Stage 1. Use the relevant skills for benchmark and render checks.
- [ ] Confirm bare `cargo dev`, viewer shorthand and explicit startup with the user. Check all three render tasks, both benchmark aliases and every package operation.
- [ ] Immediately before the release commit, bump only [`animatrwr`](../../Cargo.toml) from 0.4.3 to 0.5.0 and refresh [Cargo.lock](../../Cargo.lock). Verify the locked build and `animatrwr --version`.

**Checkpoint D** — Review final help, migration guidance, evidence and any limitations before release.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| Interface | `284a413` · User review | Option B and the 0.5.0 migration approved. Separate the command migration from startup and camera enhancements. |
| A · Help and inventory | | |
| B · Migration parity | | |
| C · Startup and camera | | |
| D · Release | | |
