# Verify live Cargo outputs

Use [the skill's command setup](../SKILL.md) for `$tool`. Use fresh reports and do not kill editor processes. Review all configurations before running verified probes.

Check [Cargo aliases](../../../../.cargo/config.toml), profiles, active feature sets and `git worktree list`. Pause background builds and close the viewer. Use a trusted local checkout. Cargo builds can run build scripts, compile and relink. Avoid this step for a size enquiry.

## Retired executables and symbols

1. Inspect `candidates[ID].paths`, `evidence`, `hold` and last-link estimates. The tool excludes current targets and locked dependency names. It checks Cargo fingerprint ownership, the exact output rule in the matching `.d` file and the Rust entry point. Missing fingerprints or ambiguous ownership can exclude a file entirely. An unlisted file stays untouched.
2. Check Git history, manifests, scripts, source trees and plans for the target and package names. Verify the probe is retired and its measurements survive. An absent target can belong to another active checkout, feature combination or ongoing experiment. For a renamed binary sharing `src/main.rs`, verify the old package and build command explicitly. The script checks the recorded Cargo package name. It cannot establish retirement from that name alone.
3. On Windows review the executable and PDB together. On POSIX check executable permissions and separate symbols. Keep partial groups, surprising links, live outputs and files referenced by plans. If a reference must change, follow [the evidence preservation steps](captures.md#preserve-evidence-before-deletion) and probe again. Keep sources, fingerprints, `.d` files, libraries and benchmark evidence.
4. **Top-level debug hard links are protected by default.** If the approved scope includes aliases, add `--include-debug-aliases` to the retired probe. This only admits an unhashed binary's matching top-level links with the same file identities, allowing Cargo's hyphen/underscore spelling. A Windows pair must have both aliases. Count each file once and review every path. Unrelated top-level files are never candidates.
5. For an authorised cleanup, run the verified probe using the active configurations described below. It checks live output identities and skips incremental object scans in this mode. Every retired group requires **two independent reasons** at any selectable age. The six-hour protection still applies.

Use the [retired program commands](../SKILL.md#retired-debug-outputs) for this path. Top-level aliases require the matching option on **both** inspection and verification. Confirm the verified report still lists the intended group.

## Build matrix

All [billboard paths](../../../../crates/bevy_rwr_anim/docs/render-architecture.md#where-skinning-runs) share one build since `bevy_voxel_anim` 0.5.0 (now `bevy_rwr_anim`). For other active Cargo configurations, repeat `--features` and use commas for features enabled together. Check names against the manifests in each worktree.

The verified probe runs locked offline workspace no-run tests, examples, standalone and Bevy-enabled catalogue tests, extra builds, the default build and two dynamic viewer builds. Its **Build verification** table lists each command, total targets, rebuilt targets and elapsed time. Each JSON `builds` record includes `duration_seconds` measured with a monotonic clock. Older reports show `n/a` for missing timings. Inspect the artifact records for target kinds, features, profiles, filenames and freshness. Keep all active configurations, even if they share a top-level executable.

The first dynamic build can relink the viewer. The repeated build should report the viewer executable and zero rebuilt targets. If the tool warns about an unexpected rebuild or missing viewer, investigate and repeat the verified probe before cleanup. The warning also appears when reviewing or applying that report. It does not block the command.

The ordinary incremental probe also reads object files and compares Cargo fingerprints. Allow extra time for large caches. The plain probe skips these reads. Use a fresh **version 3** verified report for cleanup. Earlier reports lack object-owner protection and cannot be reviewed or applied. Review and apply repeat the checks against the saved build records and compare all workspace manifests, including tools outside `crates/`.



## Verify retained builds

Read the removal count, measured free-space change and retained-file verification **before** rebuilding. On any mismatch inspect the survivors first. After a successful cleanup, check the dynamic viewer first.

```text
cargo build --locked --offline --features bevy/dynamic_linking
```

Then repeat the same verified probe for the active configurations with a fresh report filename. Compare the build records and timings. Finish with the dynamic viewer warm and its second build fresh. Report reclaimed space, the largest remaining groups, skipped items, missing sessions and unexpected recompilation or relinking. A warm no-change build measures freshness. Only an actual edit can establish edit-to-run time. Never touch tracked sources to force a rebuild.
