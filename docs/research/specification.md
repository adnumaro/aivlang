# From a product request to independent acceptance

**Publish the current revision of a chapter only once when two different people have approved it. Notify its followers.**

The [review example](../../examples/review/product.toml) publishes a stored revision through an authenticated service. Its default dispatch operation recovers one local marker. For 0.2.0, notification means a durable [in-app notice](followers.md) that each eligible follower can retrieve. Email, push and a person reading that notice are separate outcomes.

## Decide what a user would notice

| Distinguishing case | Decision for this example | What the service implements |
|---|---|---|
| Ana and Luis approve. Nobody presses Publish. | Wait for an authorized editor. Two or more approvals suffice. | An explicit publish request is required. Members can already read draft titles and states. |
| A third person edits the draft after approval. | Reviews apply only to the exact revision. | Each accepted edit advances the version. The operator must supply the approvals for the new version. |
| The connection drops during publication. | Show an uncertain outcome until the original result can be recovered. | The same authorized actor can retry the same command. The client owns the pending state. |
| The notification service is down. | Keep publication confirmed. Show outstanding delivery separately. | A committed publication is recoverable input to a later dispatch scan. |
| A reader follows after publication and another opts out before sending. | Neither receives this notice. Use followers at publication time and honor subsequent opt-outs. | The optional follower channel requires eligibility at publication and checks subsequent withdrawals. |

The AI should obtain a product decision when two reasonable interpretations change a person's authority, visibility, cost or irreversible outcome. Choose implementation details autonomously when the agreed outcomes stay the same. Preserve the request, clarifications and expected examples outside the implementation's write access. The Kit does not enforce that organizational separation.

## Keep the original acceptance criteria

These identifiers name product commitments. The [advisory findings](advice.md) use codes such as `PUB02` for individual specification risks.

| Commitment | Required observation | Coverage today |
|---|---|---|
| **PUB-01** · Current approvals | At commit the chapter revision is current and at least two different eligible people have approved it. Repeating Ana's approval or adding Luis's approval of an older revision cannot suffice. | The host checks a revision and distinct eligible actor IDs. The trusted directory attests to people and reviews. The optional [issuer](issuer.md) orders revocation and writes on the same primary. |
| **PUB-02** · One publication | Two editors racing on one project, chapter and revision cause one transition. A lost reply can be recovered without a second publication. | Guarded retries, changed authority, restart and rotation are tested. The [live race](publication.md) uses different editors, IDs and processes. |
| **PUB-03** · Recoverable notification | The publication and the obligation to notify the approved audience survive together or neither survives. Observe subsequent delivery separately. | The encrypted publication itself records the cause of one local inbox item. The optional [recipient channel](followers.md) derives notices independently for eligible followers. |

Use a namespace for the project, a key for the chapter and the current stored version for the reviewed revision. The example treats publication as terminal for that key. Publishing successive editions of the same chapter needs a further product decision and a different transition contract.

## Walk through the executable example

### Review the interpretation

From the repository root, preview the original profile and one change. These commands do not deploy a service.

```sh
bin/aivk advise examples/review --strict --json
bin/aivk derive examples/review
bin/aivk derive examples/review --change "Require 3 approvals."
```

The [generator](../../tools/cli/src/derive.rs) reads the structured choices and reports `requirement_interpreted=false`. It generates this Aiv predicate with a typed document parameter.

```aiv
main next = next.title != "" && next.content != ""
```

This rule rejects empty strings. A title containing only spaces passes it. If the requirement means a visible title, add that case before accepting the service. The [checked-in rule](../../examples/review/src/document.aivl) uses a three-argument transaction vote. The [HTTP tests](../../tools/cli/tests/access_postgres.rs) generate, verify and deploy the predicate version.

Compare four identities before changing anything. The approved `revision` pins the interpretation for generation. The `artifact` identifies the generated service. The `access.policy` digest binds the operator directory to the access contract. The `history` fingerprint identifies the compatible storage shape. A draft's numeric `version` is local to its record.

### Follow one publication

```diagram
Controller | Approve the reviewed revision and verify the generated files.
Owner | Submit a full Draft. The host seals the actor reference with that revision.
Operator | Activate the matching directory with eligible approvals and the current expected epoch.
Editor | Request publication by ID, key and current version.
Host | Check authority and prior receipt, authenticate the draft, validate quorum and run the Aiv vote.
Transaction | Append the encrypted publication. The host rechecks the live grant before PostgreSQL commits.
Observer | Compare the reply, stored versions, authorized reads and later inbox entry.
```

Follow [generation and verification](advice.md), [authenticated setup](access.md) and [local dispatch](dispatch.md). For a clean single-record run use namespace `chapters` and key `k`. Send each body separately, using the corresponding bearer outside the JSON. Alice owns the record. Bob and Cam are eligible editors.

1. Alice submits the first request. The stored draft becomes version 1. A member reads its title and state. Only the owner and editors can read its content.
2. With two copies of Bob's approval, Bob's publish request receives HTTP 403 and `{"error":"denied"}`. The draft stays at version 1. A dispatch scan finds no eligible publication.
3. Activate a directory with Bob and Cam's approvals for revision 1. Bob retries the publish request. The host derives the next value from the stored draft, changing only `status`. The receipt confirms version 2.
4. Repeat the publish request as Bob. Expect the same receipt and no new ledger row. Run dispatch and then run it again. Expect one inbox item and zero new claims on the repeat.

```jsonl
{"id":"save1","key":"k","version":0,"value":{"status":"Draft","title":"First","content":"Notes"}}
{"id":"publish1","key":"k","version":1,"publish":true}
```

The successful receipt contains the committed version. The reviewed version is in the request.

```json
{"commit":true,"id":"publish1","key":"k","version":2}
```

These steps compose the documented interfaces. The HTTP and dispatch suites use separate fixtures. The [protected dispatch case](../../tools/cli/tests/dispatch.rs) submits its authenticated commands over a local pipe and checks the inbox in PostgreSQL.

### Transfer ownership and change the rule

The [v2 access host](../../packages/server/access.hrl) compares the current owner with the authenticated writer of the exact draft. If Alice transfers the draft to Dana, neither can count toward quorum or publish it. If Dana saves a new revision, Alice can participate as an eligible editor on that revision. The caller cannot supply an actor field. A changed bearer for the same actor can recover an existing receipt with the correct live grant. Another actor holding the same role cannot.

For **three approvals on future publications**, the preview gives the smallest distinguishing case. Two independent current approvals change from sufficient to insufficient. The access policy changes and the history fingerprint stays the same. In the HTTP test, the old host rejects the new directory, the new host recovers an earlier receipt, a fresh publication fails with two reviews and succeeds with three. This is a controlled policy switch. Concurrent rollout still needs its own test.

## Observe the effects independently

Run the public checks against a disposable PostgreSQL 19 database using the server Kit and `AIV_TEST_DATABASE_URL` described in [the access chapter](access.md). The tests create their own roles and schemas.

```sh
cargo test --locked --test advice --test access_postgres --test dispatch
```

For the single-record walkthrough an authorized test observer can use a separate read connection after each step. Run these queries after installing the inbox. Never grant the application login extra privileges for observation.

```sql
SELECT revision, visible::jsonb ->> 'status' AS status, count(*) AS copies
FROM aiv_tx_chapters.ledger
GROUP BY revision, visible::jsonb ->> 'status'
ORDER BY revision;

SELECT j.state, count(*) AS jobs, count(i.ticket) AS inbox_items
FROM aiv_events_chapters.jobs AS j
LEFT JOIN aiv_events_chapters.inbox AS i USING (ticket)
GROUP BY j.state;
```

After the successful retry and drain expect one `Draft` row at 1, one `Published` row at 2 and one `sent` job with one local item. Before the first scan a committed publication can have no job row yet. Compare the source and inbox together. The projection alone cannot prove the encrypted contents. Compare the owner's read before and after publication and run `audit --deep --json` on the same service and namespace. A member's reply must omit `content`. Store no tokens or private values in the evaluation report.

The suites also block an insert, stage a directory without the editor and observe rollback. [Both orders of a grant change](../../tools/cli/tests/access_postgres.rs) exercise a separate SQL lock that spans the whole operation. They rotate an encrypted history, recheck receipt ownership and reject a changed SQL projection. Separate dispatch tests interrupt workers on either side of the inbox commit and check the durable result. These are reproducible public tests. A protected evaluator still needs cases that the implementing agent cannot edit or anticipate.

## Publication and acceptance controls

- **Lost publication response.** Prepare chapter 42 at revision 7 with Ana and Luis's eligible approvals. Pause dispatch. Eva sends `{"id":"r17","key":"42","version":7,"publish":true}`. Drop the reply after commit, restart and retry as Eva. Expect an uncertain client state followed by a receipt for version 8, one publication of revision 7 and one recoverable local item. Run the complementary interruption before commit. The inbox worker interruption tests cover a different boundary.
- **Racing editors.** Send two different IDs for the same revision from independent eligible editors. Observe both responses and the ledger after restart. Require one winner. A reused ID with different data must disclose no prior receipt. Repeat with chapter 42 in a different project to check isolation. The [in-memory race](../../tools/cli/tests/intent.rs) is a separate control.
- **Issuer revocation.** Local changes take effect at the [operator commit](access.md#activate-a-directory). Delay the external signal and partition the issuer. Define which new operations must stop and how to bound in-flight work.
- **Eligible recipients.** Add a late follower, an opt-out, a provider outage and an accepted send whose acknowledgement is lost. Count each intended recipient independently. Keep delivery uncertain until the channel can establish its result.
- **A wrong interpretation that passes checks.** The [generation tests](../../tools/cli/tests/advice.rs) replace “Only publish” with “Never publish”. The approval pin changes while the generated artifact stays identical. Challenge a separately approved implementation with the original sentence and an eligible draft. Under “Never publish”, any successful publication fails acceptance.

Report each commitment with the observed outcome, evidence and unresolved assumptions. A generated service can be reproducible while the product is still awaiting acceptance. The [release record](release.md) distinguishes the independently tested change from the open-ended language goal.
