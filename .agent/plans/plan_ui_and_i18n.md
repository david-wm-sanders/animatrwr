# animatrwr — Viewer UI, Enhanced Input and i18n at a glance

[Enhanced Input (E)](plan_enhanced_input.md) owns bindings and contexts. [Feathers UI (U)](plan_viewer_ui.md) displays and activates those actions. [Fluent (I)](plan_i18n.md) supplies their descriptions. Start with the U1 baseline, then install E1 before wiring F11. I1 can proceed independently.

```mermaid
flowchart TD
    U1["U1 · Record baseline"] --> E1["E1 · Install Enhanced Input"]
    E1 --> A["A · U1 window modes and F11, I1 Fluent smoke test"]
    I1["I1 · Typed Fluent setup"] --> A
    A --> E2["E2 · Define the colour action"]
    E2 --> U2["U2 · Feathers bone button and C badge"]
    E2 --> I2["I2 · Language selection and tooltip"]
    U2 --> B["B · Try one translated action by key and click"]
    I2 --> B
    B --> E3["E3 · Contexts, dispatch and benchmark transitions"]
    E3 --> C["C · U3 focus, I3 messages and U4 icon prototypes"]
    C --> D["D · E4 viewer and camera actions with U4–U5 controls and I4 labels"]
    D --> E["E · E5 modal input, U6 picker and I4 search text"]
    E --> F["F · E6 focus tests, U7 layout checks, I4 notices and I5 expanded text"]
    F --> G["G · E7, U7 and I5 verification and documentation"]
```

At each letter, update the [shared schedule](plan_viewer_ui.md#shared-delivery-schedule), record evidence in all three review logs and pause for approval. Migrate each command alongside its widget and translation. Remove the old input reader as each binding goes live. Archive all four documents together after G.
