# Refresh the debug profile

Use [the skill's command setup](../SKILL.md) for `$tool`. Prefer [selective cleanup](incremental-caches.md) when space for a second build is limited or preserving warm tests, examples or experimental builds matters.

**Scope.** The refresh covers the whole workspace `target/debug/`, including current and recent artifacts, dependency libraries, incremental sessions, all examples, tests and hard links within that directory. The age and per-ID rules in the selective guide apply to selective cleanup only. Preserve release, historical experiment directories, logs outside debug and the rest of the workspace. Never use an unscoped `cargo clean` for this task.

1. Inspect the profile and check for manually stored inputs or results. Inspect any nonstandard build-script outputs. Keep irreplaceable data out of the replacement scope. Check the [dev alias](../../../../.cargo/config.toml), available space and offline dependencies. Stop builds, close the viewer and pause automatic editor checks where possible. Rust Analyzer can trigger a workspace check after the profile moves. Do not kill editor processes.
2. Preview the exact directory and its measured footprint. Choose a **new** report filename outside `target/`. On Windows with limited space, preview early PDB cleanup. Omit `--pdb-first` to preserve a complete recovery copy until verification.

```text
python "$tool" review-refresh --pdb-first --save experiments/debug-refresh.json
```

3. Check `symbols` and `symbol_bytes` in the report. Early removal covers workspace programs in `debug/build/<package>/<hash>/out` with a matching Cargo fingerprint and sibling EXE. Both the PDB and EXE must be at least 12 hours old and have only one link. Keep the full backup if any listed symbols are needed. Legacy layouts can still refresh with zero early savings. Allow headroom for linking, blocked files and editor activity. Report the recovery trade-off before using the token. Review again if the inventory, eligibility or configuration changes.

```text
python "$tool" apply-refresh experiments/debug-refresh.json --confirm TOKEN
```

4. The tool moves the old profile to `target/.previous-debug` on the same volume. It checks the inventory, removes any reviewed early symbols and verifies survivors before building. **Recovery then excludes those symbols even if the build fails.** Locked offline Cargo runs the normal build once and the dynamic build twice. The final pass must report the viewer and zero rebuilt targets. No window opens. After matching the remaining backup, retained files and manifests, the tool removes the old profile and verifies survivors.
5. Record the before and after sizes, actual free-space change, cold timings, repeat timing, rebuild count and limitations. If needed, run the read-only size probe again. Finish with the dynamic viewer warm. Skip the full verification matrix on this path unless requested. The first subsequent tests, examples or other configurations can rebuild. A fresh no-change build does not measure edit-to-run time.

**Windows locks.** A blocked early PDB stays for the normal removal attempt. During final cleanup the tool skips blocked DLLs and their parents, verifies survivors and moves the residue to `target/.locked-debug-<timestamp>`. Record its path and size. After the owning process exits, inspect remaining files separately before any removal. Never kill the editor or delete folders by wildcard.

**Space and timing reference.** The [first Windows refresh](../../../plans/archive/plan_00021_smart_cargo_target_cleaning.md#stage-8--preferred-debug-refresh) took about eight minutes for both builds. The new debug tree occupied 13.19 GiB of unique data, plus temporary space during compilation. A subsequent dynamic build took 0.41 seconds. Allow for changes in dependencies, linkers and hardware. Cargo can rewrite `.rustc_info.json` and Rust Analyzer can update `flycheck*/stdout` and `stderr` during builds. The tool leaves those files alone and excludes their changes from the retained-file comparison during the rebuild.

**Recovery.** If interrupted, keep both directories. Inspect the error and compare the backup with the reviewed inventory. A failure during removal can leave a partial backup. Never overwrite a recovery copy, assume a partial copy is intact or automatically delete the new build. If the previous profile is intact and restoration is needed, stop Cargo, check the exact paths and identities, move the failed build to a fresh recovery location and rename the complete previous profile back to `debug`. Verify the dynamic build. If the new profile is good, resolve the failure and independently verify any remaining backup before authorising its removal.
