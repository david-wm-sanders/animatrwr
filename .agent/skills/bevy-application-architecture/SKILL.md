---
name: bevy-application-architecture
description: Design a Rust and Bevy workspace or trace a control across plugins, Enhanced Input, Feathers, typed Fluent translations and saved preferences. Use when starting an application or changing how these layers interact.
---

# Bevy application architecture

Start with one observable behaviour. Identify which code owns it, which inputs can request it and how to tell when the change takes effect. Read the reference for the task at hand.

| Task | Start here | First decision |
| --- | --- | --- |
| Create a workspace | [Workspace patterns](references/workspace.md) | Does any code need an independent consumer or dependency boundary? |
| Copy or upgrade the starter | [Distribution and maintenance](references/maintenance.md) | Which toolchain, dependency versions and targets have been verified together? |
| Add a control | [Enhanced Input](references/enhanced-input.md) and [Feathers](references/feathers-ui.md) | Is this a command, a held action or an editable value? |
| Add a locale | [Localisation](references/localisation.md) | How does the build discover the catalogue and how does the running app select it? |
| Persist a preference | [Settings](references/settings.md) | What changes immediately, what can be cancelled and what survives restart? |
| Diagnose an input conflict | [Input trace](references/enhanced-input.md#trace-one-frame) | Which context owned the key when the action fired and when it was consumed? |

For a new project, assemble the smallest working path before adding another plugin. For an existing one, inspect the manifests, lockfile, enabled features, plugin registration, system ordering and nearby tests. Follow the project's conventions. Keep a migration separate from an unrelated feature.

Consult [plugin contracts](references/plugin-architecture.md) when ownership crosses a boundary. Choose a [verification level](references/testing.md) that observes the behaviour. Use [control.rs](examples/control.rs) for plain Rust decisions or the [standalone workspace](examples/foundation/README.md) for a tested Bevy schedule and desktop build. Check the host's versions before adapting either example.

When asked for agent guidance, adapt the [root](templates/root-AGENTS.md) and optional [feature](templates/feature-AGENTS.md) templates. Replace every placeholder, check the links from their installed locations and preserve existing instructions.
