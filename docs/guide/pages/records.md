# Records under a project

In this guide a project holds many tasks. People say what they want to do, such as "rename this task", and the program builds the new record. It also knows who is asking and what time it is.

## A project with tasks

```run
aivk new shop --records > new.txt
aivk form records/tasks --project shop
```

```output
create=project.create
write=editor
update=approve project.approve, edit project.edit
capacity=quota
units=none
nullable=none
defaults=none
test_clock=false
```

`tasks` is a family of records under each project. `create` names the function that makes one, and `update` lists what can happen to it later. An editor or the owner may use them.

The types are in `src/domain.aivl`:

```run
cat shop/src/domain.aivl
```

```output
Project(archived Bool, quota Int, closes_at Int)
Task(title String, approved Bool)
Time(now Int)
Review(now Int, actor String, author String)
Title(title String)
Approval(confirm Bool)
```

## What the program knows

These are the three functions, with one that they share:

```run
sed -n '/^open/,$p' shop/src/project.aivl
```

```output
open project Project now = !project.archived && now < project.closes_at

create ctx Time project input Title =
  open(project, ctx.now) && input.title != "" -> Ok(Task(title: input.title, approved: False))
  _ -> Error(Nil)

edit ctx Review project old Task input Title =
  open(project, ctx.now) && ctx.actor == ctx.author && !old.approved && input.title != "" -> Ok(Task(..old, title: input.title))
  _ -> Error(Nil)

approve ctx Review project old Task input Approval =
  open(project, ctx.now) && ctx.actor != ctx.author && !old.approved && input.confirm -> Ok(Task(..old, approved: True))
  _ -> Error(Nil)
```

The first parameter, `ctx`, has facts that the service supplies and nobody can make up in a request. You declare a type with the fields that you need:

| Field | Type | What it is |
|---|---|---|
| `actor` | `String` | who is asking |
| `author` | `String` | who created the record |
| `now` | `Int` | the time of the decision, in seconds since 1970 |
| `created` | `Int` | when the record was created |
| `position` | `Int` | its place in the project, starting at 1 |
| `key` | `String` | its key, which the service chooses |

After it come the project, the old task when there is one, and what the person sent. The result is `Ok` with the new task, or `Error(Nil)`.

So "only the author can rename it" is `ctx.actor == ctx.author`, and "somebody else has to approve it" is `ctx.actor != ctx.author`.

## Trying it

With `aivk dev shop` running, the owner creates a project with room for two tasks, and an editor adds the first one:

```live
curl -q --config $owner -X PUT $url --data '{"id": "init", "version": 0, "value": {"archived": false, "quota": 2, "closes_at": 4102444800}}'
curl -q --config $editor $url/tasks --data '{"id": "first", "input": {"title": "Draft"}}'
```

```output
{"commit":true,"id":"init","key":"demo","version":1}
{"commit":true,"created":…,"id":"first","key":"…","position":1,"version":1}
```

The answer has the `key` of the task, which we write as `KEY` from here on. The editor renames it, and then tries to approve it:

```live
curl -q --config $editor $url/tasks/KEY/edit --data '{"id": "rename", "version": 1, "input": {"title": "Final"}}'
curl -q --config $editor $url/tasks/KEY/approve --data '{"id": "ok", "version": 2, "input": {"confirm": true}}'
```

```output
{"commit":true,"created":…,"id":"rename","key":"…","position":1,"version":2}
{"error":"denied"}
```

The author cannot approve their own task. Another person can:

```live
curl -q --config $owner $url/tasks/KEY/approve --data '{"id": "ok", "version": 2, "input": {"confirm": true}}'
curl -q --config $editor $url/tasks/KEY
```

```output
{"commit":true,"created":…,"id":"ok","key":"…","position":1,"version":3}
{"created":…,"key":"…","position":1,"value":{"approved":true,"title":"Final"},"version":3}
```

Both sent a request called `ok`. They do not get in each other's way, because each person has their own. For one person, an `id` counts once in a project, for the project and all its tasks together.

## A limit that holds

`capacity = "quota"` says which field of the project limits the number of tasks. The project has room for two, so the third one is refused:

```live
curl -q --config $editor $url/tasks --data '{"id": "second", "input": {"title": "Two"}}'
curl -q --config $editor $url/tasks --data '{"id": "third", "input": {"title": "Three"}}'
```

```output
{"commit":true,"created":…,"id":"second","key":"…","position":2,"version":1}
{"error":"denied"}
```

The service counts while it holds the project, so two people who ask at the same moment cannot both get the last place.

## Who can do what

The Kit reads the rules and tells, for each operation, what the person has to be:

```run
aivk inspect shop --json | jq -c '.web.records.tasks.operations'
```

```output
{"approve":{"context":["actor","author","now"],"operation":"project.approve","requires":"other-actor"},"create":{"context":["now"],"operation":"project.create"},"edit":{"context":["actor","author","now"],"operation":"project.edit","requires":"author"}}
```

This helps to show or hide a button. It covers only simple comparisons between the actor and the author. If it says nothing about an operation, that does not mean that everybody can use it.

## What this kind of service does not do

There is one family of records in each service, and no way to delete a record or to list them. The guide on [related lists and documents](lists-and-documents.md) shows another way to keep many things in a project.

@checks tools/cli/tests/typed_records.rs, tools/cli/tests/record_authority.rs, tools/cli/tests/access_postgres/records.rs
