# <Application> agent guide

<One sentence about the application and its main user task.> Start at [the entry point](<entry-path>) and [architecture decisions](<architecture-path>).

## Current work

| Area | Resume here | Stop condition |
| --- | --- | --- |
| <Area> | [<Next task>](<task-path>) | <Review or blocker> |

For substantial work, keep the handover in the linked task. Record where to resume, the last verified revision and evidence, pending review, one next action and known limits. Keep one current link per area here.

## Ownership

- <Host> assembles <plugins> and owns <adapters>. It depends on <library>.
- <Library> owns <state and operations>. Keep <host concerns> outside it.
- Before changing <feature>, read [its local guide](<feature-path>/AGENTS.md). Check <consumers> when a public contract changes.

## Verification

From the workspace root, use `<focused command>` to confirm <observable result>. Widen to `<consumer or workspace command>` when <condition>. Record prerequisites and checks that could not run.
