# animatrwr — Workspace Rust and Clippy lints

**Status** — Proposed · Stage 1 next · Five workspace packages

Adopt a shared lint policy that catches errors in parsing, discovery, playback and rendering while keeping tests readable and CLI output stable. Measure the impact before changing manifests. Keep the existing strict workspace check green at each commit.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | Reproducible diagnostic audit | Next |
| 2 | Findings by lint, package and target | Pending |
| 3 | Policy review and adoption strategy | Pending |
| 4 | Data and catalogue libraries | Pending |
| 5 | Bevy asset and animation libraries | Pending |
| 6 | Application, CLI, examples and tests | Pending |
| 7 | Workspace inheritance and final verification | Pending |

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

- [ ] Record the revision, working tree state, `rustc -Vv`, `cargo -V` and `cargo clippy -V`. Start from a clean tree. Save local evidence under `target/lint-audit/<revision>/`.
- [ ] Run the existing strict check first. Stage 9 of [package discovery](plan_package_discovery.md) passed at the previous baseline. Record any new findings separately.
- [ ] Run the proposed Clippy rules as warnings using the command below. This keeps diagnostics flowing across packages. The audit measures occurrences, including test uses, before applying exemptions.
- [ ] Check the exit code and stderr. Confirm every package and applicable target was analysed. Repeat for `rwr_catalog` without default features to cover code excluded by workspace feature unification.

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

## Stage 2 — Classify the findings

- [ ] Read Cargo `compiler-message` records. Group by package, lint code and target. Deduplicate repeated diagnostics by primary location and lint, retaining the target list. Record manifest diagnostics without spans separately.
- [ ] Separate production paths, unit tests, integration tests, examples and benchmarks. Inspect inline test modules manually where necessary. A test build can also report production code.
- [ ] Identify correctness risks, mechanical fixes, intentional behaviour and suggestions with unclear benefit. Give one representative file and line for each high-volume rule.
- [ ] Run a separate optional comparison for public error and panic documentation, `let_underscore_must_use`, `exit`, `mem_forget` and `wildcard_enum_match_arm`. Keep those counts separate from the original proposal.

| Package | Production | Tests | Examples / benches | Main findings and proposed action |
| --- | ---: | ---: | ---: | --- |
| animatrwr | | | | |
| rwr_data | | | | |
| rwr_catalog | | | | |
| bevy_rwr_assets | | | | |
| bevy_voxel_anim | | | | |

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

Proposed test settings for a root `clippy.toml` if approved. Verify them against the installed toolchain and check examples separately.

```toml
allow-unwrap-in-tests = true
allow-expect-in-tests = true
allow-panic-in-tests = true
```

**Checkpoint A — Stop for review.** Present counts, representative findings, expected effort, proposed exceptions and the exact policy. Get agreement before editing manifests or fixing code. Record the approved rules here. During Stages 4–6 use the agreed command-line flags per package, introducing approved test settings as needed. Enable shared inheritance once all packages pass, avoiding intermediate commits that break strict checks.

## Stage 4 — Data and catalogue libraries

- [ ] Review [rwr_data](../../crates/rwr_data/) for malformed XML, missing references, indexing and numeric conversions. Preserve source order, duplicate bindings and validation diagnostics.
- [ ] Review [rwr_catalog](../../crates/rwr_catalog/) for file errors, path handling, ambiguous keys and explicit animation pairing. Keep standalone discovery independent of Bevy.
- [ ] Run the approved lint set and tests for each package. Test the catalogue both with `--no-default-features` and with `--features bevy`.

**Acceptance** — Both configurations pass. Invalid input produces useful diagnostics and package selection remains deterministic.

## Stage 5 — Bevy libraries

- [ ] Review [bevy_rwr_assets](../../crates/bevy_rwr_assets/) for validation boundaries, skeleton limits and asset conversion failures.
- [ ] Review [bevy_voxel_anim](../../crates/bevy_voxel_anim/) for casts, floating-point comparisons, time sampling, mesh indices and GPU data layout. Preserve the 16,384-voxel index boundary and packed point lookup.
- [ ] Run package tests, examples and the approved lint set. If a fix changes arithmetic or geometry, compare representative renders before accepting it.

**Acceptance** — Playback, skinning, geometry and asset semantics are preserved. Avoid broad automated rewrites of numerical code.

## Stage 6 — Application and remaining targets

- [ ] Review CLI validation, catalogue switching, viewer systems and Photographrwr capture. Distinguish recoverable input errors from internal invariants. Keep useful error context.
- [ ] Check intentional stdout in [package commands](../../src/packages.rs), [LAB BENCH](../../src/plugins/viewer/benchmark.rs), exports and examples. Preserve machine-readable output, stderr diagnostics and exit codes.
- [ ] Prefer a narrow `#[expect(clippy::…, reason = "…")]` for a known exception. Use a scoped allowance for repeated intentional behaviour where appropriate. Avoid workspace-wide suppression to fix a single site.
- [ ] Check all targets, including test helpers and examples. Exercise viewer or GPU paths affected by changes and record the commands and outcomes.

**Acceptance** — The agreed policy passes across the workspace. Review remaining exceptions and any user-visible changes before enabling inheritance.

## Stage 7 — Enable inheritance and verify

Add the agreed workspace tables to the [root manifest](../../Cargo.toml). Opt each package into the shared policy with the following package-level table.

```toml
[lints]
workspace = true
```

- [ ] [animatrwr](../../Cargo.toml) — the root is also a package.
- [ ] [rwr_data](../../crates/rwr_data/Cargo.toml)
- [ ] [rwr_catalog](../../crates/rwr_catalog/Cargo.toml)
- [ ] [bevy_rwr_assets](../../crates/bevy_rwr_assets/Cargo.toml)
- [ ] [bevy_voxel_anim](../../crates/bevy_voxel_anim/Cargo.toml)
- [ ] Verify the effective lint flags for all five packages and remove temporary audit flags. Document the policy, test treatment and exception guidance in the [development notes](../../README.md#development).
- [ ] Run the final checks below and record any additional installed-content or GPU checks warranted by the changes.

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

**Checkpoint B — Final review.** All five packages inherit the agreed policy, strict checks pass without temporary overrides, and exceptions have a documented rationale. Review any outstanding verification limits before archiving.

## Review log

| Checkpoint | Revision | Evidence and decision |
| --- | --- | --- |
| A · Audit and policy | | |
| B · Final verification | | |
