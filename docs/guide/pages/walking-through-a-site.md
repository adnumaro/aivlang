# Walking through a site

In this guide the Kit goes from page to page as each person of a service would, and judges every page on the way. We see which records it uses, what it finds, who learns a field that they may not read, and what it says when it could not show everything.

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
view!Read<task> page = case page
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
signing token = [ui.password(token, "Your key", []), html.submit("Sign in")]
frame title parts =
  start = Home, "The start" |> html.a html.p
  Html(lang: "en", title, head: [], before: [], main: [html.h1(title), ..parts], after: start)
```

```run exit=1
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
pages/sitemap · 13 of 13 filled.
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

If the forms say that a field goes [when somebody is erased](access-and-roles.md#whom-a-record-is-about), there is also a record without it, whatever the rule says about that. So a page that shows it badly is a finding. For [who learns a field](#who-learns-a-field-that-they-may-not-read) that is no value, so nobody learns one from it.

The service asks the rule about every later change of such a record. If the rule took a change of it before and takes none after that, nobody can change it any more. The walk says so in a line that begins with `After an erasure`, and with `--json` in `after_erasure`. That is no finding, because no page shows it. If the rule does not come to its end, the walk does not know it, and says so under `Not shown`.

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

## Who learns a field that they may not read

The form of access says [who reads a field](access-and-roles.md). A program can still tell others what stands in it. In a copy of our service, a task can be finished only if its notes say `paid`:

```run exit=0
cp -R shop other
sed 's/old.status == Open \&\&/old.notes == "paid" \&\& old.status == Open \&\&/' other/src/task.aivl > task.txt
mv task.txt other/src/task.aivl
aivk walk other
```

```output
Y041 · Members and editors of a task learn notes, which only its owner may read: it decides whether the rule of task refuses.
  With notes "paid": stored. With "Desk": refused
  Is this intended? If it is, do nothing. If not, decide by something that they may read. Whoever signs the contracts hears of it too.
  19 of 445 pairs of runs showed it · one yes or no · with the button "Finish"
  src/task.aivl:1:1 · task.main · /desk/r001/ and 1 more
  | main key next Task prior =
  | ^
...
```

No page shows the notes to a member. But a member sees whether the task is done, and now that says something about the notes.

The walk knows nothing about the purpose of the program. When it has been everywhere, it does each act again in several stores. They are equal but for one field of one record. The same person opens the same page and presses the same button, or sends the same in JSON. In a list that is the button of the same record, in whatever row it stands. A button with [`html.disabled(True)`](icons-and-states.md#chosen-on-and-out-of-use) counts as none, because nobody can press it. A choice of `ui.select`, `ui.radios` or `ui.checkboxes` counts as a button with its value if that value comes from a record, because a person sees its words and not the value. Then the walk looks at what each role gets in each store. Whoever may not read the field and gets something else has learned something about it. The answers come from the functions that serve people, as before.

For example, a box in [`ui.checkboxes`](aiv-ui.md#checkboxes) can say “Keep it” and submit the notes of a task as a tag. Only the owner can read the notes, but members and editors can read the tags. The walk reports `Y041` and names the choice “Keep it”. If the same box submits the title instead, those people can already read it and the walk gives no notice for that choice.

Each choice belongs to the nearest group around it. If those boxes stand between two radio buttons for the title, ticking one still sets only a tag. The walk tries one box at a time. It can miss what happens only when several are ticked together.

The message names everybody who learns it and what tells them, with two values and what came of each. The last line says how often it happened and how much they learn: the value itself, or `one yes or no`. The place is the button, the operation or the rule that does it.

The walk accepts the program all the same, because a program can mean what it tells. In the shop of the repository the staff reads what was in a cart as soon as it is an order:

```run exit=0
cp -R $AIV/examples/shop order
rm -f order/build/.told
aivk walk order
```

```output
Y041 · Editors and the owner of the shop learn lines of a cart, which only its owner may read: order.place writes it into lines and total of an order.
  With lines [(count: 1, product: "r001")]: total 1. With [(count: 1, product: "r002")]: total 2
  Is this intended? If it is, do nothing. If not, leave lines out of what order.place writes. Whoever signs the contracts hears of it too.
...
```

That is what ordering means. The Kit cannot tell it from a leak, and it does not decide for the program. It says it once and keeps that in `build/.told`. Later walks only count what they told before, and with `--json` the field `notices` has all of it. A sentence comes again if somebody else learns the field, or learns it in another way.

If another site learns a field without a click, the code is [`Y040`](diagnostics.md#y040). A browser asks by itself for the pictures of a page. So a map of an address gives that address to the site of the map, if [the contract lists that site](serving-a-site.md#images-of-another-site). Everything else that somebody learns has the code [`Y041`](diagnostics.md#y041), also a link that carries the field and works only when somebody follows it.

[`Y042`](diagnostics.md#y042) says that the service itself gave a field away. No program can cause that, so it is a finding and the walk fails.

An act of which no store showed anything stands in the line `Not shown`. The walk knows nothing about it.

A service without pages has rules and operations too, so the walk compares them there as well:

```run
cp -R $AIV/examples/tasks bare
aivk walk bare
```

```output
OK · 0 pages · 13 records
```

This is a help and no protection. The service does what the program says, whatever the walk tells about it. And [no line proves nothing](#what-it-does-not-reach).

### What an erasure leaves

The forms say [whom each field is about](access-and-roles.md#whom-a-record-is-about), and what is about somebody goes [when they are erased](erasing-a-person.md). An act can write the same into another field, which is about nobody or about somebody else. Then the copy stays. The walk of the shop says that too:

```run
rm order/build/.told
aivk walk order
```

```output
...
Y043 · An erasure leaves lines of a cart, which is about its owner: order.place writes it into lines and total of an order.
  With lines [(count: 1, product: "r001")]: total 1. With [(count: 1, product: "r002")]: total 2
  Is this intended? If it is, do nothing. If not, leave lines out of what order.place writes into lines and total. Whoever signs the contracts hears of it too.
...
```

An order is about nobody, so it stays in the books of the shop. If that is not meant, leave the field out of what the act writes, or say in the form of access that the copy is about the same person. With `about.whom=owner` an order goes with whoever ordered, and the walk says nothing, because only its owner sees a cart. If a cart is shared, somebody else can order from it, and the sentence is there again.

The walk looks at the same runs for this. It also types two words into each input of an operation, one after the other. If the operation stores them in a field about a person and in another one too, the sentence says `what somebody types as`. Here it does not matter who may read the field, so a copy of what everybody may read counts as well. A copy that only says yes or no, as whether there is a phone, gets no line.

### It stands in the contracts

In Aiv a form says who reads a field, and a person confirms each change of it. A program that hands a field on does the same by another way. So the walk also writes a form, with a line for each way:

```run
aivk form learns/task --project other
```

```output
notes.task.main=editors (one yes or no), members (one yes or no)
learns/task says who learns a field of task that they may not read, and which field keeps a copy after an erasure. aivk walk writes it. If it has no line, that proves nothing.
```

The line has the field, what hands it on and who learns it. That is `page.One` for a page, `act.Change` for an act that a form or a button asks for, and the name of the function for an operation or a rule, as `order.place` and `task.main`. Who learns it has a role, is everybody, or is another site by its address. If one place in the source leads to more than one site, the line says `several sites`, and it stays the same if one more comes. A copy that [an erasure leaves](#what-an-erasure-leaves) stands there as `order.total after an erasure`. Nobody fills this form. If the program tells nobody anything, there is none.

Another text on a button, another place in the source or another example changes no line. If somebody else learns the field, if they learn the value and no longer one yes or no, or if something else hands it on, a line changes. The program still passes `aivk check`, `aivk build` and `aivk walk`. But whoever [signs the forms](access-and-roles.md#signing-the-rules) signs this one too, and a service [waits for `aivk grants`](deployment.md#changing-the-program) after a change of it.

An author can forget the walk. So the Kit looks at the program again before the review of `aivk contract seal --key`, before `aivk bundle` and before `aivk deploy`. If a line changes there, the command says so. It takes a minute at most for this. On a computer with ten cores, that was enough for a service with eighty kinds of record, each with 28 fields. The walk makes 33,000 records and 105,000 pages for it. If the program needs more, the form stays as it is, and the command says that nobody has looked at all of it. A walk with [`--limit`](#what-it-could-not-show) does not write the form.

`aivk bundle` and `aivk deploy` also print what is wrong on the pages that they see, the first finding of each kind and how many there are. They go on, so that a wrong label holds back no repair. Only [`Y042`](diagnostics.md#y042) stops them. The report of `aivk deploy` and the one of `aivk bundle --json` have all of them in `findings`, for a rule of your own. The review says how many there are and their codes and nothing else, because the text of a page comes from the author and not from the Kit.

A later version of the Kit can see more than this one. Then a line can come up although the program is the same, and a service needs `aivk grants` after the next `aivk bundle`.

## What it could not show

A walk that knows that it left something out never ends with `OK`. The line `Not shown` says what that was.

**A limit.** Each person gets at most 1,000 pages of each kind, and as many again in the service to which nobody has added a record. So a calendar without an end stops there and takes nothing from the other pages. Another limit holds for each kind too:

```run
aivk walk shop --limit 12
```

```output
No finding in 54 pages of 4 kinds · nobody 3 · member 17 · editor 17 · owner 17 · 23 records
Not shown · 11 more addresses of One past the limit of 12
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

**A loop that does not end.** A rule and an operation get a second, as in the service. If one has not come to its end three times in a row, the walk does not ask for it again and names it with `Y015`. This line then says that nobody knows who learns a field there.

With `--json`, the field `complete` says whether everything was shown, and `changed` has the lines of `contracts/learns/` that came or went. The command fails if there is a finding, as `aivk judge` does.

## What it finds

The walk has every rule of [`aivk judge`](judging-a-page.md#what-it-refuses), and twelve codes for what needs more than one page, a person or two stores. It fails for each of them but `Y040`, `Y041` and `Y043`:

| Code | What is wrong |
|---|---|
| [`Y003`](diagnostics.md#y003) | A link to a part of another page that does not have it |
| [`Y013`](diagnostics.md#y013) | One title for two kinds of pages, or for every page of a kind |
| [`Y014`](diagnostics.md#y014) | A link to a page that this person does not get |
| [`Y015`](diagnostics.md#y015) | A view that stops for a record that the service accepts, takes more than a second or asks the service more than 32 times. A rule or an operation that does not come to its end in a second |
| [`Y016`](diagnostics.md#y016) | An act that does something in the service and that no page offers to anybody |
| [`Y017`](diagnostics.md#y017) | A page without a link to another page of the site, a form or a button for this person. The button to sign out is none |
| [`Y018`](diagnostics.md#y018) | An act or a choice that the view leaves out and the service accepts from this person |
| [`Y020`](diagnostics.md#y020) | A record that the rule accepts and that names more records than an operation of the service can get |
| [`Y040`](diagnostics.md#y040) | Another site learns a field as soon as somebody opens the page |
| [`Y041`](diagnostics.md#y041) | Somebody learns a field that they may not read |
| [`Y042`](diagnostics.md#y042) | The service itself gave somebody such a field, or let them replace it |
| [`Y043`](diagnostics.md#y043) | An act copies a field about somebody into one that an erasure leaves |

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

**No line about a field proves nothing.** The comparison finds what its values show. It misses these ways to tell somebody a field:

- A decision by a text that no record has. The walk uses the texts and numbers of the source, and does not make up a text that fits a pattern, such as `text.matches(notes, "^PO-[0-9]{6}$")`.
- A choice after the first twelve of one field whose values come from a record.
- A decision that needs two hidden fields at once.
- A way over two acts gets the name of the act that crosses the line, with the field from there. If a button copies the notes into a memo of the owner and another one the memo into the title, the walk names the memo.
- A yes or no that others see for more than half of the values. That keeps an honest rule quiet, such as one that wants some notes before a task is finished.
- How long an answer takes, how long it is, and whether a record exists.
- The buttons of the other rows, if a record comes into a list or leaves it because of the field. The rows then move, and a person picks one by what it says, so the walk looks only at the button of the record itself.
- What somebody writes into an [outside service](delivery-and-recovery.md), a publication, a document or a list inside a record. Of a long list of records only the first two and the last one change.
- Anything in a service with [several databases](deployment.md#several-databases). The walk does not look into one, and `aivk deploy` says so.
- What PostgreSQL does. The walk divides lists into pages itself.

For a [publication](access-and-roles.md) the walk asks for the role and the rule, and not whether enough people have agreed. For a page with such a fault write [an equation with sample values](judging-a-page.md#which-pages-it-judges).

In the next guide we compare a page with [the design](comparing-with-a-design.md) that somebody has drawn for it.

@checks tools/cli/tests/walk.rs, just judge-check
