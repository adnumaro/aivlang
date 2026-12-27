# Forms and acts

In this guide people change the records of a service from a page. We list what they can ask in one type, build a form and a button from it, and say what they read afterwards.

> **Preview.** A served site answers [a search](a-site.md#a-search), and a service takes [the form to sign in](#signing-in). No program can receive an act yet. The Kit checks everything on this page, and `aivk judge` shows what a person gets.

## One type lists what people can ask

We take the service with tasks from [Your first web service](first-web-service.md) and let each person have five of them:

```run
aivk new shop --web > new.txt
aivk form web/tasks list=true owned=5 --project shop
```

```output
web/tasks · 2 of 2 filled.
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

This is the module with the pages. Its first lines build a form for a new task, and for one task a form and a button:

```text shop/src/site.aivl
view page = case page
  Home -> frame("Tasks", [html.form(Add(title: _, effort: 1, status: Open, notes: _), adding)])
  One(key) -> frame("Build shelves", [html.form(Rename(key, title: "Build shelves"), renaming), html.button(Finish(key, status: Done), [html.text("Finish this task")])])
adding title effort _ notes = [html.input(title, "Title", [html.hint("At most 80 letters")]), html.number(effort, "Hours", []), html.textarea(notes, "Notes", []), html.submit([html.text("Add")])]
renaming _ title = [html.input(title, "Title", []), html.submit([html.text("Rename")])]
done act key = case act
  Rename(..) -> html.done(One(task.key(key)), "Renamed.")
  Finish(..) -> html.done(Home, "Finished.")
  Add(..) -> html.done(One(task.key(key)), "Added.")
refused act = case act
  Add(effort:, ..) if effort <= 0 -> html.wrong("effort", "At least one hour.")
  _ -> html.refused("That is not allowed.")
say trouble = case trouble
  Empty -> "Fill this in."
  NoNumber -> "Write a whole number."
  NoDay -> "Write a day."
  NoChoice -> "Choose one."
  Stale -> "Somebody changed this task. Here it is as it is now, with your text."
  Unknown -> "We do not know whether that was saved. Look before you send it again."
frame title parts = Html(lang: "en", title, head: [], before: [], main: [html.h1([html.text(title)]), ..parts], after: [])
```

The title stands in the source here. A view that [reads the task](pages-of-a-service.md#a-view-reads-a-record) takes both values from it, as in `Rename(key: found.key, title: found.value.title)`.

`html.form` takes an act and the name of a function that we write. The function gets the fields of the act in their order, and makes the controls.

- `renaming` writes `_` for the key, so the key stays as it is and nobody sees it.
- `title` becomes a control. It starts with the title that stands in the act.
- In `Add` the title is `_`. So its control starts empty.

`html.button` is a whole form with nothing to fill in. It cannot be written without an act, so every button does something.

The other functions say what a person reads. We come back to them [below](#what-a-person-reads).

## What each act does

The source does not say what `Rename` does with a task. That is a [contract](contracts.md), because it gives people a right. Its form has the name of the module with the type `Act`:

```run
aivk form modules/asks --project shop exports=none imports=domain,aiv/store/task
aivk form modules/sitemap --project shop exports=none imports=aiv/store/task
aivk form modules/site --project shop exports=view,done,refused,say imports=aiv/html,aiv/store/task,asks,domain,sitemap
aivk form pages/sitemap --project shop view=site.view Home.path=/ One.path=/desk/{key}/
aivk form acts/asks --project shop done=site.done refused=site.refused say=site.say Rename.does=task.change Finish.does=task.change
```

```output
modules/asks · 5 of 5 filled.
modules/sitemap · 5 of 5 filled.
modules/site · 5 of 5 filled.
pages/sitemap · 9 of 9 filled.
acts/asks · 5 of 5 filled.
Written, and aivk check refuses it:
H012 · site.done says that Add changed something, and nothing says what it does. Its fields fit task.create: aivk form acts/asks Add.does=task.create. If Add changes nothing, write html.go(...) without words.
  src/site.aivl:9:14
  |   Add(..) -> html.done(One(task.key(key)), "Added.")
  |              ^
```

We left `Add` out, and the Kit proposes what it can be. We take it:

```run
aivk form acts/asks --project shop Add.does=task.create
aivk judge shop --page /desk/7/ --tree
```

```output
acts/asks · 6 of 6 filled.
page "Build shelves" en /desk/7/
 main
  heading 1 "Build shelves"
  form
   textbox "Title" required
   button "Rename"
  form button "Finish this task"
OK · 1 page
```

`task.change` changes the fields that the act has and leaves the others as they are. `task.create` needs every field of a task. The service decides on both as it does for its JSON address: the same people may do it, and [the rule of the service](transactions-and-votes.md) accepts or refuses the result. A page can never allow more than that.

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

## The controls

Which controls a field can have depends on its type:

| Type of the field | Controls |
|---|---|
| `String` | `html.input`, `html.textarea` |
| `Int` | `html.number` |
| `Bool` | `html.checkbox` |
| `Day` of [aiv/day](aiv-day.md) | `html.date` |
| `List(T)` | `html.checkboxes` |
| any of the first four, or alternatives without fields | `html.select`, `html.radios`, `html.choose` |

A `Result(T, Nil)` has the controls of `T`. Another control does not compile:

```text shop/src/asks.aivl
Act = Rename(key task.Key, title String) | Finish(key task.Key, status Status) | Add(title String, effort Int, status Status, notes Result(String, Nil))
```

```run
sed '/^adding/s/html.input/html.checkbox/' site.txt > shop/src/site.aivl
aivk check shop
```

```output
T001 · title is of type String, and html.checkbox gives a Bool. Write html.input, html.textarea, html.select with its choices, as in html.select(title, "...", [html.option(..., "...")], []) or html.radios with its choices, as in html.radios(title, "...", [html.option(..., "...")], []).
  src/site.aivl:4:37
  | adding title effort _ notes = [html.checkbox(title, "Title", [html.hint("A
  |                                     ^
```

If only one control takes the same values, the Kit knows which one we meant and `aivk build` writes it.

## Which fields can stay empty

The type says that too. A field of the type `Result(T, Nil)` can stay empty, and every other one has to be filled. So a `String` of an act always has a word in it. In [the state of a page](a-site.md#the-state-of-a-page) a `String` can be empty, because an empty search is a search.

The notes of a task are a `String` in the record and a `Result(String, Nil)` in the act. An empty one is then stored as the empty text.

## What a person reads

`say` has the words for what the Kit finds wrong before the program gets an act, such as an empty field. `done` has the page and the words after an act, and `refused` has the words if the service refuses it. Each of them is a `case`, so Aiv asks for a row that is missing:

```run
sed '/Unknown -> /d' site.txt > shop/src/site.aivl
aivk check shop
cp site.txt shop/src/site.aivl
```

```output
T001 · This case lacks rows. Add
    Unknown -> ?
  src/site.aivl:13:15
  | say trouble = case trouble
  |               ^
```

`Unknown` is for a request that nobody answered. A row with `_` that would also take it is refused.

`refused` cannot change a decision, only explain it. The condition `effort <= 0` stands in the rule of the service too. If we change the rule and forget this row, the words are wrong and the decision is still right.

A refused form comes back with the text that the person typed. `html.wrong` puts its words beside the control of that field, and `html.refused` at the start of the form. The first control with something wrong gets the focus, so a screen reader says its label and what is wrong with it.

## Styling a form

The Kit writes the labels, the hints and the words about a mistake, and gives them no class. A stylesheet finds them by their elements:

| What | Selector |
|---|---|
| the words of a control and of a group | `label`, `legend` |
| a hint | `label ~ small`, `legend ~ small` |
| what is wrong with a field | `label ~ strong`, `legend ~ strong` |
| a control with something wrong | `[aria-invalid]` |
| words about the whole form | `form > [role=alert]` |

A class or an `id` in the list of a control belongs to the `div` or the `fieldset` around it.

## Signing in

Two forms go to the service itself. `html.sign_in` takes the words for a key that nobody has, and a function that gets one field. Only `html.password` takes that field, so no act can carry a key. `html.sign_out` is a button. The service [keeps the person signed in](pages-of-a-service.md#signing-in-with-a-browser):

```text shop/src/entry.aivl
door = Html(lang: "en", title: "Sign in", head: [], before: [], main: [html.h1([html.text("Sign in")]), html.sign_in("This key is not known.", signing), html.sign_out([html.text("Sign out")])], after: [])
signing token = [html.password(token, "Your key", []), html.submit([html.text("Sign in")])]
```

```run
aivk form modules/entry --project shop exports=door imports=aiv/html
aivk judge shop --page entry.door --tree
```

```output
modules/entry · 5 of 5 filled.
page "Sign in" en
 main
  heading 1 "Sign in"
  form
   textbox "Your key" required
   button "Sign in"
  form button "Sign out"
OK · 1 page
```

`aivk inspect` lists which acts each page offers, and the acts that no page offers. The page on [aiv/html](aiv-html.md) describes every control.

@checks tools/cli/tests/acts.rs, just judge-check
