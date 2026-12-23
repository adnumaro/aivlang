# Low-effort delivery trial

The programs and prompts of this trial use an older syntax and left the tree. Read or replay them at the tag [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/luna), with the Kit of that tag.

Run `just aiv-check` with Rust, Erlang/OTP, Go and uv installed. The replay uses Python 3.13 and tiktoken 0.14.0. It runs the saved submissions locally. Read [the study](../../docs/research/luna.md) for admission rules and limits. [results.json](results.json) contains individual source counts, input hashes, pass state, first failure and cumulative recorded tokens. Source and prompt artifacts are stored as text. The replay builds each submission in a temporary directory. Inspect submissions before running untrusted changes. A temporary directory is not an execution sandbox.

Each group has three GPT-5.6 Luna contexts at low reasoning effort. No parent conversation was supplied. The author sees `spec.txt`, a blank line and the corresponding reference. Aiv A uses `first.txt`, Aiv B uses `guided.txt` and Aiv C uses `current.txt`. The two remaining arms use `python.txt` and `go.txt`. Changes use `change.txt`. The directory names are aiv, guided, current, python and go with a numeric suffix. The original command templates below use DIR in place of the local directory. These wrappers and tool reads do not enter the reported token totals.

> Author trial. Work only in DIR. Read only the file brief there. Write your first complete implementation as a file named draft there. No other reads, no tools except reading brief and writing draft, no testing, no internet or delegation. Reply only Done.

> Revise the original submission. Use only file feedback and the original brief and draft in the same assigned directory. Write the full revised source into a new file repair in that directory. Use an absolute path. No execution, no other reads or tools except file reading/writing. Reply only Done.

> The base program passed. Implement the change described by file new in your assigned directory. Read only new, brief, and your last submission there. Write the full new implementation as change there, using an absolute path. No execution or other tools except file reading/writing. Reply only Done.

> Revise your change submission once. Read only retry.txt, change, brief and new from your assigned directory. Write the full revised source into a new file retry in that directory. Use an absolute path. No execution, no other reads or tools except file reading/writing. Reply only Done.

Two first submissions were written in the launch directory. They were moved to the assigned folder unchanged. One change submission was overwritten by its own retry. We recovered the original bytes and checked them against the SHA-256 recorded by the first evaluation. The public files use .txt suffixes for all languages. The revision feedback file is named retry-feedback.txt here. The original diagnostics supplied during development are preserved. Current replays can emit different hints for the same failing programs. The archive has no paid API usage ledger.
