# Independent acceptance of a guarded review service

Use the trusted workspace and an operator-controlled copy of the [review](../../examples/review/aiv.toml) project. Change only the body of `review.main` in the candidate. Keep the three-argument header, domain and manifest contract. The [approved inspection](../../bench/observer/policy.json), issuer, evaluator, case custodian, signing key and delivery destination must stay outside the author's write access. Use a vetted local candidate, synthetic records and disposable PostgreSQL 19.

## Operator commands

Use new absolute paths under operator control outside the checkout. Choose a new run directory and an absent destination. Keep the signing key in a separate account. Pin its public file independently of the run. Only the signer runs key generation. Supply the public file to the build and delivery operators.

```sh
umask 077
op=bench/observer/operator.escript
escript "$op" keygen "$KEY"
```

The custodian records the requirement, expected outcomes, SHA-256 of exact JSONL bytes, number of cases and total step count before the change. Transfer only the commitments. Set `CANDIDATE` to a directory with `aiv.toml`, `src/domain.aivl` and `src/review.aivl`. From the workspace root use the original commitments and the trusted release build.

```sh
just build driver
escript "$op" freeze "$RUN" "$KEY.pub" "$CASES_SHA" "$CANDIDATE" "$COUNT" "$STEPS"
```

Freeze copies those files, checks the approved inspection, compiles the service with `bin/aivk` and chooses a fresh namespace. It builds and retains the actual test executable with `cargo test --workspace --locked --test access_postgres --no-run` and reads its path from Cargo JSON. Use the same toolchain, workspace, target directory and Cargo profile for observation. The running observer checks its own digest before reading the cases. A verified review must exercise a committed write and a denial across the case set. Record the printed `PROGRAM_SHA`, `PIN` and `NAMESPACE` outside the run. Verify the SHA-256 of `$RUN/freeze.json` against the pin and compare its authority, compiler, sources, policy, evaluator inputs, scope and case commitments with the decision. Only then reveal the cases to the observer. The run uses its frozen service directly. No source or build output in `examples/review` needs replacement.

```sh
AIV_OBSERVER_RUN="$RUN" AIV_OBSERVER_PIN="$PIN" \
  just observe "$CASES" "$PROGRAM_SHA" "$CASES_SHA"
shasum -a 256 "$RUN/report.json"
```

Require exit zero, one successful observer test and a completed run. Compare the `REPORT_SHA` printed by the evaluator with the hash of `report.json` before signing. Stop if either is missing or they differ. Compare the schedule in `started.json` with the custodian's approved cases. Review the redacted observations against the original request and case count. Retain the reviewed `REPORT_SHA` independently. Only the approver runs the first command below. Supply trusted copies of the pins to the delivery operator.

```sh
escript "$op" approve "$RUN" "$KEY" "$PIN" "$REPORT_SHA"
escript "$op" deliver "$RUN" "$KEY.pub" "$PIN" "$REPORT_SHA" "$DEST"
```

The [operator](../../bench/observer/operator.escript) uses OTP Ed25519 to sign the two commitments under a fixed protocol label. Approval and delivery check both digests, the external authority, the exact executable, candidate sources, package, evaluator inputs, approved inspection, destination scope and complete positive results. Delivery checks the signature and creates a new file from the verified bytes. It never deploys to an external system. Install the matching OTP and PostgreSQL driver separately.

## What the observer verifies

The [runner](../../tools/cli/tests/observer/mod.rs) uses the frozen release compiler for inspection, deployment, grant activation and deep audit. Its own test executable has a separate fingerprint. It creates `started.json` once before the first case. Signing reconciles the schedule, row counts, revisions, grant epochs, owner reads and retries with the report. It starts the committed service in a reduced environment. Only the operator's fixture supplies identities and approvals. The namespace identifies the disposable ledger for the review project. Each case starts with an empty ledger. Keys are limited to `a`, `b` and `c`.

- Equivalent TOML key ordering, inline and table forms of the same access map can pass. Each distinct input still gets its own source commitment. Member reads contain title and status. Editor reads also include content. Only status is projected to SQL. Widening either contract fails independently.
- Compare each response, private event and entire ledger change. The independent [index calculation](../../bench/observer/indices.escript) binds both SQL equality indexes to the original request ID, key, storage shape and namespace. A successful write must add one matching revision, preserve prior rows, expose the approved SQL value and survive an owner read and retry. A denial requires a matching event and unchanged ledger.
- Check the active directory digest and grant epoch against the database. Validate the final deep audit against the approved storage, role, namespace and observed row count. The report uses case numbers in input order and zero-based steps. It omits record contents, case text, actor credentials, SQL indexes and raw events.
- A disagreement stops verified observation. Preserve `discrepancy.json` from the first failed step even when a later audit fails. A matching commit receipt with no corresponding append is a `ReceiptConflict`. Keep the original run for review. Repair only after independent classification and use a new directory and fresh approval.

Ordinary [calibration](../../bench/observer/README.md) with zero or two supplied digests cannot authorize delivery. The profile assumes trusted evaluator code, operating system, paths, runtime libraries and operator-controlled storage. A process using the same account has no physical isolation from another process. A signature identifies the approving key. The operator owns its association to a person and any revocation decision. The observations concern sequential requests to this local service. They do not establish coverage of untested requirements, external identity, cross-host races, provider delivery or release readiness.

## Reproduce the public controls

Run the [Rust controls](../../tools/cli/tests/observer/mod.rs) with local OTP. The live test stays ignored until the database runner selects it. No listener or database is needed for the controls below.

```sh
cargo test --workspace --locked --test access_postgres observer::
```

For a live rehearsal use a disposable key and the commands above with these public inputs. Retain a separate run and key for any real decision.

```sh
CANDIDATE="$PWD/examples/review"
CASES="$PWD/bench/observer/public.jsonl"
CASES_SHA=$(shasum -a 256 "$CASES" | cut -d' ' -f1)
COUNT=4
STEPS=21
```

After a successful public observation run the [signing controls](../../bench/observer/controls.escript) with an absent absolute scratch directory outside the checkout. The controls only accept the public case digest. They copy the evidence and use a disposable authority. They first require a successful signature. They then recompute each changed report's digest before submitting it for approval, including an empty case list, a different evaluator, an omitted write, missing probes, changed targets and success after denial. Delivery must also refuse a substituted package, another authority, a damaged signature, an existing destination and an unresolved discrepancy.

```sh
escript bench/observer/controls.escript "$RUN" "$SCRATCH"
```

Every verified commit also exercises a counterfactual. The observer reuses the actual receipt and private event with the previous snapshot and must classify the missing append as a receipt conflict. This control does not alter the database or add a user step. Keep it separate from an actual disagreement. Repeat the [known content omission](../../bench/observer/README.md#check-that-the-cases-discriminate) in a second candidate directory to exercise the failure path. Keep both trials. These are public replays and cannot attest to an unseen change.

## Public rehearsal on the development build

The first PostgreSQL 19 run stopped at the initial contract comparison. The ledger contract includes the grant protocol version. The encrypted equality indexes retain the original storage shape. After checking those two identities separately, ordinary calibration and the existing two-digest invocation passed. The verified replay also passed all four cases and 21 steps. All four real commit receipts failed the missing-append control as required. The delivered file matched the observed service byte for byte.

The public omission passed the first 11 steps and failed at step zero of case three. The run retained the discrepancy and the operator refused approval. The first signing-control invocation had compared a list to a binary for the public digest. After correcting that fixture, the operator rejected 25 changed reports with recalculated hashes and all six file, authority and delivery controls. These results belong to a synthetic rehearsal with a disposable signing key. Independent ownership and the unseen change require a separate run.
