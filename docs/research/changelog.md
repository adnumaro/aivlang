# Change log and test evidence

Each entry connects an explanation with the language sources and tests that passed at that revision. The first verifiable record starts with the existing implementation. [Earlier history](history.md) draws on previous examples and experiments.

## Recorded changes

Fingerprints cover the contents and paths of sources, tests, examples and build files. The list identifies what changed since the preceding record. A documentation change can update the HTML edition without changing the compiler version.

## Updating this guide

Read the product definition in `docs/research/Aiv.html`. Edit its Markdown, templates and data. Changes made directly to the generated HTML disappear on regeneration. Run the following commands at the Aivlang root.

| Command | Behavior |
|---|---|
| `make brief` | Reads the current briefing from the guide. It does not check the working tree |
| `make pilot` | Builds the compiler, checks policy comparisons and replays the [paired pilot](evaluation.md) with Gleam installed |
| `make docs` | Rebuilds the guide from the actual inventory. Keeps a warning for pending differences |
| `make docs-watch` | Watches local inputs while running and rebuilds the file on save. Stop with Ctrl+C |
| `make build` | Updates the document before compiling. Compilation alone does not validate new guarantees |
| `make test` | Updates the guide, tests the language and checks synchronization. Flags unrecorded differences |
| `make docs-record` | Runs the checks and records an explained revision if they pass. Requires a summary and impact |
| `make docs-check` | Compares the existing HTML with a fresh rendering without writing it. Checks internal links, status and the acceptance and protocol experiments |

For a language change, update the affected chapter. Adjust `tracking.json` if the version, status, limitations or next step changed. Replace the sample descriptions with the actual change.

```sh
make docs-record SUMMARY="What changed and why" IMPACT="Guarantee, limit and compatibility"
make docs-check
```

Recording verifies that sources stay unchanged during the tests. Language changes require an editorial update. For documentation alone, run `make docs` and `make docs-check`. When correcting historical records, identify exactly what changed.

**Automation limits.** An HTML file opened from disk cannot watch other files or write its own design rationale. Keep the watcher running or regenerate the guide when working outside the project commands. Reload any open tab. Local checks cannot prevent someone with full project access from changing references or skipping commands.
