# Reproduce the language trials

Read [the findings](../docs/research/benchmarks.md) or open the [interactive guide](../docs/research/Aiv.html) at `#benchmarks`. The source files include rejected submissions. Run the checked-in drivers from the repository root. Review new submissions before executing them. The scripts use temporary directories but provide no sandbox for untrusted code.

## Environment

In addition to the [compiler prerequisites](../README.md), put Gleam, Go, Elixir, rustc and clang++ with C++23 on PATH. The saved run used Apple M1 Pro, macOS 27.2.1, Rust 1.100.1, Go 1.27.5, Gleam 1.19.2, Apple Clang 21.0.0, Elixir 1.20.5, Erlang/OTP 29 (ERTS 17.0.6) and Aiv 0.2.0-dev.3. See [the recorded machine and samples](results.json). Compiler builds are locked. uv manages Python and tiktoken. The first run may download packages and tokenizer data. Model access is unnecessary.

```sh
just build
just core-test
just test
just pilot
just intent-cost
just bench-check
just bench-run /tmp/aiv-fresh-run
```

`bench-check` recompiles the saved attempts, runs cases, races and timed inputs, and checks the saved evidence. Expected compiler failures can appear on standard error. It does not demand identical wall times. `bench-run` creates a new directory for the five timing reports, refusing to replace an existing directory. With mise and both tool versions installed, `mise exec go@1.27.5 elixir@1.20.5-otp-29 -- just bench-check` selects those versions for one command. Use a quiet host, compare raw samples and repeat on other hardware.

## What was held constant

- [Two tasks](prompts/base.md) went to one fresh agent per language. Each received the same requirements and a language-specific file and signature card. Agents could read the assigned files and save code, with no tests, compiler, examples or internet. A separate agent implemented the [reference](oracle.py) from the brief. The original submitter received only a diagnostic or failing input for repairs and then [a change](prompts/change.md). [The plan](plan.json) includes the feedback. The driver supplies state and validates every returned field.
- [Two additional first drafts](repeats.json) per language test repeatability, without repair or change. Some source hashes repeat. They are separate sessions under one model configuration, not independent samples of different AI systems.
- [The application](workflow/brief.md) used a fresh author for each language and a separate [reference author](workflow/oracle.py). The runner covers every event, including past receipts, revocation and cycles. See [saved attempts](workflow/results.json), [feedback](workflow/feedback.json), [scaling and compiler swaps](workflow/speed.md) and [the dictionary rerun](workflow/indexed.json). The latter gives three new agents per language [the same library](../runtime/dict.gleam) through [Aiv](workflow/aiv-dict.txt) or [Gleam](workflow/gleam-dict.txt). All six passed without feedback.
- Submissions and oracles were separated by instructions in one shared workspace. The reference was separate from the candidates but used the same model family. The tests are public now. A new measurement of model reliability needs fresh hidden cases and enforced isolation. The trials replay actual files, not a model's internal process. Provider model identifiers, hidden reasoning, cache hits, sampling seeds and billing totals were unavailable. Counted source uses `o200k_base` with tiktoken 0.14.0, including comments and whitespace. The prompts and signature cards are counted separately.
- [Mutation controls](mutations.py) use a separate credit operation. [The call-site study](scale.py) tests a compatible API change. [The contention trial](contention.py) uses Erlang processes exercising the actual Aiv runtime. [The equivalence study](equivalence.py) compares instructions and reruns the rejected drafts using a tool designed afterwards. The post-trial repairs do not change the first-pass scores.

The two microbenchmarks preload 2,048 inputs, repeat them 4,096 times and check a checksum outside the timed interval. Each cell has one warmup followed by nine samples in a process. These are submitted implementations plus their callers, data movement and checksum work. Native code can inline calls. BEAM uses dynamic dispatch and tuples. Build and launch timings include different harness work. Native drivers compile during the build while escript drivers compile at startup. [The application trial](workflow/speed.py) measures complete in-memory batches and separately checks every observation. Neither harness estimates real service throughput.
