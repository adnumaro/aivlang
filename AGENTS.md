# Aiv project instructions

Use English for all material in this repository. This includes source code, identifiers, comments, diagnostics, command help, example data, tests, documentation, release notes, paths, build tools and the interactive guide. Preserve the spelling of proper names, original third-party evidence and reference URLs. Users can describe requirements in their own language. Respond to them in the language they use.

[Aiv.html](docs/research/Aiv.html) is the source of truth for the product and language. Start with the `aiv-state` JSON near the top of the file, the `handoff` article, the design principles and the latest change record. For a local edit, follow the linked chapters and evidence. Keep proposals and experiments distinct from shipped features.

For every language change, update its tests, affected chapters and diagrams, current status and next step in `docs/research/tracking.json` in the same delivery. Keep historical decisions and measurements tied to their limits and versions. Document a valid case, a relevant rejection or error, and evidence of the outcome. Apply the eight admission questions in `principles` to each new feature.

Edit the Markdown and data sources under `docs/` and the guide templates in `docs/research/portal/`. Always regenerate the HTML and test evidence. Register new chapters in the generator index and new source trees in `portal/edition.py`. Exclude secrets, build output and unrelated files.

From the Aivlang root, `make docs-watch` rebuilds the guide when files change. Close a language change with `make docs-record SUMMARY="…" IMPACT="…"` using concrete descriptions, then `make docs-check`. This requires Cargo, Rust, Erlang and uv. For documentation-only revisions use `make docs` and `make docs-check`. If the results disagree or tests fail, leave the change pending and report the reason. Never relax a check to make it pass. The `changelog` and `handoff` articles document the full process.
