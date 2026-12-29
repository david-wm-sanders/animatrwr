# Present an action with Feathers

Assume a host with Feathers, UI rendering, picking, focus traversal and a font. Use one focusable button for the action. Put its translated label and key badge inside the caption. Give the button a translated accessible name.

In `src/ui/playback.rs`, insert a decorative scene with `@badge()` in the caption. This illustrative fragment assumes the Bevy prelude and scene notation. Substitute the effective binding when shortcuts are configurable.

```rust
fn badge() -> impl Scene {
    bsn! {
        Text::new("Space")
        Pickable::IGNORE
    }
}
```

An `Activate` observer should accept only enabled buttons and forward the intent through [the input route](enhanced-input.md). Derive the label, tooltip and enabled state from the result. Keep keyboard focus when refreshing existing text.

**First check.** [button_offers_next_action](testing.md#run-the-example) starts with Pause and expects Resume after one change. In the host, click the badge, then Tab to the button and press Space. Each gesture should toggle once. A dead badge area suggests a child picking target. A double toggle suggests a second handler. Test disabled activation with a widget event as well as the pointer.

On modal open, remember focus, move it inside and block underlying controls. On close, restore the previous target if still valid. Revalidate queued actions in the same update.
