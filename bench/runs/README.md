# Auditing saved runs

Run `uv run bench/runs/check.py --check` from the repository root to verify the saved reports without collecting new timings.

The dev.6 and dev.7 paired reports record identical bytes for the [project loader](archive/project.rs.txt), [runtime registry](archive/runtime.rs.txt), [JSON interface](archive/json.gleam.txt) and [JSON implementation](archive/aiv_json.erl.txt). The recovery reports also record that implementation. The audit requires each corresponding SHA-256 entry and checks it against the archived dev.7 file. Other service inputs resolve to their recorded paths in the checkout. Builds use current sources.

The service replays verify that the live card contains exactly one `j.has(j.Value, String) -> Bool` signature, added in dev.8. They remove that line and normalize the Kit version before checking the saved dev.6 cards.
