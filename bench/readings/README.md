# Six readings of one vague request

This small trial supports [the ideas chapter](../../docs/research/ideas.md#keep-every-reading-alive). It asks whether a program can keep several AI-written versions of a rule and act only where they agree. It is a first probe. It ranks no model.

On 21 December 2026 nine subagents of one Claude Code session received [one of two fixed messages](request.md). Six wrote Aiv, two each from Claude Opus, Sonnet and Haiku. Three chose from legal moves, one from each family. The session recorded no exact model versions. Their harness also loaded this repository's agent instructions. No author used a tool.

| Files | Content |
|---|---|
| [answers](answers/) | The six replies in Aiv with their stated reasons |
| [moves.txt](moves.txt) | The three replies made of legal moves, including both failures |
| [grid](grid/src/probe.aivl) | 160 situations. Two people, manager or not, approved or not, 20 amounts |
| [outcomes.txt](outcomes.txt) | One digit per situation for eight rules. `1` approves |
| [live](live/src/live.aivl), [inverted](inverted/src/live.aivl) | The programs that hold five rules and the same five plus the wrong one |
| [request.toml](request.toml) | The same request and types in the form that `aivk reading` accepts |
| [rows.json](rows.json) | For each rule row, the position of the reason that its author stored. The authors gave reasons for parts of the rule and never numbered rows, so this mapping is a judgement. Made by hand on 22 December 2026 |
| [compared.json](compared.json), [compared-inverted.json](compared-inverted.json) | The Kit's reports on the six replies and on the same six plus the wrong rule |
| [handwritten](handwritten/inverted.json) | The inverted rule with reasons that a coordinating session wrote. A fixture. No author gave these reasons |

The coordinator expanded two move replies by hand into [a sensible rule](moves-opus.aivl) and [the inverted one](inverted/src/inverted.aivl). The third left its amount blank and has no rule.

## Reproduce

Run `just readings-check` with Rust, OTP, `jq` and `shasum`. The replay checks the stored replies, compiles each rule, compares all 160 answers and runs both programs. It then lets the Kit read the same request. It calls no model, so it is never a new trial.

## Read a request with the Kit

The Kit now does the steps that this trial did by hand. None of them calls a model.

```bash
bin/aivk reading ticket bench/readings/request.toml
```

1. `ticket REQUEST` prints the task for one author. It holds the numbered sentences, the types and the reply shape. Add `--contrast` to ask for the most different rule that still honors every sentence.
2. `check REQUEST REPLY` runs the normal check on the rule. It then requires one reason per row and one row per sentence. It refuses a row that decides none of the derived situations, because that row implements nothing. The last row is mandatory in Aiv, so it may stay unused, but then it answers for no sentence. A literal that its cited sentence never gives is an open choice, whatever the author declared.
3. `compare REQUEST REPLY REPLY...` derives the situations from the rules and reports each open decision once. Each literal is tried only on the fields that a rule compares with it. A field that no rule reads keeps one value.

A decision holds the disagreements with the same reasons behind them. A reason is one condition of a rule without which that reply could answer otherwise. `a || b -> False` has two reasons, and so has a result such as `!a && !b`. `because` names them. It is empty for a reply that only reached its default. `where` describes the cases, and `where_also_covers` counts the derived situations inside that description that belong to another decision or to none.

| On the stored answers | Result |
|---|---|
| Open limit | 500 or 1000 is open in all six replies. As mapped, each one cites sentence 3 for that row, and the sentence gives no number |
| Situations | 104, derived from the literals 0, 500 and 1000. Nobody picked them |
| Open decisions | Three. Zero or less, 501 to 999, and exactly 1000. The last two concern the same limit. They stay apart because two replies change sides at 1000 |
| Shared by all | An approved expense cannot be approved again |
| Inverted rule | Refused, because it gives no reasons. With the handwritten reasons it is alone against all six for every manager from 1000 up and for everyone else from 1001 up. At exactly 1000 it sides with the two replies that use `>` |

All six authors also stored a separate `assumed` note about the limit. Two of them, `opus-2` and `haiku-2`, cite sentence 3 for the complete row with the number in it. One reason per row cannot hold both facts, so the Kit checks the literal itself. Reasons that belong to no row, such as “names are unique”, stay in the stored answers. The Kit cannot see them.

## Limits

The Kit compares rules. It never judges them. Six equal answers can all be wrong. It cannot tell whether an `assumed` row contradicts a sentence, or whether a cited sentence supports its row. One wrong citation removes an assumption from the shared list.

- **Numbers.** A number in the cited sentence closes the same literal whatever it refers to. “Rule 500 of the policy” closes 500, and “below 500” closes `> 500`. A number written in words counts as absent.
- **Rows.** A row that decides some situations can still change nothing, for example when a later row gives the same answer. An impossible part of a row made with `||` is not reported.
- **Decisions.** One row can appear in two decisions when it meets two rows that both matter. Two rows that return inputs can disagree in both directions, and each direction is one decision. When a rule reaches its last row because different conditions failed, those cases share one decision unless every row with the other answer required the failed condition.
- **Size.** A row that calculates or calls a function is refused, because its situations could not be derived. One check or comparison holds at most 10,000 situations. Several integers that are compared with each other and with many limits can exceed it.

The first grid had 144 situations. The coordinator added the amounts −5 and 0 after reading two replies that rejected them. The agreement figure therefore depends on a grid chosen partly after the fact. One rule, one provider and one coordinator cannot support a general claim. Token cost was not measured.
