# Aiv project instructions

Use English for project files, code, identifiers, comments, diagnostics, help, examples, tests, documentation and tooling. Preserve proper names, reference URLs and original third-party evidence. Respond to people in their own language.

The [product guide](https://github.com/adnumaro/aivlang/releases/download/v0.2.0-dev.10/Aiv.html) is the source of truth. Start with `just brief`. This creates `docs/research/Aiv.html` locally if missing. Track the sources and `Aiv.sha256`. Attach the verified HTML to the corresponding GitHub preview when publishing. Read just the relevant chapter or file using `python3 docs/research/portal/read.py status`, `--list` or `--file src/effects.rs`. Run `just docs-check` to check the snapshot against local files. The research archive records historical work and is outside the routine reading and editing path.

Use the latest stable Rust toolchain for development. Check with `rustup check` when updating the toolchain. Preserve locked dependencies and record the versions used for reproducible experiments.

For new app work read `equations`. Select only needed examples with `aivk teach`, for example `--conditions=guard --loops=list`. Read `topics` and `luna` before making claims about model cost. Use `just aiv-check` after changing the lessons or grammar. For generated services, read `infra` and inspect `examples/notebook`. Keep `build/aiv_infra` disposable. Edit only the source contracts under `infra/`. Build with `just build`. Use `bin/aivk teach MODULE.FUNCTION PROJECT` for one operation. For concurrent assignments, retain ticket metadata outside the author prompts, pass an explicit allowlist to `compose`, and verify behavior in a separate candidate tree before publication. The executable example lives in `bench/team/check.py`. Use `bin/aivc witness` to investigate two transition bodies. A sample with no differences cannot establish correctness.

- For a language change, update the affected tests and at least one relevant chapter with the valid case, rejection or error and observed result. Apply the eight questions in `principles` for a new feature. Change diagrams, roadmap and `docs/research/tracking.json` only when their claims change.
- For documentation or experiment work, edit the affected material and rerun the relevant checks. Keep recorded measurements tied to their inputs. Recheck the pilot with `just pilot` if it changes. Public fixtures cannot serve as hidden tests.
- Edit the sources under `docs/`. Register new chapters in `portal/build.py` and any new source trees in `portal/edition.py`. Keep the HTML self-contained. Exclude credentials, local output and unrelated files.

`just docs-watch` rebuilds while running. For language changes run `just docs-record "…" "…"` with concrete descriptions, then `just test`. Otherwise run `just docs` and `just docs-check`. Keep failures visible and unverified changes pending. Never weaken a check to force success.
