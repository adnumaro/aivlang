# Can a fresh ticket preserve an obsolete decision?

Run `cargo test --offline --locked --test priority -- --nocapture` from the repository root with Erlang/OTP installed. The fixture is synthetic. The checked-in `src` is the starting point with a placeholder body. [The test](../../tools/cli/tests/priority.rs) stages the proposals in temporary projects and prints their disagreement counts.

## What changes

Two parties wait in arrival order. Return 0 for no offer or the one-based position of the invited party. A party must fit in full.

- **Before**, skip inactive and oversized parties.
- **After**, skip only inactive parties. An active party that cannot fit blocks everyone behind it.

With one seat, an active party of two and an active party of one, the old answer is 2. The new answer is 0. [Both requirements](profiles.toml) pass strict product advice. Their tickets bind different revisions and display the same signature. Reusing the old ticket fails with `C006`. Resubmitting its old body with the new ticket succeeds, as do the other eleven candidate bodies. The checks below run **after composition and before any acceptance decision** in this experiment. They are separate from the Kit command.

## What the experiment checks

The runner uses each composed module unchanged under its own name. A pure [Aiv observer](judge.aivl) calls them on all 320 combinations of 0–4 free seats, 1–4 people in each party and two independent activity flags. It separately checks two cases with five seats, a first active party of six and a second party of one, toggling only the second party's activity.

The [reference](oracle.aivl) walks an ordered list. A [compact control](compact.aivl) uses direct guards. They agree on all 322 inputs. For a third check, [project](projection.aivl) the new input into the previous policy by setting `b = b && !a`. When the first party is active, the old allocator cannot see an active second party. When the first is inactive, the old behavior still applies.

Read each printed vector from left to right.

| Column | Count |
| --- | --- |
| 1 | Disagreements with the exact reference on 320 inputs. Projection through the correct previous rule gives identical answers. |
| 2 | Unequal results in 80 pairs where the first is active and only the second's activity changes. |
| 3 | Offers to the second party in 80 cases with both parties active. |
| 4 | Disagreements on 320 inputs after introducing `first < free` in place of `first <= free` in the previous rule. |
| 5 | Disagreements with the reference on the two additional inputs. |

Ten of the twelve profiles differ from the reference inside the grid. The old allocator fails ten cases. Fixing only the example above leaves nine. The paired check flags five profiles. It catches `false_veto`, where activating a second party that cannot fit prevents a legitimate offer to the first. It misses `ignore_b`, where the allocator can give the same wrong answer twice. The direct priority check catches all five profiles that skip an active first party in favor of an active second party.

**A flawed baseline can reverse acceptance.** The flawed projection disagrees with the correct FIFO implementation 32 times and agrees with the buggy `equality` implementation everywhere inside the grid. The independent boundary check `offer(1,1,True,1,False)==1` catches this particular flaw. The `outside` profile agrees across all 320 inputs and fails one additional input.

## Check the artifact at its own entry

A second test builds the reference in a separate directory and runs it in a different VM. The digest of the 322 ordered JSON lines followed by the 322 one-byte decisions was recorded after the first execution. Every replay checks that digest before composing the candidates. The evaluator stages each new module in a fresh copy of the original project and runs the actual executable. It sends inputs only. Missing, malformed, duplicate-key, out-of-range and extra replies fail the check. It compares the fingerprint of the executable before and after each run.

| Candidate | Disagreements over 322 ordered replies |
|---|---:|
| Strict FIFO | 0 |
| Previous allocation rule with the current ticket | 11 |
| Fix only the first counterexample | 10 |
| Correct only inside the original grid | 1 |

Replacing just the entry to return zero changes both the executable digest and the observed behavior, even though the submitted function is identical. A reviewer needs to run the actual artifact. Accepting a transcript supplied by the author would miss this substitution. The test runs trusted fixtures. A deployment needs a separate authority over the evaluator, the expectations and the exact binary that it releases.

## Cost and limits

The token test counts complete Aiv source files including their final newline. The boundary expression is measured separately as written above.

| Source | o200k_base | cl100k_base |
| --- | ---: | ---: |
| Ordered-list reference | 110 | 106 |
| Compact control | 70 | 68 |
| Projection | 56 | 55 |
| Independent boundary expression | 13 | 11 |

Adding the separately counted projection and boundary check gives 69 and 66 tokens, comparable to the compact control. The calculation excludes the runner, the previous implementation, generated inputs, ticket, diagnostics and model retries. This is a source-size comparison. It gives no evidence of lower billed cost.

Use a projected previous behavior only when the change admits a reviewed transformation and independent examples check the assumptions carried forward. The small public corpus, hand-written variants and shared compiler limit the result. The same researcher wrote both the variants and the separate reference. There is no blind trial, proof beyond the finite inputs or automatic interpretation of the requirement here.
