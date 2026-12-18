# animatrwr — Keep control help near the active button

**Status** — Stages 1–3 implemented · Awaiting visual review · Baseline `f213c8b`

| Stage | Task | Status |
| --- | --- | --- |
| 1 | [Separate help and notices](#stage-1--separate-help-and-notices) | Complete |
| 2 | [Anchor help to toolbar groups](#stage-2--anchor-help-to-toolbar-groups) | Complete |
| 3 | [Handle crowded layouts](#stage-3--handle-crowded-layouts) | Complete · Review |
| 4 | [Refine motion](#stage-4--refine-motion) | Pending |
| 5 | [Verify both views](#stage-5--verify-both-views) | Pending |

## Stage 1 — Separate help and notices

- [x] Keep one [popup](../../src/plugins/viewer/ui/tools/popup.rs). Anchor help to the hovered or keyboard-focused button through the fade. Keep notices and errors centred at 20% of viewport height with their existing priority and timing.

## Stage 2 — Anchor help to toolbar groups

- [x] Set placement on each [panel](../../src/plugins/viewer/ui/tools/layout.rs). Place help left of the top panel, left of the active row on the right rail, above the active playback button or above the right edge of the bottom corner group.

## Stage 3 — Handle crowded layouts

- [x] [Measure after layout](../../src/plugins/viewer/ui/tools/placement.rs). Allow 12 logical pixels around the viewport and panels. Choose the nearest clear position or minimise overlap when space runs out.

From the workspace root, `cargo fmt --all --check`, `cargo check --locked -p animatrwr --all-targets` and `cargo clippy --locked -p animatrwr --all-targets -- -D warnings` passed. `cargo test --locked -p animatrwr --lib --quiet -- ui::tools ui::search` passed 42 tests with one ignored. The full `cargo test --locked -p animatrwr --lib --quiet` run passed 133 tests with five ignored.

Tests used supplied bounds for 800×600 and 2× scale. Check actual text fit and placement in the viewer before refining motion.

## Stage 4 — Refine motion

- [ ] After review, try a 6 px entrance away from the active group. Avoid replaying the full entrance when moving between adjacent buttons.

## Stage 5 — Verify both views

- [ ] Check hover, Tab, resize, long translated help, disabled controls, F12 and package errors in single view and LAB BENCH where available. Include `cargo dev -- --window-size 800x600 --language en-XA` and normal fullscreen.
