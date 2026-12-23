# Can a small set of examples prevent a large class of mistakes?

## Call order and token cost

**Dev.21 result.** The [spelling test](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/pipes.rs) counted complete equations in o200k_base and cl100k_base. Both agree. Costs include the final newline. The first three forms are controls in the syntax of that release, where `~p` printed. The [chain tests](../../tools/cli/tests/chains.rs) check execution, scoped edits, effects and type errors.

| Form | Two operations | Five operations |
|---|---:|---:|
| Nested calls inside `~p(...)` | 15 | 22 |
| Ordinary pipes inside `~p(...)` | 19 | 25 |
| Ordinary pipes ending in `console.println` | 20 | 26 |
| Chain that ends in `~p` | 16 | 19 |
| Unimplemented prefix spelling with an explicit innermost call | 15 | 18 |

The [dev.21 prototype](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/pipes/compact.patch) preceded the [chain of the language](../../tools/cli/src/equations/chain.rs). Today it is written `main!Print = [1,2],0 |> sum label print`. That costs 15 tokens with its newline, one less than with `~p`, and 18 for five operations. A single physical separator starts a series of two or more stages. Grouping and stage order are deterministic. The Kit lowers the expression to checked calls. The final `print` still needs the Print capability.

In dev.21 the short chain tied the nested form before LF and cost one more token with LF. Five functions saved three with LF. Aiv keeps one rule across both lengths. Keep a single stage as a direct call. Line breaks delimit bindings and decisions. No experiment here establishes that a model would implement or repair the program faster. Compare fresh authors on unseen cases before claiming a net gain.

### How much nesting disappears?

The source fixtures in the same test keep function names, input names and literals identical within each pair. With LF included, o200k_base and cl100k_base agree on all four counts. Depth counts open call parentheses in the written expression, excluding quoted text.

| Operation shape | Nested tokens | Chain tokens | Peak depth before | Peak depth after |
|---|---:|---:|---:|---:|
| Normalize a title in six stages | 21 | 20 | 6 | 0 |
| Decode and transform a value with two parameterized stages | 24 | 23 | 5 | 1 |

The difference in nesting is much larger than the token saving. Both are properties of the source. Neither estimates the number of errors a model will make. Stage names in the measurements are illustrative. No regex, HTML or decimal library is implied. [Executable checks](../../tools/cli/tests/chains.rs) use typed arithmetic and text functions, including extra arguments and failed arity checks. The [admission rule](principles.md#4-prefer-one-concise-spelling) also requires preserving the original obligations.

## Can an approved change replace a model call?

**Dev.20 result.** [Finite generation](evidence.md#decisions-without-an-author-body) removed the authoring step for one pre-specified change. A separate [compression experiment](../../tools/cli/tests/review_cover.rs) grouped the authorized rows. It reduced one review and increased the size of another. Keep the explicit review format authoritative until a new trial compares reviewer errors and effort.

**Next experiment.** Let an approved operation describe which durable fact creates work. Derive a ticket, attempt, ownership transfer, expiry, retry lineage and a crash test from that fact. A person must still choose whether every matching commit or only entry into a state creates a duty, who may receive the result, and when to stop retrying. Reject any design that turns a stale worker into a confirmed sender, or succeeds on matching totals after substitution of a historical owner. Use the [current transfer test](../../tools/cli/tests/dispatch/ownership.rs) as a control.

An agent can implement a decision from product prose and still mistake a paid account for a paying member. In the [gallery experiment](evidence.md#a-fresh-decision-edit) a single counterexample identified that difference. For a finite rule, the reviewer can instead supply a complete table. The [deterministic experiment](evidence.md#generate-the-finite-function-without-a-model) compiles that table to ordinary Aiv without model inference. This transfers work to the reviewer. An incorrect approved table produced an equally incorrect program.

The next test should freeze six new requests, with two sparse edits, two dense edits and two that conflict with an inherited decision. Have a separate reviewer decide the expected outcomes before assigning authors. Compare Aiv, a second language with the same evaluator and deterministic generation. Track review minutes, paid model usage, failed attempts, verification time and independently accepted results. A safe escalation on contradictory inputs is a separate outcome. Reject any release gate that accepts a forbidden behavior. If a shared tool performs equally well at the same or lower total cost, credit the tool and keep the language claim open.

## Earlier experiments

**Research note · 20 December 2026 · Aiv 0.2.0-dev.14 baseline.** The first two measurements used the existing Kit. Later sections identify an intermediate dev.15 snapshot. The proposed integration spans roadmap stages 0.2 through 0.5. It makes no claim about production adapters, exclusivity or superiority over another language.

## Can an obsolete rule pass with a fresh ticket?

A synthetic waiting list used to skip parties too large for the available seats. The new policy skips only inactive parties. With one seat and two active parties of sizes two and one, the result must change from inviting the second party to inviting nobody.

- All twelve proposed bodies passed composition with the current ticket. The old ticket itself failed with C006. Ten bodies disagreed with the ordered-list reference within 320 cases. One more failed only when the grid grew to 322.
- Comparing the new result to a transformed input of the earlier program worked when the earlier program was correct. Changing one boundary in that program rejected the correct implementation 32 times and accepted the same inherited mistake. An independent example on the exact boundary exposed this error.
- The transformed-input rule and boundary example cost 71 o200k_base tokens together. A compact, separate reference cost 70. This gives a cross-check without evidence of cheaper authoring.
- A second experiment ran the original entry point. Over 322 ordered calls, the correct program matched all responses. Resubmitting the old decision disagreed 11 times. Fixing only the first example left 10 failures. A variant tuned to the grid failed once. Replacing just the entry invalidated the earlier artifact and changed the result.

Run `cargo test --locked --offline --test priority`. Read [the protocol](../../bench/priority/README.md) and [the runner](../../tools/cli/tests/priority.rs). The public cases and local digest can catch accidental drift. The same workspace contains the proposals, reference and runner. A protected trial still requires independent authority and resource limits. Keep execution outside `compose`.

## What reached the Kit

| Hypothesis | Current evidence | Remaining gap |
|---|---|---|
| An agent needs only a bounded part of the project. | [Impact](impact.md) follows resolved references, including callbacks. The integrated trial retained every observed change in four synthetic variants. | This is a review hint. The compiler still needs complete, valid inputs. The cost of the agent's entire delivery is unknown. |
| Deterministic work can leave application code. | A supported quorum change alters the generated policy and decision binding without rewriting application functions. | The document profile has a fixed scope. A machine cannot infer an arbitrary product rule from a changed sentence. |
| A checked permission can bound actions. | The [guarded host](access.md) binds each revision to its writer and each retry to its actor. [Protocol checks](protocol.md) cover specific handles, loans and replies. The [dispatcher](dispatch.md) records local responsibility. | The guarantee ends at each checked boundary. External grants, issuer behavior and recipient delivery require separate evidence. |
| A few examples can explain intent cheaply. | Five examples cover the seven modeled mistakes below. Grouping unresolved state decisions can reduce a questionnaire. | The example selector and decision template remain research prototypes. Hidden evaluation, independent interpretation and full verification are still needed. |

## One change, three observations

“Require three distinct approvals on the current revision for new publications.” A test generated only from the most obvious success case can miss three things. Did a repeated vote count twice? Did a retry overwrite the first publication? Did the application say “published” without making a change?

**Proposal.** Keep competing interpretations of a changed rule until an example distinguishes them. Present the smallest set of cases that distinguishes each known mistake from the intended rule. Use the same case identifiers in the agent's task, the checks on candidate code and a separately observed history. Keep additional acceptance cases out of the agent's view. The approved rule, interpreter and observer need independent review because one mistaken interpretation could contaminate all three.

A difference between two interpretations tells product engineering which decision matters. Once the rule is approved, a difference between the rule and a candidate is a repair request. A mismatch between the approved result and a durable write is an operational failure. These require different owners and actions.

## A bounded experiment in Aiv

I modeled one key and one request. Five inputs state whether the caller is currently authorized, a matching receipt already exists, the requested revision is current, how many distinct people approved it (0–3), and whether one of these votes was repeated. A repeat with zero voters is impossible. A matching receipt means the original target, caller and proposal have already been checked. The authorization in this example controls both publishing and receipt access. Revocation therefore blocks even a retry.

The reference outcome is denial (D), recovery of the original receipt (R), or a new publication with its pending notification (W). Both R and W display “published”. An authorized retry can recover a past publication even when the chapter has since changed. This is a finite decision model. It does not execute a database or dispatch an event.

| Deliberate change to this model | Distinguishable states out of 56 | Distinguishable by displayed response alone |
|---|---:|---:|
| Retain the old threshold of two | 2 | 2 |
| Ignore the revision check | 2 | 2 |
| Ignore the grant | 16 | 16 |
| Count a repeated vote as a distinct person | 1 | 1 |
| Discard a valid receipt after an edit | 7 | 7 |
| Repeat the write on a retry | 14 | 0 |
| Report a recovered receipt in place of a new write | 2 | 0 |

For each row, mark each incorrect implementation whose result differs from the reference. Select rows whose union covers all seven implementations. The following is one minimum, in generation order. The first line is the full legend charged to every group. The row contains the five digits in legend order and the expected outcome.

```text
grant receipt current uniqueVotes repeat. D=denied R=existing receipt W=write and queue. R and W both return published.
00130 D
10030 D
10130 W
10121 D
11000 R
```

| Selection | Cases | Distinct modeled faults exposed | Tokens, o200k_base and cl100k_base |
|---|---:|---:|---:|
| All admissible inputs | 56 | 7 | 252 each |
| First prefix covering every fault | 43 | 7 | 200 each |
| First five rows | 5 | 0 | 48 each |
| Five rows drawn uniformly without replacement | 5 | 2.71 on average | 48 each |
| Minimum covering set | 5 | 7 | 48 each |

The minimum follows directly from five disjoint groups of rows. A grant violation, a stale proposal, a valid fresh write, an approval overcount and a lost historical receipt require separate witnesses. The overcount row also catches the old threshold. The historical row catches duplicate writes. There are 16 × 2 × 2 × 1 × 7 = 448 such five-row sets among 3,819,816 possible sets. The average above comes from enumerating subset counts by covered faults, with 10,356,861 detections in total. Generation order groups similar rows, so the first five are a deliberately weak comparison.

The selected rows saved 204 visible tokens (81%) in this table. No author model saw the table. The calculation excludes the product description, syntax help, tools, orchestrator, reasoning, failures, retries, generation time and billing. The compact digits can be misread. Compare them against labeled examples before choosing any default representation.

**A counterexample to the selection itself.** Suppose a defective implementation repeats a write only when the original revision is still current. The selected recovery case has an obsolete revision, so all five examples pass. The full model catches it on `11130 R`, among other cases. Keep the unabridged checks in the evaluator. Do not select hidden tests based on the same seven mistakes.

### Reproduce the measurement

For this archived edition 3 program, use the dev.22 Kit with `bin/aivk single` or an explicit edition 3 console project. The baseline emits 56 lines. Each contains the input, the expected result and the seven alternatives in table order. The first draft used an unsupported discard binding and then exceeded the eight-binding limit. Naming the binding and extracting the result substitution solved both diagnostics without a grammar change.

```aiv
main!Print = rows(0)
rows i!Print =
  i == 64 -> Nil
  _ -> step(i)

step i!Print =
  let votes = i % 4
  let repeat = i / 4 % 2 == 1
  let fresh = i / 8 % 2 == 1
  let authorized = i / 16 % 2 == 1
  let receipt = i / 32 == 1
  let done = emit(authorized, receipt, fresh, votes, repeat)
  rows(i + 1)

bit b =
  b -> "1"
  _ -> "0"

count v = case v
  0 -> "0"
  1 -> "1"
  2 -> "2"
  _ -> "3"

outcome grant history fresh votes min =
  !grant -> "D"
  history -> "R"
  fresh && votes >= min -> "W"
  _ -> "D"

emit g h f v r!Print =
  let row = bit(g) <> bit(h) <> bit(f) <> count(v) <> bit(r)
  let want = outcome(g,h,f,v,3)
  let extra = case r
    True -> 1
    False -> 0
  let old = outcome(g,h,f,v,2)
  let stale = outcome(g,h,True,v,3)
  let grant = outcome(True,h,f,v,3)
  let votes = outcome(g,h,f,v+extra,3)
  let replay = outcome(g,h && f,f,v,3)
  r && v == 0 -> Nil
  _ -> ~p(row <> " " <> want <> " " <> old <> stale <> grant <> votes <> replay <> swap(want,"R","W") <> swap(want,"W","R"))

swap actual before after =
  actual == before -> after
  _ -> actual
```

Count differences from the middle character of each output triple. For response-only coverage, map W and R to the same response first. For subset counts, start with one empty set. For each output row, update sizes from five down to one by adding the number of smaller sets with mask `m` to the count for the union of `m` and this row's mask. The 128 masks cover seven independent bits. The entire computation needs 6 × 128 counters for the five-row comparison. The number of masks grows exponentially with the number of modeled mistakes. For larger sets, try a greedy rule that adds the most uncovered high-severity cases per token and report the remaining gaps.

For token accounting, keep only the first seven ASCII bytes of each selected line followed by a single LF, preceded by the legend and LF. Use `tiktoken-rs` 0.12.1 and `encode_ordinary` as in the [spelling test](../../tools/cli/tests/visibility_tokens.rs). The legend is 28 tokens. Each case adds four in this fixture.

## From requirements to useful warnings

An agent may translate a product request to a candidate policy. A checker should identify exactly which stated facts make a warning applicable. It should retain the source sentence, approved policy version, affected operation, conflicting obligation, synthetic witness, consequence, owner and potential remedy. The default response can be a short rule ID with the witness. Full explanations belong on demand, as in [Credo](https://credo.hexdocs.pm/explain_command.html).

For a request to “let people sign in with SSO and contact them by email”, distinguish authentication from contact. [OpenID Connect §5.4](https://openid.net/specs/openid-connect-core-1_0.html#ScopeClaims) makes email optional. [§5.7](https://openid.net/specs/openid-connect-core-1_0.html#ClaimStability) identifies the stable key as the validated issuer and subject pair. Two distinct identities can have the same address. An address can change while the identity stays the same. A nickname is a possible login alias and cannot authenticate a person on its own.

| Evidence in the specification | Proposed response | Smallest useful example |
|---|---|---|
| OIDC account linking uses email equality alone | Block automatic linking and request an approved linking mechanism | Two distinct subjects share an address |
| Email is required for every sign-in | Ask what happens when the provider omits the optional claim | A valid identity arrives without a contact address |
| A contact address is retained or exposed with no declared purpose | Warn about retention or plaintext visibility and name the field | Login succeeds without a stored address |
| Passwords must be retrievable | Block reversible storage of authentication passwords | A support agent can request a reset without reading the current secret |
| A notification must arrive exactly once but the receiver provides no deduplication contract | Report an unsupported guarantee | Receiver accepts, sender crashes before recording the acknowledgment |

Minimize stored personal data. Where recovery of a necessary contact address is authorized, protect it with managed authenticated encryption and separate access checks. Use a password hashing implementation such as Argon2id for local passwords. See OWASP guidance on [storage](https://cheatsheetseries.owasp.org/cheatsheets/Cryptographic_Storage_Cheat_Sheet.html) and [passwords](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html). These are proposed checks over declared semantics. A field name alone is insufficient. A clean specification cannot prove the identity provider, storage adapter or live application follows it.

## What to borrow, what to test

| Stage | Precedent and strength | Limitation and Aiv experiment |
|---|---|---|
| 0.2 | [Catala](https://book.catala-lang.org/en/5-1-literate-programming.html) keeps source provisions near executable rules. [CUE](https://cuelang.org/docs/tour/basics/unification/) exposes contradictory constraints. | A consistent translation can still miss a product requirement. Keep distinct sources and ask one question when two interpretations imply different outcomes. |
| 0.2 | [Cedar's symbolic compiler](https://docs.rs/cedar-policy-symcc/latest/cedar_policy_symcc/) can compare policy sets and construct counterexamples. | Policy equivalence is scoped to the model. Compare a case against actual emitted effects and durable state. An unsupported operation or incomplete search must return unknown. |
| 0.3 | [Hazel and ChatLSP](https://arxiv.org/abs/2409.00921) use typing and binding information to select context at a program hole. | Two available calls can have the same type. Supply a case that distinguishes them. Label incomplete context as provisional and check the whole project before acceptance. |
| 0.4 | [Koka](https://koka-lang.github.io/koka/doc/book.html) expresses effects in function types. Rust rejects [reuse after a move](https://doc.rust-lang.org/error_codes/E0382.html) and [captures that outlive a borrow](https://doc.rust-lang.org/error_codes/E0373.html). | A typed permission can expire independently of lexical scope. Consume each transaction handle at most once on each path. Check borrowed values in closures and messages. Keep receipts reusable. Revalidate external authorization at the action. |
| 0.4 | [Pony](https://tutorial.ponylang.io/reference-capabilities/reference-capabilities.html) constrains which references can pass between actors. [Erlang aliases](https://www.erlang.org/doc/system/ref_man_processes.html) can prevent future messages to a retired address. | Already queued replies can remain. Give each view opening a fresh identity and check it again when applying a reply, even after reopening the same key. |
| 0.5 | [OTP supervisors](https://www.erlang.org/doc/system/sup_princ.html) bound restart intensity. [P](https://p-org.github.io/P/getstarted/usingP/) explores message schedules, with [exhaustive checking](https://p-org.github.io/P/advanced/pex/) for small finite instances. | A restart cannot reconstruct an unrecorded decision. Compare a recorded schedule with an actual process kill before commit, after commit, and after the receiver accepts. Preserve the seed, ownership changes and observed state. |
| 0.5 | [PostgreSQL transactions](https://www.postgresql.org/docs/19/tutorial-transactions.html) commit related writes atomically. [SKIP LOCKED](https://www.postgresql.org/docs/19/sql-select.html) can let queue workers make progress. | Skipping locks gives an incomplete view of pending work. Measure queue depth independently. Bind a stable effect ID to a committed intent and reject acknowledgments from superseded workers. [An outbox can emit duplicates](https://docs.aws.amazon.com/prescriptive-guidance/latest/cloud-design-patterns/transactional-outbox.html). |

## Four information budgets for an agent

**Calibration, separate from the author trials.** I used the two frozen natural-language briefs, an offline media operation A and a typed editorial transaction B. I checked synthetic implementations against their separate Aiv references. These implementations served to hold answer length constant across strategies. No author's submission entered this calculation. A ran against 28,561 time combinations. B covered 7,488 typed proposals. It used the ordinary transaction entry and a separate Aiv bridge for decisions outside the wire format.

Both tasks already supplied an exact header. A valid starter project using constant results allowed the dev.14 Kit to infer the interfaces without seeing a reference body. These are the actual outputs of `aivk describe candidate.window --signature` and `aivk describe candidate.main --signature` in the respective projects.

```text
candidate.window(duration:Int,start:Int,stop:Int,resume:Int)->Int
candidate.main(key:String,next:domain.Document,prior:Result(domain.Document,Nil))->tx.Decision
```

Count each UTF-8 message separately with `encode_ordinary`, retaining the final LF. Each CLI query includes the command spelling and stdout. The external test command and its reply form a different cost item. Compiler validation alone accepted both deliberately incorrect calibrations. Only the evaluator detected the behavior changes.

| Visible text charged in all four strategies | A | B |
|---|---:|---:|
| Original brief | 135 | 233 |
| Passing calibration, complete source | 52 | 200 |
| `aivk check --json` and stdout | 20 | 20 |
| External `aiv_eval` invocation and JSON verdict | 41 | 41 |
| Total before discovery | 248 | 494 |

| Strategy | Additional Kit queries | A / B total, o200k_base | A / B total, cl100k_base |
|---|---|---:|---:|
| Direct | None | 248 / 494 | 248 / 494 |
| Verify the interface | `describe --signature` | 272 / 524 | 272 / 524 |
| Focused assistance | Signature plus tailored `teach` | 310 / 605 | 310 / 605 |
| Broad inspection | `describe --json`, `context candidate --types`, `discover --all` and tailored `teach` | 400 / 742 | 397 / 740 |

The tailored lessons were `aivk teach --function --conditions=guard` for A and `aivk teach --conditions=guard,case --transaction` for B. These are complete-operation tasks. The dev.14 operation-specific `teach` card would have asked for a body only. The broad strategy used the same operation names as above. In this baseline `discover --all` returned `none` for both starters despite B having available constructors. A query by the qualified constructor name recovered its signature. Keep the type description visible if selecting a constructor affects the decision.

The external runner used `aiv_eval a src/candidate.aivl` or `aiv_eval b src/candidate.aivl`. It compared each returned JSON decision with its reference. Its aggregate verdict includes the task, status, counts and visible brief and submission token counts. The evaluator was sealed outside the working tree. These aggregate figures document a local measurement. Reproducing exact totals also requires the sealed inputs, calibration bodies, evaluator and baseline compiler. The recorded SHA-256 digests are for provenance and cannot prevent a participant with filesystem access from reading a case.

| Frozen input | SHA-256 |
|---|---|
| A brief | `67ead39177263416638b967b57d764684d8f28ee0dafad55d28ee8b1c117e3ef` |
| B brief | `872913b15217fc105afff3ed3d53736fd9ba62875f3addf7d0cf7dfcff11355f` |
| Oracle checksum manifest | `5fa2ed2b00535bf190b083d87fafa111016460ada8cf4af6c76ffb2222bc601f` |
| Local Kit executable | `769aa7ddea4a861696475d5106fb1894cf6162e7d40e7b13e5057e5f5db19a99` |

### When is help worth its cost?

A deliberate behavioral error added 114 visible tokens on A (52 for the failed draft, 20 for checking, 42 for the failed evaluation). On B it added 259 (196, 20 and 43). These counts reuse the original brief, allow one extra draft and assume that the following draft succeeds without reading an additional hint.

For a single attempted repair with cost `R`, paying `H` tokens upfront only breaks even if it reduces the probability of that repair by at least `H/R`, at equal final acceptance. The focused strategy would need to avoid 54.4 percentage points of such repairs on A and 42.9 on B. The broad strategy would need more than one such repair on A. This is a crossover calculation. It measures no model's probability of a mistake.

**Recommendation.** Prefer an existing, complete checked interface. If the interface is stale or missing, refresh only that operation. Ask for the missing syntax or the smallest distinguishing case when a concrete mismatch appears. Broaden context when a decision depends on another rule. A trusted orchestrator can run the complete checks outside the model conversation and pass back one bounded observation. Count its execution cost even if that saves visible text. Do not trade away authority checks to fit a smaller prompt.

This accounting assumes the model sees the complete CLI and evaluator replies. It excludes starter project creation, tool wrappers, hidden reasoning, cache behavior, setup, billing and human review. A controlled trial must also charge unsuccessful sessions and divide total spend by delivered changes. Comparing the expense of a complete application requires including maintenance of the Kit and its alternatives.

## The strongest case against maintaining a new language

A product team could start with one of these alternatives. Their components cover substantial parts of the proposed system. The combinations below are designs for controls, without an integration or performance claim.

| Control | What it could replace | What the comparison still owes |
|---|---|---|
| Elixir and PostgreSQL | [Ash field policies](https://hexdocs.pm/ash/policies.html#field-policies) for per-field visibility, [AshCloak](https://hexdocs.pm/ash_cloak/readme.html) for encrypted attributes, [Ecto.Multi](https://hexdocs.pm/ecto/Ecto.Multi.html) and [Oban](https://hexdocs.pm/oban/Oban.html) for jobs staged with a transaction, plus OTP supervision | Test all release paths after decryption. Keep a database invariant for durable deduplication and test concurrent retries. [Oban's basic uniqueness mechanism](https://hexdocs.pm/oban/unique_jobs.html) documents race limits. |
| Rust with libraries | [SQLx transactions](https://docs.rs/sqlx/latest/sqlx/struct.Transaction.html) consume the transaction on commit or rollback. [Typestate](https://docs.rs/typestate/latest/typestate/) can constrain state transitions. [Cedar](https://docs.rs/cedar-policy/latest/cedar_policy/struct.Authorizer.html) evaluates authorization requests. | Compare the boilerplate and compiler rejection paths for the same scopes, including captured references. Authorization at the live operation and post-commit recovery remain part of the application. |
| Go with a policy service | [River](https://riverqueue.com/docs/transactional-enqueueing) enqueues work in the same PostgreSQL transaction as the change. [OPA](https://www.openpolicyagent.org/docs/policy-testing) supports policy tests and structured reports. | Measure the cost of checking authority at every use, controlling stale replies and prohibiting leaks across the application boundary. |
| Gleam plus a Kit | [Opaque types](https://tour.gleam.run/advanced-features/opaque-types/), [typed actors](https://hexdocs.pm/gleam_otp/gleam/otp/actor.html) and [OTP supervision](https://hexdocs.pm/gleam_otp/gleam/otp/static_supervisor.html) can share the Aiv host and a separate verifier. | Keep host and verifier identical. Attribute any gain from call selection or generated scaffolding to the shared Kit. Isolate the effect of the surface language in a separate trial. |

The most economical rival may be to ship only the requirement checker, interface queries and trusted runtime on a known language. A separate grammar, compiler, editor support, security maintenance and training all have recurring costs. Aiv earns those costs only by preventing an important failure the smaller system still admits, or by reducing complete delivery cost at equal guarantees. Require an alternative with the same helpers, evaluator access and opportunity for optimization. Report the first application separately from subsequent changes to avoid hiding fixed costs.

## What a successful derivation can miss

A local development build of dev.15 (SHA-256 `5fc99fcbfc73a2fe862bc0fa8d389e5d15adc8ec83904c6228d082993fdf7e0c`) supplied the following measurements. This identifies an intermediate snapshot. Repeat the checks against a release before carrying a finding forward. I tested the [advisor](../../tools/cli/src/advice.rs), [document derivation](../../tools/cli/src/derive.rs), [access contract](../../tools/cli/src/access.rs) and [host checks](../../packages/server/access.hrl) against synthetic copies of the [sample product](../../examples/review/product.toml).

For each variant I ran the strict review against the base, previewed the derivation, and where allowed generated a fresh project under the returned revision and verified it. The comparison in this snapshot explicitly covers approval rules. I compared the artifact, policy, source, history and revision separately.

| Single variant or related group of changes | Strict review | Derivation | Result compared with base |
|---|---|---|---|
| Original product | Clear | Verified | Baseline |
| Raise the declared minimum and text from two to three | Clear | Verified | New artifact and policy, same history |
| Change only prose to require an owner-only title and encrypted status | Clear | Verified | Same artifact and policy |
| Change only prose to require one inbox item per eligible follower with opt-outs | Clear | Verified | Same artifact and policy |
| Switch the provider from OIDC to local password with nickname and Argon2id | Clear | Verified | Same artifact and policy |
| Omit the email and declare no contact purpose | Clear | Verified | Same artifact and policy |
| External delivery with declared deduplication | Clear | Refused | Unsupported profile |
| External delivery without deduplication, promising one delivery | Blocked | Refused | PUB05 and PUB06 |

The two prose-only variants changed the source revision. In both cases the original project also passed `--verify` under the **new** preview's pin. The approval-count change correctly rejected that original project. The tool verified correspondence to a generated template. Counting these results as fulfilled natural-language requirements would miss both a privacy conflict and a delivery conflict.

- The sampled template granted members access to the title and placed status in its SQL plaintext projection. Marking status visible discloses a fact even when every content field stays encrypted. The product statement needs separate decisions for who can read each field, which fields can appear in SQL and whether visibility changes across publication. A role filter on a final response does not prove that earlier processing or derived fields cannot reveal information.
- A [local inbox marker](dispatch.md) represents a committed publication. Its presence does not establish a recipient list, consent, downstream delivery or eventual success. Cancellation, an exhausted retry budget and a stopped dispatcher are separate possible outcomes. Record the deployment owner responsible for each pending step. A promise of delivery needs evidence from the intended receiver.
- Provider validation, revocation and address retention are external obligations. The local identity directory is not an OIDC client or a password verifier. A service can remain identical when the provider changes. Verification still needs current evidence at that boundary. Checking a separate authorization file inside a database transaction leaves a gap between the last check and commit.

**Two decisions hidden by a static list of roles.** The earlier host excluded only the live owner from approvals. A transfer could count the original author as a reviewer. An authorized editor could recover a matching publication receipt without proving they initiated it. The finite model at the start of this chapter assumed the host already checked that relationship. The guarded storage revision below addresses both discrepancies.

An additional identity-only probe changed local login from nickname to email while keeping the declared email purpose as contact. The strict review remained clear. Decide whether login implicitly adds a second purpose. The privacy review should show both intended uses before sign-off.

### Follow-up after the document profile changed

I repeated the probes against a later dev.15 executable (SHA-256 `e9a9898edcaacc5cabf42eed5776c3afb651395f87ffe9c2fdd2c95e0b1b92d1`). The earlier table records historical results. The following observations supersede them for the revised [sample](../../examples/review/product.toml).

- Omitting `[document]` blocked derivation. Explicitly setting owner-only titles and disabling `status_exp` changed the generated policy. Refusing the local inbox raised DOC01. Restricting status at the API while exposing it in SQL raised DOC02. The earlier contact-only login probe raised ID12.
- The two prose-only conflicts still produced the original enforcing artifact when the structured decisions stayed fixed. The preview now reports `requirement_interpreted: false`, specifies a local marker and lists external obligations. The old project failed verification against the new revision with S004. Its `decision.json` binding was stale. The integrated impact command requested full review for that decision change.
- A binding detects a different requirement. It cannot resolve a contradiction in the approved text. Require a distinguishing case or leave that interpretation unresolved. Independent acceptance remains necessary.

### What a transfer now preserves

The [guarded host](../../packages/server/access.hrl) now seals an opaque writer reference with each revision. It uses the namespace, document key and authenticated local subject. It excludes both the stored draft writer and the current owner from publishing and supplying approvals. A new draft revision records its own writer. A replacement credential for the same subject can recover a receipt while the subject retains the required role. Another subject cannot. The caller cannot supply this reference, and the vote, response and SQL projection never contain it.

I ran a temporary BEAM harness over five writers, five current owners, five candidate publishers and 32 approval subsets with duplicated votes. Four subjects were editors. The quorum was two. The host accepted 856 of 4,000 combinations, matching an independent count of eligible people. It rejected stale revision attempts and cross-subject replays in the harness. The exercise used the real parser, approval checks and frame codec through a simulated key and cipher change. In-memory substitutes handled database operations. The separate [PostgreSQL test](../../tools/cli/tests/access_postgres.rs) exercises actual transfers, key rotation and credential changes.

The [storage format](../../tools/cli/src/runtime.rs) for protected histories is now `aiv/access v2`. Earlier protected frames lack attribution. Never manufacture it from present ownership. A subject ID must remain stable and cannot be reassigned to another person. The trusted directory still changes independently of a SQL commit. See [the operating limits](access.md).

## Choosing calls after a rule changes

For the supported sentence `Require 3 approvals.` the sampled Kit generated the same artifact as changing the structured minimum and text together. The Aiv source files and `describe review.main --json` result remained identical. Only `access.minimum` changed in the generated manifest. The runtime checks the new quorum. **No application function needed rewriting.** The observer still needs to check a new request with two approvals, a valid one with three, a retry of an old receipt and renewal of the operator directory for the new policy.

Other applications implement a decision in several helpers of the same type. A local prototype measured how many such signatures an agent needs to see for an impact review. It used the real Kit, an independent synthetic project and a temporary Rust harness. The following table describes that early experiment. The [integrated command](impact.md) now checks the changed bodies directly, including an unrelated edit that escaped the early graph.

1. Compile a pure Aiv module with 32 candidate functions of type `domain.Facts -> Bool`. Include decisions for quorum, editing, reading, opt-out, publication, replay, notifications and retirement. A fixed caller `review.evaluate` supplies the reference parameter `f`. Use two protected zero-argument functions as the only sources of the minimum approval count and member title visibility.
2. Run `aivk discover review.evaluate --args f --to Bool`. Get the resolved direct calls for each result using `aivk describe review.FUNCTION --json`. Starting from a changed policy function, follow the graph backwards to all callers. Keep the intersection with the original authorized signatures. A selected call may merit review even when no feasible input changes its answer.
3. For each variant execute every original and revised candidate in Aiv on the same 640 inputs. Use 0–4 approvals and all Boolean combinations of owner, editor, member, matching receipt, current revision, follower and opt-out. Compare 20,480 Boolean outputs per variant. The synthetic caller graph is acyclic. The finite inputs include overlapping roles. No database or production data enters this comparison.
4. Fall back to the full inventory when the inputs outside the approved changes differ. The prototype compares the manifest, domain, driver and every line outside the two fixed declarations. A production version would require checked declaration identities, unchanged types, compiler version, authority, imported modules and trustworthy bindings to each policy fact. An incomplete graph or a change to an unknown input must also widen the review.

| Change | Calls shown out of 32 | Functions with changed answers | Differing outputs | Inventory tokens |
|---|---:|---:|---:|---:|
| Unfiltered inventory | 32 | — | — | 246 |
| Two approvals to three | 8 | 7 | 168 | 58 |
| Restrict title reads to the owner | 3 | 3 | 520 | 22 |
| Both changes | 11 | 10 | 688 | 80 |
| New quorum plus an unrelated edit to late replies | 32 | 8 | 488 | 246 |

All four variants had **identical full signature lists**. The first three reduced inventories retained every function that changed an observed output. One extra notification branch was conservatively selected because its owner and reviewer conditions were mutually exclusive. In the last variant the naive graph missed `late_reply`. The source comparison triggered the fallback and kept it in view. This is why a short inventory must never be treated as permission to skip independent tests.

These token counts use o200k_base on the returned signatures including LF. They exclude the common user question. Obtaining the graph through the model would have added **2,137 tokens** (316 for invocations and 1,821 for JSON). Compute the graph inside the trusted Kit, cache it only for the checked snapshot and charge its actual execution cost to the trial. A smaller list is useful only if it preserves relevant context and measurably reduces delivered cost. This pilot covers a chosen project with explicit policy dependencies. A hidden dependency, unrelated code changes or a newly imported provider requires reconsidering the boundary.

## When all current tests pass for the wrong reason

Should someone still be able to unsubscribe from notifications if tomorrow only the owner can read a document's title? A developer could choose a helper that checks permission to see the notification subject. In the initial synthetic project it returns the correct answer on **every one of the 640 inputs**. A later change to title privacy would then quietly change the unsubscribe policy.

[Disambiguation by example](https://www.microsoft.com/en-us/research/wp-content/uploads/2015/11/uist15.pdf) and [question selection in program synthesis](https://xiongyingfei.github.io/papers/PLDI20.pdf) provide precedents. The Aiv proposal is to vary one *policy* in an isolated copy when varying data alone leaves two legitimate calls indistinguishable. Obtain the intended dependency from an approved contract or an explicit product decision. Keep that relationship as a regression check. The user should never have to choose an internal function name.

I grouped the 32 helpers by their complete 640-answer vectors. I then repeated the grouping across the three permitted variants in the previous experiment. The comparison counts inputs where the two helpers within a pair give different answers.

| Candidate pair | Original | Higher quorum | Private title | Both changes |
|---|---:|---:|---:|---:|
| `can_read` and `title` | 0 | 0 | 240 | 240 |
| `subject` and `unsubscribe` | 0 | 0 | 120 | 120 |
| `can_preview` and `show_votes` | 0 | 0 | 0 | 0 |

Originally 26 of 32 functions had unique behavior. Considering all four configurations together increased this to 30. The remaining pair requires another source of intent. Asking only about the new configuration would introduce a different ambiguity between `private_address` and `title`. Preserve the earlier observations.

**Cost of asking.** For a separate simulation I treated each of the 32 original helpers as a target in turn. Start with the 29 distinct answer vectors. Choose the row that splits the remaining vectors closest to evenly, preferring fewer true flags plus a penalty of one for a positive count, then the earliest row. Ask for the target's Boolean answer and eliminate incompatible vectors until one remains. Return every name with that vector. A simulated perfect respondent needed 4–6 questions per target, averaging 4.91. With a legend, packed digits, answers and remaining signatures, the mean visible cost was 62.53 o200k_base tokens. With labeled questions it was 185.72. Asking one further question for each of the four targets separable by title visibility added 59 tokens in total, including the savings on returned signatures.

For replication, index rows by approvals plus 5 times a seven-bit number. From least to most significant, its bits represent owner, editor, member, receipt, current, follower and opt-out. The compact transcript starts with `Approvals followed by owner editor member receipt current follower optout. Reply 1 for true or 0 for false.` Each question is eight digits in that order. Each answer is one digit. Labeled questions follow `Approvals 0. Owner no. Editor yes. Member no. Receipt no. Current no. Follower no. Opt-out no. Should the result be true?` with yes or no answers. The additional question was `If only owners could read titles, should an editor with no other flags or approvals still succeed?` For the follower pair, substitute `an editor who follows, without other flags or approvals`. Count each line separately with its LF.

**Why this cannot certify a program.** I also considered changing one Boolean answer at a time for every target. Of 20,480 such variations, 20,323 would leave the original question transcript identical. These deliberately rare changes are a stress test. They do not predict the real frequency of mistakes. No human or model participated, no tool overhead was counted and the prompts give no advantage over a known correct helper name. Use an existing specification to answer questions internally when possible. Ask a product engineer only about a consequential ambiguity that remains. Never infer consent from silence or run policy variants against live data.

### Reproduce the call-selection experiments

The [integration fixture](../../tools/cli/tests/impact.rs) includes the complete Aiv rule module, record, manifest, input numbering and observer. Run `cargo test --locked --test impact -- --nocapture` for the integrated comparison. To repeat the earlier graph trial, use its 32 discovered signatures and the two named policy inputs only. To repeat question selection, group the fixture's response columns as described above. Neither the decision tree nor the counterfactual questions are built-in Kit commands.

## Can a state table reduce clarification cost?

**Local prototype only.** An offline export needs a decision when the sender cannot tell whether an earlier attempt finished. The experiment selects an action. It neither sends data nor establishes that a retry is safe. [DMN decision tables](https://www.omg.org/spec/DMN/1.5/PDF#page=80) distinguish overlapping rules and match policies. [SCXML](https://www.w3.org/TR/scxml/) specifies priority when transitions conflict. Here each state and event must have exactly one approved action. No priority rule silently resolves a conflict.

The synthetic brief was “Select the action for an offline export. Start a queued export on dispatch, stop it on cancellation. Begin a check on a timeout while sending. Use a single rule per event for saved, missing and cancel both while sending and after a timeout. Ignore every other pair.”

The contract provided the state names, event names and permitted options separately. It gave the same three decisions to both representations. `Unknown` means the export timed out. The original request explicitly links that state to `Sending` for three events. Without that sentence, merging the six unanswered cells into three would silently rule out 56 of 64 possible binary assignments.

```text
Dispatch Timeout Saved Missing Cancel
Queued Start Ignore Ignore Ignore Stop
Sending Ignore Check ?saved ?missing ?cancel
Unknown Ignore Ignore ?saved ?missing ?cancel
Done Ignore Ignore Ignore Ignore Ignore
Stopped Ignore Ignore Ignore Ignore Ignore
```

The prototype asked one question with labeled answers.

```text
Before and after timeout, which action should each event take? Saved (Finish/Review), Missing (Retry/Review), Cancel (Defer/Review). Label each choice.
Saved Finish
Missing Retry
Cancel Defer
```

These are equivalent conventional Aiv decisions for those answers, in the syntax of that release.

```aiv
pub type State { Queued Sending Unknown Done Stopped }
pub type Event { Dispatch Timeout Saved Missing Cancel }
pub type Action { Start Check Finish Retry Defer Review Stop Ignore }

pub pure choose(s,e) {
  case s,e {
    Queued, Dispatch -> Start
    Queued, Cancel -> Stop
    Sending, Timeout -> Check
    Sending, Saved | Unknown, Saved -> Finish
    Sending, Missing | Unknown, Missing -> Retry
    Sending, Cancel | Unknown, Cancel -> Defer
    _, _ -> Ignore
  }
}
```

I wrote a temporary Rust harness to check rows, bind only approved options and expand every cell to an explicit Aiv case arm. The ordinary function used grouped patterns and a fallback. I compiled and ran both forms on BEAM for all eight permitted answer triples and every state and event. **All 200 paired results agreed.** Two programs can agree on the wrong interpretation.

| What the agent sees | o200k_base tokens |
|---|---:|
| Original brief | 54 |
| Six individual questions with responses | 109 |
| One question requesting separate choices for each state | 48 |
| One question using the shared rule, answers by position | 36 |
| Same question with labeled answers as above | 45 |
| Open table / filled table | 47 / 43 |
| Conventional function with the same three slots / filled function | 80 / 78 |
| Generated exhaustive function | 202 |

Count the literal blocks with LF. Exclude the common three type declarations from both functions. Placeholders are template data outside Aiv. The open function replaces the last three named outcomes with their respective placeholders. The cost of the temporary harness, tool wrappers, model reasoning, retries and author review is absent. Treat the dialogue figures as scripted examples. No model or product engineer participated. Both representations can use the same compact dialogue. Most of the questionnaire saving came from asking the questions together.

**Failure probes.** A duplicated state, missing state, short row, reordered events, unrecognized action, changed grouping, unanswered slot and disallowed option each stopped the template. The ordinary function still compiled after dropping its cancellation branch and gave two wrong answers. Adding an event silently reached the ordinary fallback. The generated function failed exhaustiveness checking, as did deleting one generated arm. A fully explicit handwritten Aiv match would have the same protection. A permitted but unintended `Review` and an incorrect fixed cell both passed structural checks. Keep the approved template immutable and test the answers independently.

**Where the advantage ends.** Adding rows `State5` onward and columns `Event5` onward, all returning `Ignore`, cost 77 tokens at 7×7, 97 at 8×8 and 1,177 at 32×32. The sparse Aiv function remained at 78 in this workload. Use a table only for a small closed domain. For a known template the labeled answers alone cost ten tokens. Keep shared rules and missing decisions in the trusted Kit until a controlled trial shows an advantage for changing the language.

## Research questions by stage

| Stage | Question that could change the decision |
|---|---|
| 0.3 | On unseen requirements, does asking only about unresolved choices reduce cost per accepted change, including delays, compared with the same dialogue and ordinary Aiv functions? |
| 0.4 | Can the checked lifetime rules survive useful helper extraction, exceptional exits and captures without excessive false rejections? |
| 0.5 | Under interrupted work, renewed grants and concurrent workers, can an independent observer explain every terminal outcome and bound the backlog? |
| 0.6 · deferred | What evidence would a replacement adapter need to preserve the same guarantees? No implementation or validation of this stage is included here. |

## Admission test for the combined system

Apply the [eight questions](principles.md) at the smallest useful layer. Keep example selection and warning explanations in the Kit. Use the compiler for nominal types, transitive effects and checked resource lifetimes. Runtime owners validate live identity and durable changes. An independent observer verifies the resulting history. Record an explicit unknown when observations or contracts are incomplete.

1. Freeze a small standalone operation and a larger service with several changing dependencies. Collect a prediction **before** revealing the requested edit. Preserve the source snapshot, allowed imports, model, effort, budget, deadline and permission set. Keep the independent oracle outside the editable deployment.
2. Randomize new task variants between signatures alone, signatures with a full decision table and signatures with selected examples. Compare equivalent helper libraries on another language under the same runtime and authority. Include ordinary changes unrelated to security. Measure whether adding unrelated modules or one broken module changes context size, latency and availability.
3. Score valid deliveries, false rejections, undetected defects, clarification quality and successful recovery. Measure all tokens, fees and elapsed time per accepted delivery, including failures. Report zero successes separately. Measure p50 and p95 latency, memory, queue growth, retries and recovery time under the same load. A smaller source file cannot establish cheaper delivery.
4. Require the candidate to pass independent happy paths, previously unseen changes and retained failures. [EvalPlus](https://arxiv.org/abs/2305.01210) shows that broader tests can expose missed defects. [OpenAI's SWE-bench review](https://openai.com/index/why-we-no-longer-evaluate-swe-bench-verified/) documents the risk of tests that reject a valid solution and leakage of published answers. [Anthropic's evaluation guide](https://www.anthropic.com/research/demystifying-evals-for-ai-agents) distinguishes final environmental state from the agent's transcript. Audit the test harness itself.
5. Reject the design if any promised critical guarantee fails. Drop compact examples if they increase repair cost or false acceptance. Retain the smaller alternative if an ordinary library and equivalent tools provide the same guarantees at lower total cost. The bounded experiment supports trying better examples. It does not establish a need for a separate language.
