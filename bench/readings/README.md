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

The coordinator expanded two move replies by hand into [a sensible rule](moves-opus.aivl) and [the inverted one](inverted/src/inverted.aivl). The third left its amount blank and has no rule.

## Reproduce

Run `just readings-check` with Rust, OTP, `jq` and `shasum`. The replay checks the stored replies, compiles each rule, compares all 160 answers and runs both programs. It calls no model.

## Limits

The first grid had 144 situations. The coordinator added the amounts −5 and 0 after reading two replies that rejected them. The agreement figure therefore depends on a grid chosen partly after the fact. One rule, one provider and one coordinator cannot support a general claim. Token cost was not measured.
