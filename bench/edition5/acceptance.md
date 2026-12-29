# Edition 5 independent acceptance

## Pre-implementation oracle

Baseline 869a52d, Kit 0.3.0-dev.2. Edition 4 remains the default. Edition 5 is explicitly selected in the project manifest. This is a fixed, synthetic regression exercise. There is no model trial, private application, network, database, customer record, identity, projection or author budget. The compiler tests are offline, need the installed local OTP, and use only temporary application directories. The same source and manifest bytes must survive both accepted and rejected checks.

The probes change a single call shape or authority condition wherever possible. Use pure application equations for computation and Print as the only observable effect. No variants of a proposed source become accepted by modifying a grant or return type. The sole extra built-ins used in callbacks are from aiv/flow.

| Intent | Required Edition 5 observation | Published Edition 4 control |
|---|---|---|
| Print the result of a nullary operation | Bare ready prints All aboard. Extra invocation parentheses are rejected. | Bare printing fails P005. The explicit invocation prints All aboard. |
| Print a binding | Bare s prints Aiv. A terminal let without a consumed name is invalid. | Bare printing fails P005. Parenthesised s prints Aiv. |
| Concatenate before printing | Print consumes both operands and prints Hello, Aiv! | The ungrouped expression fails T001. |
| Call board with two arguments | One pipe transfers both inputs to board, then prints Lima at B2. Preserve their order. | The single named stage plus print fails P007. Nested print succeeds. |
| Construct a variant, match and print | Held is a constructor stage, owner is a unary operation, output Ada. | The constructor stage fails P007. Nested print succeeds. |
| Resolve lexical scope | Local bindings, parameters and patterns shadow a global nullary of the same name. Imported nullaries are qualified. Text and names after a selector stay intact. | Explicit invocation remains available and bindings resolve to the local value. |
| Declare a nominal parameter | Use two colons on a parameter. Reject a single colon, a conflicting nominal record with the same shape, or repeated authority from the manifest. | A single colon selects the correct nominal type. |
| Control effects | Evaluation happens once, in source order. A missing grant fails E301 and a missing effect declaration fails E201. | Both exact diagnostics and observable ordering were checked. |
| Distinguish references from invocation | Named callbacks remain references in authorized positions. A callback with Print fails E207 even with the grant. Generic function parameters and ordinary function values still fail E203. Missing positional inputs never silently become values. | The same constraints apply. |
| Preserve integrity | Reject missing or ambiguous providers, invalid pipelines, absent arguments and mixed types with source-oriented diagnostics. Keep the prior edition, line positions and checked source across a scoped change. | Existing edition 4 policy and original source bytes are the control. |

The distinction between two interchangeable providers and general runtime abstraction is intentional. The module example varies only the selected implementation at build time. It does not claim that a language-level interface exists. The test only covers these particular fixtures. Do not infer optimal token cost, general semantic equivalence, proof of safety, or performance from these regressions.

## Revised binding requirement

The owner subsequently specified that a direct `|> ~p` on a named Edition 5 binding consumes the newly bound value. This revision replaces the earlier assumption that this form was incomplete. The original expectations above remain as a historical record.

- `let s = "Aiv" |> ~p` as a final row prints `Aiv` and returns Nil, matching the two-row form. Edition 4 retains its existing syntax.
- With more rows, `s` holds the computed String. A producer with an effect executes once. Concatenation belongs to the producer. The new name shadows an outer definition only after the producer runs.
- The ordinary terminal `let s = "Aiv"` still lacks a result. A chain with a named transformation before the final print binds that entire chain's result, which is Nil.
- Print still needs a String, the console import, a module grant and a declared effect. Rejections refer to the original source.
