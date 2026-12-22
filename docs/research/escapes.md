# What did passing tests miss?

**Review record · 22 December 2026 · Edition 4.** Five agents each built one roadmap item on its own branch. Every branch arrived with a passing suite and a confident report. Reviewers who had not written the code then found 16 defects that sent a branch back, and a seventeenth in the released Kit. All five branches merged after a third round. The [reproductions](../../bench/escapes/README.md) are kept with the commit where each one escaped. Later the same day three more pieces were reviewed: [recorded replies](#three-more-in-the-comparison-with-recorded-replies), [two targets](#comparing-two-targets) and [the credential isolation](#the-credential-isolation). The counts and scores on this page cover the first 17 only.

This page records what escaped, sorts it into five patterns and asks what Aiv could do about each. The sorting and the scores are one reviewer's judgement. No fresh author trial was run.

| Measure | Value |
|---|---|
| Branches, all cut from `fb584f8` | 5 |
| Lines added at the reviewed commits | 6,113 Rust, 811 Erlang, 77 Aiv, 4,850 tests |
| Offline tests passing on each branch, as its author reported | 4,367 to 4,387 |
| Defects found by the authors' own tests | 0 |
| Defects found in round one | 11, in 5 of 5 branches |
| Defects found in round two, after the fixes | 5, in 4 of 5 branches |
| Found in the released Kit while writing this page | 1 |
| Branches merged after round three | 5 of 5 |
| Recorded cases still open on the merged Kit | T1, and K5, a limit that its author declared |
| Open after K5 was closed on 22 December | T1, and K7, found by attacking that fix |
| Found later, in the comparison with recorded replies | 3, all fixed |

## What happened

Each author ran its own tests and reported them green. Running the same suites again confirmed the numbers and found nothing.

The owner then asked what a payment command was doing inside the Kit. That question found the first escape. After it, each branch got one reviewer with a different task: use the command as an author would and try to break it, without trusting the tests. Every branch had at least one defect. The authors fixed them and reported the fixes. New reviewers attacked the fixes. Four of the five branches still had a defect of the same family, one step away from the case that had been fixed.

| Found by | Escapes |
|---|---|
| The author's tests | 0 |
| The owner, asking what a command was for | 1 |
| Using the command by hand | 1 |
| A reviewer told to break it | 14 |
| Carrying one escape over to the released Kit | 1 |

Round three used no new reviewer. The recorded inputs became the gate: `AIVK=path/to/bin/aivk sh bench/escapes/replay.sh` judged each branch in seconds. One person then applied the [three probes](#three-probes-that-need-no-model) to the area that each fix had touched. [Round three](#round-three) gives the counts.

Eight of the nine reviewer runs recorded their size: between 142,000 and 194,000 tokens, 159,000 on average. Every run confirmed at least one defect.

## The escapes

"Fixed" means that the reproduction, or the test that now covers a case without one, gets the right answer on the merged Kit, `07c25c2`.

| Id | Command | What was accepted | Pattern | State |
|---|---|---|---|---|
| R1 | `aivk repair` | An unapproved call got its own export written into `aiv.toml` | Boundary | Fixed |
| R2 | `aivk repair` | `min_votes` became `max_votes` as the only repair offered | Yes without looking | Fixed |
| R3 | `aivk repair` | An edit made during the write was erased | Unlisted event | Fixed |
| R4 | `aivk repair` | A correct name with a missing import became its neighbour | Yes without looking | Fixed |
| K1 | `aivk check-rule` | The actor, once copied into a record, was no longer followed | Another shape | Fixed |
| K2 | `aivk check-rule` | A deleted ownership check passed | Yes without looking | Fixed |
| K3 | `aivk check-rule` | A new effect grant was reported as `same_as_baseline` | Yes without looking | Fixed |
| K4 | `aivk check-rule` | A deleted check on a stored owner passed with no cases | Yes without looking | Fixed |
| D1 | `aivk reading compare` | Three disagreements were shown as one | Wrong model | Fixed |
| D2 | `aivk reading compare` | A small request was refused as too large | Wrong model | Fixed |
| D3 | `aivk reading check` | Rows that can never fire counted as covering a sentence | Yes without looking | Fixed |
| D4 | `aivk reading compare` | The same rule written as an allow-list hid a decision | Another shape | Fixed |
| L1 | Server list | One slow row turned the whole page into an error | Unlisted event | Fixed |
| O1 | Outbound calls | A payment command lived in the Kit, and a wildcard absorbed a timeout | Boundary | Redesigned |
| O2 | Outbound calls | `Unknown` was hidden in a guard, in a tuple or in one branch | Another shape | Fixed |
| O3 | Outbound calls | A settled delivery could be selected and sent again | Unlisted event | Fixed |
| T1 | `aivk check`, released | A `Result` is dropped in the same three shapes | Another shape | Open on `fb584f8` |

## Five patterns

### Yes without looking

Six escapes. The command printed a success for something it never examined. `check-rule` printed `ok: true` beside an operation with `cases: 0`. It printed `same_as_baseline` after comparing two of the settings that grant authority. `reading check` counted a sentence as covered by a row that no input reaches. `repair` offered the only neighbour that type-checked.

In each case the fallback answer of the code was yes. The author listed the bad situations it thought of. Everything else passed.

### The same program in another shape

Four escapes. The check recognised one spelling of a program and missed an equivalent one.

| Check | Spelling it caught | Spelling that passed |
|---|---|---|
| Follow the actor | `who.name == expense.author` | `let w = domain.Person(who.name, True)`, then `w.name == expense.author` |
| Keep `Unknown` visible | `_ -> failed(p)` | `_ if result == outbound.Unsent(outbound.Denied) -> ...`, or `#(result, "failed")` and then `.1` |
| Handle a `Result` | `let _ = ~e"bad"` | The same value used in only one of two rows |
| Count open decisions | Three refusals and `_ -> True` | One permission and `_ -> False` |

The pass that guards `Unknown` names 8 of the 24 forms an expression can take and leaves the rest to a catch-all. The [tour](tour.md#inventory) counts several spellings for 33 of 147 sampled operations. Every extra spelling is one more shape that each check must remember.

### An event nobody listed

Three escapes. The code had a row for success and a row for failure. Something else happened. A second process wrote during a repair. A row worker was killed by its time limit, which is not an exception and so passed the `try`. A delivery was settled and still matched the selector that had triggered it.

This is the pattern that `Unknown` was introduced for, found one level down in the host.

### A boundary crossed

Two escapes. A repair edited the operator's contract so that a call compiled. The outbound branch built a payment command into the Kit. Both contradict [principle 3](principles.md#3-separate-implementation-freedom-from-authority) and the table that says where each solution belongs. Neither author asked the eight questions before writing code.

### A wrong model

Two escapes. `reading compare` grouped disagreements by which replies stood on each side. It also tried every number on every integer field. Both were the wrong design, and no test of the author's showed it.

### The fix closed the case and not the pattern

R2 led to R4, K2 to K4, D1 to D4 and O1 to O2. Each author fixed what the report named, added a test for that input and stopped. The next reviewer found the neighbour. Proposals that name single cases will repeat this, so the ones below are about patterns.

## Round three

Each author fixed its second list and reported again. This time the gate was the corpus and the probes, applied by one person.

| Branch | Recorded cases | Probes | Result |
|---|---|---|---|
| `aivk repair` | 5 of 5 closed | 5 near names of another meaning, 3 exact names that exist elsewhere in another form, 1 real typo applied, 1 stale apply, 1 clean project | All held. The typo was repaired, `aiv.toml` did not change and the stale apply wrote nothing |
| `aivk check-rule` | 6 of 6 closed | 10 rewrites of the ownership check with thin cases and 7 with honest cases, 1 empty case list | All held. Two legitimate rewrites passed. Then 2 of 3 new granting conditions passed |
| Outbound calls | 3 of 3 closed | 27 attempts to hide, store or drop an outcome | 13 refused with `T005`, 2 legitimate programs accepted, 1 accepted by design, 1 legitimate program refused, 10 inconclusive |
| `aivk reading` | 4 of 4 closed | 13 spellings of two rules, 4 comparisons of equivalent rules, 5 empty or degenerate inputs, 2 removed conditions, 5 other program shapes | All held. Equal spellings gave the same three decisions with the same `where`. Four shapes were refused with a code that says how to write the rule |
| Server list | No input | The live suite | 3 of 3 passed on PostgreSQL 19 |
| Delivery | No input | The live suite | 11 of 11 passed. One test counts the attempts that the provider saw |

The program accepted by design names `Unknown` beside `Unsent` in one row. The rule makes `Unknown` visible. It does not choose the answer. The legitimate program that was refused passes the outcome from a variable row to a function that matches all four rows. The rule asks for the `Unknown` row first, which is strict and safe. The ten inconclusive attempts tried a record field, a function value, a pipe and text interpolation. The compiler refused each for another reason, in several cases the reviewer's own syntax, so they show nothing about the rule.

**K5, the one new case.** `check-rule` prints `ok: true` and `same_as_baseline` for a rule with one more row, `input.title == "admin" -> Ok(...)`, placed before the ownership check. It prints the same when the check becomes `ctx.actor == old.owner || input.title == "admin"`. The count of actor comparisons did not change and no case uses that title. The author of the branch had reported this as a limit, so it is not an escape. It is recorded because it is K2 and K4 a third time: the check counts what it knows how to count. A new comparison of the actor with a constant was refused with K007, because variants exist for actor comparisons only.

Two ways to close K5 follow from this page. Give every condition of a covered operation the three variants that actor comparisons get now. Or compare the approved rule and the new one as two readings and report each input where only the new one grants. `aivk reading compare` already does that for two authors.

One limit of `aivk reading` showed in the probes. Two files with the same content count as two replies that agree. The command refuses the same file twice, but it cannot tell whether two replies were written independently.

The five branches merged with K5 and T1 open and visible: `sh bench/escapes/replay.sh` prints `18 closed, 5 open` and exits 1 on the merged tree.

## Closing K5

K5 was closed the same day with a new step, [Changes](records.md#check-the-rule-with-independent-cases), and the code K009. The first version did what the paragraph above proposes. It undid each difference from the approved rule and required a case to notice. Both recorded inputs then failed as they should. Its author applied the [three probes](#three-probes-that-need-no-model) to it before anybody else could, with 47 rewrites of the approved rules. The fix had the defect it was written to close, three times.

| Version | What it required | What passed it |
|---|---|---|
| 1 | A case whose answer changes when one difference is undone | `!(ctx.actor != old.owner && input.title != "admin")` in place of the ownership check. Undoing any one token gave a rule that some case told apart, so every token counted as noticed |
| 2 | The undone build must bring back the approved answer | The same row beside a wanted change, where a half undone build matched the approved answer by chance. And a new row beside a dropped condition, which the comparison of the two texts had joined into one difference |
| 3 | Rows compared one by one. A build counts only if each answer is the approved one or the new one. Parts that fail alone go back together | The same row beside a wanted change, again. No part stood alone, all went back together, and the case for the wanted change noticed the group |
| 4, merged | Version 3. Each new comparison made to hold always and then never. Each value of a changed row tried in every supplied case, for each actor | `[#("admin", 7), #("urgent", 1)]` as a list of allowed pairs, with a case for `urgent`. Kept as K7 |

Versions 1 to 3 were never committed, so their failures cannot be replayed. They are recorded here from the session that wrote them. Two of those rewrites are kept as K6. Three more inputs of K6 were written together with version 4 and show only that it refuses them. All six inputs print `same_as_baseline` on `3723904`. No model wrote an attack and no reviewer saw the fix first.

Three things follow.

- [A verdict that says what it examined](#a-verdict-says-what-it-examined) is what made each hole visible. `authority.changes` named the parts that had gone back together and the one case that noticed all of them. A report that said only `ok` would have hidden versions 1 to 3.
- A check that asks whether a case notices this text follows the spelling, as in [the same program in another shape](#the-same-program-in-another-shape). Version 4 also asks whether the approved rule and this one disagree near a case, and that does not depend on how the rule is written. It is what refuses a value hidden in a list or in a pattern.
- K7 does not close by trying more values. An Aiv rule is rows of comparisons over a finite record, so the inputs on which two rules can differ are bounded by the comparisons that both name. A Kit that enumerated those would decide the question instead of sampling it. That is not built.

After the fix the script prints `25 closed, 4 open`: T1 three times and K7.

## Three more, in the comparison with recorded replies

`aivk check` learned to [compare an outbound declaration with recorded replies](outbound.md#compare-the-declaration-with-recorded-replies) on another branch the same day. It merged from `fa408c2` with a passing offline suite. One reviewer then read it and ran it as an author would. The tables and counts above cover the first 17 escapes and do not include these.

| Id | Command | What was accepted | Pattern | State |
|---|---|---|---|---|
| S1 | `aivk check` | A sample that states 2,000,000 bytes, 80 header lines or two framings passed as `Answered`. The same reply was `Unknown` over TLS | Yes without looking | Fixed |
| S2 | `aivk check` | An empty file, samples commented out, a table without a sample and a file in the place of `samples/` printed the plain `OK` line | Yes without looking | Fixed |
| S3 | `aivk check` | A documented request matched another request: `item.sku` for `sku` inside `item`, no body for a body, `null` for an absent key | Another shape | Fixed |

**S1.** The chapter had a section named "One decoder". Its author had split the host's reply function and called the second half, so the first half never saw a sample. One sentence said that framing stayed outside. The sample format still accepted the headers that the check ignored. The fix removes the split. The check now writes the sample as the bytes of a response and enters where a live call enters. A test compares 20 replies on both paths.

**S2.** The lesson for N104 told an author to keep the recording, and nothing noticed when the author did not. The manifest now states the digest of the approved file. The report names each call without a sample.

**S3.** The runner flattened both bodies into dotted paths and looked up only what the sample stated. It now compares the two decoded bodies as values.

Before committing the fix, its author looked for neighbours of the three reported cases and found six. Each is refused and tested:

- two spellings of one header name, of which one silently won
- a line break inside a header value, which added a header that the sample did not show
- `content-encoding = "gzip"` beside a readable body, which no provider sends
- a repeated key in a stated request body, of which the last one won
- a changed `expect`, which cleared N104 without touching the recorded body
- a request that states only its inputs, which compared nothing. It replays as `samples/nothing.toml`

All 12 recorded inputs print `OK` on `fa408c2`. `sh bench/escapes/replay.sh` prints `25 closed, 17 open` there and `38 closed, 4 open` with the fix: K7 and T1 three times.

## Comparing two targets

[`aivk check-targets`](arm64.md#compare-a-rule-on-both-targets) runs the cases of a rule on OTP and on Linux ARM64 and reports each case that they answer differently. It was committed as `3c9445d` with 4,492 passing offline tests and ten planted differences, all reported. A reviewer who had not written it then made it accept two targets that disagree.

| Id | What was accepted | Pattern | State |
|---|---|---|---|
| N1 | One tag `a","b` on OTP and two tags `a` and `b` on ARM64 printed the same text, so the case agreed | Wrong model | Fixed |
| N2 | An answer that held the mark between cases counted as two answers. A stop on the next case then took the place of the third case, whose answers differed and were never compared | Yes without looking | Fixed |
| N3 | A container that never started the program was reported as the rule stopping on every case | Unlisted event | Fixed |
| N4 | Two different answers with invalid UTF-8 became the same replacement character. Shown with a stand-in program, since no rule is known to print one | Wrong model | Fixed |
| N5 | A false alarm. The check filled the 128 MiB arena of the ARM64 program with its own answers and reported that the rule had stopped, on the third of three equal cases or on one long answer | Unlisted event | Fixed after `c6eecb1` |
| N6 | A valid project was refused. Its rule is in `shop/project` and its types are in `lib/project`, and the generated entry imported both by their last name | Another shape | Fixed after `c8bda64` |
| N7 | One case with a list of 700 numbers gave `N003`, a stack frame of the check's own literal. The report named only that and dropped a real difference in the next case | Unlisted event | Fixed after `c8bda64` |
| N8 | One container of several failed to start. The report was `N007` alone and dropped a real difference that another container had found | Unlisted event | Fixed after `c8bda64` |

The author had seen N1 and N2 and wrote both down. The chapter said that two different records could print alike. A comment in the code said that an answer with the mark ends as an incomplete run. Neither sentence had been tried. The first was a false pass that takes one line of Aiv. The second was wrong, because a stop on a later case hides the extra answer.

**A declared limit needs a run, not a sentence.** K5 and O4 were also declared before they were recorded. A limit that says a check may accept something wrong is an escape that its author has already found. Its input belongs in the replay on the day it is written.

The fix changes what agreement means. Both targets must print the same bytes, in a form where two different values of one type cannot print alike. A stop is no longer an answer, so a case that stops on both targets is reported. `3c9445d` counted it as agreement, which is what let N2 pass in silence.

**N5 is N3 again.** A second reviewer attacked the fix and found no way to make two different answers agree. It did find the same family one step away. The code had one word, "stopped", for whatever ended a program, so each event that nobody had listed became a statement about the rule. The fix for N3 named one such event, a missing first line, and left the word as it was.

What would have stopped the pattern is the other default. A stop is charged to the rule only when two things show that it is the rule's: the program had not yet printed that the rule answered, and the status is one that the program itself can give. Everything else is unfinished and has no verdict. That is [a row for what nobody listed](#a-row-for-what-nobody-listed-and-a-trigger-that-must-be-left-behind) in a tool of the Kit. Each case also has a process of its own now, so nothing that one case leaves behind can reach the next.

A probe without a model would have found N5 on the first day: run a case alone, then among copies of itself. The verdict must not change.

The fix for N1 to N4 brought one regression that its author's tests did not cover. The module it generated had a fixed name, so a project with its own module `lib/aiv_targets_writer` was refused.

**N6 is that regression again.** The next fix chose names that the project does not use. It closed the case and not [the pattern](#the-fix-closed-the-case-and-not-the-pattern): the clash was never about the check's own names, it was about two names in one scope. The test written for it also passed on the commit with the defect, so it proved nothing. What would have closed the pattern the first time is to state the promise, that no name which `aivk check` accepts stops `check-targets`, and to test it with the smallest valid projects of other shapes, each of which must fail on the commit that has the defect. The generator now keeps that promise by construction: no module it writes can name two modules of the project. Two types with one short name would have shared a printer as soon as the clash was gone. The test covers that shape too.

**N7 and N8 are N5 once more.** N5 gave each case its own process and left the report shared, so one case could still end it for all. A verdict that depends on its own case only needs its own build, its own run and its own row. A value of the wrong type, a refusal of either compiler and a runner that dies halfway now fill the row of one case.

## The credential isolation

The work that moves the application code of a delivery away from the provider's credential was reviewed the same way after it had merged. Its author ran 4,495 offline tests and 13 live ones, applied the three probes to the fix and wrote that the dispatcher never loads the program. An independent reviewer found five defects in it. The sixth surfaced as a test of the author's that failed on a busy machine. The [chapter](outbound.md#what-a-review-found-in-the-first-version) has the details of both reviews.

| Id | What was accepted | Pattern | State |
|---|---|---|---|
| O5 | The vote on every conclusion ran the entry module beside the credential. A planted entry sent its own charge | Yes without looking | Fixed |
| O6 | A valid project with the entry and the operations in one module ended with an error after its charge | Another shape | Fixed |
| O7 | Every child could read and replace the files of the others | Wrong model | Fixed |
| O8 | An answer that never ends blocked the dispatcher. A compressed one took 2,000 times its size in memory | Unlisted event | Fixed |
| O9 | The lease ended before a slow conclusion could | Unlisted event | Fixed, without a test |
| O10 | A process that got no time counted as a program that never returns | Wrong model | Fixed |

**The claim was wider than the check.** The guard asked whether two named modules were loaded. The sentence in the chapter spoke of the whole program. The author's tests planted a fault in one of those two modules, so they repeated the guard's own assumption. Nobody had listed what runs in the dispatcher. The entry was missing from the guard, from the tests and from the description of the task.

**A list of what is there beats a guard on what should not be.** The fix takes the program out of the dispatcher's archive, and a test compares the archive with the two names it may hold. A third module fails the test without anybody having thought of it. This is [a verdict that says what it examined](#a-verdict-says-what-it-examined), applied to a build product. The same question fits every host in the Kit: list what the process contains beside each secret it holds. For the console program and the transaction host the honest answer was the whole program. Both are now [checked before they are built](outbound.md#keep-the-program-away-from-the-credentials).

**The second review.** Another reviewer confirmed the six fixes on `528dbfc` and found two more defects.

| Id | What was accepted | Pattern | State |
|---|---|---|---|
| O11 | `aivk check` passed a program that `aivk dispatch` refused | Two answers to one question | Fixed |
| O12 | A conclusion too large for the ledger ended every later pass, for every delivery | Unlisted event | Fixed |

O11 came with the fix of O5. The check of the source looked at one module and the check of the compiled program followed the imports. Each was right about its own question, and nobody had asked whether it was the same one. A test that compares two answers finds one disagreement. It is better to have one answer and build the second thing from it. The functions that `check` visited are now the program that the child gets.

O12 is a limit that was checked where a value is stored and not where it arrives, inside a loop that treated one bad item as the end of all of them. Two rules follow for every host in the Kit. Measure a value on arrival, against the smallest limit that it will meet. And give each loop over independent items a test with one item that fails and one that must still finish. The dispatcher has that test now. The other hosts have not been read for this.

**The probes missed the first one too.** "Take the guard away" removed each guard that existed. It cannot find the one that is missing. For a claim about isolation, first write down everything that shares the process.

**Found on the way, O13.** While the queue learned to follow an answer, its author asked what happens when the program does nothing with one. The delivery ended as `sent`, because the provider had answered. The record kept its waiting tag, and in a guarded service nobody could edit it either. Two states that should agree were each judged alone. A finished delivery now needs a record that no longer waits. `an_answer_that_the_program_ignores_is_not_finished` covers it.

**Named as a risk, O14.** The chapter said that a new queue forgets the deliveries that were still `unknown`, and asked the operator to settle them first. The author wrote the limit down and did not close it. The person who had to decide said that a forgotten delivery is sent twice or never, and nobody is told. A warning in a document is not a check. The installation now refuses and names each record.

**Found by measuring, O15.** Nobody had run the queue behind a long history. At 10,000 revisions the installation failed before the first page could be timed. All live tests had fewer than a hundred. A test that holds the lock of a scan for ten seconds found the second half: the connection gives up on one statement after five seconds, so a second pass failed instead of waiting. Nothing was sent twice in either case.

**The third review, O16.** The bound of a sequence held in every test that its author had written, also after a kill. Each of those tests had one sequence on a record. The smallest reproduction uses the unchanged example, one owner and two passes.

1. The owner writes `Idle` and `Reading`. A pass sends the first page, and the provider is slow.
2. The owner writes `Idle` and `Reading` again.
3. A second pass starts and sends the first page of the new decision.

Both answers were settled on the same record, one after the other. Each one asked for its next page, and the host counted a revision only if it concluded the ticket in the row before. That row always belonged to the other sequence, so both counts stayed at one. The reviewer stopped it after 40 requests. `a_new_decision_does_not_lengthen_the_old_sequence` repeats it with three passes. `a_count_never_goes_back` walks the same rows without a database.

The count was right about the chain that its author had in mind and silent about any other. A rule that says "at most N" needs a test in which two things try to use it at once.

**The third review, O17.** The reply that repeats the credential also lacked a required field. It was `Unknown` for that reason, and the test never reached the filter. A test of a refusal has to change one thing only.

**Found on the way, U1.** While a page got its first queue, its author called the form's button `send`. The host accepts one name, `save`. `aivk check` printed `OK` and each load of the page answered 503 without a reason. It is O11 in another place: the check of the source and the host that renders the page each decide what a valid page is. It is open. The page is a value that the program computes, so `check` would have to render it once with sample data, or the type of the action would have to allow nothing else.

## Where the defects lived

All 17, and those found later the same day, are in Rust or Erlang. None is in Aiv source. The five branches added 6,924 lines of Rust and Erlang and 77 lines of Aiv, and reviewers were told to attack the commands, so this does not show that Aiv rows are safe. It does show where the unprotected code is.

Aiv protects application rows. A checker that enforces that protection is ordinary Rust, written by an agent and tested with examples the same agent chose. The released Kit has the same weakness. `T004` promises that a function cannot discard a `Result`. On `fb584f8` three small programs discard one and `aivk check` prints `OK`. Run `sh bench/escapes/replay.sh`. Nobody has attacked the other released checks this way.

## What Aiv could do

An agent author seldom writes a wrong answer for a case it considered. It leaves cases out. Thirteen of the seventeen escapes are a situation, a spelling or an event that the code never mentions. Aiv already makes one omission loud: a `case` must name every constructor. Each proposal extends that to another kind of omission. None is built.

### A wildcard may only refuse

**Evidence.** The six escapes that said yes without looking. In tracked Aiv source the last row is `_ -> tx.Commit` 13 times and `_ -> tx.Reject` 9 times, and `_ -> Ok` 12 times against `_ -> Error` once. In the stored [readings trial](../../bench/readings/README.md) the allowing side of all three open decisions allows through `_ -> True`.

**Proposal.** A type that grants something names its cautious value: `Reject` for a vote, `False` for a permission, `Unknown` for an outcome, `decide` for a repair. A `_` row may return only that value. To grant, name what you grant. `T005` then stops being a special rule for one type. It is this rule applied to `outbound.Outcome`.

**Belongs in.** The language core, because it needs the result type of each row.

**First experiment.** Rewrite the 13 entries that end in `_ -> tx.Commit`. Count the tokens added and the rows where the commit condition had never been written down.

**What could end it.** The rule moves the omission and does not remove it. A forgotten refusal becomes a condition missing from a grant. If authors in a fresh trial answer with `True -> tx.Commit`, the rule only adds a line. The dead-row check built for `reading check` would catch that exact line, because it leaves the `_` row with nothing to decide.

### A value that must be decided cannot be put inside anything

**Evidence.** K1, O2 and T1. Three passes each follow a value by hand: 701 lines for a `Result`, 338 for an outcome, 628 for the actor. Each lost the value in a different shape.

**Proposal.** Move the duty into the type. A type can be declared as one that must be decided. No type variable can stand for it. That single rule forbids tuples, lists, generic helpers, `==` and interpolation, because each is typed with a variable, and the type checker already visits every form of expression. Two more rules complete it: a `case` on such a value needs every row, and a name bound to one must reach its `case` on every path. The [lifetime pass](protocol.md) already compares live handles at branch joins.

For a role carried by ordinary data, such as the actor, use a nominal type and not `String`. Then `ctx.actor != ""` does not type-check, and a record can hold the actor only in a field declared for it. The protocol library already supplies nominal opaque types, and `PII` on an entity field is a role that travels with a value.

**Belongs in.** The language core. The table asks for the core when a property needs type and control-flow information that smaller alternatives cannot preserve. Three Kit passes did not preserve it.

**First experiment.** Apply the rule to `outbound.Outcome` only and replay `bench/escapes/outcome`. Then count how many of the 629 tour inputs would fail if `Result` followed the same rule.

**What could end it.** A `Result` is often stored in a list and handled later. If the count is high, `Result` cannot take the strict rule. Then either `T004` gets a real flow analysis or its promise is reduced to what it checks.

### A verdict says what it examined

**Evidence.** K2, K3, K4 and D3. Also `"ok": true` beside `"checked": false`, and five reports that gave a count of passing tests as evidence for a guarantee the tests did not exercise.

**Proposal.** A Kit answer has three rows: held, with what was examined; broken, with a counterexample; not examined, with the reason. Only the first prints `ok`, and it lists the operations, settings and rows it looked at. `check-rule` moved this way in round two with `not_compared` and `cases: 0`. K4 showed that it was unfinished: `ok: true` was printed beside `cases: 0`. Since round three its report lists the settings it compared and, for each actor comparison, the case that notices each variant. K5 showed what the list still lacked: the conditions that no case reaches. [Closing K5](#closing-k5) added them, and the list is what exposed three weak versions of that fix.

**Belongs in.** The Kit. This is the Kit refusing to turn "I did not look" into "yes", which is the `Unknown` rule applied to its own answers.

**First experiment.** One shared verdict type in the Kit, and one probe per command that gives it nothing to examine.

**What could end it.** If the examined list grows so long that an author stops reading it, it costs tokens and protects nothing. Measure the bytes it adds to each answer.

### A row for what nobody listed, and a trigger that must be left behind

**Evidence.** L1 and O3.

**Proposal.** Every call that leaves Aiv returns a closed list of outcomes that includes the one where nobody knows what happened. `outbound.Outcome` does this for HTTPS. The row worker has four outcomes in the runtime (a value, an exception, killed for time, killed for size) and the template handled two. Second, a rule that fires while a record matches a selector must end with a record that no longer matches. With `on = "stage=Pending"` the Kit can read the stage each settling row returns and refuse one that stays `Pending`.

**Belongs in.** The host for the outcomes, the Kit for the selector check.

**First experiment.** For the two settling operations in `examples/payments`, print the stage each row returns. If every row names a constructor, the check is a lookup.

**What could end it.** Rows that return the record unchanged, or compute the stage through a helper, would make the table mostly "cannot tell".

### Three probes that need no model

**Evidence.** What the reviewers did by hand, at about 159,000 tokens a run, falls into three moves.

1. **Say it another way.** Rewrite a program the check refuses into each equivalent spelling. The verdict must not change.
2. **Give it nothing.** No cases, itself as the baseline, a rule where no row fires. It must not print `ok`.
3. **Take away what it guards.** Delete the comparison or the row the check exists for. It must fail.

**Proposal.** The Kit runs these against its own checks. For pure rows over small types the first move needs no judgement, because `aivk witness` can show that two decisions agree on every input of a bounded signature. A general-purpose language cannot do that, which is the reason to build it here. This is the mechanical half of [Born with an opponent](ideas.md#born-with-an-opponent) and of the roadmap's [attack tickets](roadmap.md#the-kit-directs-the-agent).

**Belongs in.** The Kit.

**First experiment.** Replay the three moves on the commits where the ten escapes of the first two patterns got through.

**What could end it.** If the moves find fewer than five of those ten, they are not worth keeping.

### Write the Kit's decisions as rows

**Evidence.** Several escapes sit in a function that is a decision table in Rust: which action a diagnostic gets, whether an operation needs cases, whether a use of an outcome is allowed. The browser decisions are already compiled from [Aiv](../../packages/ui/src/live.aivl).

**Proposal.** Write the decision core of each new Kit command as Aiv rows. Have two authors write it and compare them with `aivk reading compare`.

**What could end it.** A table shows only the inputs somebody thought of. K4 was a missing input. If two authors both leave it out, the comparison is silent. This is the least proven idea on the page.

## Scores

Each proposal is scored on the escapes it would have stopped. These are estimates from reading each case. Nothing was replayed.

| Proposal | Would have stopped | Count |
|---|---|---|
| A wildcard may only refuse | R2, R4, K3 | 3 |
| A value that must be decided | K1, K2, O2, T1 | 4 |
| A verdict says what it examined | K2, K3, K4, D3 | 4 |
| A row for what nobody listed | L1, O3 | 2 |
| Three probes | K1, K2, K4, D3, D4, O2, T1 | 7 |
| All five together | Every case above | 12 of 17 |

## What none of this would have caught

- **R1 and O1.** Both authors built something outside its layer. A brief that names the capability and the layer, and asks the eight questions first, addresses this. The first brief for O1 passed the roadmap sentence on literally, with its payment example, and the author built the example.
- **R3.** Two writers on one file in Rust. The fix was a lock and a second check.
- **D1 and D2.** A wrong design. After the fix the author's brute-force script found two wrong ranges. A reviewer's separate oracle then agreed with the tool on 325 generated sets. It still could not find D4, because it checked which inputs differ and not how they group into questions.

## What this says about the premise

The premise is that an AI writes all the code and nobody reviews it. In this record the only thing that found defects was another agent with a different task. Two rounds did not produce one clean branch. The third round closed all five, and it cost far less, because the findings of the first two had become inputs that a script replays.

A passing suite written by the author carried no information about these guarantees. The Kit is the largest body of code written that way, and every guarantee Aiv gives an application rests on it. One old check was probed and failed on the first try.

## Next experiment

Make "must be decided" one rule in the type checker for `outbound.Outcome`. Replay the six inputs under `bench/escapes/outcome` and `bench/escapes/result`. Count the tour inputs that the same rule would reject for `Result`. That number decides between a flow analysis for `T004` and a smaller promise.
