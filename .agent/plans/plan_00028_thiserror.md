# animatrwr — Adopt thiserror across the workspace libraries

**Status** — Proposed · Scope and migration order open for review

Can callers distinguish a missing package from a malformed model without parsing an English error message? Adopt `thiserror` across `rwr_data`, `rwr_catalog`, `bevy_rwr_assets` and `bevy_voxel_anim`. Give each crate ownership of the failures it can explain.

Start with [rwr_data’s existing error enum](../../crates/rwr_data/src/error.rs). Compare derived and handwritten implementations for the same invalid XML. Then trace a failure through [package loading](../../crates/rwr_catalog/src/packages.rs) to see where conversion to `String` loses useful context.

## Questions for the first review

- Which errors need distinct variants so callers can recover? Where is an existing dependency error sufficient?
- How should paths, package keys and record indices travel alongside the underlying cause without repeating details in terminal output?
- Which public signatures would change? How would the viewer, Photographrwr and `hollowrwr` migrate?

Agree on one representative error chain and its expected diagnostics before planning the remaining conversions.
