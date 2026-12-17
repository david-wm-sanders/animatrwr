# animatrwr — Organise the CLI around clap subcommands

**Status** — Proposed · Command names and compatibility policy open for review

The [current parser](../../src/cli.rs) combines viewer settings, package discovery, LAB BENCH and Photographrwr in one command. Could clap subcommands make each task easier to discover and prevent invalid combinations simply by limiting which arguments a command accepts?

Keep bare `animatrwr` as the viewer entry point. Sketch the help for `animatrwr render`, `animatrwr benchmark` and `animatrwr packages list`. Compare each with the equivalent invocation today.

## Questions for the first review

- Should the viewer also have an explicit `view` command? How would existing `cargo dev` arguments work?
- Which discovery options belong at the top level? Where should commands share argument groups for rotation, package selection and skeleton overlays?
- Should existing flags such as `--render` remain available during migration? Which scripts, skills and examples depend on them?

Review sample help and error output before choosing a command tree. Preserve exit codes and machine-readable output for automation.
