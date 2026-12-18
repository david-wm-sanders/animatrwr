# animatrwr — Organise the CLI around Clap subcommands

**Status** — Complete · Checkpoint D approved · Archived · `animatrwr 0.5.0` · CLI baseline `9e6c04f`

Make each task discoverable through its own help page. Replace the [flat mode flags](../../../src/cli.rs) with typed commands. Keep bare `animatrwr` and `cargo dev` opening the interactive viewer. Verify the migration before adding startup poses and camera presets.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [CLI contract and migration inventory](#stage-1--cli-contract-and-migration-inventory) | Complete · A approved |
| 2 | [Shared arguments and module structure](#stage-2--shared-arguments-and-module-structure) | Complete |
| 3 | [Viewer and benchmark](#stage-3--viewer-and-benchmark) | Complete |
| 4 | [Package commands](#stage-4--package-commands) | Complete |
| 5 | [Photographrwr commands](#stage-5--photographrwr-commands) | Complete · B approved |
| 6 | [Viewer startup pose](#stage-6--viewer-startup-pose) | Complete · C approved |
| 7 | [Camera presets and resolution](#stage-7--camera-presets-and-resolution) | Complete · C approved |
| 8 | [Documentation and migration guide](#stage-8--documentation-and-migration-guide) | Complete |
| 9 | [Final verification and release](#stage-9--final-verification-and-release) | Complete · D approved |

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
- [x] Capture current help, defaults, diagnostics, exit codes and representative package and benchmark output. Inventory [binary fixtures](../../../src/main.rs), [package tests](../../../tests/package_commands.rs), scripts, docs, skills and user-facing advice embedded in Rust.
- [x] Sketch root, `view`, `benchmark`, `packages check` and `render sequence` help. Compare missing output, unknown commands, misplaced viewer arguments, `sequence --time` and missing package keys. Include a migration hint for retired mode flags where practical.

### Stage 1 results · `9e6c04f`

Review the [five help sketches](../ref/plan_00029_cli_contract.md#proposed-help-for-050) and [argument boundaries](../ref/plan_00029_cli_contract.md#dispatch-boundaries-to-test). Only the 0.4.3 column below has run. The replacement parser starts after review.

| 0.4.3 invocation | Observed behaviour · exit 2 unless noted | Proposed 0.5.0 behaviour · exit 2 |
| --- | --- | --- |
| `--render --model costume_panda --sequence` | Missing `--output <PATH>`. Usage still offers `--all-models`. | `render sequence costume_panda` requests `--output <DIR>` with sequence usage only. |
| `rendr` | Unexpected argument | Suggest the `render` command. Never interpret a bare typo as a model. |
| `--window-size 800x600 --benchmark` and reverse order | Conflicting flags in both orders | Reject the viewer option before or after `benchmark`. Point to `view --window-size`. |
| `--render --model costume_panda --sequence --time 0 --output frames` | Explicit time conflicts even at zero | Reject `--time` on `render sequence`. Suggest `render shot` for a single pose. |
| `--check-package` | Missing `--package <KEY>` | `packages check` requires positional `<KEY>`. Suggest `packages list`. |
| `--benchmark` | Valid today, exits **0** | Reject the retired switch with a hint such as `Use animatrwr benchmark`. Apply the migration table to other retired modes. |

### Migration inventory

| Area | Work to carry forward |
| --- | --- |
| [Parser](../../../src/cli.rs) and [dispatch](../../../src/main.rs) | Move examples, argument groups and six parser tests. Preserve window and fallback tests. Update the padding test and all five ignored GPU tests via the shared capture, skeleton and catalogue fixtures. |
| [Package reports](../../../src/packages.rs) and [seven process tests](../../../tests/package_commands.rs) | Keep discovery ahead of Bevy. The harness prepends `--rwr-dir` and sets an invalid GPU backend. Rewrite invalid combinations as meaningful subcommand conflicts so retired flags alone cannot make them pass. Preserve rejection causes and stream separation. |
| Embedded guidance | Change [sampling advice](../../../src/plugins/photographrwr/sampling.rs) to `render sequence` without `--fps`. Replace [the catalogue comment](../../../src/plugins/photographrwr/mod.rs) mentioning `--all-models`. Camera, overwrite, benchmark and discovery hints retain their flags. Keep [catalogue errors](../../../crates/rwr_catalog/src/error.rs) independent of Clap. |
| User commands | Update [README](../../../README.md) package, rotation, timing, export, skeleton and camera sections. Check shorthand in the [viewer guide](../../../docs/viewer-development.md). [Cargo aliases](../../../.cargo/config.toml) and [Convert-Sequence.ps1](../../../scripts/Convert-Sequence.ps1) need no syntax change. The converter consumes frames directly. |
| Skills | Update [LAB BENCH](../../skills/benchmark-lab-bench/SKILL.md), [Photographrwr](../../skills/photographrwr/SKILL.md), [hand authoring](../../skills/hand-author-rwr-animations/SKILL.md) and [Wave v02](../../skills/hand-author-rwr-animations/references/wave-v02.md). Split shared PowerShell arrays into roots, positional check key and render selection. |
| Active plans | Reconcile the future `--headless` proposal in [14](../plan_00014_headless_benchmarking.md) and forward-looking capture recipes in [15](../plan_00015_experimental_animation_authoring.md), [20](../plan_00020_extended_voxel_rigs.md) and [24](../plan_00024_forearm_transport_symmetry.md). Keep historical commands in [18](../plan_00018_voxel_rendering.md), the backlog and archives. Other tools own their flags. |

### Reproduce the baseline

From the workspace root on Windows, with the default release features, run the following commands at `9e6c04f`. The local `target/cli-migration/9e6c04f/` directory holds `cases.json` with 20 invocations and exit codes, separate stdout and stderr files per case, and the Quick run's streams and exit code.

```powershell
cargo test --locked -p animatrwr --bin animatrwr --test package_commands
cargo build --release --locked --bin animatrwr
$exe = './target/release/animatrwr.exe'
& $exe --version
& $exe --help
& $exe --list-packages
& $exe --check-package --package game/vanilla
& $exe --check-package --package game/vanilla.winter --animations-from game/vanilla
& $exe --check-all-packages
& $exe --benchmark
```

**Tests and defaults** — Nine binary and seven package tests passed. Five GPU tests remained ignored. Both help switches produced the same 79 lines on stdout, headed `Usage: animatrwr.exe [OPTIONS]`. Help and version exited 0. Release rejected `en-XA`, zero window width, markers without sticks, zero FPS and a JPEG destination with exit 2 before discovery.

- Viewer defaults from code and tests are borderless fullscreen on the primary monitor, FIFO, system language with en-GB fallback, hidden rotation controls and local transport at 150–175°. The [catalogue](../../../src/plugins/viewer/catalog.rs) prefers `soldier_agent_female` and `still`. Preserve the embedded fallback for automatic viewing. Explicit packages, invalid extra roots and benchmarks fail strictly.
- Photographrwr defaults to `still` at 0 s, 1024 × 1024, zero yaw, pitch and roll, 45° vertical FOV, 1× zoom, automatic centre and distance, 5% padding, no skeleton, no markers and no overwrite. Sequences default to authored keys. No viewer session or PNG export was needed for this inventory.

**Installed packages** — All four package commands above exited 0. Inventory printed 26 tab-separated rows under `Key`, `Origin`, `Display name`, `Models directory` and `Local animations`. Discovery messages and the skipped invisible placeholder went to stderr.

```text
game/vanilla  Compatible  |  game/vanilla (local), 556 clips, 15 particles  |  266 candidates, 266 accepted, 0 rejected
game/vanilla.winter  Compatible  |  game/vanilla (explicit), 556 clips, 15 particles  |  23 candidates, 23 accepted, 0 rejected
26 packages: 3 compatible, 0 partially compatible, 0 failed, 6 library required, 17 no character models
```

Checking winter alone printed `game/vanilla.winter  Library required` on stdout, requested `--animations-from` on stderr and exited 1. An unknown key also exited 1. Batch checks tolerate missing libraries and empty packages. Failures and partial compatibility still fail the batch.

**Quick benchmark** — One successful run on RTX 5070 Ti, Vulkan 617.42. Use it to compare workload, field names, row order and sample counts. Timings are illustrative. Preserve all four `geometry_cache` reports. Both grids held 266 entries, 562,442 scene points and 4,696,144 payload bytes.

```text
LAB BENCH partial_grid=false
LAB BENCH rotation=local-transport transport_range=150,175
LAB BENCH package=game/vanilla animations=game/vanilla origin=Local models=266 clip=running
LAB BENCH | 266 models | running | 800x600 | AutoNoVsync | preset=Quick | warmup=30 | frames=250 | cycles=3 | transition=5 | settle=30 | sticks=false
voxel_bindings mode=custom material_assets=0
scenario,samples,median_ms,p95_ms
first_entry_5_frames,1,21.403,21.403
playing,250,1.609,2.060
paused,250,1.519,2.049
entry_5_frames,3,9.011,9.959
exit_5_frames,3,7.603,7.770
```

**Checkpoint A** — Review the help sketches, compatibility cases and migration inventory before replacing the parser.

## Stage 2 — Shared arguments and module structure

- [x] Keep [`src/cli.rs`](../../../src/cli.rs) as the root parser. Split `common.rs`, `view.rs`, `benchmark.rs`, `packages.rs`, `render.rs` and `tests.rs` under `src/cli/`. Keep execution in [main](../../../src/main.rs) and [package reporting](../../../src/packages.rs).
- [x] Use Clap’s [derive API](https://docs.rs/clap/latest/clap/_derive/index.html) for nested `Subcommand` enums, shared `Args` and command-specific `ValueEnum` types. Reserve [global options](https://docs.rs/clap/latest/clap/struct.Arg.html#method.global) for discovery. Keep Clap types in the binary.
- [x] Reuse existing parsers for names, dimensions, roots, rotation and camera values. Preserve OS-native paths, negative angles and signed targets. Use [typed errors](../../../docs/architecture.md#error-handling) where validation needs context. Test the command tree with Clap’s debug assertions.
- [x] Build and test the new command groups alongside the current entry point until Stage 5 can switch dispatch in one buildable change. Avoid shipping two public syntaxes.

### Stage 2 results · based on `3098611`

At Stage 2 the [root parser](../../../src/cli.rs) exported the 0.4.3 interface to the executable. Binary tests also compiled the four new command groups. Stage 5 removed the temporary test gates and legacy module together, migrating its tests. Use `CommandLine::parse_args` for the new interface so it includes discovery.

**Discovery** — Clap 4.6.7 propagates the deepest explicit occurrence of a global option across command levels. This can discard earlier values of repeatable options. Register the same [discovery arguments](../../../src/cli/common.rs) at every level and collect them from root to leaf. Preserve the order of each list and reject a second `--rwr-dir` anywhere. The application now uses the already locked `clap_lex` directly to split `ALIAS=PATH` at the first equals sign. Only the alias needs Unicode.

**Verification** — 17 binary tests and seven package tests passed. The [eight new tests](../../../src/cli/tests.rs) include Clap debug assertions, help for all eight leaf commands, mixed root placement, a non-Unicode Windows path, signed camera inputs and invalid values. Five existing GPU tests stayed ignored. The debug executable matched the Stage 1 exit codes and both output streams byte for byte on 19 cases. Excluded the release-only rejection of `--language en-XA`, which opens the viewer in debug builds. No interactive or timed run.

```powershell
cargo fmt --all --check
cargo check --locked -p animatrwr --bin animatrwr --tests
cargo clippy --locked -p animatrwr --bin animatrwr --tests -- -D warnings
cargo test --locked -p animatrwr --bin animatrwr --test package_commands
```

## Stage 3 — Viewer and benchmark

- [x] Normalise no command and explicit `view` to the same viewer request. Preserve bare viewer options, embedded fallback and strict explicit package handling. Reject options that belong to a different command.
- [x] Expose `bench` and `lab` as visible aliases for `benchmark`. Map the enums to the existing benchmark preset, grid view and green skeleton overlay. Preserve the fixed window, timing and CSV schema. Test all three spellings, including rejection of `--skeleton only`.

### Stage 3 results · based on `e3fe944`

Both parsers use the same [viewer startup code](../../../src/main.rs). In [binary tests](../../../src/cli/tests.rs), bare options and `view` produce the same settings. Automatic viewing can fall back to the embedded character. Explicit `-p game/vanilla` and timed runs fail against an empty installation. Misplaced viewer options fail on either side of a command, including an explicitly supplied default.

All three benchmark spellings select Quick, full grid and no skeleton by default. Tests checked independent preset, grid and overlay choices against the actual Bevy resources and fixed 800 × 600 AutoNoVsync window configuration. The timing and CSV code is unchanged. The executable still accepts the 0.4.3 syntax until Stage 5.

- [x] `cargo test --locked -p animatrwr --bin animatrwr --test package_commands` passed 23 binary tests and seven package tests. Five GPU tests remained ignored.
- [x] `cargo fmt --all --check`, `cargo check --locked -p animatrwr --bin animatrwr --tests` and `cargo clippy --locked -p animatrwr --bin animatrwr --tests -- -D warnings` passed.
- [x] `cargo test --locked -p animatrwr --lib viewer::benchmark` passed all five benchmark tests. `cargo build --release --locked --bin animatrwr` succeeded.
- [x] All 20 Stage 1 release cases matched exit codes, stdout and stderr byte for byte. One `target/release/animatrwr.exe --benchmark` run matched the workload, cache reports, bindings, CSV header, scenario order and sample counts. Logs are under `target/cli-migration/e3fe944-stage3/`.

**Quick run** — Same RTX 5070 Ti, Vulkan 617.42, full vanilla grid with 266 models and 562,442 points, `running`, sticks off. One run verifies the reporting contract. Timing differences remain inconclusive.

| Scenario | Samples | Median (ms) | P95 (ms) |
| --- | ---: | ---: | ---: |
| First entry, five frames | 1 | 20.206 | 20.206 |
| Playing | 250 | 1.540 | 2.120 |
| Paused | 250 | 1.503 | 2.040 |
| Entry, five frames | 3 | 8.447 | 8.930 |
| Exit, five frames | 3 | 7.806 | 8.904 |

## Stage 4 — Package commands

- [x] Replace inventory booleans with `list`, `check <KEY>` and `check-all`. Keep package commands independent of window, GPU and asset server setup.
- [x] Compare tab-separated inventory, compatibility summaries, rejection details and exit codes with Stage 1. Exercise repeated roots, explicit animation libraries and missing or ambiguous keys.

### Stage 4 results · based on `4865d56`

The [package dispatcher](../../../src/packages.rs) now matches [three typed commands](../../../src/cli/packages.rs) before Bevy starts. It preserves discovery, selection and compatibility errors until presentation. The temporary 0.4.3 adapter at `757b2eb:src/cli/legacy.rs` read inventory switches until Stage 5 passed the parsed command directly to `packages::run`.

- **New syntax** — [Binary tests](../../../src/cli/tests.rs) parsed all three tasks, checked help and invalid combinations and ran the dispatcher against two named roots. The same short name in both roots produced ambiguity for both model package and animation library. A missing positional key suggests `animatrwr packages list`.
- **Current executable** — With `WGPU_BACKEND=invalid`, replayed seven package cases from `target/cli-migration/9e6c04f/cases.json`. Inventory, vanilla, winter with explicit vanilla animations and batch exited 0. Missing library and unknown package exited 1. Missing key exited 2. Both streams matched Stage 1 byte for byte.
- **Rejections** — Stage 1 had no rejected installed models. Compared five additional cases with the Stage 3 release executable using disposable fixtures based on [package_commands.rs](../../../tests/package_commands.rs). Two Workshop roots, two named roots, ambiguous package and library keys, three per-file rejection causes and batch results matched on stdout, stderr and exit status. Repeat process checks with the new spelling once Stage 5 switches dispatch.

The [Stage 2 check commands](#stage-2-results--based-on-3098611) passed, including 26 binary and seven package tests. Five GPU tests stayed ignored.

## Stage 5 — Photographrwr commands

- [x] Convert each task into the existing [`PhotoRequest` and `Sampling`](../../../src/plugins/photographrwr/runtime.rs). Require a `PathBuf` for output so conversion can drop the current `expect`. Validate file versus directory, overwrite protection, numeric ranges and skeleton options before rendering.
- [x] Preserve windowless capture, automatic framing, authored keys, fixed-rate sampling and catalogue behaviour. Verify matching requests with existing camera values before introducing presets. Keep dimensions testable during the transition to `--size`.
- [x] Switch the entry point to one match on the validated command. Remove the flat mode parser. Migrate executable tests and diagnostics, including [sampling advice](../../../src/plugins/photographrwr/sampling.rs). Reject retired flags before discovery.

**Checkpoint B** — Compare equivalent requests, output and failure behaviour with the baseline before implementing new startup and camera features.

### Stage 5 results · based on `757b2eb`

The [entry point](../../../src/main.rs) now dispatches a validated viewer, package or render request. [Render tasks](../../../src/cli/render.rs) own their output paths and sampling options. Invalid arguments exit 2 before discovery. Existing file protection still applies during publication. Bare viewing and viewer shorthand remain available. Retired switches give migration hints. Keep `--width` and `--height` until Stage 7 and version 0.4.3 until Stage 9.

**PNG comparison** — Built with `cargo build --release --locked --bin animatrwr`. Compared the Stage 3 release executable (`4865d56`, flat CLI) with Stage 5 on the same installation. All 48 relative paths and SHA-256 hashes matched. Local captures, logs and manifests are under `target/cli-migration/757b2eb-stage5/{before,after}/`. Each command below also takes `-o <destination>`.

| Command after `animatrwr render` | Options | Identical PNGs |
| --- | --- | ---: |
| `shot soldier_agent_female -a running -t 0.35` | `--width 480 --height 360 --yaw -25 --pitch 12 --roll -3 --target -1,30,-2 --distance 115 --zoom 1.1 --fov 45` | 1 |
| `sequence costume_panda -a running` | `--width 256 --height 256` · automatic framing | 6 |
| `sequence costume_panda -a running --fps 30` | `--width 256 --height 256 --skeleton overlay --joint-markers --yaw 45 --pitch 30 --fov 15` | 17 |
| `shot costume_panda` | `--width 256 --height 256 --skeleton only --joint-markers` | 1 |
| `catalogue -p game/vanilla.winter --animations-from game/vanilla` | `--width 160 --height 192 --padding 8` · zero failures, peak one cached geometry | 23 |

**CLI parity** — All 20 migrated Stage 1 cases matched exit status. The six installed package reports and five additional Stage 4 fixture cases matched both streams byte for byte. Checked help, command-specific usage and migration hints separately. Bare `packages` and `render` listed their tasks and exited 2. Explicit help exited 0.

**Quick LAB BENCH** — `animatrwr benchmark` matched the Stage 1 metadata, cache counters, scenario order, sample counts and CSV structure. Same RTX 5070 Ti Vulkan setup, 266 models, 562,442 points, 800×600, running, full grid. Playback median 1.523 ms and p95 1.993 ms from one run. This checks dispatch and reporting only.

**Verification** — The [Stage 2 checks](#stage-2-results--based-on-3098611) passed with 24 binary and eight process tests. Also passed 31 library tests with `cargo test --locked -p animatrwr --lib photographrwr` and five GPU fixtures with `cargo test --locked -p animatrwr --bin animatrwr photographrwr_ -- --ignored --test-threads=1`. The fixtures deliberately load one missing model and Bevy reports repeated logger setup in the shared test process. Interactive `cargo dev` remains with the user.

## Stage 6 — Viewer startup pose

```powershell
animatrwr view costume_panda -a running --paused --time 0.35
animatrwr view -a running
animatrwr view --paused
animatrwr view costume_panda -t 0.35
```

- [x] Allow each override independently. Preserve [preferred model and clip selection](../../../src/plugins/viewer/catalog.rs) for omitted values. Reuse [catalogue lookup](../../../crates/rwr_catalog/src/lib.rs) for model stems, exact relative XML paths, clip names and numeric aliases. Report missing, ambiguous or incompatible explicit selections without silently choosing a different character.
- [x] Resolve once when the intended catalogue is ready. Retain the requested settings while the embedded demo is temporary. Test automatic fallback when no installation is available. Keep subsequent picker selections, package changes and grid transitions independent of the startup request.
- [x] Use [initial playback state](../../../crates/bevy_voxel_anim/src/spawn.rs) and match [Photographrwr timing](../../../src/plugins/photographrwr/sampling.rs). Apply clip speed once, wrap loops and clamp one-shots. Check the first visible pose, pause, resume and end states. Compare a paused viewer pose against `render shot` at the same time.

### Stage 6 results · based on `620d487`

The positional model requires `view`. Playback flags also work in viewer shorthand. An explicit `-t 0` requests the exact first pose. With no overrides the viewer retains its normal startup behaviour.

- **Selection** — [ViewerStartup](../../../src/plugins/viewer/catalog/startup.rs) waits for the catalogue result. Resolve the stem or exact path against all candidates, then use the [source-qualified model path](../../../crates/rwr_catalog/src/integration.rs) to find the accepted handle or the rejection cause. This avoids reloading XML or silently choosing a surviving duplicate. Explicit selection failures exit with an error. Automatic fallback can apply playback settings to the embedded character.
- **Playback** — [Shared pose timing](../../../src/plugins/playback.rs) converts playback seconds to clip time. Hold the first sample through animation evaluation to avoid advancing by the loading frame's delta. Resume afterwards unless paused or at a one-shot endpoint. The request is consumed once. Package switching continues to carry the user's current playback state.
- **Tests** — [Windowless fixtures](../../../src/plugins/viewer/tests/startup.rs) cover case and alias resolution, a rejected duplicate, an exact nested XML path, fallback, a 2× clip, looping, one-shot completion, Space, picker and grid changes. The [package switching fixture](../../../src/plugins/viewer/ui/search/picker_tests.rs) resumes a paused demo before changing libraries and confirms the new character keeps playing.
- **Installed comparison** — `cargo test --locked -p animatrwr --lib installed_panda_matches_photographrwr_shot -- --ignored` passed. The first paused viewer pose and a GPU photograph of `game/vanilla` → `costume_panda` → `running` at 0.35 s had exactly equal joint positions and skin matrices with default local transport. Compared before camera projection. The 1,024 × 1,024 reference from `render shot costume_panda -a running -t 0.35 -o target/cli-migration/620d487-stage6/panda.png` is available locally for interactive review.

**Verification** — `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, `cargo test --workspace --locked` (309 passed, 25 ignored), `cargo test --locked -p rwr_catalog --features bevy` and both [strict Clippy checks](../../../README.md#rust-and-clippy-checks) passed. The installed comparison above ran separately. Checked `view --help` and the PNG. Interactive `cargo dev` remains with the user.

## Stage 7 — Camera presets and resolution

- [x] Replace render `--width` and `--height` with `-s/--size WIDTHxHEIGHT`. Share dimension parsing with viewer `--window-size`. Keep window and output dimensions independent.
- [x] Add `--camera` to all render tasks. Start with the preset, then override explicitly supplied axes regardless of argument order. Distinguish an omitted angle from an explicit zero. Keep roll at zero unless supplied and preserve all current fitting, target, distance, FOV, zoom and padding controls.

| Preset | Yaw | Pitch | View from |
| --- | ---: | ---: | --- |
| `front` (default) | 0° | 0° | +Z |
| `back` | 180° | 0° | −Z |
| `left` | 90° | 0° | +X, character’s left in vanilla bind pose |
| `right` | −90° | 0° | −X, character’s right in vanilla bind pose |
| `top` | 0° | 90° | +Y |
| `oblique` | 45° | 35.264° | Elevated three-quarter perspective |

- [x] Check [orientation](../../../src/plugins/photographrwr/camera.rs) against explicit angles, including top at 90°, `--camera oblique --pitch 0` and portrait and landscape images. Confirm fixed sequence framing and per-model catalogue fitting. Reserve true isometric views for future orthographic projection.

### Stage 7 results · based on `c378bdd`

The [render parser](../../../src/cli/render.rs) resolves preset angles before creating the existing perspective request. Only omitted axes inherit the preset. The render tasks share the viewer's dimension parser and default to 1024 × 1024. Retired dimension flags suggest `--size`. All three help pages list the six presets.

**Image comparison** — Captured the explicit angles above with the Stage 6 debug executable, then repeated with presets and `--size`. All 48 PNG paths, dimensions and SHA-256 digests matched. Local images, command logs and hashes are under `target/cli-migration/c378bdd-stage7/{explicit,preset}/`.

| Capture | Verification |
| --- | --- |
| `render shot costume_panda -a running -t 0.35` | Inspected all six views at 320 × 320, including overhead. |
| Same pose with overrides | Portrait 256 × 384 with `--camera oblique --pitch 0`. Landscape 384 × 256 with `--yaw -25 --camera oblique --roll -12`. |
| `render sequence costume_panda -a running --fps 30 --camera oblique -s 256x320` | 17 frames. Inspected 0001, 0008 and 0017. The fixed-camera bounds test also passed. |
| `render catalogue -p game/vanilla.winter --animations-from game/vanilla --camera left -s 256x192` | 23 models. Individual shots of `soldier_a1` and `soldier_b1_camouflage_suit` also matched their catalogue PNGs exactly. |

**Checks** — The [Stage 2 checks](#stage-2-results--based-on-3098611) passed with 27 binary and eight process tests. The two Photographrwr test commands from Stage 5 passed 31 library tests and five GPU fixtures. The Stage 6 installed pose comparison remains separate.

**Checkpoint C** — Review startup and camera examples together. Use `cargo dev -- view costume_panda -a running --paused -t 0.35` and matched headless samples. Leave interactive checks to the user.

## Stage 8 — Documentation and migration guide

- [x] Add a short deprecation note to the [README](../../../README.md). Keep the old-to-new table in this plan only. Update the [viewer guide](../../../docs/viewer-development.md), [benchmark](../../skills/benchmark-lab-bench/SKILL.md), [Photographrwr](../../skills/photographrwr/SKILL.md), [hand-authoring](../../skills/hand-author-rwr-animations/SKILL.md) and [worked example](../../skills/hand-author-rwr-animations/references/wave-v02.md). Review scripts and active plans. Preserve historical commands alongside recorded revisions.
- [x] Move PowerShell package argument arrays after the relevant command. Adapt `--package` to a positional key for `packages check`. Check examples with quoted paths, repeated roots, negative targets and Cargo’s `--` separator.

### Stage 8 results · based on `f14db2e`

The README documents current commands and briefly flags the deprecated CLI. The viewer guide pairs a paused startup with a shot at the same playback time. Updated the three skills, Wave v02 and future commands in Plans 14, 15, 20 and 24. Historical results, Cargo aliases, the converter and the Wave XML are unchanged.

- Built with `cargo build --release --locked --bin animatrwr`. PowerShell parsed all 29 shell blocks across the README, viewer guide, skills and worked example. A search of current instructions found no retired mode or render switches.
- `packages list` found both named roots with spaces in their paths, one supplied before the command and one after. `packages check` accepted all 266 vanilla models with `lab/wave` and all 23 winter models with `game/vanilla`. The winter shot selected the explicit library.
- Ran the Wave capture examples under `target/cli-migration/f14db2e-stage8/`. Inspected the greeting and profile overlay. The 36 authored overlays and both 60-frame sequences matched the expected counts. The clean shots at 0.6 and 2.6 seconds matched frames 0019 and 0060 byte for byte.
- `cargo run --release --locked -- render shot costume_panda -a running -t 0.35 --camera oblique --pitch 0 -s 320x240 --target "-1,30,-2" -o "target/cli-migration/f14db2e-stage8/quoted paths/panda pose.png"` succeeded. Checked benchmark help only. Timed runs and interactive viewer checks remain in Stage 9.

## Stage 9 — Final verification and release

- [x] Run the [workspace checks](../../../README.md#rust-and-clippy-checks), parser tests and binary fixtures. Verify help and successful commands exit 0, runtime failures exit 1 and usage errors exit 2. Compare package reports, benchmark CSV, render paths and diagnostics against Stage 1. Use the relevant skills for benchmark and render checks.
- [x] Check all three render tasks, both benchmark aliases and every package operation.
- [x] Remove conflicting spelling suggestions when a migration hint already gives the exact command. Preserve ordinary typo suggestions.
- [x] Confirm bare `cargo dev`, viewer shorthand and explicit startup with the user.
- [x] Immediately before the release commit, bump only [`animatrwr`](../../../Cargo.toml) from 0.4.3 to 0.5.0 and refresh [Cargo.lock](../../../Cargo.lock). Verify the locked build and `animatrwr --version`.

**Checkpoint D** — Review final help, migration guidance, evidence and any limitations before release.

### Stage 9 results · based on `0efd74a`

Local reports and images are under `target/cli-migration/0efd74a-stage9/`. The Stage 1 baseline covers command behaviour and Quick output. The first matched set of PNGs comes from the pre-migration executable saved in Stage 5.

- **Workspace** — `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, `cargo test --workspace --locked` (311 passed, 25 ignored) and both strict Clippy checks passed. The focused run covered 27 binary tests and eight package process tests. All five ignored Photographrwr binary fixtures passed separately. Both standalone and Bevy-enabled catalogue suites passed.
- **Migration hints** — Clap suggested `--help` for `--check-all-packages` and `--package` for `--list-packages`. [The CLI](../../../src/cli.rs) now drops a competing flag guess and its usage line when supplying a known replacement. [Process tests](../../../tests/package_commands.rs) check the hints and preserve the `rendr` → `render` correction. Repeated the workspace and focused checks after the fix.
- **Release commands** — All 20 cases matched the Stage 1 exit codes. Help and successful commands returned 0, missing packages and libraries returned 1, and invalid arguments returned 2 before discovery. All six installed package cases matched stdout and stderr byte for byte. Checked help for all tasks and both aliases.
- **Photographrwr** — Repeated the [five Stage 5 captures](#stage-5-results--based-on-757b2eb) with `-s WIDTHxHEIGHT`. All 48 relative paths and SHA-256 hashes matched both saved sets. Inspected the running agent, panda overlay sequence and winter character. Catalogue export saved all 23 winter models with one cached geometry at peak.
- **Quick LAB BENCH** — Ran `animatrwr bench` and `animatrwr lab` separately on the RTX 5070 Ti with Vulkan, driver 617.42. Both matched Stage 1's full-grid settings, cache and binding counts, CSV header, scenario order and sample counts. Each ran 266 models and 562,442 points at 800 × 600 with VSync off. Playback median and p95 were 1.624 and 2.210 ms for `bench`, 1.637 and 2.223 ms for `lab`. One run per alias verifies dispatch and reporting only.

**Release candidate** — `cargo build --release --locked --bin animatrwr` passed and `animatrwr --version` printed `animatrwr 0.5.0`. Only the application version changed. Repeated the 20 cases, help and migration checks, 35 focused CLI tests and 48 PNG comparisons on 0.5.0. All passed. Four installed-content tests passed with `cargo test --locked -p animatrwr --lib installed_ -- --ignored --test-threads=1`, including matching the paused panda's particle positions and skin matrices against Photographrwr at 0.35 s.

**Interactive verification** — The user confirmed all three viewer startups passed on 18 December 2026.

```powershell
cargo dev
cargo dev -- --window-size 800x600
cargo dev -- view costume_panda -a running --paused -t 0.35
```

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| Interface | `284a413` · User review | Option B and the 0.5.0 migration approved. Separate the command migration from startup and camera enhancements. |
| A · Help and inventory | `9e6c04f` · 16 tests passed, 20 release cases and one Quick run · [Help sketches](../ref/plan_00029_cli_contract.md) | Approved. Build the new parser alongside the existing CLI through Stage 4. |
| B · Migration parity | [Stage 5 results](#stage-5-results--based-on-757b2eb) · 48 identical PNGs, 20 release cases, Quick and 68 tests | Approved. Proceed to viewer startup poses. |
| C · Startup and camera | [Stage 6](#stage-6-results--based-on-620d487) · Exact pose match · [Stage 7](#stage-7-results--based-on-c378bdd) · 48 identical PNGs | Approved. Documentation and migration guide next. |
| D · Release | [Stage 9 results](#stage-9-results--based-on-0efd74a) · 0.5.0 | Approved on 18 December 2026 after automated verification and user confirmation of all three viewer startups. |
