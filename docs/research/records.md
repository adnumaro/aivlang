# Create and change records under a project

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Records under a project](../guide/pages/records.md).

Use this profile when an operation needs the current project, one child record and trusted facts about the caller or time. The client submits an intention such as a new title. A pure Aiv function constructs the task. The host chooses its key, time and position and writes an encrypted receipt in the same PostgreSQL transaction.

## Try the service

Follow the [starter prerequisites](starter.md) and have curl, jq and Docker available. Put the installed Kit on PATH. The generator checks a copy of the [example](../../examples/records/aiv.toml) in a new directory. You can run these commands outside the checkout. Stopping `dev` discards the temporary database.

```sh
aivk new app --records
aivk dev app
```

In a second terminal assign `url`, `owner` and `editor` from the readiness JSON. The URL ends in `/projects/demo`. The third file belongs to a member who cannot read tasks. Keep all three credential files private. These curl files already set the content type. Supplying the header twice produces HTTP 400. Create the project as owner, then create and edit a task as editor.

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

Use `aivk inspect app --web` for the generated HTTP contract and `aivk teach --records=types,context` for handler signatures. Use explicit modules, a fresh guarded namespace and one PostgreSQL primary. Keep `main` for the parent. Export pure handlers and name them in the [manifest](../../examples/records/aiv.toml).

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

- Creation receives context, parent and input. Each update adds the old task before input. Both return `Result(Task, Nil)`. Use `Ok(task)` to commit and `Error(Nil)` to refuse. All handlers share the exact nominal parent and task types. See the [types](../../examples/records/src/domain.aivl) and [rules](../../examples/records/src/project.aivl).
- The owner writes the parent. The family has one read and write threshold, owner by default or editor as above. Every writer must be able to read all parent fields. All task fields are readable at that threshold. Use a project grant per parent. The `r:` prefix is reserved.
- Optional `capacity` names a parent Int. Creation reserves consecutive positions starting at 1. A parent update cannot reduce capacity below the existing count.
- This profile has one family, one create handler and up to 32 updates. It excludes listing, named queries, private allocation, publication, plaintext SQL fields, related lists, documents, rooms and shards. There is no child deletion route.

## Actor and time

Declare a public context record with just the needed fields. The [compiler](../../tools/cli/src/web/records.rs) selects that subset from the host context and reserves these names in the top-level client input.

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

## Discover who can act

Run `aivk inspect app --web` offline. The operations for the example expose these extra fields.

| Update | Required project role in x-aiv-write | Necessary condition in x-aiv-requires |
|---|---|---|
| edit | editor or owner | `author` |
| approve | editor or owner | `other-actor` |

To request just the operations of the example, use the JSON report.

```sh
aivk inspect app --json | jq -c '.web.records.tasks.operations'
```

The condition concerns the original creator of every affected record. Both the single and batch POST carry it. The JSON inspection report carries the same hint under `.web.records.tasks.operations.edit.requires` or the corresponding operation. Check current access separately. Deadline, approval status and all other business rules still apply. The actual decision stays in the Aiv handler.

The [typed analysis](../../tools/cli/src/web/records/authority.rs) recognizes a direct comparison of the first parameter's actor and author within a conjunction guarding the only successful branch. Reversing the operands preserves the requirement. An alternative successful branch, unresolved helper or a comparison on client data is insufficient. Missing metadata means **unknown**. A condition on the deadline or submitted values can still reject the update. A 403 alone does not distinguish an exhausted capacity from denied access. An authorized replay can return an earlier receipt even after the rule changes.

## Check the rule with independent cases

Types accept a rule written upside down. In [one trial](../../bench/readings/README.md) an author returned an approval rule that let a teammate approve a large expense and refused the manager. It compiled. Have somebody other than the rule's author write cases from the request, keep that file outside the author's write access and run them against the compiled rule.

```sh
aivk check-rule app --cases cases.json --against approved
```

`approved` is a separate copy of the project that was reviewed, for example a checkout of the approved commit. The command refuses the project itself and any directory inside it. The case file is a JSON list with one entry per operation. This excerpt covers `edit`.

```json
[{"operation": "project.edit", "cases": [
  {"name": "the author renames a draft", "actor": "ana", "author": "ana",
   "given": {"context": {"now": 10},
             "parent": {"archived": false, "quota": 5, "closes_at": 100},
             "old": {"title": "Draft", "approved": false},
             "input": {"title": "Final"}},
   "expect": {"title": "Final", "approved": false}},
  {"name": "another editor cannot rename it", "actor": "bo", "author": "ana",
   "given": {"context": {"now": 10},
             "parent": {"archived": false, "quota": 5, "closes_at": 100},
             "old": {"title": "Draft", "approved": false},
             "input": {"title": "Final"}},
   "expect": null}]}]
```

`expect` is the complete stored value or `null` for a refusal. The Kit places `actor` and `author` where the host would. On creation omit `author` and `old`, because the actor becomes the author. A case file can hold up to 256 KiB, with 1 to 256 distinctly named cases for each operation, and past either limit the command answers with K001. See the [complete set for the example](../../tools/cli/tests/fixtures/rule_records.json).

An exported pure function that returns `Bool` works too. Name the parameter or field that holds each identity and use the function's own parameter names. This is the start of the [cases for the three expense sentences](../../tools/cli/tests/fixtures/rule_expenses.json).

```json
[{"operation": "rule.main", "actor": "who.name", "author": "expense.author", "cases": [
  {"name": "a teammate approves a small expense", "actor": "luis", "author": "ana",
   "given": {"who": {"manager": false}, "expense": {"amount": 20, "approved": false}},
   "expect": true}]}]
```

The expected outcomes are a list and not an Aiv oracle on purpose. An oracle would be a second implementation of the rule, open to the same misreading and in need of its own check. A row states one outcome that a person can hold against the request. The list decides nothing and never executes. The rule, its variants and every decision stay in Aiv.

The command stops at the first step that fails.

| Step | What it requires | Code |
|---|---|---|
| Authority | The same authority as the approved project. | K005 |
| Coverage | The comparisons of the actor that the approved project makes, one with the author wherever an operation receives both, and cases for every operation that receives an identity. | K005, K003, K001 |
| Cases | Every case returns its expected outcome on the compiled rule. Each mismatch lists the whole case and the actual answer. | K004 |
| Variants | At least one case fails when a comparison of the actor is removed or inverted. | K007 |
| Same action | One action allowed for one actor and refused for another, one of them its author. | K008 |
| Changes | A supplied case decides every difference between the approved rule and this one. | K009 |

**Authority** covers every setting in `aiv.toml` and `product.toml`, the decision binding, each infra/ contract, the fields each named query reads, the readers and the type of every stored field with nested fields included, and the SQL projection. Module grants, exports, imports, calls, write roles, capacity and quorum are settings, so a difference in any of them stops the check and appears by name in `changes`. A tighter setting also needs a new baseline. Comments and the order of module lists do not count. One change passes. A new operation may add its export and its `[web.records.*.update]` entry if the cases cover it. The report then says `only_covered_operations_added` and lists both. Without `--against` it says `not_compared`, which is allowed only for a project without read access or infra/.

**Coverage** cannot be avoided by dropping the check. Every comparison of the actor in the approved operation must remain, with the same part of the arguments. That part can be the author, a stored owner such as `old.owner`, a field of the parent or an item of a stored list. They are counted per part, so one of two equal checks cannot disappear either. A missing one fails with K005 and appears in `deleted`, whatever the cases say. Joining two such rows into one therefore needs a new baseline. So does an approved rule that uses the actor where the Kit cannot follow. Beyond that, every record operation that receives an identity needs cases, even a creation that only stores the actor. An update that the approved project lacks, or that no longer receives an identity, needs the same action decided for its author and for another actor.

An exported Boolean decision needs cases when it takes the record in which a covered decision finds its actor. Omit `author` in the case file only if the decision receives none. The report lists every exported operation, and `cases: 0` marks one without cases that receives no known identity. The Kit cannot recognize an actor passed under another type or name, so read those rows.

For the variants the Kit takes every `==` or `!=` with the acting identity on one side from the checked syntax tree. It follows the actor through field reads, `let` names, patterns, case guards, pipes and named functions, and through any record, tuple or result that holds a copy. It builds the program again with that comparison always true, always false and inverted. Cases that only show allowed actions miss the first one. The failure then names the comparison and `missing_case`, usually the same action under a different actor. `rule_returns` there is what the rule does today. Decide the expected outcome from the request.

Editing a shared helper changes all its calls at once. When an operation calls one Boolean helper in several places, each call therefore gets the same three variants. A helper that also tests something else, or that does not return `Bool`, can still hide a call whose comparison decides nothing.

When `missing_case` is null, changing the actor of the supplied cases never changes the answer. Add a case where only that comparison decides, or delete it if an earlier row already covers it.

**Changes** covers the text of the rule. With `--against`, every difference from the approved project must be decided by a supplied case, in any module that the application owns. Comments, blank lines and the order of declarations are no difference. The Kit asks four questions and lists each answer in `authority.changes`.

| Question | How the Kit asks it | A case counts when |
|---|---|---|
| Does the difference decide anything? | It puts the approved text of each difference back on its own and runs the cases. | The approved answer returns where the rule as written gives another. |
| Does each new way to decide have a case? | It takes away each new row and each side of a new `\|\|`. | Its answer changes. |
| Does each new comparison matter? | It makes the comparison always hold, then never hold. | Its answer changes, once for each. |
| Does a value named in the change decide more than the cases say? | It puts each constant of a changed row, the opposite of each Boolean and each other value of the case into every place of the same kind of every supplied case. | The approved rule and this one agree on the case and disagree on that neighbor, and a supplied case is that neighbor. One for each actor. |

A part that cannot go back alone goes back with the other such parts of its row, then of its declaration, its module and the project. A build counts only if every answer it gives is the approved one or the one of the rule as written. Two builds that compile to the same Erlang run once, and a difference that compiles to the same rule is reported as `the_same_rule`. A new row or comparison that the Kit could not take away alone, because the rule no longer builds without it, stays in the list with `examined_through: the_change_that_holds_it`. Read those rows.

A failure is K009. `unnoticed` lists every part, and `missing_case` gives the action with `approved_returns` and `rule_returns`. Decide the expected outcome from the request and never from the rule. A rewrite that means the same also fails, because no case can show that. Restore the approved text. A wanted change passes with the status `changes_examined`:

```json
"authority": {"status": "changes_examined", "compared": ["aiv.toml", "product.toml", "decision.json", "infra", "query_fields", "stored_readers", "stored_types", "actor_comparisons", "sql_projection", "source_text"],
  "changes": [{"kind": "changed", "file": "src/project.aivl", "line": 10,
    "approved": "!old.approved &&", "here": "",
    "noticed_by": {"operation": "project.edit", "case": "an approved task is final"}}]}
```

K003 also stops the check at any use of the actor that the Kit cannot follow, such as a list, a text function, a comparison of whole records built in the rule or a value that holds the actor in only one branch. A sound rule can be refused this way. Compare the two identities directly. K002 rejects an operation the command cannot run. K006 means that the run did not end. The limit for a rule counts its work and not the time, so a busy machine alone does not reach it. The whole run still has a deadline of one minute plus five seconds per variant.

**Limits.** The cases check the rule against whoever wrote the cases. They cannot show that the cases match what the operator meant. The report repeats this in `limit`. Without `--against`, and in the approved rule itself, only comparisons of the actor get variants. A wrong deadline or amount is then caught only if a case exposes it. With the five expense cases and no approved project, `amount > 1000` passes in place of `amount >= 1000`. With `--against` two kinds of change still pass, and [one input](../../bench/escapes/README.md) replays the first. A new way to allow that needs two values at once passes if both arrive as data, such as a list of pairs, beside a value that a case does decide. So does a difference that needs two values of every supplied case changed at once and is written only by rearranging approved comparisons. A general helper added with the change fails until a case decides each of its rows and alternatives, so prefer the direct comparison. The Kit cannot tell whether `approved` was really approved. Compare `baseline_base` with the revision you reviewed. The command runs the pure rule. Roles, capacity, versions, receipts and storage belong to the host and need separate tests. Reproduce the failures with `just rule-check`. The [tests](../../tools/cli/tests/check_rule.rs) include the inverted expense rule, a weak case set, an undeclared disclosure, a deleted ownership check, an actor hidden in a record and a new way to allow in seven shapes.

## Count records or units

A parent `quota` of ten can mean ten loads or ten units of cargo. Use `capacity = "quota"` alone for ten loads. To charge by weight in a **fresh namespace**, the child must contain an original Int field called `weight`. Add one line beside capacity.

```toml
capacity = "quota"
units = "weight"
```

Ask for `aivk teach --records=capacity`. The host charges the value produced by the Aiv handler. The `minimum` and `maximum` of `x-aiv-capacity` apply to **each approved child weight**, from 0 through 9,223,372,036,854,775,807. The named parent field limits their sum. Set a weight to zero through an approved update to release all its units. The position stays reserved. If zero should be forbidden, require a positive weight in your rule.

Two loads of 4 and 6 can become 9 and 1 in one batch. The sum is checked only after all votes succeed. A failed batch has no visible writes. Lowering the parent quota below usage fails. Replaying a receipt never charges twice. The host maintains the balance in the same encrypted header as the count. New commands remain ordered on the project lock.

A weighted layout binds the parent and child field names. Switching a populated count-only service to units requires a separate data migration. An additive default cannot select a weight field. This profile covers one sum per project. It does not infer a scheduling policy, check interval overlap or decide which states should consume units.

## Atomic batches

Ask for `bin/aivk teach --records=request,batch`. Send one operation per batch and use 1–512 items. For example, create two tasks with one POST to `$url/tasks`.

```json
{"id":"pair","items":[{"title":"A"},{"title":"B"}]}
```

For POST to `$url/tasks/edit`, substitute the returned keys and current versions.

```json
{"id":"rename","items":[{"key":"7","version":1,"input":{"title":"New A"}},{"key":"9","version":1,"input":{"title":"New B"}}]}
```

Each key can appear once. One failed decision, stale version or exhausted quota rolls back the batch. The [host](../../packages/server/records.hrl) locks the parent through commit, including for a single child update. An archive and a creation therefore take effect in one order. Independent edits on a hot project still contend. Each handler sees its own prior record and the shared parent. A batch cannot inspect arbitrary siblings, change the parent or span projects. Separate reads can straddle a commit. Keep the HTTP body and each stored command, including the batch receipt, within 1 MiB.

## Read a batch

For a new command, the host waits for the request and project locks and checks the receipt first. If the ID is unused, the host groups the requested keys in the submitted order. PostgreSQL looks up the parent, the balance and up to eight current children in one statement. It sees keyed indexes and sealed frames. The first lookup also checks that freshly allocated child keys are unused. A missing row keeps its place in the result. A missing or stale edit target fails the entire command.

The host authenticates the parent and balance and opens each child immediately before its vote. It matches the original key inside each frame. At most eight prior children are fetched at a time. The limit applies to the number of frames held together. Total process memory also depends on the frame contents and the rule. Accepted changes still share one transaction, even if an input near the end rejects the batch. The caller cannot select a window size or a different locking strategy.

A 300-item batch takes 38 statements to read the current entity revisions. Authorization, locking, receipt lookup and inserts are separate. One busy project still serializes its writes. A 403 can mean the server lost access to PostgreSQL. Keep the original request ID when the outcome is uncertain and check service health separately. [Reproduce the measurements](evidence.md#project-contention).

## Activate a new rule

**Upgrading from 0.2.0-dev.33 or earlier.** Compare `.access.policy` on both Kits with the same application. If `.web.rule_features` contains `guard_alias_utf8`, the emitter used the [corrected string guard](evidence.md#literal-emission-and-string-guards) in an application module. The correction changes the policy even if you have edited nothing. Follow the activation steps below. The storage layout stays the same. Exact authorized retries still recover the decision made at commit time. Review earlier accepted records separately if your business rule previously relied on the affected guard. Activation cannot undo them.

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
Task(title String, approved Bool, note Result(String, Nil), priority Int)
```

In `create`, use `Task(title: input.title, approved: False, note: Error(Nil), priority: 3)`. The existing updates copy unchanged fields from the old value. Check that `.transaction.namespace_shape` matches the previous deployment. Follow the [rule activation procedure](#activate-a-new-rule). This change needs no application SQL or history rewrite.

Older tasks read with `note` set to JSON null and `priority` to 3. Stored values win over defaults. New requests still require their exact input shape. The first subsequent edit persists the extended value. Old receipts keep their original result.

**Activation pins additions across the namespace.** Keep every adopted field, type and default, including in rollback builds. Required defaults support Int, Bool and String. The combined encoded defaults must fit in 32 KiB. Changing the parent layout, removing or retyping an original field, or changing the family requires a separate migration. Keep a verified backup and both snapshots.
