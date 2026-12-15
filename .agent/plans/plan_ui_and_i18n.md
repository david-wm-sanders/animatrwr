# animatrwr — Viewer UI and i18n at a glance

Follow the [viewer stages (U)](plan_viewer_ui.md) and [internationalisation stages (I)](plan_i18n.md) together. Start with U1 and I1 in either order. At each checkpoint A–G, update the [shared schedule](plan_viewer_ui.md#shared-delivery-schedule), record evidence in both review logs and pause for approval.

```mermaid
flowchart TD
    U1["U1 · Fullscreen and window sizing"] --> A["A · Review both foundations"]
    I1["I1 · Typed Fluent setup"] --> A
    A --> U2["U2 · Feathers theme and BSN scenes"]
    A --> I2["I2 · Language selection and translated tooltip"]
    U2 --> B["B · Try the coloured-bone button and C shortcut"]
    I2 --> B
    B --> U3["U3 · Shared actions and focus"]
    U3 --> I3["I3 · Bind actions and state to typed messages"]
    I3 --> C["C · Review U4 icon prototypes in both languages"]
    C --> D["D · U4 icons and U5 HUD with I4 controls and help"]
    D --> E["E · U6 search with I4 picker and package messages"]
    E --> I4["Finish I4 · Notices and benchmark progress"]
    I4 --> F["F · Stress-test U7 layouts with I5 expanded text"]
    F --> G["G · U7 regression checks, I5 validation and documentation"]
```

**Stages that span reviews** — Prototype U4 at C and finish it at D. Translate each surface in I4 as it lands from D through F. Use F for visual checks and G for final verification, then archive all three plans together after sign-off.
