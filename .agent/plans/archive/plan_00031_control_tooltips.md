# animatrwr — Keep control help near the active button

**Status** — Complete · All five stages approved · Baseline `f213c8b`

| Stage | Task | Status |
| --- | --- | --- |
| 1 | [Separate help and notices](#stage-1--separate-help-and-notices) | Complete |
| 2 | [Anchor help to toolbar groups](#stage-2--anchor-help-to-toolbar-groups) | Complete |
| 3 | [Handle crowded layouts](#stage-3--handle-crowded-layouts) | Complete |
| 4 | [Refine motion](#stage-4--refine-motion) | Complete |
| 5 | [Verify both views](#stage-5--verify-both-views) | Complete |

## Stage 1 — Separate help and notices

- [x] Keep one [popup](../../../src/plugins/viewer/ui/tools/popup.rs). Anchor help to the hovered or keyboard-focused button through the fade. Keep notices and errors centred at 20% of viewport height with their existing priority and timing.

## Stage 2 — Anchor help to toolbar groups

- [x] Set placement on each [panel](../../../src/plugins/viewer/ui/tools/layout.rs). Place help left of the top panel, left of the active row on the right rail, above the active playback button or above the right edge of the bottom corner group.

## Stage 3 — Handle crowded layouts

- [x] [Measure after layout](../../../src/plugins/viewer/ui/tools/placement.rs). Allow 12 logical pixels around the viewport and panels. Choose the nearest clear position or minimise overlap when space runs out.

From the workspace root, `cargo fmt --all --check`, `cargo check --locked -p animatrwr --all-targets` and `cargo clippy --locked -p animatrwr --all-targets -- -D warnings` passed. `cargo test --locked -p animatrwr --lib --quiet -- ui::tools ui::search` passed 42 tests with one ignored. The full `cargo test --locked -p animatrwr --lib --quiet` run passed 133 tests with five ignored.

Tests used supplied bounds for 800×600 and 2× scale. Stage 5 covers the full visual checklist.

### Review follow-up · Based on `5504217`

- [x] Keep an active camera right-drag going across toolbar panels and suppress mouse hover help until release. Preserve keyboard focus, notifications and wheel handling. A fresh press over a panel leaves the camera alone.

The headless regression test crosses a control, holds the drag, releases over the button and presses again. `cargo test -p animatrwr --locked --lib --quiet` passed 134 tests with five ignored. Formatting and strict application Clippy passed. The user approved the drag fix after running `cargo dev`.

## Stage 4 — Refine motion

- [x] Ease help 6 logical pixels away from the active group over 120 ms. The top panel and right rail slide help left. The dock and corner group slide it up.
- [x] Refresh the text and three-second timer when moving between buttons in the same panel. Skip the entrance while help is visible, including during the brief fade across a gap. Replay it on a different panel or after the previous tooltip disappears.

Based on `f63f3f0`. Notifications and errors retain their 7 px upward entrance and existing deadlines. `cargo fmt --all --check` and `cargo clippy -p animatrwr --locked --all-targets -- -D warnings` passed. `cargo test -p animatrwr --locked --lib --quiet` passed 135 tests with five ignored. The [headless tests](../../../src/plugins/viewer/ui/tools/tests.rs) check motion at 0, 60 and 120 ms, pointer gaps, keyboard focus changes, re-entry after fading and screenshot feedback. The user approved the motion after running `cargo dev`.

## Stage 5 — Verify both views

- [x] Check hover, Tab and Shift+Tab, camera drag suppression, help timing and translated disabled reasons. Keep Search hovered while switching to LAB BENCH and verify the expanded title changes without restarting the timer.
- [x] Check placement across all four groups. Supply 800×600 and 1600×900 bounds at 2× scale while Search stays hovered. Verify the panel and caption move together.
- [x] Check F12 availability, screenshot feedback, package rejection, retry and error expiry. Confirm grid mode restricts search to clips and blocks capture.
- [x] In fullscreen (`cargo dev`) and expanded text (`cargo dev -- --window-size 800x600 --language en-XA`), hover and Tab across groups in both views. Resize with help visible and check wrapping, clipping and disabled explanations. In single view check F12 and package errors stay centred at 20% height.

### Stage 5 results · Based on `fffd17c`

The [tool tests](../../../src/plugins/viewer/ui/tools/tests.rs) exercise the viewer hierarchy with supplied layout bounds. The [picker tests](../../../src/plugins/viewer/ui/search/picker_tests.rs) use incompatible fixture packages to verify feedback. Headless tests do not show actual text wrapping or window resizing. The user signed off Stage 5 and approved archiving the plan.

| Command | Result |
| --- | --- |
| `cargo fmt --all --check` and `cargo clippy --locked -p animatrwr --all-targets -- -D warnings` | Passed |
| `cargo test --locked -p animatrwr --lib --quiet -- ui::tools ui::search f12_respects` | 46 passed, one ignored |
| `cargo test --locked -p animatrwr --lib --quiet` | 136 passed, five ignored |
| `cargo test --locked -p animatrwr --lib --quiet -- --ignored installed_switch_cycles installed_catalog_and_grid` | Both passed, including ten cycles through vanilla.winter, ww2_base and vanilla |
