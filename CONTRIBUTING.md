# Contributing to Aiv

Anyone can propose a change. A short example that shows the wrong answer is a good starting point. Corrections to the guide, tests and implementation are all welcome. Please follow the [code of conduct](CODE_OF_CONDUCT.md).

## Report a problem

If you suspect a security vulnerability, [report it privately](SECURITY.md).

For other problems, search the [issues](https://github.com/aiv-lang/aiv/issues) first. Include the output of `bin/aivk --version`, the target, the smallest program that reproduces the problem, the command you ran and what you expected instead. Replace real data with invented values. Keep credentials, private applications and customer data out of issues, commits and logs.

## Work from a fork

1. [Fork Aiv](https://github.com/aiv-lang/aiv/fork) and clone your fork. In the commands below, `origin` is your fork.
2. Install the [build tools](README.md#build-and-run). For the PR checks use stable Rust, a C compiler, Git, just, Bash, jq, Node.js 22, Chromium or Google Chrome, and Erlang/OTP 29 with OpenSSL 3.5 or newer. The tests use loopback sockets.
3. Add the upstream remote once. Start each change from its current `main`.

```sh
git remote add upstream https://github.com/aiv-lang/aiv.git
git fetch upstream main
git switch --no-track -c explain-diagnostic upstream/main
just build
just round-check
```

The public PR checks need no database, Docker, publishing credentials or `AIV_PRIVATE_TERMS`. Leave that variable unset. The project's publication hook and private list belong to the owner's checkout. Never put a private list in a fork, issue, pull request or Actions secret.

## Make and test the change

Keep one change per PR. Write project text in English and preserve upstream attribution. For a bug fix, include a regression test that fails before the change. CLI integration tests live in `tools/cli/tests`. If behavior changes, update the corresponding [guide](docs/guide/README.md) in the same commit and describe the change under **Unreleased** in [CHANGELOG.md](CHANGELOG.md).

| What changed | Additional checks |
| --- | --- |
| Language or compiler | `just aiv-check` |
| Guide | `just guide` and `just guide-check` after rebuilding the Kit |
| Packages or Kit profiles | `just workspace-check` |
| Database or service | With Docker and disposable databases, run `sh packages/postgres/test.sh` from the repository root |

Use only a disposable database for tests. Leave `AIV_TEST_DATABASE_URL` unset to let the database script start PostgreSQL 19 locally. The owner rebuilds the product book and verifies its digest for publication. A stale digest after source edits is expected until that step.

## Open a pull request

Stage the files for this change and check the diff. Use `git add` with the paths of new files before running `git add -p` for existing files. Keep the commit message outside the checkout. The command below reruns the PR checks and commits only if the staged files stay unchanged. It stops if other unstaged or untracked inputs remain.

```sh
git add -p
git diff --cached --check
message=$(mktemp)
printf '%s\n' 'Explain why this diagnostic needs a named equation' > "$message"
just round-commit "$message"
git push -u origin HEAD
```

[Open a PR](https://github.com/aiv-lang/aiv/compare) from your fork to `aiv-lang/aiv:main`. Describe the problem, what changed, how you tested it and any remaining limits or upgrade steps. Link the issue if there is one.

GitHub runs **Aiv round** on the proposed integration. Push follow-up commits to the same branch. The lead integrates a passing PR into `main` through the owner's authorized session. A separate release PR brings the changes together for review. Each development release needs an independent audit and the owner's explicit approval.

## Licence

The project uses the [Apache License 2.0](LICENSE). Keep the [NOTICE](NOTICE) and the [compiler's upstream attribution](compiler/README.md) intact.
