# Aiv project instructions

Write project files, tests, diagnostics and documentation in English. Reply in the user's language. Preserve upstream attribution. Keep private applications and customer data outside this public repository.

Start with `just brief`. The [interactive product book](https://github.com/adnumaro/aivlang/releases/download/v0.2.0-dev.13/Aiv.html) is the source of truth. Edit [current.md](docs/research/current.md) and relevant sources together. Use the eight questions in [principles](docs/research/principles.md). Archived research through dev.11 has historical commands and evidence. Keep failed attempts. Never relabel a replay as a fresh model trial.

Run `just build` with stable Rust. Use `bin/aivk discover MODULE.FUNCTION PROJECT --from arg` or `--args arg.field --to Int` to check available calls. Request only missing topics from `bin/aivk teach`. Freeze the manifest, types, test oracle and author budget before a scoped edit. Keep evidence and results separate. Keep application decisions and behavioral oracles in Aiv. Use PostgreSQL for database-backed work. Keep secrets out of the source tree. Separate the deployment and service logins, audit the live policy and history, and test key changes on a disposable database before migrating a namespace. Never introduce a second scripting runtime for service or test logic.

Run `just aiv-check` for the language and `just bench-check` to replay the author trials. See [README](README.md) for test database setup. Run `just docs`, `just docs-check` and `just test` before publishing. The generator is `docs/research/portal/pack.mjs`. Check the source inventory and scan for private data. Track the digest and source files. Attach the self-contained HTML and its checksum to the corresponding GitHub preview.
