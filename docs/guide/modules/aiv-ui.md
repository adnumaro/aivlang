# aiv/ui

The fields of a form: a control with its label, its hint and the words about a mistake.

It is written in Aiv with the parts of [aiv/html](aiv-html.md#controls), and [its source](#the-source) stands below. A module that may use `aiv/html` may use this one too, so no contract names it. A source calls it `ui`, so a project cannot have a module `ui`, `shop/ui` or another one with that last name.

This search has one control of each kind:

```forms
aivk form modules/sitemap exports=none imports=aiv/day
aivk form modules/main exports=view imports=aiv/html,sitemap
aivk form pages/sitemap view=main.view Trips.path=/ 'Trips.state=town "", notes "", degrees 20, day none, bus false, cabin Small, sort Date, extras none, view Rows'
```

```aiv sitemap
Page = Trips(town String, notes String, degrees Int, day Result(Day, Nil), bus Bool, cabin Cabin, sort Sort, extras List(Extra), view Shape)
Cabin = Small | Large
Sort = Date | Price
Extra = Food | Bike
Shape = Rows | Map
```

```aiv
view page = case page
  Trips(town, notes, degrees, day, bus, cabin, sort, extras, view) -> frame(html.form(Trips(town, notes, degrees, day, bus, cabin, sort, extras, view), searching))
frame form = Html(lang: "en", title: "Trips", head: [], before: [], main: [html.h1("Trips"), form], after: [])
searching town notes degrees day bus cabin sort extras view = [..typed(town, notes, degrees, day), ..chosen(bus, cabin, sort, extras), ..buttons(view)]
typed town notes degrees day =
  place = ui.input(town, "Town", html.hint("In any language"))
  lowest = ui.number(degrees, "Lowest temperature", html.signed)
  date = ui.date(day, "Day", [])
  [place, ui.textarea(notes, "Notes", []), lowest, date]
chosen bus cabin sort extras =
  room = ui.select(cabin, "Cabin", cabins, [])
  order = ui.radios(sort, "Sort by", orders, [])
  more = ui.checkboxes(extras, "With", foods, [])
  [ui.checkbox(bus, "By bus only", []), room, order, more]
buttons view = [html.choose(view, Rows, "Show a list"), html.choose(view, Map, "Show a map")]
cabins = [html.option(Small, "Small"), html.option(Large, "Large")]
orders = [html.choice(Date, "Day"), html.choice(Price, "Price")]
foods = [html.choice(Food, "Food"), html.choice(Bike, "A bike")]
```

```output
OK · 2 modules · 9 functions · types, architecture, and effects
Judged · 1 page
```

The first value of each function is the field and the second its label. `select`, `radios` and `checkboxes` take what a person can choose after that. The last value is the list of the settings, and it can be empty. It can hold [`hint`](aiv-html.md#hint), [`placeholder`](aiv-html.md#placeholder), [`autocomplete`](aiv-html.md#autocomplete) and [`signed`](aiv-html.md#signed), and `class`, `id`, `lang` and `data` for the control.

The guide on [forms and acts](forms-and-acts.md#the-controls) says which of them a field can have by its type, and how to [build another field](forms-and-acts.md#the-parts-of-a-field).

## Functions

### checkbox

A box to tick with its label behind it, for a Boolean, as in `ui.checkbox(bus, "By bus only", [])`.

### checkboxes

Several boxes, for a list of the values that a person ticks, as in `ui.checkboxes(extras, "With", [html.choice(Food, "Food")], [])`.

### date

A field for a [`Day`](aiv-day.md#day-type), as in `ui.date(day, "Day", [])`.

### input

A field for a line of text, as in `ui.input(town, "Town", [])`.

### number

A field for a whole number, as in `ui.number(degrees, "Lowest temperature", html.signed)`.

A phone shows the keys for digits, which can lack a minus. Give it [`signed`](aiv-html.md#signed) if a number can be negative.

### password

The field for what a person signs in with, as in `ui.password(key, "Your key", [])`. The page never shows it again.

It stands only in the function of [`sign_in`](aiv-html.md#sign-in).

### radios

Several values of which a person chooses one, all of them on the screen, as in `ui.radios(sort, "Sort by", [html.choice(Date, "Day")], [])`.

### select

Several values of which a person chooses one, in a list that opens, as in `ui.select(cabin, "Cabin", [html.option(Small, "Small")], [])`.

If the value at the start is none of them, nothing is chosen. The choices from data do not limit what somebody can send, so the rule of the service has to decide.

### textarea

A field for a text of several lines, as in `ui.textarea(notes, "Notes", [])`.

## The source

A function of the program can do the same with other parts. This is the whole module:

```text ui.aivl
input field label settings = field, label, settings |> html.input framed(field)

textarea field label settings = field, label, settings |> html.textarea framed(field)

number field label settings = field, label, settings |> html.number framed(field)

date field label settings = field, label, settings |> html.date framed(field)

password field label settings = field, label, settings |> html.password framed(field)

select field label options settings = field, label, options, settings |> html.select framed(field)

checkbox field label settings =
  tick = html.checkbox(field, label, settings)
  [tick, ..beside(field)] |> html.div

radios field label choices settings = html.radios(field, label, [..beside(field), ..map(choices, row)], settings)

checkboxes field label choices settings = html.checkboxes(field, label, [..beside(field), ..map(choices, row)], settings)

framed control field = [..beside(field), control] |> html.div

beside field = [html.label_for(field, []), html.hint_for(field, []), html.error_for(field, [])]

row choice = html.div([choice])
```

```run
cmp ui.aivl $AIV/packages/core/ui.aivl && echo The same
```

```output
The same
```
