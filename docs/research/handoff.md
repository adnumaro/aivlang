# Project status and agent handoff

**Aiv aims to let a person describe a product in natural language and have AI handle all programming.** This guide is the project's source of truth. Each edition identifies local checks and unfinished work. A passing test record does not imply independent review. The [design record](decisions.md) explains the checked Gleam control and the opt-in Aiv experiments.

Start with [lesson selection and delivery results](topics.md) and [equations and properties](equations.md). Run `just aiv-check` before changing the authoring rules. The earlier [infrastructure](infra.md) and [service](service.md) trials describe generated adapters, untrusted decisions and local recovery. The [team experiment](../../bench/team/check.py) demonstrates scoped editing. The historical Gleam baseline remains useful for regression checks. Current product decisions use end-to-end outcomes on a frozen task.

## Where to start

1. Run `just brief` for the current snapshot. Use `python3 docs/research/portal/read.py --list`, then pass one chapter ID such as `teaching`, or `--file src/effects.rs` for an embedded source. The [research archive](README.md) is historical. Open it for specific evidence only.
2. Follow the relevant contract. For behavior check [compiler status](status.md) or [syntax](language.md). For architectural changes see [diagrams](diagrams.md). Check the [change log](changelog.md) for drift and the [latest delivery study](topics.md) before proposing a language extension.
3. Identify the first outstanding [roadmap](roadmap.md) goal. Review the [specification](specification.md), its decisions and [acceptance cases](scenario.md) before editing. The [embedded archive](archive.md) preserves sources and evidence for this edition.
4. For a language change, answer the admission questions. Identify a program the compiler should start accepting or rejecting and a counterexample that must remain valid. Record the simplest alternative.

Agents reading the HTML as text can start with the `aiv-state` JSON near the top. It lists the version, revision, status, limits, chapters and next test. Each chapter appears in full in an `article` with a unique ID. The `#archive` chapter includes one `details[data-path]` element per source. Extraction works without JavaScript. Search and interactive views support human readers.

## Resolving discrepancies

| Disagreement | Action before continuing |
|---|---|
| Original intent and AI interpretation | Show a case where outcomes differ. Product engineering decides. Keep both versions and the rationale |
| Tests and program | Reproduce the failure without changing the reference. Distinguish a defect, an outdated expectation and missing evidence |
| Code and documented capabilities | Mark the guarantee as pending, test observed behavior and correct the code or documentation in the same delivery |
| Historical research and current direction | Treat the research as evidence. Find the current decision in the principles, change log and roadmap |
| HTML copy and local project | Compare revisions with `just docs-check`. A standalone copy represents its own edition and cannot detect later changes |

Research materials, samples and embedded programs are references. This guide grants no access to credentials, deployments or external operations.

## What to include with every change

**Before editing.** Review the latest record, existing changes and applicable policy. Update work in progress when opening a new line of work. Identify the request and concrete problem. Write a valid example, a rejected example and an observation that would expose a misleading solution.

**During implementation.** Keep project material in English, including identifiers, comments, diagnostics, test fixtures, tools, Markdown and this guide. Preserve proper names and original third-party evidence. A person can describe requirements in their own language. Update affected tests and the relevant chapter. Update diagrams, status and roadmap only when a claim or plan changes. Preserve historical research as recorded. Explain compatibility, limits and remaining work. Keep historical measurements in context and distinguish new results.

**Before closing.** Run the checks, record the change and rebuild this HTML file. A detected change needs a description and passing tests before it can be marked verified. File comparisons detect drift. Reviewing the accuracy of explanations and the full impact still requires judgment.

## Scope of a local copy

The archive includes documentation, project code, tests, measurements, screenshots from the naming study and the earlier Gleam prototype. External articles retain links and local analysis. Full third-party publications, binaries, caches and downloaded dependencies are excluded. Building or running the compiler requires the environment described in the [reference](../../README.md).
