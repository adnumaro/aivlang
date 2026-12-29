# A frozen change to the review vote

The programs and prompts of this trial use an older syntax and left the tree. Read or replay them at the tag [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/acceptance-020), with the Kit of that tag.

The author received only [this brief](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/acceptance-020/brief.txt) as task input. The [first answer](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/acceptance-020/submission.aivl) replaces `src/document.aivl` in a private copy of [review](../../examples/review). Keep the existing example unchanged. The assessment uses its edition 3 domain, manifest, two approvals, identity source, projections and SQL exposure. New projects still default to edition 4.

## Order of operations

1. A separate evaluator fixed six synthetic cases and 28 steps, including expected outcomes, before the author received the task. SHA-256 of exact JSONL bytes is `43b95e581a0709acc042672fd22a9d64d0abdf2c0eced6147dd82d5e7f89aa98`.
2. Freeze the [contract](../../examples/review/aiv.toml), [domain](../../examples/review/src/domain.aivl), [baseline vote](../../examples/review/src/document.aivl) and [product choices](../../examples/review/product.toml) at `9814c139f8640ba643e48e525bc2a9a7940a29ac`. The budget permits one submission and at most one diagnostic-only repair. No author tools or access to the oracle, policy, issuer or release decision.
3. Save the original answer including its final newline. The [offline replay](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/acceptance_trial.rs) checks the source hashes, measures tokens and checks the project with `aivk`. An early version of that replay failed to format a Rust digest. Fixing the harness left the answer unchanged.
4. Before opening the cases, [freeze](../../docs/research/independent.md) the submitted program and two alternatives separately. The unchanged vote omits the new refusal. Removing just the Index exception rejects a permitted write. Both should compile. Neither should pass the hidden observation. Preserve all failed attempts.
5. The operator checks the served program, current authority, database target, responses, history and final audit. Only the independent approver may approve the complete successful report. Keep evidence separate from these inputs. The public cases and any later runs are replays.

## Author effort

On 20 December 2026 an ephemeral read-only session in an empty directory returned the complete vote in one response. It made zero tool calls and used zero repairs. The author client warned that it had shortened skill descriptions. The unedited source checks locally. The brief costs 264 tokens and the submitted source 68 using `o200k_base`. Session accounting, including surrounding context, recorded 18,465 input tokens (11,648 cached) and 72 output tokens. Billing and a comparable end-to-end cost were unavailable. Do not extrapolate to autonomous delivery.

Run `cargo test --locked -p aivlang --test acceptance_trial -- --nocapture` for the offline measurement. It cannot establish the product result. See the [release record](../../docs/research/release.md) for what each check establishes.

## Verify the signed record

Use a trusted checkout of the 0.2.0 tag. Extract the release asset `review-observation.tar.gz` into an empty directory. From the repository root run `escript bench/acceptance-020/verify.escript DIRECTORY` with OTP 29. This checks the signed freeze and report against the public key pinned here before revealing any case. It compares the initial schedule digest, exact synthetic cases, approved policy and submitted sources with the signed record. The verifier never runs an executable from the archive.

The authority fingerprint is `87cf9e7a4ee569cea27864b6fbf7d90c74f125fb3144e35277a3b88f2493bf95`. The observer and approver were separate agent roles on a shared machine. The author was a different read-only session with no tool use. This design separates the application author from release inputs. It cannot provide institutional independence or protection against a malicious machine administrator. The signature covers this guarded review observation only. The release tag, suite totals, controls and archive checksums have separate provenance.
