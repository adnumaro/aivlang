# Frozen cold Aiv authoring tasks

Run the following from the evaluation root with an absolute path in AIVK.

```sh
shasum -a 256 -c oracle/frozen.sha256
CARGO_TARGET_DIR="$PWD/lab-target" cargo test --offline --locked --manifest-path oracle/Cargo.toml -- --nocapture
CARGO_TARGET_DIR="$PWD/lab-target" cargo run --quiet --offline --locked --manifest-path oracle/Cargo.toml -- a /absolute/path/to/answer.aivl
```

Use b for the second task. Pass the original submission unchanged. No fences, imports, explanation, header changes or additional operations on A. Helpers in B must be private. Whitespace around the supplied signature is tolerated. The test binary runs Aiv against both known good and deliberately defective synthetic calibrations. The scoring binary reports JSON and returns 0 for full acceptance, 1 for rejection. Treat environment and reference failures as harness errors. Keep the tasks, calibration, evaluator and failures separate from author contexts until collection is complete. Select a frozen compiler version and record its digest before requesting edits. Do not repair the compiler mid-run. Give each author only the requested brief and any preregistered common context. Record the model, reasoning level, complete instructions, edits, feedback, retries, resource costs and missing usage fields independently of the score.

The Aiv references produce complete products over chosen finite axes. A spans 13 signed sample times for each of four arguments. The second sample uses legal persisted states of different owners, stages and editions plus absence. The generated inputs vary three stages, six edition values, four owners, four titles and two key forms against 13 prior states. Existing states use a positive host revision independent of the edition. The transaction wire rejects an empty key before calling user code. The evaluator runs nonempty cases against the ordinary transaction entry. It tests the empty-key contract via a second typed Aiv entry that invokes the unchanged candidate with an empty key. A failure during either part is a failure of the whole assignment. No database or credential is needed. The trial measures pure decision logic only.

The Rust harness stages a fixed module graph, serializes the inputs, runs the Kit and BEAM, compares exact typed JSON decisions and counts visible brief plus raw answer tokens in o200k_base. A separate generated worker holds the reference for each task. Its code never loads into the author's executable. No expected output, acceptance input, calibration or mismatch example is sent to an author. Neither a public digest nor sharing a machine provides enforced isolation. Each subprocess has 60 seconds of processor time and an output limit. Until 0.3.0-dev.3 the limit was 60 seconds of clock time, which a busy machine could exceed. No recorded result had reached it. This is a local research harness for controlled submissions. It does not sandbox arbitrary binaries.

The bounded products are not a proof over all inputs. Record omissions and retain failures. The harness does not estimate hidden reasoning, provider charges, cache discounts or external tooling costs.
