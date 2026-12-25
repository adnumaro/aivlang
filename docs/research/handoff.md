# Agent handoff

The user gives the product requirement. The agent owns implementation and verification. Keep the approved policy, oracle, identity issuer and release authority under independent control. This is the live guide to the development snapshot.

## Read the minimum

Start with the [claim and its control](evidence.md#which-objectives-have-evidence). For a compiler change, try to distinguish the published compiler and an incorrect variant using a fixed expectation. Check both directions of error. For a live service, compare private outcomes and durable changes with the expected HTTP response. A 403 alone does not establish why a request failed.

For a performance change, use [the contention procedure](evidence.md#project-contention). Distinguish fewer database statements from fewer rows or less time. Recheck a stale version near the end of a shuffled batch and replay on the other listener.

For a capacity requirement, decide whether it limits records or the sum of one field. Read [the two contracts](records.md#count-records-or-units) before deployment. Review `x-aiv-requires` as a necessary condition on new updates. Test actual access and recovery on the live service. Omitted metadata means unknown.

For [record operations](records.md), read `examples/records` and ask only for the relevant `aivk teach --records` topics. Check both the current actor and the prior author. Freeze the parent contract, rule snapshot and defaults. Run `just test` for the races and `just records-bench` for evolution. Existing [document moves](rebalance.md) apply to a different profile.

For [network deployments](transport.md), verify both the client-facing authority and the upstream PostgreSQL certificate. Exercise the restart path with `just remote-check`.

For [online moves](rebalance.md) read `packages/server/move.hrl` for local authority, `packages/server/rebalance.hrl` for the restart protocol and `packages/server/transfer.hrl` for the authenticated copy. Keep the primary set fixed. Run `just moves-check` and inspect `audit --active` before trusting an assignment. A release with an unactivated destination needs the controller to resume.

For storage changes, distinguish [a page proof](indexes.md), [a stopped split on one primary](repartition.md) and [placement in a fresh distributed namespace](shards.md). Check the generation of both contracts before rollback. Use the full set of service URLs for cluster evidence. Keep deployment credentials outside the serving environment.

For list changes choose [one project revision](related.md) or [independent documents](documents.md) before writing a vote. Ask for `aivk teach --related` or `--documents` and add `--collaborate` only for shared editing. Recheck access, replay scope and storage identity whenever a relationship changes.

For foreign calls, use `aivk teach --beam` and inspect the [release policy](external.md). Keep the approved policy unchanged during an author task. For HTTP creation check whether the service uses [operator-assigned keys](collection.md) or [per-owner slots](owned.md).

```sh
just brief
just chapters
just chapter changelog 0.3.0-dev.29
just chapter roadmap 0.2
just chapter language
```

`just chapter` accepts a chapter ID and an optional unique heading prefix. The offline book contains the same chapters. Read the `aiv-state` JSON at the top for the version, summary, paths and IDs. Each live chapter is an `article[data-live]`. Source files live in `details[data-path]`. The earlier studies through dev.11 are folded into one historical section. Their syntax, setup and results belong to those snapshots.

## First session

Read `aiv.toml` first. Aiv has [one syntax](reference.md#functions-and-decisions). Check a scoped reply with `aivk fill`. Use `aivk teach --error P007` for rejected spellings and `aivk teach --pipe` only for a complete chain.

For one resource with a pure write vote and named calculations, ask for `bin/aivk teach --service --encryption`. The [short form](web.md#start-with-two-modules) derives the module graph. Freeze the [query selections](web.md#generate-the-query-record) with the manifest and domain before editing any bodies. Compare the generated API, field lists, access policy and stored shape before activation.

For a finite decision begin with `bin/aivk teach --decide`. Prefer a [reviewed change](reference.md#generate-an-exact-change) over asking an agent to reproduce the truth table by hand. Keep `--invariants FILE` fixed. A controller needs the complete preview. A model checking progress can request `--brief`. Check the first uncovered case and run an independent reference before trusting a retained rule.

For a change of compiler, keep the exact binary under reviewer control. The [source identity](reference.md#which-kit-issued-a-ticket) can invalidate edits even if the package version is unchanged. Review the previous decision before requesting a new revision. A source fingerprint cannot confer approval.

1. Read [setup](../../README.md) and build with `just build`. Check the [example](../../examples/review/aiv.toml) with `bin/aivk check examples/review`. Use [the changelog](../../CHANGELOG.md) to identify changes since your last snapshot.
2. Identify one acceptance case that would fail today and one valid control that should keep working. Write down what the independent observer must see even if the implementation reports success.
3. For an existing operation, use `describe`, `discover` or `ticket` on the checked project. Use `teach` only for missing syntax. For a new document contract, [review decisions](advice.md) before deriving the service. Refuse an unsupported policy instead of granting extra authority to satisfy it.
4. Compare a changed product contract with the independently approved baseline using `aivk advise NEW --against OLD --strict --json`. Check each scope. Check `email_delta`, `document_delta` and `decision_delta` separately. A mixed approval change has two witnesses. An unchanged approval count can accompany wider disclosure. Read [the policy examples](advice.md#distinguish-two-policies) for these fields.
5. After the change, inspect [impact](impact.md). A shorter reading list never permits skipping verification. Compare the observed state and receipts. Check denial, retry, revision changes and failure before and after commitment.

## Ownership map

For service manifest changes, use `aiv_transition::manifest`. It normalizes the module graph, query selections and [approved read roles](access.md#group-approved-reads-by-role) before project or migration checks. Deserializing the normalized Rust `Manifest` directly skips those checks. Hold SQL visibility and each collection writer fixed independently. Compare the effective grants and generated host with `just acceptance`.

| Change | Read first | Check |
|---|---|---|
| Syntax or type inference | [Canonical forms](../../tools/cli/src/equations/canonical.rs), [chains](../../tools/cli/src/equations/chain.rs), [parser](../../compiler/core/src/parse.rs), [project](../../tools/cli/src/project.rs), [reference](reference.md) | `just aiv-check` and `just core-test` |
| Effects or authorization | [Effect analysis](../../tools/cli/src/effects.rs), [access checks](../../tools/cli/src/access.rs), [runtime](../../packages/server/access.hrl) | `cargo test --locked --test advice --test protocol` plus authenticated PostgreSQL cases |
| Agent guidance | [Lessons](../../tools/cli/src/teach.rs), [signatures](../../tools/cli/src/describe.rs), [type search](../../tools/cli/src/discover.rs) | `just aiv-check` and `just cold-check` |
| Live editor | [UI](ssr.md), [Aiv decisions](../../packages/ui/src/live.aivl), [reader](../../packages/http/ssr_sync.hrl) | `just editor-check` and `just live-check` on a disposable primary with Chromium |
| HTTP applications | [Service](web.md), [compiler](../../tools/cli/src/web.rs), [transport](../../packages/http/web.hrl) | `just tasks-check` and the live [query tests](../../tools/cli/tests/access_postgres/query.rs) |
| Data or delivery | [PostgreSQL](../../tools/cli/src/database.rs), [catalog](../../packages/postgres/src/policy/catalog.rs), [worker](../../packages/server/dispatch_pool.hrl) | `just test` with disposable PostgreSQL, then targeted recovery trials |
| Product intent | [Example requirement](../../examples/review/product.toml), [advisor](../../tools/cli/src/advice.rs), [generator](../../tools/cli/src/derive.rs) | Run `just acceptance` for public controls. Verify the approved revision separately and run independent behavior cases |
| Release | [Changelog](../../CHANGELOG.md), [sources](changelog.md), [generator](portal/pack.mjs) | `just docs` and `just docs-check` from a clean checkout |

## Next assignment

Before editing a Boolean decision, ask the reviewer to fix the baseline and [expected rows](reference.md#authorize-one-exact-change) independently. Verify the approved change and compare invariant behavior to a separate reference. A green change check alone preserved eight bad approvals in the [finite control](evidence.md#what-an-approved-change-can-miss).

For a pure Boolean edit, use [`witness`](reference.md#compare-a-boolean-decision) on frozen projects. Check both directions. Keep a separate expected outcome. For a service, [collect evidence](evidence.md#collect-a-record) with a retained base. A missing live check must remain visible. Inspect [the inbox](dispatch.md#inspect-without-delivery) without advancing work before any repair.

Start from [0.2 acceptance](roadmap.md#0-2-authority-and-acceptance). The host retains draft authorship across transfer and binds receipts to the authenticated actor. Activate [the private directory](access.md#activate-a-directory) with `grants --expect 0` on a new guarded ledger. A guarded ledger of 0.2.0-dev.15 requires `deploy --upgrade-access` while stopped. Audit the epoch. Test an issuer disconnect and a change of policy across two hosts. Keep user identifiers stable and non-reassignable.

Calibrate the [observer](../../bench/observer/README.md) with `just observe` and the [shared host](../../bench/vote_host/README.md) with `just vote-host`. Then test an unseen product change under the [evaluation plan](roadmap.md#what-would-change-the-investment). Freeze the package before revealing cases. Preserve failures, clarification requests, tool and repair costs and evidence of unintended effects. A short accepted example cannot justify a new language.

## Keep the guide current

Edit the affected pages of the [documentation](../guide/README.md) and their examples beside the code. The chapters of this book that say how to build and run something are frozen, and their first lines name the guide to change. Update the live summary, roadmap and version entry with the change, evidence, remaining risks and next falsifiable test. Use [the admission questions](principles.md) for a new mechanism. Keep older results attached to their original versions. Keep private applications, real identities and credentials outside the public tree. Only release the generated HTML with its matching checksum.
