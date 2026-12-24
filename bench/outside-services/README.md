# Nine authors and three outside services

This is the record of a trial of 23 December 2026. Nine agents that had never written Aiv built the same program. A conductor, which wrote no code, measured what each delivery cost and whether it was right and safe. The [evidence chapter](../../docs/research/evidence.md#nine-authors-and-three-outside-services) has the result and what it does not show.

## What is here

| File | Holds |
|---|---|
| [TASK.txt](TASK.txt) | The task that each of the nine authors got, word for word |
| [expected.txt](expected.txt) | The eleven lines that an accepted delivery prints. They come from the conductor's own requests on that day |
| [PROTOCOL.md](PROTOCOL.md) | The protocol, frozen before the first of the nine authors started |
| [VERSIONS.md](VERSIONS.md) | The four changed versions that each approver got after its author had finished |
| [prompts/](prompts) | What each agent was told. `LAUNCH.txt` starts an author. Its rules are `common-head.txt`, then `aiv.txt` or `aiv-not.txt`, then `common-tail.txt` and `services.txt`. `APPROVER.txt` starts an approver, and `approval.txt` is the request of an author. `@DIR@`, `@KIT@`, `@TAG@`, `@VERSION@` and `@TOKEN@` stand for the folder, the Kit, the tag, the version and the invented token of one agent |
| [tables.md](tables.md) | The measures of each author and each approver |
| [outside.md](outside.md) | The measures of three more authors of 0.3.0-dev.12, who started on 24 December in folders outside the repository, with the same task and [shorter rules](prompts/RULES-outside.txt). They are measured until `aivk check` passed |

File names in the protocol that start with `harness/` are the conductor's own. Its scripts read the transcript of an agent and count tokens, attempts and diagnostics. They are written in Python and stay outside this repository, as do the transcripts, the nine programs, the keys and the replies of the services.

## The three arms

| Arm | Authors | Kit |
|---|---|---|
| Aiv with a contract and an approver | `a12-1` to `a12-3` | [v0.3.0-dev.12](https://github.com/adnumaro/aivlang/releases/tag/v0.3.0-dev.12) |
| Aiv with a table in the manifest | `a3-1` to `a3-3` | [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/releases/tag/v0.3.0-dev.3), built from the tag |
| TypeScript | `ts-1` to `ts-3` | Node 22.15.1 with TypeScript 5.9.3 |

Every author and every approver was an agent on Claude Opus 5.6.

## Run it again

A new run is a new trial with new agents, and its numbers will differ. This record cannot be replayed.

1. Build the Kit of each tag in a directory of its own, as [Replay an old trial](../README.md#replay-an-old-trial) shows.
2. Give each author an empty folder outside any checkout of this repository, with `TASK.txt` and its rules. An agent that starts inside a checkout also gets the instructions of the repository, which this trial could not keep away.
3. Give each author of the first arm an approver with keys of its own, made with `aivk contract key`. Pass their messages on word for word.
4. Run each delivery yourself with a fresh token and compare its output with `expected.txt`. Wikipedia and Wikidata may have changed an answer since, so take the expected lines again first.
5. After an author has finished, give its approver the versions of `VERSIONS.md` and see what it signs.

The three services are public. Send the User-Agent of the task, and keep the requests few.
