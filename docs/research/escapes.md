# What did passing tests miss?

**Review record · 22 December 2026 · Edition 4.** Five agents each built one roadmap item on its own branch. Every branch arrived with a passing suite and a confident report. Reviewers who had not written the code then found 16 defects that sent a branch back, and a seventeenth in the released Kit. All five branches merged after a third round. The [reproductions](../../bench/escapes/README.md) are kept with the commit where each one escaped. A sixth command was reviewed later the same day and is recorded under [Comparing two targets](#comparing-two-targets). The counts and scores on this page cover the first 17 only.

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
| Found later, in the comparison with recorded replies | 15, all fixed |
| Found after that, in what the Kit prints | 3, and P3 is open |
| Found in the contract files | 29, C1 to C29. C2 waits, and the others are fixed |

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

**S14 and S15 were found by the machine and by no reviewer.** On 23 December 2026 the disk of the development machine filled up. Five processes had taken 21 to 43 GB each. All five were the script that compares samples, all five had lost the Kit that started them, and each had the same reply: 100,000 lists, one inside the other, in 200 KB. That reply came from the test of contract files that asks whether any file can stop a command.

- **The line that grew** gave each value its path, and copied the path at each level. For a list that is 100,000 deep these are 5,000,000,000 numbers. The line came with the listing for whoever approves replies, `a00c04da`, one day before. So dev.3 and dev.4 have it too. A first trial of dev.4 passed, because its reply had only the open brackets. That is no JSON, and the parser stopped before the line.
- **`max_bytes` was no limit.** The list of values was made for `inspect --samples`, by every command and also for a reply that the host refuses as too large.
- **No test had a bound.** The author had timed the command by hand with an alarm that ends the Kit after eight seconds. It ended the Kit and nothing else, and the author did not look at what was left. Three other scripts of the Kit already ran their work in a process with a limit on its heap. This one did not, and nobody had asked.
- **Now** the paths are shared, the list is made only for whoever reads the replies, each reply has 256 MB and all of them two minutes. A pipe that the Kit holds ends the script with the Kit. The recorder has the same limits. Past a limit the answer is `N104` with the name of the reply.
- **A built service was never at risk.** A live reply goes through the host's decoder, which grows with the length of the reply: the worst 1 MiB needs a heap of less than 128 MB and 114 ms.

What would have found this is one question for each program that the Kit starts: what ends it if its input is hostile, and what ends it if the Kit is gone?

## Three more, in what the Kit prints

The fix for S11 to S13 came with a claim about the whole Kit: no text from a file, an argument or a provider can start or reorder a line. A fifth reviewer tested the claim. For sample files it held: 22 placements of a secret in five commands leaked nothing, and 237 files gave no two different values with one listing. For the rest of the Kit it did not.

| Id | Command | What was accepted | Pattern | State |
|---|---|---|---|---|
| P1 | `aivk check` | An entry point with 60 blanks and `OK · 2 modules · 5 outbound samples` put that verdict on a line of its own on 80 columns | Boundary | Fixed |
| P2 | `aivk` and `aivc` with any argument | An unknown argument with U+202E, U+200B or U+2028 was repeated as it came, so its line could be turned around | Another shape | Fixed |
| P3 | `aivk check` | The entry point `main is declared. OK · 2 modules · 5 outbound samples` gives `A005 · Entry point main is declared. OK · 2 modules · 5 outbound samples is missing from modules.` | Boundary | Open |

All three are open on `ce0328c`. S13 had counted blanks in quoted text only. The arguments had a conversion of their own, which knew control characters and nothing else.

- **P1 needed two fixes.** Counting blanks closes the reported form. 60 dashes in their place still moved the verdict to the next line. The Kit now also ends its lines itself at a terminal. Through a pipe it cannot know the width, and [the dashes still work there](outbound.md#keep-the-evidence).
- **P2 has no conversion of its own any more.** After an error the argument parser reads the arguments again, converted like every other text, and that answer is the one shown.
- **P3 stays open because about 200 messages are built as strings.** Each needs its fixed words and its quoted parts apart. Several branches touch the same lines, so the change waits until they are merged.

**The guard had not been attacked.** The test that forbids other prints missed `println![`, a renamed `stdout`, `/dev/stdout`, `Box::leak`, `show::exact`, `panic!` and three crates. Two conversions had no test: with either removed, all 17 tests passed. The reviewer found both by breaking the code on purpose. An author can do the same before claiming a guard: remove it, and see which test fails.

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

## A contract that nobody approved

[Contract files](contracts.md) let an approver outside the project sign what a program may send. The branch arrived with 23 passing contract tests and a live delivery on PostgreSQL. A reviewer who had not written it then tried to send without an approval. Every forged signature, changed host and foreign key was refused. These went through:

| Id | Command | What was accepted | Pattern | State |
|---|---|---|---|---|
| C1 | `aivk build` | A console program for a real place without a signature. `run` refused the same project, and the built file sent | Boundary | Fixed |
| C2 | `aivk run`, `build`, `bundle` | The same place declared in `aiv.toml`, where nobody can approve it and no command asks | Another shape | Decided, waits for edition 5 |
| C3 | `aivk run` | An unapproved contract named any variable of the environment, and the host sent its value to a loopback listener | Unlisted event | Fixed |
| C4 | `deploy --dry-run`, `evidence`, `repair`, `ticket`, `discover` | A contract that its recordings contradict, which `check` refused | Another shape | Fixed |

**C1.** The rule was a list of commands: `check` and `build` advise, `run` asks for a real place, `bundle` always asks. The list described what each command is for and not what its output can do. `bundle`, which asked, ships no sender for a console program. The permission is now part of the checked program, and the client is generated from it. A command that forgets to ask produces a program without an address.

**C2** stays as it is in edition 4. An edition means the same for a project that already exists, and where no key is trusted no operator is there to protect. `aivk check` now says that nobody signed. The rule reads the edition in one place and asks from 5 on. A Kit with edition 5 is not merged here, so only a unit test has asked it.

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

On 23 December 2026 the forms became [a file of the Kit](contracts.md#a-form-that-the-kit-reads-for-you) that describes itself. A third reviewer found no way to send without a signature. The file itself was believed too much.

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

**A random test found what no reviewer had.** It tells stories of fills, changed types, forged forms, broken files and recordings, and after each step asks what [the chapter](contracts.md#a-form-that-the-kit-reads-for-you) claims. While it was written it found C22, [S14 and S15](#thirteen-more-in-the-comparison-with-recorded-replies), a pipe in `samples/` that stopped `check`, a fill that refused a good `port` because the recordings then stopped to count, and a refusal of the types that a missing form hid. A unit test found one more in the new code itself: an input of type `List(Ticket)` passed as a `Ticket`. It also sends 120 generated replies of accepted types through a built program and compares each value that arrives.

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

## Where the defects lived

All 17, and the thirteen found later, are in Rust or Erlang. None is in Aiv source. The five branches added 6,924 lines of Rust and Erlang and 77 lines of Aiv, and reviewers were told to attack the commands, so this does not show that Aiv rows are safe. It does show where the unprotected code is.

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
