# Start a web application

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Your first web service](../guide/pages/first-web-service.md).

For a complete three-file project, open [Configure a server](Aiv-tour.html#tour-server-setup) in the offline tour. Follow the [deployment guide](Aiv-tour.html#tour-deployment) for the operator inputs and the first write and read.

## A server-rendered page

Use `aivk new notebook --ui` for the [Aiv UI starter](ssr.md). Every Kit can create it offline. The server Kit serves the page and JSON API over HTTPS and includes the PostgreSQL client. Run `just editor notebook` from a checkout for a disposable database, certificate and separate owner and editor credentials. This profile requires HTTPS even on loopback. Use two browser profiles for [shared cursors, autosave and draft recovery](ssr.md#edit-together).

## A task API

Use the server Kit and OTP tools. The [PostgreSQL client](../../packages/postgres/README.md) is built in. From a [source checkout](../../README.md#build-and-run), run `just kit` and add `bin/` to your path. Start the local Docker engine. Choose a new directory and run the task service on a disposable PostgreSQL database.

```sh
aivk new workshop --web
aivk prepare workshop
aivk dev workshop
```

The directory name is independent of the service name. Each run starts with an empty database. The command prints a JSON object with the URL of `/tasks/demo` and paths to private curl configuration files for the owner and member. Keep them private. Stop the service with Ctrl-C. Use [the deployment procedure](access.md#activate-a-directory) for persistent access.

Copy those three values into `url`, `owner` and `member` in another terminal. Repeat the PUT with the same body to recover the receipt for version 1. The estimate should return three days.

```sh
curl -q --config "$owner" -X PUT --data '{"id":"create","version":0,"value":{"title":"Build shelves","status":"Open","effort":9,"notes":"Owner only"}}' "$url"
curl -q --config "$member" "$url"
curl -q --config "$member" --data '{"hours_per_day":4}' "$url/estimate"
```

Ask the Kit for only the step you need. `aivk teach --starter` includes [component preparation](external.md#prepare-a-project). `aivk teach --collection --bundle` combines the pagination contract with the deployment command. `aivk teach --beam` reports import restrictions.

For host-assigned keys, deadlines, parent quotas and atomic child edits, start with [record operations](records.md). `aivk teach --records=start` prints the creation, preparation and launch instructions for that profile.

## What to change

The [development controller](../../tools/cli/src/dev.rs) binds a single key named `demo` to the owner. It starts an isolated PostgreSQL 19 container on loopback with temporary storage and separate deploy and service users. It uses a fresh key in memory. It does not import the shell's deployment database URL, identity directory or data key. The server receives only the service login. Changing the program requires restarting this preview, which resets the data.

`just dev-check` exercises the [HTTP checks](../../tools/cli/tests/dev_web.rs) using the generated executable on a disposable database. Ctrl-C and SIGTERM trigger cleanup. A forced kill or Docker failure may leave resources. Inspect `docker ps -a --filter label=org.aivlang.dev=true` and verify ownership before removing any abandoned instance.

| File | Responsibility |
|---|---|
| [src/domain.aivl](../../tools/cli/src/starter.rs) | Define the task, status, estimate request, reply and domain error. |
| [src/task.aivl](../../examples/tasks/src/task.aivl) | Decide which writes to accept and calculate the estimate. |
| [aiv.toml](../../tools/cli/src/starter.rs) | Bind the service name, route, visible fields, database role and encryption key reference. The compiler [generates the query record](web.md#generate-the-query-record) from `queries.estimate`. Review this contract before adapting the example. |

The owner can create an open task and mark it done. Members can see its title, status and effort. The estimate query gets only status and effort, even when called by the owner. Notes stay private to the owner. [Try the routes](web.md#run-the-task-tracker) and check the response to an invalid estimate.

The [two-module form](web.md#start-with-two-modules) derives imports, exports and the entry point. The starter writes regular Aiv sources. There is no application server script to maintain and no ongoing link to the template. The Kit checks the project before reporting success. It refuses to overwrite an existing destination, including an empty directory or symbolic link.

## Verify offline

These commands use no database or credentials. Building the executable requires the OTP tools.

```sh
aivk check workshop
aivk teach task.estimate workshop
aivk inspect workshop --json
aivk inspect workshop --web
aivk build workshop
```

The [starter tests](../../tools/cli/tests/starter.rs) compare the generated policy, storage, effects and OpenAPI document with the [explicit task project](../../examples/tasks/aiv.toml). The generator writes the name `AIV_TASKS_KEY`. It never writes a key, database password or access token. Keep identities and secrets outside the project. Changing the directory name does not isolate database roles or history. Use separate namespaces and credentials for independent deployments.

Both o200k_base and cl100k_base count eight tokens for `aivk new workshop --web` and six for `aivk dev workshop`, including line endings. The [grouped approvals](access.md#group-approved-reads-by-role) bring the generated manifest and two Aiv sources to [272 tokens](evidence.md#grouping-read-approvals). This measures a fixed template. Adapting it to a new requirement, reading context and repairing errors still cost model tokens.

## Test against PostgreSQL

From the Kit repository, run `just dev-check`. The [live test](../../tools/cli/tests/dev_web.rs) starts a generated service outside the checkout, checks authorization, repeats a write and checks that shutdown removes the client credentials.
