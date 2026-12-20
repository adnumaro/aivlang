# Create and change records under a project

Use the dev.31 preview when an operation needs the current project, one child record and trusted facts about the caller or time. The client submits an intention such as a new title. A pure Aiv function constructs the task. The host chooses its key, time and position and writes an encrypted receipt in the same PostgreSQL transaction.

## Try the service

Follow the [starter prerequisites](starter.md) and have curl, jq and Docker available. Put the installed Kit on PATH. The generator checks a copy of the [example](../../examples/records/aiv.toml) in a new directory. You can run these commands outside the checkout. Stopping `dev` discards the temporary database.

```sh
aivk new app --records
aivk dev app
```

In a second terminal assign `url`, `owner` and `editor` from the readiness JSON. The URL ends in `/projects/demo`. The third file belongs to a member who cannot read tasks. Keep all three credential files private. Create the project as owner, then create and edit a task as editor.

```sh
curl -q --config "$owner" -X PUT --data '{"id":"init","version":0,"value":{"archived":false,"quota":10,"closes_at":4102444800}}' "$url"
body='{"id":"first","input":{"title":"Draft"}}'
receipt=$(curl -q --config "$editor" --data "$body" "$url/tasks")
key=$(printf '%s' "$receipt" | jq -er '.key')
curl -q --config "$editor" --data '{"id":"edit1","version":1,"input":{"title":"Review"}}' "$url/tasks/$key/edit"
curl -q --config "$editor" "$url/tasks/$key"
```

The read should show version 2, position 1, title `Review` and `approved: false`. Attempt approval as the author and then as the other actor.

```sh
approval='{"id":"approve1","version":2,"input":{"confirm":true}}'
curl -q --config "$editor" --data "$approval" "$url/tasks/$key/approve"
curl -q --config "$owner" --data "$approval" "$url/tasks/$key/approve"
curl -q --config "$editor" --data "$body" "$url/tasks"
```

Expect a denial, a version 3 receipt and the original version 1 receipt. Treat the key as a string throughout. It is a random positive 128-bit identifier in decimal. One actor's request IDs share a scope across parent and child writes within one project. On a lost response, repeat the same ID, operation, keys, versions and ordered input under current authorization. An accepted ID cannot be repurposed. A new ID on creation can produce another task.

## Declare record operations

Use `aivk inspect app --web` for the generated HTTP contract and `aivk teach --records=types,context` for handler signatures. Use edition 4, explicit modules, a fresh guarded namespace and one PostgreSQL primary. Keep `main` for the parent. Export pure handlers and name them in the [manifest](../../examples/records/aiv.toml).

```toml
[web]
base = "/projects"

[web.records.tasks]
create = "project.create"
write = "editor"
capacity = "quota"

[web.records.tasks.update]
edit = "project.edit"
approve = "project.approve"
```

- Creation receives context, parent and input. Each update adds the old task before input. Both return `Result(Task, Nil)`. Use `Ok(task)` to commit and `~e(Nil)` to refuse. All handlers share the exact nominal parent and task types. See the [types](../../examples/records/src/domain.aivl) and [rules](../../examples/records/src/project.aivl).
- The owner writes the parent. The family has one read and write threshold, owner by default or editor as above. Every writer must be able to read all parent fields. All task fields are readable at that threshold. Use a project grant per parent. The `r:` prefix is reserved.
- Optional `capacity` names a parent Int. Creation reserves consecutive positions starting at 1. A parent update cannot reduce capacity below the existing count.
- This profile has one family, one create handler and up to 32 updates. It excludes listing, named queries, private allocation, publication, plaintext SQL fields, related lists, documents, rooms and shards. There is no child deletion route.

## Actor and time

Declare a public context record with just the needed fields. The [compiler](../../src/web/records.rs) selects that subset from the host context and reserves these names in the top-level client input.

| Context field | Aiv type | Meaning |
|---|---|---|
| `actor` | String | Authenticated subject reference scoped to the namespace and project |
| `author` | String | Original creator's reference, equal to actor on creation |
| `now` | Int | Unix seconds at decision time, shared by a batch |
| `created` | Int | Original creation time in Unix seconds |
| `position` | Int | Stable position assigned on creation |
| `key` | String | Host-assigned child identifier |

The example allows only the author to edit and only another authorized actor to approve. The host seals actor, time, clock mode, parent revision and rule identity with the child operation. Public receipts omit private evidence. Avoid copying actor references into the task value. An actor reference has type String. The compiler does not prevent an explicit copy into a visible field. Keep the corresponding program and manifest for review. A deep audit authenticates stored frames without re-executing the decision.

For an isolated clock fixture, add `test_clock = true` under `[web.records.tasks]` **before** activating its own policy. Run `serve` with `AIV_TEST_RECORD_TIME` set to canonical Unix seconds. To test a project with `closes_at = 64800`, use separate processes at 64799, 64800 and 64801 with distinct request IDs. Only the first new task should be accepted. A replay keeps its original decision time. Production omits both settings. A mismatched clock configuration prevents startup.

## Atomic batches

Ask for `bin/aivk teach --records=request,batch`. Send one operation per batch and use 1–512 items. For example, create two tasks with one POST to `$url/tasks`.

```json
{"id":"pair","items":[{"title":"A"},{"title":"B"}]}
```

For POST to `$url/tasks/edit`, substitute the returned keys and current versions.

```json
{"id":"rename","items":[{"key":"7","version":1,"input":{"title":"New A"}},{"key":"9","version":1,"input":{"title":"New B"}}]}
```

Each key can appear once. One failed decision, stale version or exhausted quota rolls back the batch. The [host](../../runtime/records.hrl) locks the parent through commit, including for a single child update. An archive and a creation therefore take effect in one order. Independent edits on a hot project still contend. Each handler sees its own prior record and the shared parent. A batch cannot inspect arbitrary siblings, change the parent or span projects. Separate reads can straddle a commit. Keep the HTTP body and each stored command, including the batch receipt, within 1 MiB.

## Activate a new rule

For persistent deployments, follow the [PostgreSQL setup](../../README.md#run-a-postgresql-service) and [directory format](access.md#prepare-the-identity-file). The example uses login `aiv_records` and key variable `AIV_RECORDS_KEY`. Use a new namespace such as `work` and grant project `demo`. Deploy once and activate the initial directory at epoch 0. Keep deployment credentials out of the service.

1. Keep two program snapshots, `$old` and `$next`. Review `bin/aivk inspect "$next" --json`. The rule fingerprint under `.web.records.tasks.rule` includes the exact manifest and every application source, including helpers. Even whitespace changes require a new policy. Use `.access.policy` for the directory.
2. Keep the old listener on `$old_file`. Prepare a separate `$next_file` with the reviewed policy and grants. Use absolute paths to protected files with mode 0600. Keep the same namespace, service role, encryption settings and stable subjects. Start the new listener with the restricted service environment and `AIV_IDENTITY_FILE="$next_file"`. It cannot serve requests until activation.
3. Read the current epoch with the old service account. In the **operator** environment with `AIV_ADMIN_DATABASE_URL` and the key, activate the new file at that epoch. In the **service** environment, verify the result before directing traffic to the new listener.

```sh
# Service
AIV_IDENTITY_FILE="$old_file" bin/aivk audit "$old" --postgres work --active --json
# Operator, using the observed grants.epoch
AIV_IDENTITY_FILE="$next_file" bin/aivk grants "$next" --postgres work --expect "$epoch"
# Service
AIV_IDENTITY_FILE="$next_file" bin/aivk audit "$next" --postgres work --active --deep --json
```

Activation waits for earlier transactions. After commit, even an already connected old instance loses access. Requests sent to a stale listener can be denied. If the command loses its response, check the active directory and epoch before retrying. Recover outstanding receipts on the new listener. A rule-only rollback requires a fresh activation of a compatible snapshot at the current epoch.

## Extend a stored record

To extend the example, add these entries inside the existing `[web.records.tasks]` table before its update table.

```toml
nullable = ["note"]
defaults = { priority = 3 }
```

Add both fields to the task type and supply both values in new constructors.

```aiv
pub type Task { Task(title: String, approved: Bool, note: Result(String, Nil), priority: Int) }
```

In `create`, use `domain.Task(input.title, False, ~e(Nil), 3)`. The existing updates copy unchanged fields from the old value. Check that `.transaction.namespace_shape` matches the previous deployment. Follow the [rule activation procedure](#activate-a-new-rule). This change needs no application SQL or history rewrite.

Older tasks read with `note` set to JSON null and `priority` to 3. Stored values win over defaults. New requests still require their exact input shape. The first subsequent edit persists the extended value. Old receipts keep their original result.

**Activation pins additions across the namespace.** Keep every adopted field, type and default, including in rollback builds. Required defaults support Int, Bool and String. The combined encoded defaults must fit in 32 KiB. Changing the parent layout, removing or retyping an original field, or changing the family requires a separate migration. Keep a verified backup and both snapshots.
