# animatrwr — Workspace Rust and Clippy lints

**Status** — Complete · Checkpoint B approved · Archived · Five workspace packages

Adopt a shared lint policy that catches errors in parsing, discovery, playback and rendering while keeping tests readable and CLI output stable. Measure the impact before changing manifests. Keep the existing strict workspace check green at each commit.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | Reproducible diagnostic audit | Complete |
| 2 | Findings by lint, package and target | Complete |
| 3 | Policy review and adoption strategy | Approved |
| 4 | Data and catalogue libraries | Complete |
| 5 | Bevy asset and animation libraries | Complete |
| 6 | Application, CLI, examples and tests | Complete |
| 7 | Workspace inheritance and final verification | Complete |

## Starting proposal

Use the following policy as the audit input. Decide which settings to keep at Checkpoint A. The lower priority on groups lets individual lint levels take precedence.

```toml
[workspace.lints.rust]
unsafe_code = "forbid"
unused_imports = "warn"

[workspace.lints.clippy]
pedantic = { level = "warn", priority = -1 }
nursery = { level = "warn", priority = -1 }
cargo = { level = "warn", priority = -1 }

unwrap_used = "deny"
expect_used = "deny"
panic = "deny"
todo = "warn"
unimplemented = "warn"
dbg_macro = "warn"
print_stdout = "warn"

module_name_repetitions = "allow"
missing_errors_doc = "allow"
missing_panics_doc = "allow"
must_use_candidate = "allow"
```

The normal verification command uses `-D warnings`, so even a warning blocks that check. A denial also fails an ordinary Clippy run. Keep the restriction group opt-in by individual lint.

## Stage 1 — Audit without changing the workspace

- [x] Record the revision, working tree state, `rustc -Vv`, `cargo -V` and `cargo clippy -V`. Start from a clean tree. Save local evidence under `target/lint-audit/<revision>/`.
- [x] Run the existing strict check first. Stage 9 of [package discovery](../plan_00007_package_discovery.md) passed at the previous baseline. Record any new findings separately.
- [x] Run the proposed Clippy rules as warnings using the command below. This keeps diagnostics flowing across packages. The audit measures occurrences, including test uses, before applying exemptions.
- [x] Check the exit code and stderr. Confirm every package and applicable target was analysed. Repeat for `rwr_catalog` without default features to cover code excluded by workspace feature unification.

```powershell
cargo clippy --workspace --all-targets --locked -- -D warnings

$revision = git rev-parse --short HEAD
$out = "target/lint-audit/$revision"
New-Item -ItemType Directory -Force -Path $out | Out-Null
$rules = @(
    '-Wunsafe_code', '-Wunused_imports',
    '-Wclippy::pedantic', '-Wclippy::nursery', '-Wclippy::cargo',
    '-Wclippy::unwrap_used', '-Wclippy::expect_used', '-Wclippy::panic',
    '-Wclippy::todo', '-Wclippy::unimplemented', '-Wclippy::dbg_macro',
    '-Wclippy::print_stdout', '-Aclippy::module_name_repetitions',
    '-Aclippy::missing_errors_doc', '-Aclippy::missing_panics_doc',
    '-Aclippy::must_use_candidate'
)
cargo clippy --workspace --all-targets --locked --message-format=json -- @rules > "$out/workspace.jsonl" 2> "$out/workspace.log"
cargo clippy -p rwr_catalog --no-default-features --all-targets --locked --message-format=json -- @rules > "$out/catalog-core.jsonl" 2> "$out/catalog-core.log"
```

**Acceptance** — Both reports are complete and no tracked files changed. Keep the raw reports local. On Windows PowerShell 5.1, account for UTF-16 redirection when reading the files.

**Evidence · 4d6e536** — Clean tree before and after analysis. Windows x86_64 MSVC, rustc 1.97.1 and Clippy 0.1.97 (8bab26f4f6), Cargo 1.97.1 (c980f4866). Strict baseline passed. The proposed rules, optional comparison and policy trial all exited 0 in warning mode for both configurations. Cargo reported successful builds covering all 14 workspace targets, including three examples and five integration tests. The standalone run built the catalogue library and integration test plus its data dependency. No benchmark targets were declared.

Local evidence in `target/lint-audit/4d6e536/` includes raw UTF-8 Cargo JSON captured directly from the process, stderr, commands, tool versions, per-site CSVs and separate manifest reports. The production comparison used `--workspace --lib --bins`. The trial used a temporary `CLIPPY_CONF_DIR` under the evidence directory.

## Stage 2 — Classify the findings

- [x] Read Cargo `compiler-message` records. Group by package, lint code and target. Deduplicate repeated diagnostics by primary location and lint, retaining the target list. Record manifest diagnostics without spans separately.
- [x] Separate production paths, unit tests, integration tests, examples and benchmarks. Inspect inline test modules manually where necessary. A test build can also report production code.
- [x] Identify correctness risks, mechanical fixes, intentional behaviour and suggestions with unclear benefit. Give one representative file and line for each high-volume rule.
- [x] Run a separate optional comparison for public error and panic documentation, `let_underscore_must_use`, `exit`, `mem_forget` and `wildcard_enum_match_arm`. Keep those counts separate from the original proposal.

The original proposal produced 1,550 diagnostic records across both runs. Deduplicating by lint and source file, line and column yielded **809 source findings**. Macro diagnostics use the calling location so distinct assertions remain separate. Library and binary findings also seen in the production comparison count once as production. Checked test-only locations against inline tests and separate test files.

| Package | Production | Unit | Integration | Examples | Total | Trial total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| animatrwr | 191 | 268 | 14 | 13 | 486 | 141 |
| rwr_data | 2 | 0 | 15 | 5 | 22 | 10 |
| rwr_catalog | 18 | 2 | 157 | 0 | 177 | 25 |
| bevy_rwr_assets | 8 | 10 | 3 | 0 | 21 | 7 |
| bevy_voxel_anim | 49 | 28 | 23 | 3 | 103 | 36 |
| **Total** | **268** | **308** | **212** | **21** | **809** | **219** |

**Cargo findings** — Deduplicating workspace-wide messages by lint and text yielded five missing metadata fields on `animatrwr` and 18 dependencies with multiple versions. These messages repeat at target entry points. Keep them separate from source findings. Review packaging and dependency changes independently.

### Findings by lint

Examples refer to the audited revision. The CSVs retain all targets and lower-volume rules.

| Rule | Total | Production | Example and proposed treatment |
| --- | ---: | ---: | --- |
| `unwrap_used` | 469 | 17 | `src/plugins/viewer/ui/hud.rs:98` · 11 production sites format into strings in the HUD and benchmark. Document infallible writes locally. Review the six remaining path and state assumptions individually. |
| `needless_pass_by_value` | 101 | 96 | `src/plugins/photographrwr/capture.rs:73` · Bevy systems receive parameters by value. Preserve system signatures. |
| `print_stdout` | 44 | 26 | `src/plugins/photographrwr/catalogue.rs:104` · Scope exceptions to intentional CLI, benchmark, example and test output. |
| `float_cmp` | 34 | 3 | `src/plugins/photographrwr/sampling.rs:176` · Review exact loop endpoints and scroll changes. Preserve exact assertions where intentional. |
| `missing_const_for_fn` | 17 | 17 | `crates/rwr_data/src/xml.rs:52` · Consider const APIs individually. |
| `redundant_pub_crate` | 15 | 15 | `crates/bevy_rwr_assets/src/model.rs:21` · Low priority visibility cleanup. |
| `cast_precision_loss` | 15 | 12 | `crates/bevy_rwr_assets/src/model.rs:97` · Check representable ranges before changing conversions. |
| `panic` | 12 | 0 | `crates/bevy_voxel_anim/src/mesh.rs:130` · Eleven test sites and one playback example. Return an error in the example where appropriate. |
| `doc_markdown` | 11 | 11 | `crates/bevy_rwr_assets/src/lib.rs:28` · Mechanical documentation edits. |
| `cast_possible_truncation` | 10 | 8 | `crates/bevy_voxel_anim/src/mesh.rs:86` · Check packed index range and the guarded U16 conversion. Also review sample counts. |
| `cast_lossless` | 10 | 10 | `src/plugins/photographrwr/sampling.rs:154` · Use lossless conversions where equivalent. |
| `expect_used` | 9 | 5 | `src/cli.rs:184` · Review CLI validation and library publication invariants. |

The nursery warning in `crates/bevy_rwr_assets/src/skeleton.rs:7` flags all four endpoint comparisons in `shares_particle`. All four are intentional. Preserve them. There were no findings for unsafe code, unused imports, `todo!`, `unimplemented!` or `dbg!`.

**Optional comparison** — 58 additional sites, counted separately. Missing error documentation accounts for 42, e.g. `crates/rwr_data/src/animation.rs:39`. Both missing panic docs are in `rwr_catalog/src/packages.rs` at lines 33 and 113. Revisit after removing the unwraps. There are 12 wildcard enum arms, one watchdog exit and one discarded progress send in `src/plugins/photographrwr/shutdown.rs` at lines 51 and 139 respectively. No `mem_forget` findings. Defer these optional rules for the first adoption.

## Stage 3 — Agree the policy

| Decision | Options to review | Initial recommendation |
| --- | --- | --- |
| Rust safety | Forbid or deny unsafe code | Forbid across all five packages after checking generated code |
| Pedantic | Whole group with exceptions or individual rules | Start with the group and justify exceptions using the audit |
| Nursery | Whole group or selected rules | Select useful rules after reviewing their suggestions |
| Cargo | Whole group, exceptions or defer | Check publication metadata and transitive duplicate versions separately. Four libraries have `publish = false` |
| Production failures | Deny all three panic-related rules or phase in `expect_used` | Deny all three where practical. Document necessary invariants locally |
| Test failures | Same rules as production or test exemptions | Permit unwrap, expect and panic in tests. Verify coverage of integration helpers |
| Console output | Workspace warning with local exceptions or library-only policy | Preserve intentional reports and CSV output with narrow exceptions |
| Public documentation | Relax globally or enforce in reusable libraries | Review error and panic documentation findings per API |

Approved test settings in the root [clippy.toml](../../../clippy.toml). Examples remain subject to production rules.

```toml
allow-unwrap-in-tests = true
allow-expect-in-tests = true
allow-panic-in-tests = true
```

### Checkpoint A · approved policy

Keep the starting Rust levels, restriction rules and four allowances. Retain pedantic, allow `needless_pass_by_value` for the Bevy-heavy workspace, select two nursery rules and leave the Cargo group at its default. The approved manifest policy follows.

```toml
[workspace.lints.rust]
unsafe_code = "forbid"
unused_imports = "warn"

[workspace.lints.clippy]
pedantic = { level = "warn", priority = -1 }
or_fun_call = "warn"
redundant_clone = "warn"
unwrap_used = "deny"
expect_used = "deny"
panic = "deny"
todo = "warn"
unimplemented = "warn"
dbg_macro = "warn"
print_stdout = "warn"
module_name_repetitions = "allow"
missing_errors_doc = "allow"
missing_panics_doc = "allow"
must_use_candidate = "allow"
needless_pass_by_value = "allow"
```

**Trial** — With the three test settings above and all proposed enforcement levels measured as warnings, 219 sites remain across 125 production, 45 unit, 32 integration and 17 example locations. The exemptions remove 438 test findings. Twenty helper unwraps remain across four integration-test files outside recognised test functions. Review these locally. Keep examples under the production policy. Retain `print_stdout` and `float_cmp` with narrow exceptions for intentional output and exact comparisons.

**Estimated effort** — Stage 4 covers 35 sites, mostly tests and examples. Stage 5 covers 43, including mesh range checks and numerical review. Stage 6 covers 141, the largest change, with 92 production sites. Split application work into CLI and reporting, viewer, and capture changes. Counts measure diagnostics, so one scoped exception or helper change can resolve several sites.

**Checkpoint A — Approved.** During Stages 4–6 use the agreed command-line flags per package. Enable shared inheritance once all packages pass, avoiding intermediate commits that break strict checks.

## Stage 4 — Data and catalogue libraries

- [x] Review [rwr_data](../../../crates/rwr_data/) for malformed XML, missing references, indexing and numeric conversions. Preserve source order, duplicate bindings and validation diagnostics.
- [x] Review [rwr_catalog](../../../crates/rwr_catalog/) for file errors, path handling, ambiguous keys and explicit animation pairing. Keep standalone discovery independent of Bevy.
- [x] Run the approved lint set and tests for each package. Test the catalogue both with `--no-default-features` and with `--features bevy`.

**Acceptance** — Both configurations pass. Invalid input produces useful diagnostics and package selection remains deterministic.

**Stage 4 results** — All 35 findings addressed. Removed both catalogue production unwraps, generalised clip lookup over hashers and avoided an eager fallback allocation. XML parsing stayed unchanged. Scoped lint expectations document exact fixture values, test setup failures and intentional reports.

| Configuration | Tests passed | Approved all-target lints |
| --- | ---: | --- |
| `rwr_data` | 9 including Rustdoc | Passed |
| `rwr_catalog --no-default-features` | 19 plus 3 installed checks | Passed |
| `rwr_catalog --features bevy` | 24 | Passed |

Used `cargo clippy -p <package> --no-deps --all-targets --locked` with the approved flags and `-D warnings` to isolate each package. Without isolation, the Bevy configuration also reports the three coordinate casts and documentation finding in `bevy_rwr_assets` scheduled for Stage 5. The existing strict workspace check including dependencies and `cargo fmt --all --check` passed. The bundled inspector reported 2,009 bound voxels, 15 particles and 13 frames.

## Stage 5 — Bevy libraries

- [x] Review [bevy_rwr_assets](../../../crates/bevy_rwr_assets/) for validation boundaries, skeleton limits and asset conversion failures.
- [x] Review [bevy_voxel_anim](../../../crates/bevy_voxel_anim/) for casts, floating-point comparisons, time sampling, mesh indices and GPU data layout. Preserve the 16,384-voxel index boundary and packed point lookup.
- [x] Run package tests, examples and the approved lint set. If a fix changes arithmetic or geometry, compare representative renders before accepting it.

**Acceptance** — Playback, skinning, geometry and asset semantics are preserved. Avoid broad automated rewrites of numerical code.

**Stage 5 results · based on `60cc57b`** — Addressed seven asset and 36 animation findings. Coordinate conversion uses Bevy vectors. The packed mesh builder checks its 30-bit point index limit before allocation and panics for more than 2³⁰ points. Two new tests exercise the last representable corner and first invalid count without allocating a large mesh. Existing tests cover the 16,384 / 16,385 index transition, storage layout, malformed assets, bone limits, bounds and playback. No shader or timing changes.

- Both packages passed the approved all-target lint flags together, including dependencies. The existing strict workspace check, formatting and package Rustdoc passed.
- `cargo test -p bevy_rwr_assets -p bevy_voxel_anim --locked` passed 42 tests including two doctests. The playback example printed 20 samples at 100 ms intervals.
- Fresh debug renders matched the Stage 8 package discovery references byte for byte. Checked `soldier_agent_female` and `costume_panda` at 256 × 256 in the default pose and all six panda `running` frames at 10 FPS and 256 × 320. Local evidence is under `target/lint-audit/60cc57b/stage5/`.

## Stage 6 — Application and remaining targets

- [x] Review CLI validation, catalogue switching, viewer systems and Photographrwr capture. Distinguish recoverable input errors from internal invariants. Keep useful error context.
- [x] Check intentional stdout in [package commands](../../../src/packages.rs), [LAB BENCH](../../../src/plugins/viewer/benchmark.rs), exports and examples. Preserve machine-readable output, stderr diagnostics and exit codes.
- [x] Prefer a narrow `#[expect(clippy::…, reason = "…")]` for a known exception. Use a scoped allowance for repeated intentional behaviour where appropriate. Avoid workspace-wide suppression to fix a single site.
- [x] Check all targets, including test helpers and examples. Exercise viewer or GPU paths affected by changes and record the commands and outcomes.

**Acceptance** — The agreed policy passes across the workspace. Review remaining exceptions and any user-visible changes before enabling inheritance.

**Stage 6 results · based on `5d80d67`** — Addressed 141 application findings. Split HUD formatting and benchmark setup into helpers. Grid width now uses integer arithmetic, including just beyond a perfect square. Sequence timestamps retain double-precision calculations until playback conversion. Missing screenshot filenames and outline example failures report errors. Scoped expectations cover validated CLI and catalogue invariants, infallible string formatting, intentional stdout, bounded casts and test assertions.

| Verification | Result |
| --- | --- |
| `cargo clippy --workspace --all-targets --locked` | Passed with the approved command-line policy plus `-D warnings` and separately with the existing strict check. Formatting and application Rustdoc passed. |
| `cargo test -p animatrwr --locked` | 73 passed. Repeated with `--lib` and `--bin animatrwr` separately using `-- --ignored --test-threads=1`. All eight installed and GPU tests passed, including live switching and F12. |
| Package commands | Listing succeeded. Winter accepted 23 models with vanilla animations. Omitting the library exited 1 with the required flag on stderr. |
| Debug `--benchmark --package game/vanilla.winter --animations-from game/vanilla` | Quick printed the expected pairing, CSV header and five timing rows. Both grid snapshots retained 24 entries and 4,711,688 bytes. Functional check only. |
| Debug `--render` | Six panda running frames at 10 FPS (256 × 320), eleven throwing self over frames at 20 FPS (320 × 256) and 23 winter catalogue stills with vanilla animations (256 × 256) matched the previous package discovery references byte for byte. |
| `cargo build --locked --example outline_references` | Ran the example from an isolated directory. All eight 800 × 600 files saved and the process exited successfully. |

Local logs and outputs are under `target/lint-audit/5d80d67/stage6/`. Stage 7 verifies the same policy through Cargo inheritance.

## Stage 7 — Enable inheritance and verify

Add the agreed workspace tables to the [root manifest](../../../Cargo.toml). Opt each package into the shared policy with the following package-level table.

```toml
[lints]
workspace = true
```

- [x] [animatrwr](../../../Cargo.toml) — the root is also a package.
- [x] [rwr_data](../../../crates/rwr_data/Cargo.toml)
- [x] [rwr_catalog](../../../crates/rwr_catalog/Cargo.toml)
- [x] [bevy_rwr_assets](../../../crates/bevy_rwr_assets/Cargo.toml)
- [x] [bevy_voxel_anim](../../../crates/bevy_voxel_anim/Cargo.toml)
- [x] Verify the effective lint flags for all five packages and remove temporary audit flags. Document the policy, test treatment and exception guidance in the [development notes](../../../README.md#development).
- [x] Run the final checks below and record any additional installed-content or GPU checks warranted by the changes.

```powershell
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
cargo test -p rwr_catalog --no-default-features --locked
cargo test -p rwr_catalog --features bevy --locked
cargo clippy -p rwr_catalog --no-default-features --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo doc --workspace --no-deps --locked
```

### Stage 7 results · based on `cf12c11`

The root manifest matches the approved policy. Each package opts in with `[lints]` and `workspace = true`. Verified all 17 flags in each of the 20 compiler invocations from verbose workspace Clippy output, including tests and examples. The pedantic group preceded the individual exceptions. No temporary rule overrides were supplied.

| Verification | Result |
| --- | --- |
| Formatting, locked all-target check and workspace Rustdoc | Passed |
| Strict Clippy for the workspace and standalone catalogue | Passed with warnings denied |
| Workspace tests | 148 passed including doctests |
| Isolated catalogue tests | 19 passed without default features and 24 with Bevy |
| `cargo test --workspace --locked -- --ignored --test-threads=1` | All 11 passed, including installed discovery, grid and switching checks, F12 and headless GPU capture |

The [README](../../../README.md#rust-and-clippy-checks) documents inheritance, test exemptions and scoped exceptions. Logs and flag verification are under `target/lint-audit/cf12c11/stage7/`. Verification used Windows MSVC and Rust 1.97.1. No Rust code changed in Stage 7.

**Checkpoint B — Final review.** All five packages inherit the agreed policy, strict checks pass without temporary overrides, and exceptions have a documented rationale. User approved the results on 15 December 2026.

## Review log

| Checkpoint | Revision | Evidence and decision |
| --- | --- | --- |
| A · Audit and policy | `4d6e536` | Strict baseline passed. Original proposal gave 809 source and 23 Cargo findings. User approved the 219-site trial policy and test settings. |
| B · Final verification | Based on `cf12c11` | Policy verified across all five packages. All checks passed. User signed off on 15 December 2026. |
