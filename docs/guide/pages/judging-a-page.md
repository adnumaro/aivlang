# Judging a page

In this guide we ask the Kit what somebody gets from a page who hears it or uses it with a keyboard, and we repair what is wrong. We see which pages it judges and what it cannot know.

## The first defect

The types of [aiv/html](aiv-html.md) refuse a part in the wrong place. They do not see that a heading is missing or that two links say the same. `aivk judge` does. This program builds a page with a list of towns:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/html grants=Print
```

```aiv main
main!Print = front |> html.render print
front = page(["Lima", "Quito"])
page towns = Html(lang: "en", title: "Towns", head: [], before: [], main: [html.h1([html.text("Towns")]), html.ul(items(towns))], after: [])
items towns = case towns
  [] -> []
  [town, ..rest] -> [html.li([html.text(town), html.text(" "), html.a(html.path(["towns", town]), [html.text("More")])]), ..items(rest)]
```

```run
aivk judge shop
```

```output
Y003 · Two links say "More" and lead to "/towns/Lima" and "/towns/Quito". In a list of links nobody can tell them apart. Put in each text what the link is about, such as the name of the item.
  src/main.aivl:6:64 · main.items
  | ml.li([html.text(town), html.text(" "), html.a(html.path(["towns", town]),
  |                                         ^
1 finding in 1 page
```

A screen reader can list the links of a page without the text around them, and then this page is a list of "More". The message says what is wrong and what to write. The line below it has the place of the call that built the part, and the function that it stands in.

We put the name of the town into the link:

```aiv main
main!Print = front |> html.render print
front = page(["Lima", "Quito"])
page towns = Html(lang: "en", title: "Towns", head: [], before: [], main: [html.h1([html.text("Towns")]), html.ul(items(towns))], after: [])
items towns = case towns
  [] -> []
  [town, ..rest] -> [html.li([html.a(html.path(["towns", town]), [html.text(town)])]), ..items(rest)]
```

```run
aivk judge shop
```

```output
OK · 1 page
```

The command ends with an error as long as there is a finding, so a script can stop there. It never gives advice: each finding has to be repaired.

## Which pages it judges

`aivk judge` judges every equation without parameters and without effects that gives an `Html`. In our program that is `front`. It computes only these equations, so nothing is printed or stored.

A page is only judged with data. For a function such as `page` we write an equation that calls it with example values. If no judged page comes from a function that gives an `Html`, that is a finding too:

```aiv main
main!Print = front |> html.render print
front = page(["Lima", "Quito"])
page towns = Html(lang: "en", title: "Towns", head: [], before: [], main: [html.h1([html.text("Towns")]), html.ul(items(towns))], after: [])
items towns = case towns
  [] -> []
  [town, ..rest] -> [html.li([html.a(html.path(["towns", town]), [html.text(town)])]), ..items(rest)]
about town = Html(lang: "en", title: town, head: [], before: [], main: [html.h1([html.text(town)])], after: [])
```

```run
aivk judge shop
```

```output
Y010 · main.about gives an Html, and no page that was judged comes from it. Call it with example values in an equation without parameters.
1 finding in 1 page
```

The case without data is worth an equation of its own. Here `empty` shows what the page looks like without towns:

```aiv main
main!Print = front |> html.render print
front = page(["Lima", "Quito"])
empty = page([])
page towns = Html(lang: "en", title: "Towns", head: [], before: [], main: [html.h1([html.text("Towns")]), html.ul(items(towns))], after: [])
items towns = case towns
  [] -> []
  [town, ..rest] -> [html.li([html.a(html.path(["towns", town]), [html.text(town)])]), ..items(rest)]
```

```run
aivk judge shop
```

```output
Y008 · html.ul is empty, so nobody can tell whether there is nothing or something is missing. When the list has no items, write a sentence in its place, as html.p([html.text("No results")]).
  src/main.aivl:4:107 · main.page
  | , main: [html.h1([html.text("Towns")]), html.ul(items(towns))], after: [])
  |                                         ^
1 finding in 2 pages
```

If the same call has the same defect in several pages, such as a menu that all of them share, the message comes once and says in how many pages it is. `--page main.front` judges one page alone, and `--json` gives the same answers for a program.

## What a person gets

`--tree` prints the page as a screen reader gives it: the role of each part, its name, and the text in its order. We repair the empty list and ask for both pages:

```aiv main
main!Print = front |> html.render print
front = page(["Lima", "Quito"])
empty = page([])
page towns = Html(lang: "en", title: "Towns", head: [], before: [html.header([html.a(html.path([]), [html.text("Start")])])], main: [html.h1([html.text("Towns")]), list(towns)], after: [])
list towns = case towns
  [] -> html.p([html.text("There are no towns yet.")])
  _ -> html.ul(items(towns))
items towns = case towns
  [] -> []
  [town, ..rest] -> [html.li([html.a(html.path(["towns", town]), [html.text(town)])]), ..items(rest)]
```

```run
aivk judge shop --tree
```

```output
page "Towns" en
 banner link "Start" /
 main
  heading 1 "Towns"
  "There are no towns yet."
page "Towns" en
 banner link "Start" /
 main
  heading 1 "Towns"
  - link "Lima" /towns/Lima
  - link "Quito" /towns/Quito
OK · 2 pages
```

Each line is a part or a text. What is inside a part stands below it, one space further in. A `-` is an item of a list. A part that says nothing to a person, such as a `div`, is not there, and neither is an image with `Decoration`. The text of the page always stands between quotes.

No browser runs for this. The Kit reads the HTML that `html.render` writes and follows the rules by which browsers give roles and names to its elements. A test of the repository compares both with Chromium.

## What it refuses

| Code | What is wrong |
|---|---|
| [`Y001`](diagnostics.md#y001) | A blank title, a language that does not exist, or more than 512 elements inside each other |
| [`Y002`](diagnostics.md#y002) | No `h1` or a second one, a heading without text, or one that skips a level |
| [`Y003`](diagnostics.md#y003) | A link without a name, one text for two addresses, or a link to an `id` that is not in the page |
| [`Y004`](diagnostics.md#y004) | An `Alt` whose text from data is blank |
| [`Y005`](diagnostics.md#y005) | The same `id` on two parts |
| [`Y006`](diagnostics.md#y006) | A table without rows or without `th`, rows with different numbers of cells, a `th` without text or in the wrong group, or parts of a table in another order |
| [`Y007`](diagnostics.md#y007) | A `nav` or an `aside` whose name from data is blank, two of them with the same name, or a second `header` or `footer` of the whole page |
| [`Y008`](diagnostics.md#y008) | An empty list, a `dt` without a `dd`, or two `figcaption` in one `figure` |
| [`Y009`](diagnostics.md#y009) | An item of a list that holds what somebody typed or opened, and has no `id`. No element of `aiv/html` holds such a thing yet |
| [`Y010`](diagnostics.md#y010) | A page that nothing judged |

The Kit sees that a text is there, and not whether it is true. An `Alt` that describes another image passes.

## What it cannot know

The look of a page comes from the CSS of the application, and the Kit does not read it. So it does not know whether the colors have enough contrast, whether a part is visible or how large a button is. [What you trust and known limits](trust-and-known-limits.md#pages) has the whole list.

In the last guide of this group we write a program that answers requests in [JSON](json-and-workers.md).
