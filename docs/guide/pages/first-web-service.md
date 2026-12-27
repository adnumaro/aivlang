# Your first web service

In this guide we start a service that keeps tasks in PostgreSQL and talk to it with `curl`. We write no server and no SQL. An Aiv service consists of types, a rule, a few settings and some forms, and the Kit generates the rest.

> **Preview.** Nobody has audited the security of these services. Use them with data that you can afford to lose.

## What you need

The Kit needs Docker for this guide, because `aivk dev` starts a PostgreSQL 19 of its own and removes it at the end. It does not touch any other database. We also use `curl`.

## Creating the service

```run
aivk new shop --web
```

```output
Created a task service. Inside the project, run aivk prepare then aivk dev. Use aivk inspect --web for the API. Its lessons: aivk teach --syntax --library --service --access --encryption --starter
```

The file `src/domain.aivl` holds only types:

```run
cat shop/src/domain.aivl
```

```output
Status = Open | Done
Task(title String, status Status, effort Int, notes String)
Estimate(hours_per_day Int)
Plan(days Int, completed Bool)
InvalidCapacity(field String)
```

Who may see what, and what the service offers, is in [forms](contracts.md), one file for each. Only the Kit writes them. This one says who can read each field of a task:

```run
aivk form access/task --project shop
```

```output
publish.field=none
publish.minimum=none
sql.plaintext=none
share.by=none
within.field=none
name.field=none
write.by=owner
public.when=none
effort=member
status=member
title=member
notes=owner
Give each field of the record its lowest reader, as aivk form access/task title=member. It takes owner | editor | member | public. The owner reads everything.
```

A `member` can read the title, the status and the effort. The `notes` are only for the `owner`. The first three lines are for [publications](access-and-roles.md#approving-a-publication) and [reports](storage-keys-and-audit.md), and the next four for [sharing](access-and-roles.md#sharing-a-record) and for services with [several kinds of record](several-kinds.md).

Two more forms say what the service offers: its address, `/tasks`, and one question that it can answer, `estimate`. A value `none` leaves something out that this service does not need:

```run
aivk form web/tasks --project shop
aivk form queries/estimate --project shop
```

```output
record=none
list=false
first=oldest
owned=none
create=none
update=none
operation=task.estimate
reads=effort, status
record=none
```

Each module has a form too, which says [what it may use](modules-and-permissions.md). `aiv.toml` holds the settings. They name the module in which the program starts, the cipher, the variable that will hold the key, and the role that the service uses in the database. The key itself is never in the project.

The file `src/task.aivl` has the rule that accepts or refuses a change. The guide on [transactions and votes](transactions-and-votes.md) looks at it.

## Starting it

The answer of `aivk new` also mentioned `aivk prepare`. That command installs optional packages, and this project needs none, so we skip it.

This command starts the service with an empty database, and keeps running until you press Ctrl-C:

```sh
aivk dev shop
```

It prints a line of JSON with the address of one task, called `demo`, and two files for `curl`. Each file holds the secret token of one person, the owner or a member. In another terminal, copy the three values into variables:

```sh
url=http://127.0.0.1:53441/tasks/demo
owner=/path/from/the/answer/owner.curl
member=/path/from/the/answer/member.curl
```

When we save a change of the project, `aivk dev` builds the service again and starts it at the same address. The records stay. Only a change of the record itself, of its storage in `aiv.toml` or of the address needs a new start, and that begins with an empty database.

## Writing and reading

The owner stores the first version of the task:

```live
curl -q --config $owner -X PUT $url --data '{"id": "create", "version": 0, "value": {"title": "Build shelves", "status": "Open", "effort": 9, "notes": "Buy screws"}}'
```

```output
{"commit":true,"id":"create","key":"demo","version":1}
```

`id` is a name that we choose for this request. `version` is the version that we have seen, and `0` means that there is none yet. The service answers with the new version.

The owner reads the whole task, and a member reads it without the notes:

```live
curl -q --config $owner $url
curl -q --config $member $url
```

```output
{"key":"demo","value":{"effort":9,"notes":"Buy screws","status":"Open","title":"Build shelves"},"version":1}
{"key":"demo","value":{"effort":9,"status":"Open","title":"Build shelves"},"version":1}
```

Nobody wrote code to hide the notes. The service leaves out every field that the form does not give to that person.

A member cannot write, and somebody without a token cannot do anything:

```live
curl -q --config $member -X PUT $url --data '{"id": "mine", "version": 1, "value": {"title": "Mine", "status": "Open", "effort": 1, "notes": ""}}'
curl -q $url
```

```output
{"error":"denied"}
{"error":"denied"}
```

Both refusals look the same. The answer does not say whether the task exists, or why the person may not do it.

## Asking a question

`estimate` is an ordinary function of the program. Its two parameters are the fields that its form lists, and the request:

```run
sed -n '/^estimate/,$p' shop/src/task.aivl
```

```output
estimate task Summary request Estimate =
  hours = request.hours_per_day
  hours <= 0 -> Error(InvalidCapacity("hours_per_day"))
  task.status == Done -> Ok(Plan(days: 0, completed: True))
  _ -> Ok(Plan(days: (task.effort + hours - 1) / hours, completed: False))
```

The service gives it an address of its own:

```live
curl -q --config $member $url/estimate --data '{"hours_per_day": 4}'
curl -q --config $member $url/estimate --data '{"hours_per_day": 0}'
curl -q --config $member $url/estimate --data '{"hours_per_day": "4"}'
```

```output
{"key":"demo","value":{"completed":false,"days":3},"version":1}
{"error":{"field":"hours_per_day"},"key":"demo","version":1}
{"error":"invalid"}
```

The first answer is a `Plan`. The second is the `Error` of the function, and the service turns it into an answer with the HTTP status 422. The third never reaches the function, because `"4"` is not an integer.

`estimate` cannot read the notes even when the owner asks. They are not in its list. In the next guide the service gets [pages](pages-of-a-service.md).

@checks tools/cli/tests/dev_web.rs, just tasks-check
