# Transactions and votes

In this guide we look at the rule that decides whether a change is stored. The program votes, and the service does everything else.

## The vote

We use the tasks of [the first service](first-web-service.md):

```run
aivk new shop --web > new.txt
sed -n '1,/_ -> Commit/p' shop/src/task.aivl
```

```output
main key next Task prior =
  let allowed = case prior
    Error(Nil) -> next.status == Open
    Ok(old) -> old.status == Open && next == Task(..old, status: Done)
  next.title == "" || next.effort <= 0 -> Reject("invalid_task")
  !allowed -> Reject("bad_transition")
  _ -> Commit
```

`main` receives three values:

- `key` says which task it is.
- `next` is the task as somebody wants to store it.
- `prior` is the task as it is now: `Ok` with the old one, or `Error(Nil)` if there is none.

It returns `Commit` or `Reject` with a reason. These two come from [aiv/tx](aiv-tx.md). `main` has no effects, so it cannot write anything by itself. It can only say yes or no to exactly the record that it received.

Let's read the rule. A new task has to be open. A task that exists can only go from open to done, with all its other fields as they were. `Task(..old, status: Done)` is the only version that it accepts, so nobody can change the title along the way.

## Trying it

We start the service with `aivk dev shop` and store a task. Then we try to change its title, and after that we finish it:

```live
curl -q --config $owner -X PUT $url --data '{"id": "create", "version": 0, "value": {"title": "Build shelves", "status": "Open", "effort": 9, "notes": ""}}'
curl -q --config $owner -X PUT $url --data '{"id": "rename", "version": 1, "value": {"title": "Build a table", "status": "Open", "effort": 9, "notes": ""}}'
curl -q --config $owner -X PUT $url --data '{"id": "finish", "version": 1, "value": {"title": "Build shelves", "status": "Done", "effort": 9, "notes": ""}}'
```

```output
{"commit":true,"id":"create","key":"demo","version":1}
{"error":"denied"}
{"commit":true,"id":"finish","key":"demo","version":2}
```

The reason of a `Reject` stays inside. The person who asks gets the same answer as for any other refusal.

## Asking again

The answer to a request can get lost. We do not know whether the change was stored, so we send the same request again, with the same `id`:

```live
curl -q --config $owner -X PUT $url --data '{"id": "finish", "version": 1, "value": {"title": "Build shelves", "status": "Done", "effort": 9, "notes": ""}}'
curl -q --config $owner $url
```

```output
{"commit":true,"id":"finish","key":"demo","version":2}
{"key":"demo","value":{"effort":9,"notes":"","status":"Done","title":"Build shelves"},"version":2}
```

We get the receipt of the first time, and the task is still at version 2. The service did not vote again or store anything new. So use a new `id` for a new request, and keep it when you repeat one.

## Two people at once

Each request says which version it has seen. If somebody else has stored a new one since then, the request is refused:

```live
curl -q --config $owner -X PUT $url --data '{"id": "late", "version": 1, "value": {"title": "Build shelves", "status": "Done", "effort": 9, "notes": ""}}'
```

```output
{"error":"denied"}
```

The service handles the changes of one task one after the other, so two people cannot both be right about the same version.

## Who does what

| The program | The service |
|---|---|
| says whether this change is allowed | finds out who is asking, and whether they may write |
| | checks the version and the `id` of the request |
| | encrypts the record and stores it with its receipt |
| | hides the fields that a reader may not see |

That is why the rule is short. It also means that a wrong rule is still possible: the service stores what `main` accepts. Types cannot tell you that a rule is upside down. The guide on [decisions](decisions.md#cases-that-somebody-else-writes) shows how to try it with cases that somebody else wrote.

@checks tools/cli/tests/task_update.rs, tools/cli/tests/access_postgres/web.rs, just tasks-check
