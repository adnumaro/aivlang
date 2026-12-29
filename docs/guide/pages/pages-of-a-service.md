# The pages of a service

In this guide a [service](first-web-service.md) gets pages, as in the guide on [a site](a-site.md). Each person sees their records in the browser, and only the fields that they may read. We see how a view reads a record and what somebody sees who has not signed in.

## A view reads a record

We begin with the service that keeps tasks. It has to list them, so we allow that in its form:

```run
aivk new shop --web > new.txt
aivk form web/tasks --project shop list=true
```

```output
web/tasks · 6 of 6 filled.
```

A page shows the tasks of a person, and another one shows a single task. The key of the task is in its address, and `task.Key` is the type of that key:

```text shop/src/sitemap.aivl
Page = Home | Tasks(after Result(String, Nil)) | One(key task.Key)
```

```text shop/src/site.aivl
view page!Person,Read<task> = case page
  Home ->
    line = html.p(welcome())
    "Desk", line |> frame Ok
  Tasks(after) -> after |> task.list tasks Ok
  One(key) -> case task.get(key)
    Ok(found) -> found |> one Ok
    Error(Nil) -> Error(Nil)
welcome!Person = case person.signed_in()
  True -> html.a(Tasks(Error(Nil)), "Your tasks")
  False -> html.text("Sign in to see your tasks.")
tasks page task.Listed = frame("Tasks", rows(page.items))
rows items = case items
  [] -> html.p("There are no tasks yet.")
  _ -> items |> map(row) html.ul
row found task.Found = One(found.key), found.value.title |> html.a html.li
one found task.Found =
  notes = found.value.notes |> noted html.p
  frame(found.value.title, notes)
noted notes = case notes
  Ok(text) -> text
  Error(Nil) -> "The notes are for the owner."
lost = frame("Nothing here", html.p("There is no page here for you."))
sign_in _ = frame("Sign in", html.p("This page is for people of the service."))
frame title parts =
  menu = "Site", [html.a(Home, "The start"), html.text(" "), html.a(Tasks(Error(Nil)), "Your tasks")] |> html.nav
  Html(lang: "en", title, head: [], before: menu, main: [html.h1(title), ..parts], after: [])
```

The grant `Read<task>` brings the store `task`, which holds the records of the form `access/task`. Its types always carry its name, as in `task.Found`. Two of its functions read:

- `task.get(key)` takes a `task.Key` and gives a `task.Found` with the `key`, the `version` and the `value` of the record. The version is [a number that counts what this person could see](access-and-roles.md#the-number-of-a-version).
- `task.list(after)` gives a `task.Listed` with up to 20 records in `items`, and in `next` what to pass for the following ones, which is a string and no key. It exists only if the form of the service has `list=true`.

A third one, `task.key("demo")`, makes a key from a string.

`task.list` gives the tasks in which this person has a role, 20 at a time. A task with a public field is not in the list of somebody without a role in it.

The front page asks something else, and we come to it [below](#a-page-for-visitors-and-for-people).

`Error(Nil)` is the answer for a task that does not exist and for one that this person may not read. The view cannot tell them apart, and neither can the person. Nothing in the store writes, because [a view only looks](serving-a-site.md#a-view-only-looks).

## Fields that not everybody has

In the form `access/task` a member reads the title and only the owner the notes. So `found.value.title` is a string, and `found.value.notes` is a `Result(String, Nil)`. The view has to say what a member sees in their place, as `noted` does. Aiv takes these types from the form:

```run
aivk form modules/sitemap --project shop exports=none imports=aiv/store/task
aivk form modules/site --project shop exports=view,lost,sign_in imports=aiv/html,aiv/person,domain,sitemap 'grants=Person,Read<task>'
aivk form pages/sitemap --project shop view=site.view missing=site.lost sign_in=site.sign_in Home.path=/ Tasks.path=/desk/ 'Tasks.state=after none' 'One.path=/desk/{key}/'
aivk check shop
aivk form access/task --project shop title=editor
aivk form access/task --project shop title=member
```

```output
modules/sitemap · 5 of 5 filled.
modules/site · 5 of 5 filled.
pages/sitemap · 13 of 13 filled.
OK · 4 modules · 12 functions · types, architecture, and effects
Judged · 2 pages · 89 pages as each person gets them
aivk walk also says who learns a field that they may not read.
access/task · 12 of 12 filled.
Only the owner reads notes.
Written, and aivk check refuses it:
T001 · html.a takes parts, and this is a Result. Match it with case, Ok(x) and Error(_).
  Also T001 on line 19: Expected String and found Result(String, Nil).
  src/site.aivl:16:40
  | row found task.Found = One(found.key), found.value.title |> html.a html.li
  |                                        ^
access/task · 12 of 12 filled.
Only the owner reads notes.
```

When we took the title away from members, the view stopped compiling at the place that shows it.

If each person has [records of their own](first-web-service.md) and shares none, nobody but the owner reads them. Then every field is a plain value, also one that the form gives only to the owner. The command `aivk context` prints what the store of a program has:

```run
aivk context site shop --types | grep 'store/task'
```

```output
  aiv/store/task.get  fn(task.Key) -> Result(task.Found, Nil) ! {Read<task>}
  aiv/store/task.key  fn(String) -> task.Key ! {}
  aiv/store/task.list  fn(Result(String, Nil)) -> task.Listed ! {Read<task>}
  aiv/store/task.Found(key task.Key, version Int, value task.Shown)
  opaque aiv/store/task.Key
  aiv/store/task.Listed(items List(task.Found), next Result(String, Nil))
  aiv/store/task.Shown(title String, status Status, effort Int, notes Result(String, Nil))
```

`task.Found` is a record with its key and its version, and `task.Shown` has its fields as this person may read them. A function that gets a `task.Found` can be tried with a value that we write, as the guide on [forms and acts](forms-and-acts.md#a-form-for-each-item-of-a-list) shows.

## Who sees what

`aivk dev shop` starts the service as before. Its answer has one more address, `site`, for the pages. The owner stores a task, and then we ask for its page as the owner, as a member and as nobody:

```live
curl -q --config $owner -X PUT $url --data '{"id": "create", "version": 0, "value": {"title": "Build shelves", "status": "Open", "effort": 9, "notes": "Buy screws"}}'
curl -q --config $owner $site/desk/ | grep -o '<main>.*</main>'
curl -q --config $owner $site/desk/demo/ | grep -o '<main>.*</main>'
curl -q --config $member $site/desk/demo/ | grep -o '<main>.*</main>'
curl -o /dev/null -w '%{http_code}' $site/desk/demo/
curl -o /dev/null -w '%{http_code}' $site/desk/other/
curl -q --config $owner -o /dev/null -w '%{http_code}' $site/desk/other/
```

```output
{"commit":true,"id":"create","key":"demo","version":1}
<main><h1>Tasks</h1><ul><li><a href="/desk/demo/">Build shelves</a></li></ul></main>
<main><h1>Build shelves</h1><p>Buy screws</p></main>
<main><h1>Build shelves</h1><p>The notes are for the owner.</p></main>
401
401
404
```

Nobody writes this check. The Kit knows that `Tasks` and `One` read a record, so they are for people of the service. Somebody who has not signed in gets the status 401 with the page that the contract names in `sign_in`, whether or not the task exists. `Home` reads no record, so it is for everybody. So is every text that stands in the source of such a page: write nothing confidential there. `aivk inspect shop` says of each page who opens it and which fields it can show. With `--json` these are `open_to` and `can_show`.

The person is known by the same token as in the JSON routes. A browser does not send a token by itself, so it [signs in](#signing-in-with-a-browser).

## What nobody keeps

A page with the records of a person belongs to that person. No shared cache may keep it, and the browser of that person asks each time whether it has changed:

```live
curl -q --config $owner -o /dev/null -w '%header{cache-control}' $site/desk/demo/
curl -o /dev/null -w '%header{cache-control}' $site/
```

```output
private, no-cache
public, max-age=0, s-maxage=60
```

If the operator takes the token of somebody away, or the role in a record, their next request sees that. A visitor who reads [a public field](#what-everybody-may-read) gets a page that a shared cache may keep, and it has to ask each time.

## Signing in with a browser

A browser sends the token once, as the field `token` of a form, to the address `/aiv/session`. The service answers with a cookie and goes to the page in the field `Back`. An example with curl, which keeps its cookies in the file `jar`:

```live
token=$(sed -n 's/.*Bearer \([0-9a-f]*\).*/\1/p' $owner)
curl -c jar -w '%{http_code} %header{location}' --data "token=$token&Back=/desk/demo/" $site/aiv/session
curl -b jar $site/desk/demo/ | grep -o '<main>.*</main>'
curl -b jar -w '%{http_code} %header{location}' --data 'Back=/' $site/aiv/session/end
curl -b jar -o /dev/null -w '%{http_code}' $site/desk/demo/
```

```output
303 /desk/demo/
<main><h1>Build shelves</h1><p>Buy screws</p></main>
303 /
401
```

A page offers the two forms with [`html.sign_in` and `html.sign_out`](forms-and-acts.md#signing-in). Both can stand in the source of every page. A visitor gets only the form to sign in, and a person only the button to sign out, so a view asks nothing for them.

The cookie holds a random number and nothing about the person. No script can read it, and a form on another website does not send it. The JSON routes never accept it. They need the token, as before.

`session_minutes` in the form of the pages says how long a session lasts. It starts with 720, so a person signs in again 12 hours after they did, however often they come back. The cookie ends at the same time.

A bank can say 15 there, with `aivk form pages/sitemap session_minutes=15`, and a tool for a workshop 43200, which is 30 days. The highest number is 576000, which is 400 days, because the [rules for cookies](https://datatracker.ietf.org/doc/html/draft-ietf-httpbis-rfc6265bis#section-5.5) ask browsers to keep none longer.

The program that answers compares its own form with the time at which the person signed in. So a shorter time also ends the sessions that are older than it, each with its next request, and a longer one counts for new sessions. Nobody can prolong a session in the table, because the key of the service encrypts that time.

A session also ends when the person signs out, when the operator takes the token away, and when the service gets [new keys after a leak](storage-keys-and-audit.md#after-a-leak-of-the-key). After that a step back in the browser asks the service again and shows the page in `sign_in`.

The sessions are rows of the database. If a service gets its first pages after it was deployed, run `aivk deploy` once more. It adds the table, and `aivk audit` says so if somebody forgot it. Each sign-in deletes up to 100 sessions that have ended. Until then their rows stay.

## A page for visitors and for people

`Home` asks `person.signed_in()` from the module [aiv/person](aiv-person.md), which needs the grant `Person`. Whoever has signed in gets the link to their tasks, and a visitor a sentence in its place:

```live
curl -q --config $owner $site/ | grep -o '<main>.*</main>'
curl $site/ | grep -o '<main>.*</main>'
curl -q --config $owner -o /dev/null -w '%header{cache-control}' $site/
```

```output
<main><h1>Desk</h1><p><a href="/desk/">Your tasks</a></p></main>
<main><h1>Desk</h1><p>Sign in to see your tasks.</p></main>
private, no-cache
```

What a visitor gets holds nothing about a person, so a shared cache may keep it, as we saw above. What a person gets is theirs alone.

A view with this question can also read a record for some and not for others. If it reads one that is not for everybody and nobody has signed in, the host stops the view and shows the page in `sign_in`.

## What everybody may read

The fields of a record are for people of the service until a form says something else. We make the title public:

```run
aivk form access/task --project shop title=public
aivk check shop
```

```output
access/task · 12 of 12 filled.
Only the owner reads notes.
H013 · title in the form access/task is public now, also for somebody who has not signed in. At the last check it was for the role member. One can show it to them. Is this intended? If it is, do nothing. If not: aivk form access/task title=member
OK · 4 modules · 12 functions · types, architecture, and effects
Judged · 2 pages · … as each person gets them
aivk walk also says who learns a field that they may not read.
```

The Kit asks once when an edit shows something to more people. It also asks when a page that needed a person opens for everybody.

Now everybody who has the address of a task sees its title, and the list still needs a person:

```live
curl -q --config $owner -X PUT $url --data '{"id": "create", "version": 0, "value": {"title": "Build shelves", "status": "Open", "effort": 9, "notes": "Buy screws"}}'
curl $site/desk/demo/ | grep -o '<main>.*</main>'
curl -o /dev/null -w '%{http_code}' $site/desk/
curl $url
```

```output
{"commit":true,"id":"create","key":"demo","version":1}
<main><h1>Build shelves</h1><p>The notes are for the owner.</p></main>
401
{"key":"demo","value":{"title":"Build shelves"},"version":1}
```

The last answer is the one of the address in JSON. It gives the same fields as the page: the public ones to everybody, with or without a token, and the others to a person with a role on the record. A token that nobody has gets the page of a visitor, and in JSON a refusal.

As soon as one field is public, a view gets every other one as a `Result`, also those for members, because a visitor does not have them. In a service with [publications](access-and-roles.md#approving-a-publication), a page shows the public fields of a record only after somebody has published it.

## What a page costs

Each `get` and each `list` is a question to the service. One list brings all its records in one question. On one computer, a page with one record took 0.4 ms, and one with a list of 20 records and another question for each of them 7 ms.

A view may ask the service 32 questions. A check of who signed in or who may publish a draft counts too, unless the host already has the answer. One list of 20 drafts and a separate check for each publish button can take 21 questions. After the limit the person sees the page in `failed`, and the operator a line with the name of the page and this limit.

Two questions of one page can see two moments. If somebody changes a task between them, the page can show the old list beside the new task.

Pages and JSON routes live side by side. The first word `tasks` belongs to the service here. If the first part of a page address is a field and its value is `tasks`, the link starts with `/~tasks/`. Reading the link gives the page the original value. In a service with [documents](lists-and-documents.md), a page reads the main record without its documents.

A page can also [change records](forms-and-acts.md), with a form or a button.

@checks tools/cli/tests/access_roles.rs, tools/cli/tests/access_postgres/pages.rs, tools/cli/tests/people_postgres.rs
