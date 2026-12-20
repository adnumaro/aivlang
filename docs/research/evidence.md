# What the trials establish

These are development observations from 20 December 2026. The strongest result concerns a specific denied operation, durable state and retry. The evidence still cannot establish that an agent can replace an entire backend at lower cost. The two application exercises used synthetic data outside this repository on intermediate dev.15 builds. Their measurements predate the final change to draft authorship.

## Checking the reported change

**Dev.16, offline.** `just acceptance` replays the following public fixtures with a cached compiler toolchain and local OTP. All checks use synthetic inputs.

| Question | Check | Limit |
|---|---|---|
| Can different Kit inputs share a version? | [Earlier dev.15 controls](../../tests/kit_revision.rs) returned C006 and S004 after adding the source fingerprint. The generated artifact stayed identical. | A source change can invalidate a pin even if behavior is unchanged. |
| Will review flag newly disclosed data, uses, weaker approvals and removed sections? | [43 comparisons](../../tests/review_delta.rs) in both modes. Eighteen blocked under strict review. An additional mixed change failed ordinary review. | Inputs are declared policies. |
| Do the reported reader changes happen in the emitted filter? | [Three services](../../tests/role_filter.rs) yielded six directed comparisons. The 24 reported changes matched all observed changes across 36 field decisions. | The probe runs the policy and filter extracted from the compiled service. It skips identity lookup and persistence. |
| Does the declared text policy match a finite reference? | Four profiles and 376 votes, detailed below. | An accepted specification can still encode the wrong choice. |
| Can a ticket carry the previous queue policy? | [Four real entry points](../../bench/priority/README.md) with the same wrapper gave 0, 11, 10 and 1 disagreements over 322 cases. | Public regression fixtures with a locally pinned reference. |
| Do retries and grants interact as expected? | [An Aiv reference](../../tests/access_offline.rs) and the guarded path agree on 4,000 in-memory decisions. | No SQL lock, process crash or revocation timing in this test. |

## Comparing actual votes

The [compiled comparison](../../tests/vote_delta.rs) reads the constructor descriptions and loads each generated package into a separate BEAM instance. It tests two status tags and all 36 pairs of text representatives per package. A bidirectional comparison records where the new vote opens or closes a case. Moving the blank check between title and content can do both. The first witness follows enumeration order.

Two negative controls limit any conclusion. Raising the quorum changes the access policy outside the vote. Rejecting only the title `"Z"` changes a decision outside this finite grid. Both can preserve every observed vote. A matching grid never approves a change.

## Replacing one vote under the same host

The [paired control](../../bench/vote_host/README.md) compiles four predicates with stock Gleam and adapts only the module name expected by the package. It reopens each package and checks the launch options and every other module byte for byte. It checks the original and adapted Gleam decisions separately. The three whitespace-aware controls use the same runtime text helper as Aiv.

The first development run used Gleam 1.19.2, OTP 29 and an intermediate dev.16 Kit with SHA-256 `9ace0f9a15eca0102ac5c4cd6ac0eb0f60d3228fd054ef2226a6c24a1d40d051`. It compared 72 cases for each predicate. The four acceptance counts were 50 for nonempty fields, 30 for a nonblank title, 30 for nonblank content and 18 for both nonblank. There were no disagreements across the 288 pairs. A control that dropped the content check accepted 10 extra inputs.

This makes the competing explanation stronger. For these decisions the host can use either implementation. `just vote-host` calls pure functions directly. It measures neither safety under arbitrary user code nor the success rate or cost of independent authors. Keep the host fixed when testing an unseen requirement.

## Testing the observer

The [public calibration](../../bench/observer/README.md) compares wire response, private outcome and exact encrypted ledger changes. `just observe` uses a fresh PostgreSQL 19 cluster. Across 11 declared steps, the review case ended with two authenticated rows and the reset case with zero. Each commit also triggered an immediate full read and retry. The [negative controls](../../tests/observer/cases.rs) include a spurious write on replay, a response with an extra private field, a denial caused by an unavailable host and malformed evidence. The public cases remain visible to the implementer. Keep the next requirement and its acceptance cases under independent custody.

## Checking both directions of an approval change

The [comparison](../../src/advice/comparison.rs) looks for an approval that becomes allowed and one that becomes denied. For each direction it examines only the vote count required by the rule that allows the draft. Remove any votes that this rule ignores, then drop surplus votes. Keep one independent voter while repetitions remain. At fixed freshness, removing votes cannot turn a denial into approval in this model.

The [reference check](../../src/advice/comparison/tests.rs) independently enumerates 8,196 voting states. It varies independent votes, repeated votes from an existing independent voter, one possible author vote and whether the votes are current, with at most 64 total ballots. Each of the 65 thresholds combines with three independent switches for 520 policies. The test compares all 270,400 ordered policy pairs. It verifies the existence, validity and smallest ballot count of the witness in each direction. The result applies only to these declared rules. Weighted votes, individual timestamps, recipient delivery and live authorization are outside the model.

## What counts as text

**Dev.16, offline.** The same request asked for a nonblank title and terms. Four structured specifications passed generation and verification. The [test](../../tests/derived_text.rs) then ran each generated rule against a [separate Aiv model](../../tests/fixtures/derived_text_oracle.aivl). It used all 36 pairs drawn from the empty string, one and two spaces, `"A"`, `" A "` and `"0"`.

| Fields in `reject_blank` | Disagreements with the request in 36 pairs |
|---|---:|
| Neither (default) | 16 |
| Title only | 6 |
| Content only | 6 |
| Both | 0 |

An initial implementation using OTP 29 trimming accepted a nonbreaking space and an em space. The revised predicate fixes its own whitespace set. Each profile adds 58 probes covering all 25 whitespace scalars, mixed whitespace, two invisible non-whitespace characters and a padded digit in either field. All 376 votes matched their respective structured choices and preserved the decoded string. This measures a pure decision before persistence. Only the last profile matched the original 36 expectations. The oracle is public and the corpus is finite.

## A small bilingual publication service

A reviewer can publish an approved draft without sending hidden fields. One Aiv rule checked required translations, text lengths, ordered steps and ranges. A separate Aiv application produced expected decisions. A harness operated local BEAM processes, PostgreSQL and failure timing.

| Probe | Observed outcome |
|---|---|
| Two runs with fresh identities and schemas | Each matched 135 HTTP responses, including 20 denials |
| Same draft request submitted 48 times | One stored draft revision |
| Same publication requested 48 times | One new published revision |
| Raise required reviews from two to three | An existing receipt survived. A fresh publication required the extra approval |
| Kill after observing commitment without consuming the reply | A retry recovered the original receipt |
| Rotate encryption and recover pending work | Five audited revisions, two publications and two distinct local inbox markers |

With o200k_base the application rule fell from 351 to 298 tokens. The manifest grew from 122 to 155. The domain stayed at 108. The combined source fell from 581 to 561, about 3.4%. This excludes setup, implementation attempts, host development, deployment and independent tests. The observed end-to-end benefit is still unknown.

## A larger graph editor

The editor exercised graph editing, diagnostics, undo, playback and publication. Persistence required a separate typed representation because nested payload unions exceeded the storage codec. The earlier 48 checks passed. Eleven of 15 existing modules stayed unchanged. The new project used 16 modules and 113 functions. Source plus manifest grew from 9,770 to 9,966 tokens, about 2%.

- A 50,000-node chain ran **in memory**. A separate 2,000-node chain with 1,999 edges was persisted, published and read back for full equality.
- Twenty-four matching publications across two processes returned one distinct receipt. A new process recovered it. Revocation then denied reads and replay.
- Forty-three denials covered malformed values, stale or repeated reviews, substitution and unauthorized access. The final deep audit counted five revisions.
- A named synchronous callback was missing from an operation card. [The fix](../../src/describe.rs) added its checked signature. The corrected card cost nine more tokens. Omitting a required dependency would have produced a misleading saving.

| Modules | Card bytes | Ticket bytes | Discovery bytes | Median debug check |
|---:|---:|---:|---:|---:|
| 16 | 441 | 593 | 693 | 76.644 ms |
| 48 | 441 | 593 | 693 | 87.808 ms |
| 272 | 441 | 593 | 693 | 176.861 ms |

At 16 modules those artifacts used 102, 163 and 146 visible tokens respectively. The growth trial added unrelated modules. The full ticket fingerprint changed. Compilation work increased. This supports a bounded reading surface for that operation, without demonstrating bounded compilation cost or coverage of all relevant context.

## Public evidence and its limits

| Claim | Reproducible evidence | Boundary |
|---|---|---|
| A risk can be reported before code exists | [Product review and derivation](../../tests/advice.rs) | Declared choices and a limited decision model |
| Access can survive retries and deny stale requests | [Authenticated service](../../tests/access_postgres.rs) | Trusted issuer and local requests |
| Local work can recover after interruption | [Dispatch](../../tests/dispatch.rs) | Marker delivery within one database |
| Some double use can be rejected without running the program | [Protocol](../../tests/protocol.rs) | Conservative analysis of local lifetimes |
| An agent sometimes benefits from a targeted lesson | [Ten submissions](../../bench/cold/README.md) | One session per condition, no monetary usage record |
| A small change can narrow review | [Impact](impact.md) | Full verification still required |

The private applications and fixtures are excluded. The public cases above exercise the same mechanisms and cannot reproduce the private measurements. The [earlier measurements](measurements.md) retain the failed trials and comparator results. The [roadmap](roadmap.md) defines the next independent test. A new model task must use unseen requirements and its own protected acceptance cases.

## Verification for this snapshot

The dev.15 workspace run with disposable PostgreSQL passed **4,095 tests** with zero failures. Of these, 392 cover the Kit and transition packages and 3,703 cover the compiler core and supporting crates, including inherited tests. Four tests are skipped by the default command. The held-out replay ran separately. The three historical timing experiments were not repeated for this snapshot. No new speed claim follows from these checks.

We then added a separate [offline regression](../../tests/access_offline.rs). A [pure Aiv decision](../../tests/fixtures/access_oracle.aivl) and the [production host with in-memory I/O](../../tests/fixtures/access_host.escript) agreed on all 4,000 combinations of writer, owner, publisher and approvals. The host allowed 856 publications and denied 3,144. The runner reopens each successful command under the other cipher and tests receipt identity after a grant change. A fixed positive application vote isolates authorization. The live SQL tests cover separate failure modes. These are 4,000 comparisons in one additional test, not 4,000 separate tests.

Use `just offline` for compiler and local-only checks, `just test` for the full workspace with PostgreSQL, `just bench-check` for earlier saved answers and `just cold-check` for the ten recent ones. The full suite includes inherited compiler tests. The [changelog](../../CHANGELOG.md) distinguishes releases from milestone experiments.
