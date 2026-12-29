# <Feature> agent guide

Start with [workspace guidance](<relative-root>/AGENTS.md). This feature owns <state or behaviour>. The host supplies <prerequisites>.

## Contract

- Register <public plugin or entry point>. See [Rustdoc source](<api-path>) for supported types and [architecture notes](<decision-path>) for the trade-off.
- <Producer> writes <state or message> during <schedule and set>. Read it in <consumer> after <boundary>. Preserve <invariant> even when <edge case>.
- Keep <implementation details> private. Inspect <consumer locations> if <public type, timing or behaviour> changes.

## First check

From <working directory> run `<nearest test command>`. Expect <result>. If <failure symptom>, inspect [the writer](<writer-path>) and [consumer test](<test-path>) first.
