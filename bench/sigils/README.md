# Sigils without lessons

Use `cargo test --locked --test sigils -- --nocapture` for the three new short-form sessions. [Current results](../../docs/research/current.md) include all visible text. The six long-form sessions and the instructions below are historical.

Run `uv run bench/sigils/replay.py --check` after `just build`. This rebuilds saved source and checks observations. It makes no model calls. The program and test inputs are public.

Six separate GPT-5.6 Luna xhigh contexts each read [task.txt](task.txt) followed immediately by [explicit.aivl](explicit.aivl) or [compact.aivl](compact.aivl). The author had one attempt and received no language lesson. We requested a JSON prediction for stdout and a revised module. Each author was instructed to read only its brief, write two files, and avoid testing, delegation and browsing. The team shared the host. There was no OS sandbox or independent evaluator. Three sessions used each spelling. All kept `~trace`, so this contrast examines only printing and error construction together.

The driver checks stdout and the exact trace envelope separately on original and changed code. It requires the same entry line and the requested spelling of the new error. It then replaces the entry with a probe for ten inputs, checking the result payload, rendered text and absence of extra output. The compact example must stay byte-identical to [the installed example](../../examples/sigils/src/main.aivl). A replay exception fails the check. Rejecting a saved output is distinct from failing to reproduce a measurement.

The [results](results.json) count visible text using o200k_base, including the prediction, without the orchestration message, tools, hidden reasoning or billing. All six edits passed. The three compact predictions matched. One explicit prediction used a literal backslash and n. It predicted the right word but missed the newline. Within each group, all three submitted programs were identical. Median total text was 226 tokens for explicit calls and 229 for the sigils. This trial offers no evidence of a text saving. Repeated answers, similar source and a tiny change limit the result.
