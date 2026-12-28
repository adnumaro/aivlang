# Walking through a site

In this guide the Kit goes from page to page as each person of a service would, and judges every page on the way. We see which records it uses, what it finds and what it says when it could not show everything.

## A person, a page and a record

[`aivk judge`](judging-a-page.md) computes the pages that need no request. Most pages of a service need one, because they show a record. We take the service with tasks and give it a page with the tasks of a person and one for each task. An open task has a button:

```run
aivk new shop --web > new.txt
aivk form web/tasks --project shop list=true
```

```output
web/tasks · 6 of 6 filled.
```

```text shop/src/sitemap.aivl
Page = Home | Tasks(after Result(String, Nil)) | One(key task.Key)
```

```text shop/src/asks.aivl
Act = Finish(key task.Key, status Status)
```

```text shop/src/site.aivl
view page!Read<task> = case page
  Home -> "Desk", desk |> frame Ok
  Tasks(after) -> after |> task.list tasks Ok
  One(key) -> case task.get(key)
    Ok(found) -> found |> one Ok
    Error(Nil) -> Error(Nil)
desk = Nil |> Error Tasks html.a("Your tasks") html.p
tasks page task.Listed = "Tasks", [html.ul(map(page.items, row)), more(page.next)] |> frame
row found task.Found = One(found.key), found.value.title |> html.a html.li
more next = case next
  Ok(after) -> after |> Ok Tasks html.a("More tasks") html.p
  Error(Nil) -> html.p("These are all.")
one found task.Found = frame(found.value.title, finish(found.key, found.value.status))
finish key status = case status
  Open -> html.button(Finish(key, status: Done), "Finish")
  _ -> html.p("This task is done.")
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
enter _ = frame("Sign in", html.sign_in("This key is not known.", signing))
signing token = [html.password(token, "Your key", []), html.submit("Sign in")]
frame title parts =
  start = Home, "The start" |> html.a html.p
  Html(lang: "en", title, head: [], before: [], main: [html.h1(title), ..parts], after: start)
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
pages/sitemap · 12 of 12 filled.
acts/asks · 4 of 4 filled.
Y008 · html.ul is empty, so nobody can tell whether there is nothing or something is missing. When the list has no items, write a sentence in its place, as html.p("No results").
  src/site.aivl:8:36 · site.tasks · /desk/
  | tasks page task.Listed = "Tasks", [html.ul(map(page.items, row)), more(pag
  |                                    ^
1 finding in 84 pages of 4 kinds · nobody 3 · member 27 · editor 27 · owner 27 · 23 records
The walk divides a list into pages itself. Which record and which field a person gets comes from the service.
```

The walk starts at every page whose address has no field, at those that the contract names in `write`, and at the page of each record. From there it follows each link, also to a page in another state. It sends each [search](a-site.md#a-search) as it stands, once for each other choice in it, once with a word that a record has and once with a word that nothing has.

It goes once for somebody who has not signed in, and once for each role of [the form of access](access-and-roles.md). In a service with [several kinds of record](several-kinds.md) it also goes for somebody who has just signed in and has nothing yet, and for somebody who has only records of their own. People send each other links, so every address that one of them comes to is tried for the others too.

It first visits a service to which nobody has added a record. Nobody had thought of that here, and the list is empty. We write a sentence for this case:

```run
sed 's/^tasks page.*/tasks page task.Listed = "Tasks", [rows(page.items), more(page.next)] |> frame/' shop/src/site.aivl > site.txt
mv site.txt shop/src/site.aivl
printf 'rows items = case items\n  [] -> html.p("There are no tasks yet.")\n  _ -> items |> map(row) html.ul\n' >> shop/src/site.aivl
aivk walk shop
```

```output
OK · 84 pages of 4 kinds · nobody 3 · member 27 · editor 27 · owner 27 · 23 records
The walk divides a list into pages itself. Which record and which field a person gets comes from the service.
```

## Where the records come from

Nobody writes them. The Kit starts from a plain task and changes one field after the other. It tries each alternative of a type, a value and none, a list with nothing in it, a very long word and a text with `<` in it. It also tries each number that stands in the rule or in the view, with the one before and the one after it. If the program asks for the time, that is one of these numbers. The [rule of the service](transactions-and-votes.md) then decides. Only what it accepts is a record, as a new one or as a change of another one. So the walk never shows a finished task that nobody could finish.

The Kit goes on until nothing new comes up: no value of a field, no two alternatives of two fields together, and no alternative together with a number. If an alternative is still missing then, it changes up to three fields at once to find it.

If the forms say that a field goes [when somebody is erased](access-and-roles.md#whom-a-record-is-about), there is also a record without it, whatever the rule says about that. So a page that shows it badly is a finding.

The service asks the rule about every later change of such a record. If the rule took a change of it before and takes none after that, nobody can change it any more. The walk says so in a line that begins with `After an erasure`, and with `--json` in `after_erasure`. That is no finding, because no page shows it.

With several kinds, a record comes after the one in which it lies. Most of them lie in the record that an operator starts or in one that everybody may see, and one lies in a record of somebody else. In a list nobody has more records of their own than the service lets them create. If the walk found more different ones than all these people together may have, it says so in the line `Not shown`.

The view asks for these records as it asks in the service. Which record a person gets, which of its fields and which forms comes from the same functions that serve them. There is one exception, and the last line says it: the walk itself divides a list into pages. No database runs and no address is opened. A clock stands still, so the same program gives the same answer.

## A condition that only the view has

A service does [what a form asks](forms-and-acts.md) by its rights and its rule. A view can offer less than that, and then a condition of the service stands in a page. We offer the button only for a task of up to five hours:

```run
sed 's/^one found.*/one found task.Found = frame(found.value.title, short(found.key, found.value.status, found.value.effort))/' shop/src/site.aivl > site.txt
mv site.txt shop/src/site.aivl
printf 'short key status effort =\n  effort > 5 -> html.p("This task takes too long.")\n  _ -> finish(key, status)\n' >> shop/src/site.aivl
aivk walk shop
```

```output
Y018 · No page offers the owner Finish with status Done for a record that /desk/r008/ shows, with status Open and effort 6. The service does it for the owner who asks. The same holds for 1 more. The condition stands only in the view. Put it in the rule or the rights.
1 finding in 84 pages of 4 kinds · nobody 3 · member 27 · editor 27 · owner 27 · 23 records
The walk divides a list into pages itself. Which record and which field a person gets comes from the service.
```

No page offers this button, so nobody can press it. But the service also has a [route in JSON](first-web-service.md), and there the owner finishes the task of 6 hours. For every record that a page shows to a person, the walk puts other values into the fields of each act. If no page offered that change to this person, it asks the service in memory whether it would store it. Nothing is sent and nothing is stored.

An offer is what a form would change, and not the name of its act. So a button that drops a task offers nothing to somebody who wants to finish it. If two acts can make the same change, one of them is enough. Only a number or a text counts as offered whatever its value is, because it can come from the record, as in one hour more. For a new record the walk asks only whether some page offers the act.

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

The same holds for a control with choices. If a `select` shows three of the four alternatives of a type, somebody can send the fourth one. The walk asks the service about it, with the values of real records in the other fields, and it is a finding if the service takes it. A `select` for a number or a text has no list of all values, so the walk does not ask about one.

## What it could not show

A walk that knows that it left something out never ends with `OK`. The line `Not shown` says what that was.

**A limit.** Each person gets at most 1,000 pages, and as many again in the service to which nobody has added one. The kinds of pages take turns, so a calendar without an end does not use up the pages of the others:

```run
aivk walk shop --limit 12
```

```output
No finding in 45 pages of 4 kinds · nobody 3 · member 14 · editor 14 · owner 14 · 23 records
Not shown · 14 more addresses of One past the limit of 12
The walk divides a list into pages itself. Which record and which field a person gets comes from the service.
```

**A record that the walk did not find.** We add an alternative to the type of the task and forget the rule. No task can ever have it, so nobody has seen its page:

```run
sed 's/^Status = Open | Done$/Status = Open | Done | Archived/' shop/src/domain.aivl > domain.txt
mv domain.txt shop/src/domain.aivl
aivk walk shop
```

```output
No finding in 84 pages of 4 kinds · nobody 3 · member 27 · editor 27 · owner 27 · 23 records
Not shown · found no record with status Archived
The walk divides a list into pages itself. Which record and which field a person gets comes from the service.
```

The rule can also be right, and ask for more than three changes at once. The walk cannot tell the two apart.

**A page.** The address of a page can have a field that is no key of a record. If no page leads there, the walk cannot guess it. Name one such page in [`write`](a-site.md), and the walk starts there too. A page for which the view gives everybody an `Error` stands here as well, and a link to it is a finding.

**An act.** The walk names an act if it has never seen the service store what the act changes, because then it does not know who else could ask for it. It also has no [record inside another one](forms-and-acts.md), so it cannot ask about an act on one. If something else was left out, an act that no page offered to anybody stands here too. Otherwise that is a finding.

With `--json`, the field `complete` says whether everything was shown. The command fails if there is a finding, as `aivk judge` does.

## What it finds

The walk has every rule of [`aivk judge`](judging-a-page.md#what-it-refuses), and eight that need more than one page or a person:

| Code | What is wrong |
|---|---|
| [`Y003`](diagnostics.md#y003) | A link to a part of another page that does not have it |
| [`Y013`](diagnostics.md#y013) | One title for two kinds of pages, or for every page of a kind |
| [`Y014`](diagnostics.md#y014) | A link to a page that this person does not get |
| [`Y015`](diagnostics.md#y015) | A view that stops for a record that the service accepts, takes more than a second or asks the service more than 32 times |
| [`Y016`](diagnostics.md#y016) | An act that does something in the service and that no page offers to anybody |
| [`Y017`](diagnostics.md#y017) | A page without a link to another page of the site, a form or a button for this person. The button to sign out is none |
| [`Y018`](diagnostics.md#y018) | An act or a choice that the view leaves out and the service accepts from this person |
| [`Y020`](diagnostics.md#y020) | A record that the rule accepts and that names more records than an operation of the service can get |

## What it does not reach

The walk is a search with made-up records, so `OK` does not prove that a site is right. We take the last change of the type back and give the page of a task a fault that hides from it:

```run
sed 's/ | Archived//' shop/src/domain.aivl > domain.txt
mv domain.txt shop/src/domain.aivl
sed 's/^one found.*/one found task.Found = found.value.title, [stars(found.value.effort * 2), short(found.key, found.value.status, found.value.effort)] |> frame/' shop/src/site.aivl > site.txt
mv site.txt shop/src/site.aivl
printf 'stars halves =\n  halves == 62 -> html.ul([])\n  _ -> html.p("Half an hour is one star.")\n' >> shop/src/site.aivl
aivk walk shop
```

```output
OK · 84 pages of 4 kinds · nobody 3 · member 27 · editor 27 · owner 27 · 23 records
The walk divides a list into pages itself. Which record and which field a person gets comes from the service.
```

A task of 31 hours has an empty list on its page. The number 62 stands in the source and 31 does not, so no record has it. The walk also misses these faults:

- One that needs two numbers or two texts together, or a certain value in each of three fields.
- One that needs a text with a meaning. The titles of the records are words with a number, so an address or a name in a string looks like any other word.
- One that needs two records that belong together.
- A page to which no link leads, as when a list has no link to its second page. The walk opens the page of every record through its address, and does not say that people have no other way to it.
- A `select` that shows some numbers or some texts, where the service takes any other one too.

For a [publication](access-and-roles.md) the walk asks for the role and the rule, and not whether enough people have agreed. For a page with such a fault write [an equation with sample values](judging-a-page.md#which-pages-it-judges).

In the last guide of this group we write a program that answers requests in [JSON](json-and-workers.md).

@checks tools/cli/tests/walk.rs, just judge-check
