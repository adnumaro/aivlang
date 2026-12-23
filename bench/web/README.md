# A second service from the public guide

The programs and prompts of this trial use an older syntax and left the tree. Read or replay them at the tag [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/web), with the Kit of that tag.

## Task

Build one guarded Aiv parcel service. Owners can create a parcel once if weight in grams is positive and the destination is nonempty. Members read weight and destination. Notes are private. POST a rate to `/parcels/{key}/quote` and charge that rate for each started kilogram. Reject nonpositive rates with a typed field error. Use sealed PostgreSQL storage, role `aiv_parcels` and key reference `AIV_PARCELS_KEY`.

## Method and result

A fresh GPT-5.6 Luna session at xhigh received this task, an installed development Kit, permission to read the public language, access and web chapters and no conversation history. The web guide already contained the analogous task estimate. The author was instructed to avoid repository examples, other solutions and the evaluator. This was an instruction boundary with a shared filesystem. No sealed cases or separate machine were used.

The author reported reading the three chapters and the `web`, `function`, `vote`, `matching` and `encryption` lessons. It reported **six substantive repairs** plus setup and command mistakes. The failures included module and entry setup, the transaction signature, case indentation and the transaction import. The initial attempts were not independently recorded. The [manifest](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/web/parcels/aiv.toml), [domain](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/web/parcels/src/domain.aivl) and [operations](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/web/parcels/src/parcel.aivl) preserve the submission except for one trailing blank line removed from the manifest. The archived files total 1,135 bytes, 320 o200k_base tokens and 319 cl100k_base tokens. Actual context usage and paid cost are unknown.

The controller prepared probes separately, then deployed the result through the [shared local host setup](../../packages/postgres/web-demo.sh). All twelve HTTP probes passed. Owner creation stored one revision. A member saw no notes. A rate of 19 for 1,001 grams returned 38. Invalid domain values returned typed 422 responses. An extra field returned 400. A replacement was denied. An identical retry succeeded. A final SQL count found one row.

## Replay

At the [tag of dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3) run `just parcels-check` with Docker, jq, curl, openssl and the Aiv toolchain. The [runner](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/web/replay.sh) starts and removes its own PostgreSQL 19 cluster. This replays the saved code. It does not repeat model authorship. There, `bin/aivk inspect bench/web/parcels --web` prints its HTTP contract.

A positive result on this small variation supports testing more web applications. It says little about unfamiliar architecture, total delivery cost, long-term maintenance or alternatives in other languages. In a new trial, compare the current Kit with a generator that derives module wiring from an approved contract. Freeze public fields, write authority, deployment identity and acceptance cases before starting.
