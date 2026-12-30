# Cases of a page

In this guide we write down what a page has to say, in the words that a person hears, and the Kit holds the page to it. We see what a line of a case means, how a case looks after an act, and what no case sees.

## A first case

The [rules](judging-a-page.md) of `aivk judge` are the same for every page. They cannot know that a page about berths has to say which ones are free. We say that in a *case*, the last equation here:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/html grants=Print
```

```aiv main
main!Print = two |> html.render print
Berth(name String, free Bool)
two = berths([Berth(name: "North", free: True), Berth(name: "South", free: False)])
berths all =
  rows = all |> map(row) html.ul
  Html(lang: "en", title: "Berths", head: [], before: [], main: [html.h1("Berths"), rows], after: [])
row berth Berth = [html.strong(berth.name), html.text(state(berth.free))] |> html.li
state free = case free
  True -> ", free"
  False -> ", taken"
each_berth_has_its_state = html.expect(two, ["heading 1 Berths", "item North", " text free", "item South", " text taken"])
```

```run
aivk judge shop
```

```output
OK · 1 page · 1 case
```

A case is an equation without parameters that calls `html.expect` with a page and a list of lines. `aivk judge` holds every case of the program and applies its rules to the page of each one. There is no other command for it.

A line names a part as somebody with a screen reader hears it: its role and its name. No line names a class, an `id` or an element. If a case does not find a button, that person does not find it either.

## The lines

`--tree` prints the lines of a page. With `--page` it prints those of the page in one case:

```run
aivk judge shop --page main.each_berth_has_its_state --tree
```

```output
page Berths
 language en
 main
  heading 1 Berths
  listitem
   text North, free
  listitem
   text South, taken
OK · 0 pages · 1 case
```

These are the lines that a case can have, so we can copy them. `html.heard(page)` gives the same text to a program. A role alone, such as `button`, stands for any part with that role. With a name it is the part with exactly this name.

One more space at the start puts a line inside the one above, however deep it is there. So a case can leave out what stands between them, as the list above leaves out `main`.

Three words mean more in a case than in the tree. `text free` stands for these whole words in any part, so it finds them in `North, free` and in the name of a button. `item North` is the part of a list or a table, the article, or the term with its description that has these words. So a case does not say which of them the view uses. And `no` in front of a line says that nobody hears it.

What a [`details`, a menu or a dialog](menus-and-dialogs.md) holds has its lines too, as if somebody had opened it. A menu is a `group` with the words of its button, and a dialog is a `dialog` with them, as in `dialog Finish Boat`. Both stand after the button. A line with `no` looks into them too, so `no text done` fails if a closed menu has that word.

The lines of one part are heard in the order in which they stand, and others can stand between them. A line with `no` holds for the whole part, wherever it stands. What a part is, such as `wrong`, `current`, `disabled` or `value 3`, has no place in that order. If the order of two things does not matter, write two cases.

## A case that fails

Somebody shortens `state` and loses what it was for:

```run
sed 's/", taken"/""/' shop/src/main.aivl > main.txt
cp main.txt shop/src/main.aivl
aivk judge shop
```

```output
Y019 · Nobody hears "text taken" inside "item South". What a person hears there:
  text South
  src/main.aivl:11:108 · main.each_berth_has_its_state
  | tem North", " text free", "item South", " text taken"])
  |                                         ^
1 finding in 1 page · 1 case
```

The message has the line, the lines around it and what a person hears in their place, again as lines that a case can have.

A line cannot pass by mistake. If its first word is no role, nobody would ever hear it, and with `no` it would hold for ever. So Aiv refuses it:

```run
sed 's/"item North"/"no buton Save", &/; s/-> ""/-> ", taken"/' main.txt > shop/src/main.aivl
aivk check shop
```

```output
T001 · "no buton Save" begins with no word for a part of a page. aivk judge --tree prints the lines that a case can have. If only the words count, write "text buton Save".
  src/main.aivl:11:66
  | = html.expect(two, ["heading 1 Berths", "no buton Save", "item North", " t
  |                                         ^
```

If a program builds the line, as with `f"button Book $name"`, the check cannot see it. Then the case fails with the same words. A case without any line fails too.

## Cases that somebody else writes

Whoever wrote the view would repeat the same misunderstanding in its cases. So the cases should come from somebody who has read the request and the contract, and not the view. They stand in a module of their own, as in the service `examples/desk` of the repository:

```run
cp -R $AIV/examples/desk desk
aivk judge desk
sed -n '/^found/,/^shed/p; /^listed/,/^owner/p; /^list_names/p; /^owner_f/p' desk/src/cases.aivl
```

```output
Desk, One · Not judged, because the data comes from an effect: Read<task>. …
OK · 7 pages · 18 cases · 2 not judged
found title status notes = task.Found(key: task.key(title), version: 1, value: task.Shown(title, status, effort: 3, notes))
boat = found("Boat", Open, Ok("Buy paint"))
shed = found("Shed", Done, Ok(""))
listed items next = site.desk(task.Listed(items, next))
two_tasks = listed([boat, shed], Ok("Shed"))
owner = site.one(boat)
list_names_each_task = html.expect(two_tasks, ["page Your tasks", " item Boat", "  link Boat", "  no text done", " item Shed", "  link Shed", "  text done"])
owner_finishes_a_task = html.expect(owner, ["button Finish this task", "dialog Finish this task", " text nobody can change Boat", " button Not yet", " button Finish it"])
```

The functions that build these pages, `site.desk` and `site.one`, get the tasks [that a view has read](pages-of-a-service.md#a-view-reads-a-record). A case writes the same values, so it needs no service and no database. `boat` is a task as its owner reads it. For a member the notes are `Error(Nil)`.

The module `site` has to export the two functions, and the form of `cases` lists them in `calls`. Then the view can change completely. As long as a person hears the same, the cases hold. `cases` itself exports nothing, and a build leaves out a module that exports nothing and is not the entry. So no case is in the program that runs.

## After an act

What a person hears after [an act](forms-and-acts.md) is a page too. `html.after_done` gives a page with the words of `done`, and `html.after_refused` gives it with the form of the act and the words of `refused`:

```run
sed -n '/^page/,/^finish/p; /^finishing_says_so/,/^$/p; /^no_hours/,/html.expect/p' desk/src/cases.aivl
```

```output
page = "Boat" |> task.key One
finish = Finish(key: task.key("Boat"), status: Done)
finishing_says_so =
  done = site.done(finish, "Boat", page)
  html.expect(html.after_done(over, done), ["status", " text Finished.", "no button Finish this task"])

no_hours_come_back_with_what_was_typed =
  change = Change(key: task.key("Boat"), title: "Boat house", effort: 0)
  why = site.refused(change, Ok("invalid_task"), page)
  html.expect(html.after_refused(owner, change, why), ["textbox Title", " value Boat house", "textbox Hours", " wrong", " value 0", " text At least one hour."])
```

`site.done` and `site.refused` are the functions of the program that say [what a person reads](forms-and-acts.md#what-a-person-reads). The first case gives them the finished task, because that is the page that comes next. The second one has the values that somebody typed in the act itself, and `"invalid_task"` is the reason that the rule of the service gives. The title comes back as it was typed.

A field that somebody left empty never gets to the rule. For that, a case takes the words of `say`, as in `html.wrong("title", site.say(Empty, page))`.

If somebody shows the wrong words, the case says which ones are there:

```run
cp desk/src/site.aivl site.txt
sed 's/"At least one hour."/"Fill this in."/' site.txt > desk/src/site.aivl
aivk judge desk
```

```output
Y019 · Nobody hears "text At least one hour." inside "textbox Hours". What a person hears there:
  required
  wrong
  value 0
  text Fill this in.
...
```

```run
cp site.txt desk/src/site.aivl
```

## What a case does not see

- A case calls the function that builds a page. In a service it does not call the `view` that chooses it, because the view reads from the store. If `view` gives the wrong page for an address, no case notices.
- A page in a case has the forms of everybody. The service leaves out the form of [an act that a person may not do](forms-and-acts.md#who-gets-a-form).
- A case does not know from which page a form was sent. If a view gives a form [another `id`](forms-and-acts.md#a-form-for-each-item-of-a-list) each time, the service cannot find the form again and what the person typed is lost.
- `html.after_done` shows the page that the case names, and not the one that `done` leads to.

[`aivk walk`](walking-through-a-site.md) goes to every page through the view, as each person does. It finds a link that leads nowhere, an act that a person may do and that no page offers them, and pages that all have the same title. So a service needs both. In the next guide we walk through a site.
