# Inventory author trial

## Requirement

Build a guarded inventory API at /stock using the short web service form. The record contains name (String), units (Int) and cost (Int). Only the owner writes. Creation requires nonempty name, units >= 0 and cost > 0. Updates may change units only and must preserve valid data. Members see name and units but never cost. Add a read-only POST quote taking amount (Int). For amount <= 0 return a typed field error {field:"amount"}. Otherwise return {available:Bool,left:Int}. When units suffice, left is the remaining quantity after the hypothetical order. If insufficient, left is unchanged. Use encrypted PostgreSQL with aes-256-gcm, key id v1, environment reference AIV_STOCK_KEY and role aiv_stock. Do not write host code.

## First submission

A fresh GPT-5.6 Luna session at xhigh received the requirement above. It could read the installed lessons, with no compiler checks or repairs. It had a separate working directory on a shared filesystem. Access restrictions were instructions. The controller prepared the [HTTP probes](stock.sh) before assigning the task. This small public exercise has no independent ground truth or billing records.

The [initial project](stock-first/) has 265 o200k_base tokens. Its manifest was valid. It did not compile. Score the first attempt as a failure. The [replay](../../tools/cli/tests/web_service.rs) separates three problems.

1. P001 rejected record fields without commas. The original lesson showed only one-field records.
2. P006 rejected decision rows nested in a pattern branch. The controller bound a Boolean from `case prior` and placed the decisions after it.
3. H002 rejected the quote's full `Stock` input because it included `cost`. The code only used units. The [repair](stock/src/domain.aivl) supplies a nominal `StockView` containing just that field. The manifest did not change.

The [corrected project](stock/) has 287 tokens on either tokenizer. The controller made the corrections manually. `just stock-check` exercises invalid creates, owner-only restocking, access projections, positive and negative order amounts, exact stock, shortages, protected fields, extra JSON, denial and retry. All 23 HTTP probes passed. A separate PostgreSQL count returned three revisions.

The author requested further lessons including unrelated topics. Counting only its first card would understate the input. The output sizes above include the manifest, domain file and service file in order. Neither size measures the total cost of the agent session.

## Fixed lessons

Four further GPT-5.6 Luna sessions at xhigh received the same requirement. Each had one frozen lesson, one attempt, a separate directory and no compiler feedback. The first pair received different lessons. Both copied the example read field `n` and invented an unsupported `write` field. The initial checker returned A000. The released checker returns H004 and still refuses both. The second pair received the same revised lesson with an explicit note about owner writes, a reminder to name real fields and an example of a conjunction.

| Author | Lesson tokens | Project tokens | First check |
|---|---:|---:|---|
| [A](stock-a/) | [179](stock-a/card.txt) | 356 | Rejected write policy |
| [B](stock-b/) | [212](stock-b/card.txt) | 336 | Rejected write policy |
| [C](stock-c/) | [235](stock-d/card.txt) | 284 | P003 in the quote fallback |
| [D](stock-d/) | [235](stock-d/card.txt) | 282 | Compiled and passed 23 HTTP probes and one row count |

These are o200k_base counts. Both authors on the last lesson wrote the correct manifest. C also used the entire stored type in the quote and would still need a projected input. D provided a public view including both name and units. The repaired first attempt selects only units. The controller prepared the probes before the first session and later added a selector to run the same checks on D.

Recheck each directory with `bin/aivk check bench/web/stock-a --json` and the corresponding suffix. Reproduce the final card with `bin/aivk teach --service --encryption`. All five original submissions remain unchanged. The only repaired program lives in `stock/`.

The unmodified D submission passed its 23 HTTP probes and stored exactly three revisions. It is the only one of the five submissions to pass on its first attempt. No additional code or teaching was supplied to any author after submission.

Treat these as diagnostic trials. Two attempts after adjusting a lesson to a known failure cannot estimate a general success rate. There is no matched cross-language author, independent observer, measured total token bill or evidence for a larger application here.

## Additional contention check

After scoring the original requests, each runnable service received eight different writes against version three. A single owner credential submitted eight different request IDs and quantities concurrently. One write succeeded and seven were denied. Replaying the winning ID as the member or changing its quantity as the owner failed. The exact owner retry returned the original receipt. The member read showed the winning quantity without the cost field. PostgreSQL held four revisions, one more than before the race.

This is a local concurrency exercise on a single server. It measures neither sustained load nor cross-host failover.
