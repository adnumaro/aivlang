# Which calls deserve review after this change?

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Editing one operation](../guide/pages/editing-one-operation.md).

**Kit experiment.** `aivk impact PROJECT --baseline PATH` checks both snapshots and lists application functions whose bodies changed plus the functions that may call them. Use it to decide what an agent should read first. **Always verify the full application.** The command cannot establish behavioral equivalence or authorize a change.

## Try a change through a callback

After `just build`, raise the seat limit in a disposable copy of the [reservation example](../../examples/protocol/src/reserve.aivl).

```sh
after=$(mktemp -d)
mkdir "$after/src"
cp examples/protocol/aiv.toml "$after/"
cp examples/protocol/src/domain.aivl "$after/src/"
sed 's/<= 8/<= 9/' examples/protocol/src/reserve.aivl > "$after/src/reserve.aivl"
bin/aivk impact "$after" --baseline examples/protocol
bin/aivk impact "$after" --baseline examples/protocol --json
```

```text
callers 2/2 functions · verify all
* reserve.valid
+ reserve.main
```

The changed predicate is `reserve.valid`. The caller `reserve.main` passes it to `protocol.inspect`. The reviewer should check whether a nine-seat reservation can now commit. The graph alone cannot decide whether nine seats is the right product limit.

## Reading the result

The [ticket controller](../../tools/cli/src/compose.rs) shares the [product input reader](../../tools/cli/src/evidence.rs) with the reviewer. Changes to `product.toml` or `decision.json` invalidate outstanding Aiv tickets even when the code is unchanged. The author card stays the same size. C006 requires a new ticket and a review of the revised intent. The fingerprint alone cannot establish approval. Run `derive --verify` separately against the independently approved pin for generated services.

| JSON scope | What the Kit observed | What to do |
|---|---|---|
| `unchanged` | Identical checked inputs for this comparison | Look elsewhere if the behavior changed. Verify runtime configuration and dependencies. |
| `callers` | The change fits a set of named function bodies and their reverse dependencies | Start at `roots` marked `*`, then inspect `callers` marked `+`. |
| `full` | A changed contract, uncertain boundary or output limit prevents a short report | Review the entire change. Empty arrays here mean the Kit declined to select names. |

`selected` counts the proposed review set. `total` counts application functions in the revised snapshot, including private helpers. `reason` identifies the basis. `verification: "full"` means the complete verification obligation remains. The command performs static checks only. It never runs application code or acceptance tests.

The [implementation](../../tools/cli/src/impact.rs) checks the source, manifest and infrastructure of each snapshot with the same compiler. An optional `product.toml` holds product decisions. A service generated from an external specification can have a separate `decision.json` binding. Either file appearing, changing or disappearing requires full review. The reasons are `product` and `decision` respectively. The Kit compares the latter byte for byte, even if the application code is identical. Both files must be regular files. The decision must be a JSON object of at most 4,096 bytes. An invalid input gives a nonzero exit with D005 and no selection. Use `derive --verify` with an independently supplied revision to check the binding. Product advice and independent acceptance remain separate steps.

The Kit compares exact source bytes outside compiler-assigned function bodies. Even a whitespace change outside them can trigger full review. Manifest, product or infrastructure changes also require full review, as do edits involving generated transitions, changed inferred interfaces or effects, ambiguous spans and missing graph targets. If the set exceeds 32 names or one qualified name exceeds 96 bytes, the Kit requests full review instead of returning a partial list.

For body edits the Kit follows references resolved in both typed trees. This includes aliases, recursion, named callbacks, calls inside immediate inspection functions, tuple access and assertion messages. A moved trace site can become a root because the compiler includes its source position in its identity. Each root enters the reverse traversal, including edits unrelated to the requested change. A selected call may be unreachable for actual inputs.

Use trusted, immutable snapshots. A path is neither a lock nor evidence of approval. The command does not compare deployment state, grants in an external directory, installed runtimes, database contents, timing or the behavior of indirectly connected consumers. Its output contains operation names and counts. Keep identifiers suitable for the intended audience. Bodies, literals, paths, policy text and diagnostic excerpts stay out of the report.

## Reproduce the 32-function experiment

```sh
cargo test --locked --test impact -- --nocapture
```

The [test](../../tools/cli/tests/impact.rs) generates the [research fixture](innovation.md), asks `discover` for the 32 calls of type `Facts -> Bool` and runs the original and four revised Aiv programs on BEAM. Each program receives all 640 synthetic inputs. Each comparison checks 20,480 Boolean answers. The driver, two policy sources and a sample caller bring the project total to 36 functions. The table counts only the 32 candidates when evaluating selection quality.

| Body change | Selected candidates | Candidates with observed changes | Different answers | Selected signature tokens | Text report tokens | JSON report tokens |
|---|---:|---:|---:|---:|---:|---:|
| Raise quorum | 8 | 7 | 168 | 50 | 58 | 69 |
| Restrict title reads | 3 | 3 | 520 | 19 | 33 | 50 |
| Both | 11 | 10 | 688 | 69 | 76 | 83 |
| Raise quorum and edit late replies independently | 9 | 8 | 488 | 57 | 64 | 74 |

Every function with a changed observed answer appeared in the selection. The extra notification helper depends on the changed rule but requires incompatible roles. The earlier prototype missed the unrelated edit without a broad fallback. Comparing both actual bodies catches it directly. These examples change pure functions representing rules. Changing a real `[access]` manifest still yields `full`.

The full signature inventory cost 214 tokens. The selected signature column measures a separate intersection with `discover` in the harness. The CLI reports names only. Text and JSON columns count complete alternative replies, each including its final newline. The tokenizer was o200k_base. No author model participated. These counts exclude invocations, compilation, additional lookups, reasoning, tests, failures and billing. The experiment demonstrates narrower reading on a finite fixture. It cannot establish lower total delivery cost.
