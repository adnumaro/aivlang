# Walking through a site

In this guide the Kit goes from page to page as each person of a service would, and judges every page on the way. We see which records it uses, what it finds and what it says when it could not show everything.

## A person, a page and a record

[`aivk judge`](judging-a-page.md) computes the pages that need no request. Most pages of a service need one, because they show a record. We take the service with tasks and give it a page with the tasks of a person and one for each task. An open task has a button:

```run
aivk new shop --web > new.txt
aivk form web/tasks --project shop list=true
```

```output
web/tasks · 2 of 2 filled.
```

```text shop/src/sitemap.aivl
Page = Home | Tasks(after Result(String, Nil)) | One(key task.Key)
```

```text shop/src/asks.aivl
Act = Finish(key task.Key, status Status)
```

```text shop/src/site.aivl
view page!Read<task> = case page
  Home -> Ok(frame("Desk", [html.p([html.a(Tasks(Error(Nil)), [html.text("Your tasks")])])]))
  Tasks(after) -> after |> task.list tasks Ok
  One(key) -> case task.get(key)
    Ok(found) -> found |> one Ok
    Error(Nil) -> Error(Nil)
tasks page task.Listed = frame("Tasks", [html.ul(map(page.items, row)), more(page.next)])
row found task.Found = html.li([html.a(One(found.key), [html.text(found.value.title)])])
more next = case next
  Ok(after) -> html.p([html.a(Tasks(Ok(after)), [html.text("More tasks")])])
  Error(Nil) -> html.p([html.text("These are all.")])
one found task.Found = frame(found.value.title, [finish(found.key, found.value.status)])
finish key status = case status
  Open -> html.button(Finish(key, status: Done), [html.text("Finish")])
  _ -> html.p([html.text("This task is done.")])
done _ _ _ = html.done(Tasks(Error(Nil)), "Finished.")
refused _ _ _ = html.refused("That is not allowed.")
say trouble _ = case trouble
  Empty -> "Fill this in."
  NoNumber -> "Write a whole number."
  NoDay -> "Write a day."
  NoChoice -> "Choose one."
  Stale -> "Somebody has changed this task. Here it is as it is now."
  SentBefore -> "You have sent this form before."
  Unknown -> "We do not know whether that was saved. Look before you send it again."
enter _ = frame("Sign in", [html.sign_in("This key is not known.", signing)])
signing token = [html.password(token, "Your key", []), html.submit([html.text("Sign in")])]
frame title parts = Html(lang: "en", title, head: [], before: [], main: [html.h1([html.text(title)]), ..parts], after: [html.p([html.a(Home, [html.text("The start")])])])
```

```run
aivk form modules/sitemap --project shop exports=none imports=aiv/store/task
aivk form modules/asks --project shop exports=none imports=aiv/store/task,domain
aivk form modules/site --project shop exports=view,done,refused,say,enter imports=aiv/html,aiv/store/task,asks,domain,sitemap 'grants=Read<task>'
aivk form pages/sitemap --project shop view=site.view sign_in=site.enter Home.path=/ Tasks.path=/desk/ 'Tasks.state=after none' 'One.path=/desk/{key}/'
aivk form acts/asks --project shop done=site.done refused=site.refused say=site.say Finish.does=task.change
aivk walk shop
```

```output
modules/sitemap · 5 of 5 filled.
modules/asks · 5 of 5 filled.
modules/site · 5 of 5 filled.
pages/sitemap · 11 of 11 filled.
acts/asks · 4 of 4 filled.
Y008 · html.ul is empty, so nobody can tell whether there is nothing or something is missing. When the list has no items, write a sentence in its place, as html.p([html.text("No results")]).
  src/site.aivl:7:42 · site.tasks · /desk/
  | tasks page task.Listed = frame("Tasks", [html.ul(map(page.items, row)), mo
  |                                          ^
1 finding in 84 pages of 4 kinds · nobody 3 · member 27 · editor 27 · owner 27 · 23 records
The walk divides a list into pages itself. Which record and which field a person gets comes from the service.
```

The walk starts at every page whose address has no field, and at those that the contract names in `write`. From there it follows each link and each [search](a-site.md#a-search), also to a page in another state. If no page leads to the one of a record, it tries the key of each record. It goes once for somebody who has not signed in, and once for each role of [the form of access](access-and-roles.md).

It first visits a service without any record. Nobody had thought of that here, and the list is empty. We write a sentence for this case:

```run
sed 's/^tasks page.*/tasks page task.Listed = frame("Tasks", [rows(page.items), more(page.next)])/' shop/src/site.aivl > site.txt
mv site.txt shop/src/site.aivl
printf 'rows items = case items\n  [] -> html.p([html.text("There are no tasks yet.")])\n  _ -> html.ul(map(items, row))\n' >> shop/src/site.aivl
aivk walk shop
```

```output
OK · 84 pages of 4 kinds · nobody 3 · member 27 · editor 27 · owner 27 · 23 records
The walk divides a list into pages itself. Which record and which field a person gets comes from the service.
```

## Where the records come from

Nobody writes them. The Kit starts from a plain task and changes one field after the other: each alternative of a type, a value and none, a list with nothing in it, the numbers next to those in the rule, a very long word and a text with `<` in it. The [rule of the service](transactions-and-votes.md) then decides. Only what it accepts is a record, as a new one or as a change of another one. So the walk never shows a finished task that nobody could finish.

The view asks for these records as it asks in the service. Which record a person gets, which of its fields and which forms comes from the same functions that serve them. There is one exception, and the last line says it: the walk itself divides a list into pages. No database runs and no address is opened. A clock stands still, so the same program gives the same answer.

## A condition that only the view has

A service does [what a form asks](forms-and-acts.md) by its rights and its rule. A view can offer less than that, and then a condition of the service stands in a page. We offer the button only for a task of up to five hours:

```run
sed 's/^one found.*/one found task.Found = frame(found.value.title, [short(found.key, found.value.status, found.value.effort)])/' shop/src/site.aivl > site.txt
mv site.txt shop/src/site.aivl
printf 'short key status effort =\n  effort > 5 -> html.p([html.text("This task takes too long.")])\n  _ -> finish(key, status)\n' >> shop/src/site.aivl
aivk walk shop
```

```output
Y018 · No page offers the owner Finish for a record that /desk/r008/ shows, with status Open and effort 1000000. The service does it for the owner who asks and stores status Done. The same holds for 1 more. The condition stands only in the view. Put it in the rule or the rights.
1 finding in 84 pages of 4 kinds · nobody 3 · member 27 · editor 27 · owner 27 · 23 records
The walk divides a list into pages itself. Which record and which field a person gets comes from the service.
```

No page offers this button, so nobody can press it. But the service also has a [route in JSON](first-web-service.md), and there the owner finishes the task of 1,000,000 hours. For every record that a page shows to a person, the walk takes the acts that no page offered them with it. It puts other values into the fields of the act and asks the service in memory whether it would store them. Nothing is sent and nothing is stored.

If the five hours are a condition, they belong in the rule. The button can stay hidden in the view, so that nobody presses it in vain:

```run
sed 's/old.status == Open \&\&/old.effort <= 5 \&\& old.status == Open \&\&/' shop/src/task.aivl > task.txt
mv task.txt shop/src/task.aivl
aivk walk shop
```

```output
OK · 84 pages of 4 kinds · nobody 3 · member 27 · editor 27 · owner 27 · 23 records
The walk divides a list into pages itself. Which record and which field a person gets comes from the service.
```

The same holds for a control with choices. If a `select` shows three of the four alternatives of a type, somebody can send the fourth one. The walk asks the service about it, and it is a finding if the service takes it.

## What it could not show

A walk that left something out never ends with `OK`. The line `Not shown` has one of four reasons.

**A limit.** Each person gets at most 1,000 pages. The kinds of pages take turns, so a calendar without an end does not use up the pages of the others:

```run
aivk walk shop --limit 12
```

```output
No finding in 39 pages of 4 kinds · nobody 3 · member 12 · editor 12 · owner 12 · 23 records
Not shown · 45 more addresses of One past the limit of 12
The walk divides a list into pages itself. Which record and which field a person gets comes from the service.
```

**A record that the rule does not accept.** We add an alternative to the type of the task and forget the rule. No task can ever have it, so nobody has seen its page:

```run
sed 's/^Status = Open | Done$/Status = Open | Done | Archived/' shop/src/domain.aivl > domain.txt
mv domain.txt shop/src/domain.aivl
aivk walk shop
```

```output
No finding in 84 pages of 4 kinds · nobody 3 · member 27 · editor 27 · owner 27 · 23 records
Not shown · no record with status Archived
The walk divides a list into pages itself. Which record and which field a person gets comes from the service.
```

A value that only fits together with several others can be missing in the same way.

**A page to which no page leads.** Its address has a field that is no key of a record, so the walk cannot guess it. Name one such page in [`write`](a-site.md), and the walk starts there too. If only some people come to a page with an act, the line names the others.

**An act.** The walk has no [record inside another one](forms-and-acts.md). So it cannot ask what the service says to an act on such a record where no page offers it, and names the act. If something else was left out, an act that no page offered to anybody stands here too. Otherwise that is a finding.

With `--json`, the field `complete` says whether everything was shown. The command fails if there is a finding, as `aivk judge` does.

## What it finds

The walk has every rule of [`aivk judge`](judging-a-page.md#what-it-refuses), and seven that need more than one page or a person:

| Code | What is wrong |
|---|---|
| [`Y003`](diagnostics.md#y003) | A link to a part of another page that does not have it |
| [`Y013`](diagnostics.md#y013) | One title for two kinds of pages, or for every page of a kind |
| [`Y014`](diagnostics.md#y014) | A link to a page that this person does not get |
| [`Y015`](diagnostics.md#y015) | A view that stops for a record that the service accepts, takes more than a second or asks the service more than 32 times |
| [`Y016`](diagnostics.md#y016) | An act that no page offers to anybody |
| [`Y017`](diagnostics.md#y017) | A page without a link to another one, a form or a button for this person |
| [`Y018`](diagnostics.md#y018) | An act or a choice that the view leaves out and the service accepts from this person |

It cannot know whether a text means what it should. The titles of its records are words with a number, so an address or a name in a string looks like any other word. It does not put two records in relation to each other. For a [publication](access-and-roles.md) it asks for the role and the rule, and not whether enough people have agreed. For such a page write [an equation with sample values](judging-a-page.md#which-pages-it-judges).

In the last guide of this group we write a program that answers requests in [JSON](json-and-workers.md).

@checks tools/cli/tests/walk.rs, just judge-check
