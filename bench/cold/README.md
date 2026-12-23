# Can an unfamiliar author deliver a correct operation?

Two short Aiv tasks, ten independent author contexts and no repairs. Both models completed the clip task with a guard example. Both failed the document task with a general syntax lesson and passed with a worked voting pattern. The pattern was chosen after observing failures. These are exploratory observations, with one attempt in each cell.

## Trials

[Task A](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/cold/tasks/a.txt) asks which portion of a media clip can play. [Task B](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/cold/tasks/b.txt) specifies a document lifecycle. The author sees a fixed signature. Each session requested GPT-5.6 Luna at xhigh or GPT-6.3 Astra at ultra. No author received a score, feedback, other answers or the oracle. Separation was by context and instruction. No filesystem isolation or provider billing record was available.

Each visible instruction begins with `Do not use tools, other context, markdown fences, or explanations.`, a space and the trimmed task. The bare conditions end there. Others append a newline, `Aiv syntax:`, a newline and the trimmed lesson.

- A syntax used [guard rows](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/cold/lessons/a_syntax.txt) from `teach --conditions=guard`.
- B syntax used [two general lessons](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/cold/lessons/b_syntax.txt) from `teach --conditions --transaction`.
- B pattern used a [worked vote](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/cold/lessons/b_pattern.txt) from the later `teach --vote` experiment. The template supplies no solution to the document rules.

## Observations

| Saved attempt | Visible prompt | Output | Total | Evaluation |
|---|---:|---:|---:|---|
| `a_luna` | 149 | 73 | 222 | error |
| `a_astra` | 149 | 73 | 222 | error |
| `a_luna_syntax` | 171 | 63 | 234 | pass |
| `a_astra_syntax` | 171 | 63 | 234 | pass |
| `b_luna` | 247 | 269 | 516 | error |
| `b_astra` | 247 | 245 | 492 | pass |
| `b_luna_syntax` | 319 | 679 | 998 | error |
| `b_astra_syntax` | 319 | 308 | 627 | error |
| `b_luna_pattern` | 326 | 223 | 549 | pass |
| `b_astra_pattern` | 326 | 177 | 503 | pass |

The visible counter measured the full task message and answer separately in o200k_base. The JSON files' `brief_tokens` cover the original task file only. Neither count captures hidden reasoning, system instructions, caching, tool overhead or billed usage. An error is a failed delivery. Do not rank rejected programs by length. Astra's bare B attempt passed with 11 fewer total tokens than the pattern attempt.

Both A failures used an unsupported conditional. B produced P001 or P003 on the three rejected attempts. [Luna's pattern answer](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/cold/authors/b_luna_pattern.aivl) and [Astra's](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/cold/authors/b_astra_pattern.aivl) express different implementations. Each passed all 7,488 cases. Each accepted A answer passed 28,561 cases. The finite inputs include empty keys via a second typed entry because the transaction host rejects them before application code.

## Reproduce the results

The ten answers, the tasks and the lessons are written in a syntax that the Kit no longer reads. Check out the tag [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/cold) and run `just cold-check` there to replay them. In this tree the same command runs only the [checker](oracle/README.md): two decisions in the current syntax against independent references over the same 28,561 and 7,488 inputs, one changed decision that must fail and one program that must not compile. That run is a regression test. It is not an author trial.

The evaluator used a fixed development Kit during collection, SHA-256 `a0b7c91eb5cadc020a283622eb7171695ef2e6bf511106f6502d1e9be85f7848`. The binary fingerprint was recorded after the first assignments were sent and before scoring. The repository stores source, inputs, outputs and the replay procedure. A later build need not reproduce the binary bytes. All tasks and answers are now public regression material.

A follow-up should freeze lesson selection before disclosing new tasks, cover missing authority and unrelated edits, use multiple authors per condition, and record tool traffic, repair attempts and provider usage. This experiment provides no matched comparison with another language or with a trained Aiv model.
