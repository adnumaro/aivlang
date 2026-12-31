# HTML pages

In this guide we build a page as a value and turn it into HTML. We see what Aiv refuses in a page, and what happens to its strings and its addresses.

## A page is a value

A page has a language, a title, a head and its content. The type `Html` of the module [aiv/html](aiv-html.md) holds them, and `html.render` writes the HTML:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/html grants=Print
```

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Fares", head: html.description("What a trip costs"), before: [], main: html.h1("Fares"), after: [])
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Fares</title><meta name="description" content="What a trip costs"></head><body><main><h1>Fares</h1></main></body></html>
```

The function for an element has the name of the element, and it takes its parts in one list. A single part, or a single string, stands without the list, as `html.h1("Fares")` and `html.description("What a trip costs")` do here. The first line of the result, the character set and the width of the screen are always there, so we never write them.

The content goes in `main`, and each page has exactly one `main` element. What stands above it on every page, such as a menu, goes in `before`, and the foot of the page goes in `after`. Both can be empty.

`html.render` has no effects. A program can print the result, and another one can compare it with what it expects.

## Attributes

The attributes `class`, `id` and `lang` stand in the list too, next to the children, and so does [a value for the stylesheet](icons-and-states.md#a-value-for-the-stylesheet). In a list with several parts, a string goes in with `html.text`, so nobody takes it for a class. The function below takes a town and builds a paragraph with a class. The list stands before `|>` and its element after it. The rule for the class stands in the file `static/site.css` of the project, and `head` names that file:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/html grants=Print
```

```css
.fare { color: green }
.towns { list-style: none }
```

```aiv
main!Print = Html(lang: "en", title: "Fares", head: html.stylesheet("/site.css"), before: [], main: fare("Lima", 30), after: []) |> html.render print
fare town euros = [html.class("fare"), html.strong(town), html.text(f" costs $euros:d euros")] |> html.p
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Fares</title><link rel="stylesheet" href="/site.css?v=4a0e6961abff"></head><body><main><p class="fare"><strong>Lima</strong> costs 30 euros</p></main></body></html>
```

A class without a rule changes nothing, and nobody would notice. So Aiv looks for each class in the stylesheets of the folder `static` that a page loads:

```aiv
main!Print = Html(lang: "en", title: "Fares", head: html.stylesheet("/site.css"), before: [], main: fare("Lima"), after: []) |> html.render print
fare town = [html.class("fair"), html.text(town)] |> html.p
```

```output
H009 · The class "fair" does nothing, because static/site.css has no rule for it. Write one, or take the class out.
  src/main.aivl:2:25
  | fare town = [html.class("fair"), html.text(town)] |> html.p
  |                         ^
```

Now we spell `fare` correctly but put its only declaration in a comment. That leaves the rule as empty as `.fare {}`.

```css
.fare { /* color: green */ }
.towns { list-style: none }
```

```aiv
main!Print = Html(lang: "en", title: "Fares", head: html.stylesheet("/site.css"), before: [], main: fare("Lima"), after: []) |> html.render print
fare town = [html.class("fare"), html.text(town)] |> html.p
```

```output
H009 · The class "fare" does nothing, because its rules in static/site.css are empty. Add a declaration, or take the class out.
  src/main.aivl:2:25
  | fare town = [html.class("fare"), html.text(town)] |> html.p
  |                         ^
```

One nonempty rule is enough. Even `.fare a { color: inherit }` counts, although this paragraph has no link. The Kit does not check whether the selector matches.

The class can also come from a `case` or from a parameter, as long as each text for it stands in the program. A class that is made of data is refused, and the message says how to choose one with `case`.

The Kit takes a string among other parts for text and writes `html.text` around it. So a class needs `html.class`: as a plain string, its name would show on the page. A number, or a name that holds an integer, becomes a string first:

```aiv
main!Print = Html(lang: "en", title: "Fares", head: [], before: [], main: [fare("Lima", 30)], after: []) |> html.render print
fare town euros Int = html.p([town, " costs ", euros, " euros"])
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Fares</title></head><body><main><p>Lima costs 30 euros</p></main></body></html>
```

```built
main!Print = Html(lang: "en", title: "Fares", head: [], before: [], main: fare("Lima", 30), after: []) |> html.render print
fare town euros = [html.text(town), html.text(" costs "), html.text(f"$euros:d"), html.text(" euros")] |> html.p
```

A field such as `trip.euros` or a calculation needs a name of its own before it can go in as text, because [a template takes names only](kernel.md#string).

What only one element needs goes before its list. A link needs an address, and an image needs an address and a text for people who do not see it:

```aiv
main!Print = Html(lang: "en", title: "Lima", head: [], before: [], main: [photo, more], after: []) |> html.render print
photo = html.img("https://example.org/lima.webp", Alt("The coast of Lima from the air"), html.id("coast"))
more = "https://example.org/towns/lima", "More about Lima" |> html.a html.p
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Lima</title></head><body><main><img src="https://example.org/lima.webp" alt="The coast of Lima from the air" id="coast"><p><a href="https://example.org/towns/lima">More about Lima</a></p></main></body></html>
```

If the image is there only to look nice, write `Decoration` in place of `Alt`. An image without either of them does not compile, and neither does `Alt("")`.

This program prints its page. In [a site](a-site.md) a page shows the images of the folder `static`, and those of another site only if [the contract lists that site](serving-a-site.md#images-of-another-site).

A `nav` and an `aside` take a name before the list, as in `html.nav("Contents", [...])`. The page does not show it. A screen reader says it, so a person can tell the menu of the site from the contents of an article.

## A name for each part

Inside another call an element is a call itself, so the brackets of a nested page all close at the end of its row. A view, which is the function that builds a page, gives its parts names instead. Each row is one chain or one call, and no row here ends in more than two closing brackets:

```aiv
main!Print = Html(lang: "en", title: "Tasks", head: [], before: [], main: card, after: []) |> html.render print
card =
  first = "https://example.org/shelves", "Paint the shelves" |> html.a html.li
  tasks = [first, html.li("Varnish the boat")] |> html.ul
  [html.h2("Today"), tasks] |> html.section
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Tasks</title></head><body><main><section><h2>Today</h2><ul><li><a href="https://example.org/shelves">Paint the shelves</a></li><li>Varnish the boat</li></ul></section></main></body></html>
```

The link needs no list, so the chain goes on from `html.a` to `html.li`.

A row that builds an element from several parts has their list first, as in `[title, tasks] |> html.section`. So does a row that calls a function of your program that takes its parts last, as `frame` in `title, [rename, finish] |> frame`. An element stays a call if it has one part, as `html.h2("Today")`, if its list has a name, as in `html.nav("Main", items)`, or if it stands inside another expression.

If we nest the parts, `aivk build` writes those rows for us, and the page stays the same:

```aiv
main!Print = Html(lang: "en", title: "Tasks", head: [], before: [], main: card, after: []) |> html.render print
card = html.section([html.h2("Today"), html.ul([html.li("Varnish the boat"), html.li([html.strong("Paint"), html.text(" the shelves")])])])
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Tasks</title></head><body><main><section><h2>Today</h2><ul><li>Varnish the boat</li><li><strong>Paint</strong> the shelves</li></ul></section></main></body></html>
```

```built
main!Print = Html(lang: "en", title: "Tasks", head: [], before: [], main: card, after: []) |> html.render print
card =
  li = [html.strong("Paint"), html.text(" the shelves")] |> html.li
  ul = [html.li("Varnish the boat"), li] |> html.ul
  [html.h2("Today"), ul] |> html.section
```

An element with several parts of its own gets a row and a name. So does an element in a row that has more than three brackets open at once, or that would end in more than two. The name is the class of the element, if it has exactly one, and otherwise the name of its function. It gets a number if the name is taken. The build never changes a name that you wrote, so write your own where you know a better one.

The new row stands just above the old one. In a `case` it stays with the pattern that it belongs to. If the element has an [effect](effects.md) and something before it has one too, the order would change. Then the element stays where it is, and the build names the place.

The build also prints [what it rewrote](repairing-a-project.md#what-the-kit-corrects-itself), with an example of each kind from your source.

If closing brackets are missing in one place, the Kit tries each place where they can stand. Here only one place gives a page that the rules allow, because `ul` holds no paragraph:

```aiv
main!Print = Html(lang: "en", title: "Tasks", head: [], before: [], main: card, after: []) |> html.render print
card = html.section([html.ul([html.li("Shelves"), html.li("Boat"), html.p("Two are open")])
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Tasks</title></head><body><main><section><ul><li>Shelves</li><li>Boat</li></ul><p>Two are open</p></section></main></body></html>
```

```built
main!Print = Html(lang: "en", title: "Tasks", head: [], before: [], main: card, after: []) |> html.render print
card =
  ul = [html.li("Shelves"), html.li("Boat")] |> html.ul
  [ul, html.p("Two are open")] |> html.section
```

A `div` holds a paragraph, so there the same mistake has more than one correction. The Kit refuses the program, says what is still open and shows the row for each place:

```aiv
main!Print = Html(lang: "en", title: "Tasks", head: [], before: [], main: card, after: []) |> html.render print
card = html.section([html.div([html.h2("Today"), html.p("Two are open")])
```

```output
P003 · card ends, and [ at 2:21 and html.section( at 2:20 are still open. Their closers are missing.
    With )] after "Today" at 2:47, write card = [html.div(html.h2("Today")), html.p("Two are open")] |> html.section
    With )] after "Two are open" at 2:71, write card = [html.h2("Today"), html.p("Two are open")] |> html.div html.section
```

## Lists of things

`map` builds the rows of a table or the items of a list, as in the guide on [going through a list](going-through-a-list.md). Two dots put them beside what is already there:

```aiv
main!Print = ["Lima", "Quito"] |> page html.render print
page towns =
  items = [html.class("towns"), ..map(towns, item)] |> html.ul
  Html(lang: "en", title: "Towns", head: html.stylesheet("/site.css"), before: [], main: items, after: [])
item town = html.li(town)
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Towns</title><link rel="stylesheet" href="/site.css?v=bb8259175892"></head><body><main><ul class="towns"><li>Lima</li><li>Quito</li></ul></main></body></html>
```

The dots can stand anywhere in the list, so more parts can come after the items.

A parameter without a type that only goes where parts go takes a text, as `town` does in `item town = html.li(town)`. If one caller gives it a part or a list of parts, it takes parts, and every other caller can still give it a text.

## What does not go together

A browser does not read every HTML text as it was written. It closes a paragraph where another one starts, for example, so a paragraph inside a paragraph turns into something else. Aiv refuses a page like that:

```aiv
main!Print = Html(lang: "en", title: "Fares", head: [], before: [], main: note, after: []) |> html.render print
note = [html.text("Note"), html.p("Prices change on Monday")] |> html.p
```

```output
T001 · html.p cannot hold html.p. Take the inner html.p out, or replace the outer html.p with one of these: article, blockquote, div, figure, footer, header, section. html.p takes these parts: a, br, cite, code, em, img, inline, kbd, mark, progress, q, small, span, strong, sub, sup, svg, text, time.
  src/main.aivl:2:66
  | , html.p("Prices change on Monday")] |> html.p
  |                                         ^
```

The message names the two elements and what we can do. With a `div` outside, the page compiles. If one element is missing between the two, the message says which one:

```aiv
main!Print = Html(lang: "en", title: "Towns", head: [], before: [], main: html.ul(html.p("Lima")), after: []) |> html.render print
```

```output
T001 · html.ul cannot hold html.p. Put html.p in html.li.
```

These rules hold however deep an element is:

- `p`, the headings and `pre` take text and inline elements.
- A link takes what the place around it takes, but nothing else that can be pressed: no other link, no form, no button, and nothing that opens, such as a `details`.
- `ul` and `ol` take `li`, and `dl` takes `dt` and `dd`.
- `figcaption` goes in `figure` only. `summary` goes in `details`, and in the [`popover` and the `dialog`](menus-and-dialogs.md) that a button opens.
- `table` takes `caption`, `thead`, `tbody` and `tfoot`. The last three take `tr`, and `tr` takes `th` and `td`.

A name for a part is good for one kind of place. Here `town` stands in a paragraph and in a `div`:

```aiv
main!Print = "Lima" |> page html.render print
page name =
  town = html.text(name)
  Html(lang: "en", title: "Fares", head: [], before: [], main: [html.p([town, html.br]), html.div([town, html.hr])], after: [])
```

```output
T001 · town stands in two kinds of place, and a name inside an equation is good for one. Make town an equation of its own, or write its value in both places.
```

As an equation, `town` can stand in both, because each call finds its own place:

```aiv
main!Print = "Lima" |> page html.render print
page name =
  line = [town(name), html.br] |> html.p
  block = [town(name), html.hr] |> html.div
  Html(lang: "en", title: "Fares", head: [], before: [], main: [line, block], after: [])
town name = html.text(name)
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Fares</title></head><body><main><p>Lima<br></p><div>Lima<hr></div></main></body></html>
```

A string has no place of its own, so `html.p(name)` and `html.div(name)` can stand side by side.

## Strings from data

Text can hold anything. The browser shows it and never reads it as HTML:

```aiv
main!Print = Html(lang: "en", title: "Note", head: [], before: [], main: html.p(note), after: []) |> html.render print
note = "<script>alert(1)</script> & more"
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Note</title></head><body><main><p>&lt;script&gt;alert(1)&lt;/script&gt; &amp; more</p></main></body></html>
```

There is no way around this. The module has no function that takes HTML as a string, and none for a script, a style or an event.

## Addresses

An address that stands in the program is a string, and Aiv checks it before the program runs. It starts with `https://`, `http://`, `mailto:` or `tel:`, with `/` for a file of the folder `static`, or with `#` for an element in the same page. Anything else is refused, because a link that leads nowhere looks like any other link:

```aiv
main!Print = Html(lang: "en", title: "Contact", head: [], before: [], main: html.a("ada@example.org", "Write to us"), after: []) |> html.render print
```

```output
H008 · "ada@example.org" is no address. Write "mailto:ada@example.org".
  src/main.aivl:1:84
  | ct", head: [], before: [], main: html.a("ada@example.org", "Write to us"),
  |                                         ^
```

A string from data is no address, because one such as `javascript:alert(1)` runs code. `html.url` reads it, and its result is a `Result`. So we decide what the page shows if the address is not good:

```aiv
main!Print = Html(lang: "en", title: "Links", head: [], before: [], main: [link("Rules", "https://example.org/rules"), link("Rules", "javascript:alert(1)")], after: []) |> html.render print
link label to = case html.url(to)
  Ok(address) -> html.a(address, label)
  Error(_) -> html.text(label)
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Links</title></head><body><main><a href="https://example.org/rules">Rules</a>Rules</main></body></html>
```

For an `id` from data there is `html.fragment(id)`, and for the name of a file that somebody uploaded `html.path(["uploads", name])`. Both take any string.

The page on [aiv/html](aiv-html.md) describes every element. What a page cannot say yet is in [What you trust and known limits](trust-and-known-limits.md#pages). In the next guide a page gets [menus and dialogs](menus-and-dialogs.md).
