# A frozen change to the review vote

The author received only [this brief](brief.txt) as task input. The [first answer](submission.aivl) replaces `src/review.aivl` in a private copy of [review](../../examples/review). Keep the existing example unchanged. The assessment uses its edition 3 domain, manifest, two approvals, identity source, projections and SQL exposure. New projects still default to edition 4.

## Order of operations

1. A separate evaluator fixed six synthetic cases and 28 steps, including expected outcomes, before the author received the task. SHA-256 of exact JSONL bytes is `43b95e581a0709acc042672fd22a9d64d0abdf2c0eced6147dd82d5e7f89aa98`.
2. Freeze the [contract](../../examples/review/aiv.toml), [domain](../../examples/review/src/domain.aivl), [baseline vote](../../examples/review/src/review.aivl) and [product choices](../../examples/review/product.toml) at `9814c139f8640ba643e48e525bc2a9a7940a29ac`. The budget permits one submission and at most one diagnostic-only repair. No author tools or access to the oracle, policy, issuer or release decision.
3. Save the original answer including its final newline. The [offline replay](../../tools/cli/tests/acceptance_trial.rs) checks the source hashes, measures tokens and checks the project with `aivk`. An early version of that replay failed to format a Rust digest. Fixing the harness left the answer unchanged.
4. Before opening the cases, [freeze](../../docs/research/independent.md) the submitted program and two alternatives separately. The unchanged vote omits the new refusal. Removing just the Index exception rejects a permitted write. Both should compile. Neither should pass the hidden observation. Preserve all failed attempts.
5. The operator checks the served program, current authority, database target, responses, history and final audit. Only the independent approver may approve the complete successful report. Keep evidence separate from these inputs. The public cases and any later runs are replays.

## Author effort

On 20 December 2026 an ephemeral read-only session in an empty directory returned the complete vote in one response. It made zero tool calls and used zero repairs. The author client warned that it had shortened skill descriptions. The unedited source checks locally. The brief costs 264 tokens and the submitted source 68 using `o200k_base`. Session accounting, including surrounding context, recorded 18,465 input tokens (11,648 cached) and 72 output tokens. Billing and a comparable end-to-end cost were unavailable. Do not extrapolate to autonomous delivery.

Run `cargo test --locked -p aivlang --test acceptance_trial -- --nocapture` for the offline measurement. It cannot establish the product result. See the [release record](../../docs/research/release.md) for what each check establishes.
