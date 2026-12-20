# Inspect caches and remove selected variants

Use [the skill's command setup](../SKILL.md) for `$tool`. This workflow covers incremental variants and hashed test targets. For removed examples or programs, use [retired debug outputs](../SKILL.md#retired-debug-outputs).

## Inspect without building

```text
python "$tool" probe --limit 12
```

The probe asks Cargo for offline metadata and scans the workspace's dedicated `target/`. It requires matching target and build roots. It skips links, reparse points, detected mounts and unreadable paths. An incomplete inventory cannot be applied. Inspect overrides, other checkouts and build activity if the layout is unexpected.

- Show the user the largest areas, dependency extensions, incremental groups and test binaries grouped by package and target. Sizes use GiB for large groups and smaller units as needed. Candidate counts separate protected, working, unresolved and reviewable groups. Review size is the logical total for reviewable groups only.
- The probe lists priority candidates first and defaults to `--age-window 6,12` for the additional detail tables. Use `--age-window all --limit 0` for every detail row. This filter cannot change the policy below.
- Add `--save experiments/target-inspection.json` for a complete inventory of candidates, holds and session names across all ages. Use a fresh filename in an existing private directory outside `target/`.
- **Logical** counts every path. **Unique** counts each device and file ID once within that row. **Last link** estimates bytes whose final link would disappear. Recalculate this across the selection. Summing individual estimates misses links shared across candidates. Sparse files, compression and other disk activity can change actual savings.
- **Review** marks a candidate for investigation. Dates are UTC and use the newest modification anywhere within the variant. A frequently reused cache can be old. A no-change build may leave all its timestamps untouched.
- Check [active](../../../plans/) and [archived plans](../../../plans/archive/) before recommending removal of experiment binaries, benchmark references or captures. The ordinary Cargo workflow leaves these areas intact.

## Verify active configurations

Follow [build verification](build-verification.md#build-matrix) before selecting anything. Allow relinking and run the following only for an authorised cleanup.

```text
python "$tool" probe --verify-builds --save experiments/target-live.json
```

## Interpret verified matches

Start with the **Verified evidence** table. It covers the groups left after the ordinary protections, across all ages. Last-link bytes are recalculated per finding. Always measure the exact selection again during preview.

| Finding | What to do |
| --- | --- |
| `live` | Keep the whole variant. At least one object points to a verified output, even if Cargo left the timestamps untouched. |
| `conflict` | Keep the whole variant. Object owners disagree with each other or with the variant name. Both this and a live match block selection. |
| `review change` | Inspect the old and verified fingerprints. Confirm the change against manifests, Git history and active configurations before proposing removal. |
| `inconclusive` | An equivalent target exists, but the comparison found no decisive feature or dependency change. Preserve potentially useful variants. |
| `no verified equivalent` | Check separate builds, removed targets and historical plans. Require independent evidence. |
| `unresolved` | Ownership or fingerprint data is missing, incomplete or unsupported. Keep the group unless separate evidence establishes retirement. |

Inspect `candidates[ID].comparison` in the verified JSON. This example reads one finding without running Cargo again.

```powershell
$report = Get-Content -Raw experiments/target-live.json | ConvertFrom-Json
$id = 'replace-with-id'
$report.candidates.$id.comparison | ConvertTo-Json -Depth 8
```

**Object ownership.** For each otherwise selectable incremental variant the script searches every session's `.o` and `.obj` files for a rustc path under this workspace's `target/debug/deps` or `target/debug/examples`. The path must include the hashed target, the same object stem and the `.rcgu.o` ending. Reads are chunked and hard-linked copies share a scan. One live match protects the whole cache. A change finding requires a single consistent owner, matched objects throughout and no objectless sessions. This string pattern was observed on Windows. Other toolchains can omit it. Never treat a missing string as proof of disuse.

**Fingerprint comparison.** Match the package, target kind and name, toolchain, source path, profile, configuration, compile kind and Rust flags. Compare declared features against all matching verified builds. A disabled feature can still be declared. Check for unconditional dependencies required by current Cargo metadata and present in every matching build but missing from the old fingerprint. The script also follows one workspace library dependency when Cargo's little-endian fingerprint marker identifies it uniquely. These private Cargo formats may change.

Use `fingerprint`, `replacements` and `changes` to explain the finding. Each change records the source, verified alternatives, retired feature names and new required dependencies. Check enabled features, standalone builds and custom build matrices yourself. A flagged change never selects a group or supplies either required rationale automatically.

## Apply the age and evidence rules

Use the newest write anywhere in each Cargo group. The probe freezes ages at its recorded UTC time through review and apply. Generate a new verified probe to reassess older work. Existing protections always take precedence. Historical experiments use the separate plan-based policy in [historical review](../SKILL.md#review-historical-experiments).

| Age at probe | Policy |
| --- | --- |
| Under 6 hours, including future timestamps | Protected. The tool rejects selection. |
| 6 through 12 hours inclusive | Require two independent checks per ID. Use `--select` for the reason the build is obsolete and `--corroborate` for separate evidence, such as the verified replacement. |
| Over 12 hours | Prioritise review by estimated last-link bytes. Still require evidence for each ID. |

Check that the two reasons actually establish different facts. The script rejects missing and repeated explanations but cannot judge their substance. Age alone never establishes obsolescence.

| Selection | Required evidence |
| --- | --- |
| Whole `debug/incremental/<name>-<variant>` | Identify which build became obsolete using session history, changed manifests, feature sets, fingerprint dependencies or removal of a probe. Verify the replacement and exclude **all** current uses. |
| Dependency incremental cache | Check the package, version, source and features in the lockfile, dependency tree and fingerprints. Confirm a superseded graph or removed dependency. Check standalone builds too. A name match alone cannot distinguish a dependency, workspace target or retired example. |
| Hashed workspace tests in `debug/deps` | Open the listed `.fingerprint/<package>-<hash>/test-*.json`. Match package, target kind, features, profile and dependencies against a verified replacement. Review the executable and matching PDB together on Windows. Check any separate debug information on other platforms. |

Cargo artifact hashes and incremental suffixes differ. Never infer a mapping from similar names or dates alone. Keep distinct library, binary, example, test, check, Clippy, default, dynamic and experimental caches. Protect `bevy_dylib`, its import library and third-party outputs. The tool holds working sessions, unrecognised layouts, variants touched during verification and at least the newest remaining complete variant per name. These are minimum protections. Keep any other potentially live variants even when selectable.

The ordinary Cargo workflow accepts only whole recognised incremental variants and hashed test outputs. Never prune sessions inside a retained variant. Leave dependency libraries, unversioned executables, release builds, fingerprints, locks, examples and research artifacts outside this selection. Avoid blanket `cargo clean`.

## Review the selection

Use IDs from the verified probe. Replace the example ID and rationale with specific evidence. Repeat `--select "ID=reason"` for every candidate. Read the preview, including companion files, session names, totals and potential rebuilds. Report the proposed set to the user and respect any requested approval checkpoint.

```text
python "$tool" review experiments/target-live.json --select "ID=Retired probe, verified removed at revision REV" --save experiments/target-review.json
```

For a 6–12 hour group, include both `--select "ID=Probe removed in REV"` and `--corroborate "ID=Verified replacement TARGET in the live build report"` in the same review command. Replace placeholders with actual evidence. Both explanations are bound to the confirmation token.

Use [review and apply](../SKILL.md#review-and-apply) with `target-review.json` as the reviewed report, then [verify retained builds](build-verification.md#verify-retained-builds).
