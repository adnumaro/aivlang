# Change history and evidence

Read the [Aiv changelog](../../CHANGELOG.md) for the canonical record by version. The [current product guide](current.md) explains the supported language, examples, limits and roadmap. Update the changelog once at the repository root. This page explains the evidence that supports it.

## How to read the historical records

- The [earlier history](history.md) explains the original prototype and why the compiler began checking architecture and effects. The [first status report](../status-0.1.0.md) breaks down the 30 original tests by unit, CLI and BEAM execution.
- The [archived release ledger](releases.json) contains 18 records from 0.1.0 through 0.2.0-dev.11. One package version may cover multiple entries. Each entry contains an explanation, a path and content fingerprint, changed paths, documentation chapters and recorded test names. Its `revision` is a snapshot fingerprint. Use the short Git identifiers in the canonical changelog to locate repository commits.
- Entry 8 brought compiler and support-crate tests into the workspace total. Directly comparing that count to an earlier Kit-only run would overstate the growth of Aiv-specific coverage. A successful replay confirms recorded observations, including failed submissions. A new model trial needs its own inputs and evidence.
- Historical files describe their original tools and adapters. For a deleted file, inspect the corresponding checkout with `git show COMMIT:path/to/file`. The interactive guide embeds the current copy of surviving sources. Its downloadable HTML and SHA-256 digest belong to one rendering.

## Maintaining the guide

Edit [the current chapter](current.md), relevant technical notes, source and tests together. Preserve failed attempts and distinguish measured behavior from proposals. Check the [current recipes](../../justfile) with `just --list`. Archived recording and watcher recipes have been retired.

1. Run `just brief` for a short introduction and `just build` for the compiler.
2. Run `just docs` to regenerate the interactive guide and its tracked digest. Direct edits to the generated HTML disappear on regeneration.
3. Run `just docs-check` to compare a fresh rendering with the digest and any existing local HTML. Use `just test` with disposable PostgreSQL for the workspace checks. Replay the saved author responses at [its tag](../../bench/README.md#replay-an-old-trial).

A local digest can detect drift in a checkout. Someone who can replace both the sources and the digest can change the reference. Keep acceptance evidence and authority to publish under independent control.
