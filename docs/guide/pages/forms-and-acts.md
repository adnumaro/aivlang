# Forms and acts

In this guide people change the records of a service from a page. We list what they can ask in one type, build a form and a button from it, and say what they read afterwards.

## One type lists what people can ask

We take the service with tasks from [Your first web service](first-web-service.md) and let each person have five of them:

```run
aivk new shop --web > new.txt
aivk form web/tasks list=true owned=5 --project shop
```

```output
web/tasks · 6 of 6 filled.
access/task · about.whom=owner, because nobody but the owner reads such a record.
```

A person can rename a task, finish it or add one. We call each of these an *act*. The acts are the alternatives of a type `Act`, in a module of its own. The pages stand in a type `Page`, as in the guide on [a site](a-site.md):

```text shop/src/asks.aivl
Act = Rename(key task.Key, title String) | Finish(key task.Key, status Status) | Add(title String, effort Int, status Status, notes Result(String, Nil))
```

```text shop/src/sitemap.aivl
Page = Home | One(key task.Key)
```

`task.Key` is the type of the key of a task. It comes from the module `aiv/store/task`, which belongs to the record `Task` of this service.

## A form and a button

This is the module with the pages. The first page has a form for a new task. The page of one task reads it, and has a form and a button:

```text shop/src/site.aivl
view page!Read<task> = case page
  Home -> "Tasks", add |> frame Ok
  One(key) -> case task.get(key)
    Ok(found) -> found |> one Ok
    Error(Nil) -> Error(Nil)
add = html.form(Add(title: _, effort: 1, status: Open, notes: _), adding)
one found task.Found =
  rename = html.form(Rename(key: found.key, title: found.value.title), renaming)
  finish = html.button(Finish(key: found.key, status: Done), "Finish this task")
  found.value.title, [rename, finish] |> frame
adding title effort _ notes = [ui.input(title, "Title", html.hint("At most 80 letters")), ui.number(effort, "Hours", []), ui.textarea(notes, "Notes", []), html.submit("Add")]
renaming _ title = [ui.input(title, "Title", []), html.submit("Rename")]
done act key page = case act
  Rename(..) -> html.done(One(task.key(key)), "Renamed.")
  Finish(..) -> html.done(page, "Finished.")
  Add(..) -> html.done(One(task.key(key)), "Added.")
refused _ why _ = case why
  Ok("invalid_task") -> html.wrong("effort", "At least one hour.")
  _ -> html.refused("That is not allowed.")
say trouble _ = case trouble
  Empty -> "Fill this in."
  NoNumber -> "Write a whole number."
  NoDay -> "Write a day."
  NoChoice -> "Choose one."
  Stale -> "Somebody changed this task. Here it is as it is now, with your text."
  SentBefore -> "You have sent this form before, with something else in it. Look before you send it again."
  Unknown -> "We do not know whether that was saved. Look before you send it again."
enter _ = frame("Sign in", [])
signing token = [ui.password(token, "Your key", []), html.submit("Sign in")]
frame title parts =
  body = [html.h1(title), html.sign_in("This key is not known.", signing), ..parts]
  leave = "Sign out" |> html.sign_out html.footer
  Html(lang: "en", title, head: [], before: [], main: body, after: leave)
```

`One` [reads the task](pages-of-a-service.md#a-view-reads-a-record) and takes its key and its title from there. A form for a record needs a view that has read it. We see [below](#a-form-that-is-out-of-date) why.

`html.form` takes an act and the name of a function that we write. The function gets the fields of the act in their order, and makes the controls. `ui.input` and the others of [aiv/ui](aiv-ui.md) are whole fields, with a label, a hint and the words about a mistake. They come with `aiv/html`, so no contract names them.

- `renaming` writes `_` for the key, so the key stays as it is and nobody sees it.
- `title` becomes a control. It starts with the title that stands in the act.
- In `Add` the title is `_`. So its control starts empty.

`html.button` is a whole form with nothing to fill in. It cannot be written without an act, so every button does something.

`frame` puts the forms to sign in and out on every page. No view asks who is there: a visitor gets only the first and a person only the second. We come back to them [below](#signing-in).

The other functions say [what a person reads](#what-a-person-reads).

## What each act does

The source does not say what `Rename` does with a task. That is a [contract](contracts.md), because it gives people a right. Its form has the name of the module with the type `Act`:

```run
aivk form modules/asks --project shop exports=none imports=domain,aiv/store/task
aivk form modules/sitemap --project shop exports=none imports=aiv/store/task
aivk form modules/site --project shop exports=view,done,refused,say,enter imports=aiv/html,asks,domain,sitemap 'grants=Read<task>'
aivk form pages/sitemap --project shop view=site.view sign_in=site.enter Home.path=/ One.path=/desk/{key}/
aivk form acts/asks --project shop done=site.done refused=site.refused say=site.say Rename.does=task.change Finish.does=task.change
```

```output
modules/asks · 5 of 5 filled.
modules/sitemap · 5 of 5 filled.
modules/site · 5 of 5 filled.
pages/sitemap · 11 of 11 filled.
acts/asks · 5 of 5 filled.
Written, and aivk check refuses it:
H012 · site.done says that Add changed something, and nothing says what it does. Its fields fit task.create: aivk form acts/asks Add.does=task.create. If Add changes nothing, write html.go(...) without words.
  src/site.aivl:16:14
  |   Add(..) -> html.done(One(task.key(key)), "Added.")
  |              ^
```

We left `Add` out, and the Kit proposes what it can be. We take it:

```run
aivk form acts/asks --project shop Add.does=task.create
aivk judge shop --page / --tree
```

```output
acts/asks · 6 of 6 filled.
page Tasks
 language en
 address /
 main
  heading 1 Tasks
  form
   textbox Your key
    required
   button Sign in
  form
   textbox Title
    required
    text At most 80 letters
   textbox Hours
    required
    value 1
   textbox Notes
   button Add
 contentinfo
  form
   button Sign out
Nobody asks for a page here, so it has the forms of everybody. aivk walk judges it as each person gets it.
OK · 1 page
```

`task.change` changes the fields that the act has and leaves the others as they are. `task.create` needs every field of a task. In a service with [publications](access-and-roles.md#approving-a-publication) there is `task.publish` too, for an act that has only the key. The service decides on both as it does for its JSON address: the same people may do it, and [the rule of the service](transactions-and-votes.md) accepts or refuses the result. A page can never allow more than that.

An act for a record inside another one can create it, as `task.create` does in a service with projects. It cannot change one yet, because no page can read such a record.

A field that the operation does not have is refused, because its value would be lost:

```text shop/src/asks.aivl
Act = Rename(key task.Key, title String) | Finish(key task.Key, status Status) | Add(title String, effort Int, status Status, notes String, tag String)
```

```run
cp shop/src/site.aivl site.txt
sed 's/notes: _)/notes: "", tag: "")/; s/effort _ notes/effort _ notes _/' site.txt > shop/src/site.aivl
aivk check shop
```

```output
H006 · contracts/acts/asks.aivf · Add.does · task.create has no field tag, so tag of Add would be lost. It has effort Int, notes String, status Status, title String.
```

An act that changes nothing has no `does`, and `done` answers it with `html.go` and a page. A button with such an act is refused, because a link does the same.

## Sending a form

The rule of a new service lets a person only finish a task. We let them change it as long as it is open:

```run
cp site.txt shop/src/site.aivl
sed 's/, tag String//; s/notes String/notes Result(String, Nil)/' shop/src/asks.aivl > asks.txt
cp asks.txt shop/src/asks.aivl
sed 's/ && next == Task(..old, status: Done)//' shop/src/task.aivl > task.txt
cp task.txt shop/src/task.aivl
aivk check shop
```

```output
OK · 5 modules · 13 functions · types, architecture, and effects
Judged · 2 pages · 17 pages as each person gets them
aivk walk also says who learns a field that they may not read.
```

A browser sends a form to the address of its page, with the values that nobody sees. To do the same with curl we take them out of the page:

```text hidden.sh
tr '>' '\n' < page | sed -n "/value=\"$1 /,/<\/form/p" |
  sed -n 's/.*type="hidden" name="\([^"]*\)" value="\([^"]*\)".*/data-urlencode = "\1=\2"/p' > form
```

`aivk dev shop` starts the service. The owner [signs in](pages-of-a-service.md#signing-in-with-a-browser), and curl keeps the cookie in the file `jar`. Then the owner adds a task on the first page. The number of hours is missing the first time and wrong the second time:

```live
token=$(sed -n 's/.*Bearer \([0-9a-f]*\).*/\1/p' $owner)
curl -c jar --data "token=$token" $site/aiv/session
curl -b jar $site/ > page
sh hidden.sh add
send() { curl -b jar -c jar --config form --data "title=Build shelves&effort=$1&notes=" -o answer -w '%{http_code} %header{location}' $site/; }
send '' && grep -o '<strong.*</strong>' answer
send 0 && grep -o '<strong.*</strong>' answer
send 9 | tee sent
```

```output

422 
<strong id="add-effort-error">Fill this in.</strong>
422 
<strong id="add-effort-error">At least one hour.</strong>
303 /desk/…/
```

The first words come from `say`. The second time the rule of the service answers `Reject("invalid_task")`, and `refused` has the words for that. The third time the rule accepts the task, and the answer leads to the page that stands in `done`. This page says what happened, once:

```live
sed 's/303 //' sent > place
curl -b jar -c jar $site$(cat place) | grep -o '<main>.*</h1>'
curl -b jar -c jar $site$(cat place) | grep -o '<main>.*</h1>'
```

```output
<main><p role="status" tabindex="-1" autofocus="">Added.</p><h1>Build shelves</h1>
<main><h1>Build shelves</h1>
```

The words travel in a cookie that only the service can read. It is for this person and this page, and ends after a minute.

## Who gets a form

A person gets a form or a button only if the service would let them do its act now. The Kit takes the rights from the contracts, so no view asks for them. Somebody who has not signed in sees the front page without the form for a task, and with the one for a key:

```live
curl $site/ | grep -o '<button>[^<]*</button>'
curl -b jar $site/ | grep -o '<button>[^<]*</button>'
```

```output
<button>Sign in</button>
<button>Add</button>
<button>Sign out</button>
```

It is the same for a person who may read a task and not change it, and for a record that is published. What stands around the form stays on the page. So a heading for the form belongs into its function. An act without `does` changes nothing, and its form is for everybody.

How many records a person may have is a limit and no right. Whoever has reached it still gets the form, and reads the words of `refused`, which gets the reason `full`.

## A form that is out of date

A form for a record carries the version that the person saw. If somebody else changes something in the meantime that this person reads, the form comes back with the text of the person, over the task as it is now. We open the page in two windows. We send the form of the first one three times, the last time with another title, and then the form of the second one:

```live
for window in one two; do
  curl -b jar $site$(cat place) > page
  sh hidden.sh rename
  mv form $window
done
send() { curl -b jar --config $1 --data "title=$2" -o answer -w '%{http_code}' $site$(cat place); grep -o '<p role="alert" t[^<]*</p>' answer || test "$?" -eq 1; }
send one 'Build two shelves'
send one 'Build two shelves'
send one 'Build three shelves'
send two 'Build four shelves'
grep -o '<h1>[^<]*</h1>' answer
grep -o 'value="Build[^"]*"' answer
```

```output
303
303
409
<p role="alert" tabindex="-1" autofocus="">You have sent this form before, with something else in it. Look before you send it again.</p>
409
<p role="alert" tabindex="-1" autofocus="">Somebody changed this task. Here it is as it is now, with your text.</p>
<h1>Build two shelves</h1>
value="Build four shelves"
```

The second time is a repetition, as when somebody presses the button twice. The service answers it as the first time and changes nothing. The page for the third one has the words of `SentBefore`, and the page for the other window those of `Stale`.

A form that changes a record belongs to the operation, key, field mapping and access rules it was given. If the fields that a role may read change while a form is open, the old form gets `Stale` even if the version number stayed the same. Read the record again before sending another change.

So a view has to read the record of a form. If the page reads no task at all, `aivk check` refuses it. If it reads another task than the one in the form, only the data shows it. Then the service answers with the page in `failed` and writes a line with `"why":"unread"`, the page and the act.

## What a request by hand can do

The hidden values also hold a signature over everything that the person cannot fill in: who they are, the act, its fixed values and the version. A request that no page has offered to this person changes nothing:

```live
curl -b jar $site$(cat place) > page
sh hidden.sh finish
sed 's/=done/=open/' form > other
curl -b jar --config other -o /dev/null -w '%{http_code}' $site$(cat place)
curl -b jar --config form -o /dev/null -w '%{http_code}' $site$(cat place)
```

```output
409
303
```

The first request asks for another status than the button. The same happens to the form of somebody else. If somebody loses the right between the page and the request, the page comes back with the status 403 and without the form. The words of `refused` go to the [page message](aiv-html.md#page-message). If the database does not answer, nobody knows whether the task has changed. Then the page has the words of `Unknown` and the status 503.

When the script of the Kit sends a change and the connection breaks or the server answers 503 directly, the script keeps the form, its text and its request number. It shows the warning even if the server could only send plain text. Check whether the change went through before sending the form again. The script never repeats the write by itself.

An act that does something needs a person. Without one the service answers 401 with the page in `sign_in`, and [who signs in there](#signing-in) comes back to the page with the form. Somebody who has signed in, and whose key was taken away since then, gets the same answer to every form.

## The controls

Which controls a field can have depends on its type:

| Type of the field | Controls |
|---|---|
| `String` | `ui.input`, `ui.textarea` |
| `Int` | `ui.number` |
| `Bool` | `ui.checkbox` |
| `Day` of [aiv/day](aiv-day.md) | `ui.date` |
| `List(T)` | `ui.checkboxes` |
| any of the first four, or alternatives without fields | `ui.select`, `ui.radios`, `html.choose` |

The choices of a control are what a person sees, and no limit for what arrives. Somebody can send every value that the type has, also one that `ui.select` did not show. The rule of the service decides whether it is right.

A `Result(T, Nil)` has the controls of `T`. Another control does not compile:

```text shop/src/asks.aivl
Act = Rename(key task.Key, title String) | Finish(key task.Key, status Status) | Add(title String, effort Int, status Status, notes Result(String, Nil))
```

```run
sed '/^adding/s/ui.input/ui.checkbox/' site.txt > shop/src/site.aivl
aivk check shop
```

```output
T001 · title is of type String, and ui.checkbox gives a Bool. Write ui.input, ui.textarea, ui.select with its choices, as in ui.select(title, "...", [html.option(..., "...")], []) or ui.radios with its choices, as in ui.radios(title, "...", [html.choice(..., "...")], []).
  src/site.aivl:11:35
  | adding title effort _ notes = [ui.checkbox(title, "Title", html.hint("At m
  |                                   ^
```

If only one control takes the same values, the Kit knows which one we meant and `aivk build` writes it.

## Which fields can stay empty

The type says that too. A field of the type `Result(T, Nil)` can stay empty, and every other one has to be filled. So a `String` of an act always has a word in it. In [the state of a page](a-site.md#the-state-of-a-page) a `String` can be empty, because an empty search is a search.

The notes of a task are a `String` in the record and a `Result(String, Nil)` in the act. An empty one is then stored as the empty text.

## What a person reads

`say` has the words for what the Kit finds wrong before the program gets an act, such as an empty field. `done` has the page and the words after an act, and `refused` has the words if the service refuses it. `done` also gets the key of the record as a String. For `Add` it is the one that the service has given, and for an act that changes nothing it is empty. The last value of each is the page with the form. So "Finish" in a filtered list can lead back to that list, and a site in two languages can answer in the language of the page.

`done` has a row for each act and `say` one for each fault. Aiv asks for a row that is missing:

```run
sed '/Unknown -> /d' site.txt > shop/src/site.aivl
aivk check shop
```

```output
T001 · This case lacks rows. Add
    Unknown -> ?
  src/site.aivl:20:17
  | say trouble _ = case trouble
  |                 ^
```

A row with `_` would take what nobody has thought of, so these two may not have one:

```run
sed 's/^  Finish(..) ->/  _ ->/; /^  Add(..) ->/d' site.txt > shop/src/site.aivl
aivk check shop
```

```output
H012 · This row also takes Finish and Add, so nobody has said what a person reads then. Write a row for each act in its place.
  src/site.aivl:15:3
  |   _ -> html.done(page, "Finished.")
  |   ^
```

```run
cp site.txt shop/src/site.aivl
```

`Stale` is for a record that somebody else has changed, `SentBefore` for a form that comes again with something else in it, and `Unknown` for a request that nobody answered.

`refused` cannot change a decision, only explain it. Its second value is `Ok` with the text of the `Reject` in [the rule](transactions-and-votes.md), and `Error(Nil)` if something else refused, such as the rights of the person. The text goes to the program and not to the person. So the condition `effort <= 0` stands only in the rule, and here are the words for it.

A refused form comes back with the text that the person typed. `html.wrong` puts its words beside the control of that field. The first control with something wrong gets the focus, so a screen reader says its label and what is wrong with it.

To show the words of `html.refused` just before the button, write `[ui.input(title, "Title", []), html.form_error, html.submit("Rename")]` in `renaming`. The alert gets the focus. Without [`html.form_error`](aiv-html.md#form-error), or with several of them, it appears once at the start of the form.

To show "Renamed." below the heading, put [`html.page_message`](aiv-html.md#page-message) after `html.h1(title)` in `frame`. The same place shows a refusal when the form has gone. The message gets the focus and goes at the start of `main` if the page has no place for it or has several.

If you close a [`details`](aiv-html.md#details) and send the form again, it opens again to show the message. A [menu](menus-and-dialogs.md#a-menu) stays open after a successful change if the confirmation is inside it.

These places apply to the page the service sends back. The warning that the script shows on its own when a reply is lost still goes at the start of the form, or of the page if the form has gone.

## The parts of a field

A field of `aiv/ui` has no class and no words of its own. A design that needs another one builds it from the same parts, in a function of the program. Here the label stands behind the control and says if somebody can leave the field empty, and a hint follows:

```text shop/src/look.aivl
words field label settings =
  box = html.input(field, label, [html.class("box"), ..settings])
  free = html.optional(field, "(optional) ")
  about = [html.hint_for(field, html.class("hint")), html.error_for(field, html.class("error"))]
  [box, html.label_for(field, free), ..about] |> html.div
```

- [`html.input`](aiv-html.md#input) and the other controls of `aiv/html` are the control alone. The label, the hint and the settings stand in it.
- [`html.label_for`](aiv-html.md#label-for), `html.hint_for` and `html.error_for` say where the words of the field show, with a class or an icon before them.
- [`html.optional`](aiv-html.md#optional) and `html.required` hold parts for a field that can stay empty and for one that cannot. Put controls beside them so that the form always shows what it asks for.

The Kit ties them by the field, so a person who presses the label gets the control, and a screen reader says the hint and the mistake with it. Nobody writes an `id` for that.

```run
aivk form modules/look --project shop exports=words imports=aiv/html
aivk form modules/site --project shop imports+=look calls+=look.words
mkdir -p shop/static
echo '.box, .hint, .error { display: block }' > shop/static/site.css
sed '/^adding/s/ui.input/look.words/; /^adding/s/ui.textarea/look.words/; s/head: \[\]/head: html.stylesheet("\/site.css")/' site.txt > shop/src/site.aivl
aivk judge shop --page / --tree | sed -n '/textbox Title/,/button Add/p'
```

```output
modules/look · 5 of 5 filled.
modules/site · 5 of 5 filled.
   textbox Title
    required
    text At most 80 letters
   textbox Hours
    required
    value 1
   textbox (optional) Notes
   button Add
```

If a control stands alone, a person who hears the page gets its label and nobody sees it. The Kit reports that:

```run
cp shop/src/look.aivl look.txt
sed 's/html.label_for(field, free)/free/' look.txt > shop/src/look.aivl
aivk judge shop --page /
```

```output
Y011 · The label "Title" of this control shows nowhere, so whoever sees the page does not know what it asks for. Write the control of aiv/ui, which shows it, or put html.label_for(title, []) beside this one.
  src/look.aivl:2:35 · look.words · /
  |   box = html.input(field, label, [html.class("box"), ..settings])
  |                                   ^
1 finding in 1 page
```

```run
cp look.txt shop/src/look.aivl
```

A control with a [`placeholder`](aiv-html.md#placeholder) shows its words in the box, so it can go without a label. In the function of a form `aivk build` writes `html.input` as `ui.input` if nothing else there is about the same field.

If the field has no place for its error, the words go to the alert for the whole form.

## Styling a form

A class, an `html.id`, an `html.lang` or an [`html.data`](aiv-html.md#data) in the list of a control belongs to the control. In the list of `html.form` it belongs to the form, and in that of `html.button` or `html.submit` to the button. The label, the hint and the mistake have the class that stands in their own part.

The Kit says what state a control and a form are in, and a stylesheet finds it by an attribute:

| What | Selector |
|---|---|
| a control with something wrong | `[aria-invalid]` |
| words about the whole form | `form [role=alert]` |
| a form that waits for its answer | `form[aria-busy]` |

`html.radios` and `html.checkboxes` write a `fieldset` around their choices, and a browser gives it a border, a padding, a margin and a least width. A design takes them away with `fieldset { border: 0; padding: 0; margin: 0; min-inline-size: 0 }`.

The script of the Kit marks a form that waits. Without the script the browser shows that it loads a page.

## A form for each item of a list

The function of a form can get further values after its fields. With them each form says what it is about, because two buttons with the same words that ask different things are [refused](judging-a-page.md). An `html.id` around each item keeps the forms apart:

```text shop/src/rows.aivl
row found task.Found =
  title = found.value.title
  rename = html.form(Rename(key: found.key, title), naming(title))
  finish = html.button(Finish(key: found.key, status: Done), "Finish " <> title)
  [html.id(found.key), rename, finish] |> html.li
naming _ title name = [ui.input(title, "New title of " <> name, []), html.submit("Rename " <> name)]
sample =
  rows = [row(task("a", "Shelves")), row(task("b", "Boat"))] |> html.ul
  Html(lang: "en", title: "Tasks", head: [], before: [], main: [html.h1("Tasks"), rows], after: [])
task key title = task.Found(key: task.key(key), version: 1, value: task.Shown(title, status: Open, effort: 1, notes: ""))
```

```run
aivk form modules/rows --project shop exports=row imports=aiv/html,aiv/store/task,asks,domain
aivk judge shop --page rows.sample --tree
```

```output
modules/rows · 5 of 5 filled.
page Tasks
 language en
 main
  heading 1 Tasks
  listitem
   form
    textbox New title of Shelves
     required
     value Shelves
    button Rename Shelves
   form
    button Finish Shelves
  listitem
   form
    textbox New title of Boat
     required
     value Boat
    button Rename Boat
   form
    button Finish Boat
Nobody asks for a page here, so it has the forms of everybody. aivk walk judges it as each person gets it.
OK · 1 page
```

The page has these rows for `task.list`, and `sample` has two tasks that we wrote. A [case](cases-of-a-page.md) says in the same way what the page has to have, also after an act.

## Asking before an act

Nobody can change a finished task, so a press by mistake costs something. We put the button into a [dialog](menus-and-dialogs.md#a-dialog), with a way out before it:

```text shop/src/rows.aivl
row found task.Found =
  title = found.value.title
  finish = html.button(Finish(key: found.key, status: Done), "Finish it")
  ask = html.summary("Finish " <> title), [html.p("After that nobody can change it."), html.close("Not yet"), finish] |> html.dialog
  [html.text(title), ask] |> html.li
sample =
  rows = [row(task("a", "Shelves")), row(task("b", "Boat"))] |> html.ul
  Html(lang: "en", title: "Tasks", head: [], before: [], main: [html.h1("Tasks"), rows], after: [])
task key title = task.Found(key: task.key(key), version: 1, value: task.Shown(title, status: Open, effort: 1, notes: ""))
```

```run
aivk judge shop --page rows.sample --tree
```

```output
page Tasks
 language en
 main
  heading 1 Tasks
  listitem
   text Shelves
   button Finish Shelves
   dialog Finish Shelves
    text After that nobody can change it.
    button Not yet
    form
     button Finish it
  listitem
   text Boat
   button Finish Boat
   dialog Finish Boat
    text After that nobody can change it.
    button Not yet
    form
     button Finish it
Nobody asks for a page here, so it has the forms of everybody. aivk walk judges it as each person gets it.
OK · 1 page
```

Opening the dialog is no act, so `Act` stays as it was and the service hears nothing until somebody presses "Finish it". Then the dialog closes. If the service refuses the act, the dialog stays open with the reason in it, also in a browser that does not run the script of the Kit. A person who may not finish a task gets neither the button nor the dialog.

The Kit knows each dialog by the act in it and the key of the task, so the rows need no `html.id`. The same holds for an `html.form` in a dialog or a menu.

## Signing in

Two forms go to the service itself. `html.sign_in` takes the words for a key that nobody has, and a function that gets one field. Only `ui.password` takes that field, so no act can carry a key. `html.sign_out` is a button. The service [keeps the person signed in](pages-of-a-service.md#signing-in-with-a-browser) and leads them to the page that they asked for. After a key that nobody has the form comes back with its words and an empty field.

Both can stand in the source of every page, as in `frame`. The service knows who asks, so a visitor gets only `html.sign_in`, and a person only `html.sign_out`. A visitor finds the way in on the first page and is there again after signing in:

```live
token=$(sed -n 's/.*Bearer \([0-9a-f]*\).*/\1/p' $owner)
curl $site/ | grep -o 'name="Back" value="[^"]*"'
curl -c new --data "Back=/&token=$token" -w '%{http_code} %header{location}' $site/aiv/session
curl -b new $site/ | grep -o '<button>[^<]*</button>'
```

```output
name="Back" value="/"
303 /
<button>Add</button>
<button>Sign out</button>
```

If somebody asks for an address that needs a person, they get the page in `sign_in`. Its function gets the page that they asked for, as `enter` above. The page in `failed` has neither form, because the host makes it before anybody asks.

`aivk inspect` lists which acts each page offers, and the acts that no page offers. The page on [aiv/html](aiv-html.md) describes every control. The project `examples/desk` in the repository is a service with a list, a page for each task and three acts. In the next guide a service keeps [several kinds of record](several-kinds.md).

@checks tools/cli/tests/acts.rs, tools/cli/tests/access_postgres/acts.rs, tools/cli/tests/page_script.rs, just judge-check
