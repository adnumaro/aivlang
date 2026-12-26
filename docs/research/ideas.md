# What could a program leave undecided?

**Ideas to explore · 22 December 2026.** Nothing on this page is language syntax or a promised language feature. One idea has a [small prototype](../../bench/readings/README.md), one has a [first step in the Kit](#read-a-request-before-implementing-it) and one failed its first attempt. The rest are proposals.

Objects model things. Functions model transformations. These ideas start from something an AI author changes. Writing six versions of a rule costs a person six times the work. For an AI it is cheap. So a program could hold **decisions**, including the ones that nobody has made yet.

| Idea | In one sentence | State |
|---|---|---|
| [Keep every reading alive](#keep-every-reading-alive) | The program is every version that fits the request | Prototype |
| [No reason, no build](#no-reason-no-build) | Each line cites the request or says that it is assumed | The Kit checks one decision at a time |
| [Not knowing is a value](#not-knowing-is-a-value) | An open choice has a name and a type | Sketch |
| [Forget the code every night](#forget-the-code-every-night) | Decisions persist and code is rewritten | Proposal |
| [Born with an opponent](#born-with-an-opponent) | Each operation grows up with its attacker | Proposal |
| [A language without text](#a-language-without-text) | The compiler offers legal moves and the author picks | First attempt failed |
| [Five forms for a list](#five-forms-for-a-list) | A list question names its rule instead of its recursion | Measured by hand |
| [A control that nobody can reach](#a-control-that-nobody-can-reach) | The build presses every button and refuses one that is never live | Proposal |

## Keep every reading alive

A stakeholder says what they want and goes back to work. Nobody waits by the agent to answer questions. The program has to run with whatever the request left open.

Ask several authors to write the same rule without talking to each other. Keep all the versions. For each real case the program does one of these things.

1. **All agree.** Answer.
2. **They differ, and there is someone whom every version accepts.** Pass the case to that person. Work continues.
3. **They differ and nobody fits.** Hold the case and record the doubt.

A later fact discards the versions that contradict it. The fact can be a correction, a reversed approval or last year's spreadsheet. The program narrows as it is used.

### What the prototype showed

The request had three sentences. The team should approve expenses without the stakeholder. Nobody approves their own. A manager approves the big ones. It never says how much is big.

Six authors from three model families received the request and a few lines of Aiv. They used no manual and no tool. All six rules passed the check on the first attempt. They agree in 153 of 160 situations. The other seven come from three open points: amounts from 501 to 999, exactly 1,000, and zero or less.

The [live program](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/readings/live/src/live.aivl) keeps the five different rules and runs on the current Kit.

| Who approves an expense written by Ana | Answer |
|---|---|
| Luis, 300 | Approve |
| Luis, 750 | Pass to a manager |
| Marta, a manager, 750 | Approve |
| Luis, 5,000 | Refuse |
| Ana, 20 | Refuse |
| Luis, −5 | Hold and record the doubt |

**A wrong reading was contained.** Another author, working with [legal moves](#a-language-without-text), returned the rule upside down. Anyone except a manager could approve a big expense. The Kit accepted it, because its types are correct. With that reading [inside the group](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/readings/inverted/src/live.aivl), the 5,000 expense is held. On its own it would have been approved.

### What it does not show

- **Agreement is not truth.** All six authors assumed that an approved expense cannot be approved again. The request never says so. Comparing versions cannot reveal a guess that everyone shares.
- One wrong reading can also hold cases that the other versions would have answered correctly.
- This is one small rule. All the authors belong to the same model provider. The AI session that ran the trial also wrote the situations and the program, and it chose part of them after reading the answers.

### What could end this idea

Three rules with five readings each make 125 combinations. If most cases end up held, the program protects nobody and helps nobody. If one good author plus tests catches as many errors for less, keep the author and drop the group.

## No reason, no build

Each condition cites the sentence that justifies it or carries the mark `assumed`. A sentence without code is an unfinished request. Code without a sentence is a guess that the operator should see.

This covers what comparison misses. In the trial all six authors marked as assumed both the limit for a big expense and the rule about approved expenses. Four of them never mentioned negative amounts. Comparing versions exposed that gap.

The report to the operator then needs no invention. It lists the assumptions that decided real cases, in the operator's words.

### Read a request before implementing it

`aivk reading` joins this idea with the previous one, before any code enters a project. It is a tool of the Kit. It adds no syntax to Aiv, and open choices exist only in the reports. No step calls a model.

| Step | What it does |
|---|---|
| `aivk reading ticket REQUEST` | Prints the task for an author: numbered sentences, types and the reply shape. `--contrast` asks for the most different rule that still honors every sentence |
| `aivk reading check REQUEST REPLY` | Runs the normal check. Refuses a row without a reason or a row that never decides. Reports the request as unfinished if no row cites a sentence. Lists every literal that its cited sentence never gives, with the comparison beside it |
| `aivk reading compare REQUEST REPLY REPLY...` | Derives the situations from the literals in the rules. Reports each open decision once, with one case, the replies on each side, their reasons and the rows that clash. The reasons come from the answers, so two spellings of one rule give the same decisions. Lists what every reply assumed |

On the [stored answers](../../bench/readings/README.md#read-a-request-with-the-kit) it finds the same three open points in 104 situations that nobody picked. It reports 500 or 1000 as open in all six replies. As mapped, each one cites sentence 3 for that row, and the sentence gives no number. It lists the approved expense as a guess that all six share. The upside-down rule gave no reasons, so the check refuses it.

**Limits.** Agreement is not correctness. The Kit cannot tell whether an `assumed` row contradicts a sentence, or whether a cited sentence supports its row. A number in the cited sentence closes the same literal, whatever the number refers to. It reads one yes-or-no decision made of direct comparisons. It refuses arithmetic and function calls. This replayed answers that already existed. No new author has used the ticket, and nobody has measured whether it helps.

**First experiment.** Plant code that nobody requested and drop one requested rule. Count how many of both a build with reasons rejects. An author can cite the wrong sentence, so check the citations with a separate reader.

## Not knowing is a value

Six complete rules repeat almost everything. The difference is one number. The [reading step](#read-a-request-before-implementing-it) lists such choices in a report. The program itself still cannot hold one. Give the open choice a name, keep its candidates and let it flow through the program.

```text
Sketch only. The Kit refuses this.

large = ? 500 | 1000

approve who expense =
  who.name == expense.author -> False       [sentence 2]
  expense.approved -> False                 [assumed]
  expense.amount > large -> who.manager     [sentence 3]
  _ -> True                                 [sentence 1]
```

Two rules that use `large` share one unknown. A fact that settles it in one rule settles it in the other. This may avoid part of the growth in combinations, because the program multiplies open choices and not whole rules.

**First experiment.** Write three rules that share one unknown. Compare the number of live programs with the number of open choices.

## Forget the code every night

Keep the decisions, the facts and the stored data. Delete the code. Another author writes it again from what remains. Compare both programs on the same cases.

If the behavior changes, someone made a decision and never recorded it. The code was the only place that knew. Code becomes a cache of the decisions, and a missing decision shows up as a difference instead of a surprise.

**First experiment.** Rewrite one example service five times from its contract alone. Every difference is either a missing decision or a defect. Classify each one before changing anything. Never use a real service or real data.

## Born with an opponent

No operation exists alone. The Kit creates an attacker with it. The attacker sees the published contract and never the code. Each successful attack stays in the program as a permanent check, the way a body keeps an antibody. When the operation changes, its attacker changes too.

The roadmap already plans [attack tickets](roadmap.md#the-kit-directs-the-agent). This idea makes the attacker part of the program and not a step in the process.

**First experiment.** Plant four known defects in a disposable service. Count how many rounds pass until the attacker finds each one, and whether its checks catch the same defect after a rewrite.

## A language without text

An agent spends effort learning syntax. Remove the syntax. The compiler shows the legal facts and the author picks among them. An invalid program cannot be expressed, and the language can change without teaching anyone.

**The first attempt failed.** Three authors chose from facts named with single letters.

| Reply | Result |
|---|---|
| `aN eN cY i1000Y *N` | A sensible rule |
| `aN eN h1000cN h1000Y bfY *N` | Legal and upside down |
| `aN eN hNcY hNN *Y` | The right shape with the amount left blank |

Every fact was legal and the result was still wrong. Single letters removed the names that help an author notice a mistake. The third reply is interesting for another reason. The request gives no amount, and that author left it open. That led to [not knowing as a value](#not-knowing-is-a-value).

**Next attempt.** Offer the same moves with words. After each move, show one concrete case that it just decided.

## Five forms for a list

An equation that asks something of a list is a recursion of three or four rows. Only one of them holds the rule. The examples have 25 of these recursions, outside the model runtime.

| Shape | Count |
|---|---|
| Every element holds | 6 |
| One of them holds | 4 |
| The first that holds | 4 |
| How many hold | 3 |
| Keep or change each one | 2 |
| Carry a state or look at the rest | 6 |

Five forms with a named function would write 17 of the 25 with little change: `all`, `any`, `count`, `keep` and `first`. The Kit would write each one as a direct recursion, so no function value would exist. In 12 of the 17 the rule needs more than the element, so the function takes its other arguments the way a stage does.

```text
in_flow id flow nodes = any(nodes,holds(id,flow))
holds node Node id flow = node.id == id && node.flow == flow
```

Six equations rewritten by hand go from 225 to 122 tokens in o200k_base. That is the case for it. Against it, an author must learn five more names, and no recorded diagnostic comes from a wrong recursion.

Nothing of this is built. The Kit refuses [a recursion that cannot end](reference.md#a-recursion-that-cannot-end), which needs no new name. The next author trial counts how many list recursions an author writes, how many are wrong and what they cost. That number decides.

## A control that nobody can reach

A view in the retired [Aiv UI](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#covered-controls) can declare a control that a cover always hides. It is a mistake. `layout.faults` reports it for one view at one size, and nothing reports it across the states of a program. Looking at the first screen alone is the wrong check. It would refuse a page that opens with a dialog, and it would miss most real cases, which appear after a press.

The view and the update are pure functions. So the build can walk. Start from the first model. Press every live control, keep each new model and repeat. A control that some view declares and that is live in no visited view fails the build.

**The limit.** Models can be too many. Prisma combines two themes, three shapes, four palettes, nine layer counts and 99 editions. The walk needs a limit, and past it the answer must be "not proven". It must never be a pass.

**Two correct views that it would refuse.** One control is uncovered only by a reply from a server, which no press produces. Another is uncovered only at a screen size that the walk did not try.

**Why it is not built.** No recorded defect stands behind it, and it is a model checker rather than a fix.

**First experiment.** Use the archived sources to run the walk on Prisma and on the [keyboard fixture](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/bench/ui/activation/src/app.aivl). Count the states and the time. That number decides.

## Is this quantum programming?

The picture is similar. Several alternatives exist at once, an observation settles them, and two rules can share an unknown that must be settled together.

The mechanism is different. A quantum state holds amplitudes that can [cancel each other](https://dev.to/ki-mathias/why-quantum-computers-are-faster-the-answer-isnt-parallelism-5ef1). An algorithm arranges that cancellation so that a wrong answer becomes unlikely, and a measurement returns one outcome by chance. Here every reading is an ordinary program on an ordinary computer. Nothing cancels, more readings cost more work, and the same facts always give the same answer. A reading disappears because a fact contradicts it. Chance plays no part.

Use the comparison as an image. It brings no quantum speedup.

A closer relative comes from philosophy. **Supervaluation** studies vague words such as “tall”. A statement counts as true when it is [true under every acceptable way of making the word precise](https://plato.stanford.edu/entries/vagueness/). “Big expense” is a vague word, and the live program acts on what holds for every reading of it.

## Who has explored parts of this?

- [Socrates](https://www.cs.utexas.edu/~isil/socrates-pldi26.pdf) groups candidate programs by behavior and asks the user a multiple-choice question. It settles the program before it runs.
- The [choice calculus](https://web.engr.oregonstate.edu/~erwig/papers/ChoiceCalculus_TOSEM11.pdf) represents software variation in general, including how to select a variant.
- [Faceted execution](https://arxiv.org/abs/1807.09377) carries several versions of a value while a program runs. A policy decides which one each observer sees.

So live alternatives are not new. The part to explore is their use as the unit of a language for AI authors. The alternatives come from readings of a request, the program acts where they agree, and facts retire them. A short search found no language built on that. It does not prove that none exists.

## Next experiment

Join the first two ideas. Take three rules that depend on each other, with at least one shared unknown. Use authors from more than one provider. Fix the correct outcomes and the budget before asking.

Measure four things: wrong approvals, cases held for no good reason, shared assumptions that reached the report, and total cost. Compare with one author plus tests on the same budget. Continue if the group lets through fewer wrong approvals and still answers most cases by itself.
