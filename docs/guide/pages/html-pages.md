# HTML pages

In this guide we build a page as a value and turn it into HTML. We see what Aiv refuses in a page, and what happens to its strings and its addresses.

## A page is a value

A page has a language, a title, a head and its content. The type `Html` of the module [aiv/html](aiv-html.md) holds them, and `html.render` writes the HTML:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/html grants=Print
```

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Fares", head: [html.description("What a trip costs")], before: [], main: [html.h1([html.text("Fares")])], after: [])
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Fares</title><meta name="description" content="What a trip costs"></head><body><main><h1>Fares</h1></main></body></html>
```

The function for an element has the name of the element, and it takes one list. A string goes in with `html.text`. The first line of the result, the character set and the width of the screen are always there, so we never write them.

The content goes in `main`, and each page has exactly one `main` element. What stands above it on every page, such as a menu, goes in `before`, and the foot of the page goes in `after`. Both can be empty.

`html.render` has no effects. A program can print the result, and another one can compare it with what it expects.

## Attributes

The attributes `class`, `id` and `lang` stand in the list too, next to the children. The function below takes a town and builds a paragraph with a class. The rule for the class stands in the file `static/site.css` of the project:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/html grants=Print
```

```css
.fare { color: green }
.towns { list-style: none }
```

```aiv
main!Print = Html(lang: "en", title: "Fares", head: [], before: [], main: [fare("Lima", 30)], after: []) |> html.render print
fare town euros = html.p([html.class("fare"), html.strong([html.text(town)]), html.text(f" costs $euros:d euros")])
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Fares</title></head><body><main><p class="fare"><strong>Lima</strong> costs 30 euros</p></main></body></html>
```

A class without a rule changes nothing, and nobody would notice. So Aiv looks for each class in the stylesheets of the folder `static`:

```aiv
main!Print = Html(lang: "en", title: "Fares", head: [], before: [], main: [fare("Lima")], after: []) |> html.render print
fare town = html.p([html.class("fair"), html.text(town)])
```

```output
H009 · The class "fair" does nothing, because static/site.css has no rule for it. Write one, or take the class out.
  src/main.aivl:2:32
  | fare town = html.p([html.class("fair"), html.text(town)])
  |                                ^
```

The class can also come from a `case` or from a parameter, as long as each text for it stands in the program. A class that is made of data is refused, and the message says how to choose one with `case`.

If a string stands in the list by itself, it can only be text. The Kit writes `html.text` around it. A number, or a name that holds an integer, becomes a string first:

```aiv
main!Print = Html(lang: "en", title: "Fares", head: [], before: [], main: [fare("Lima", 30)], after: []) |> html.render print
fare town euros Int = html.p([town, " costs ", euros, " euros"])
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Fares</title></head><body><main><p>Lima costs 30 euros</p></main></body></html>
```

```built
main!Print = Html(lang: "en", title: "Fares", head: [], before: [], main: [fare("Lima", 30)], after: []) |> html.render print
fare town euros = html.p([html.text(town), html.text(" costs "), html.text(f"$euros:d"), html.text(" euros")])
```

A field such as `trip.euros` or a calculation needs a name of its own before it can go in as text, because [a template takes names only](kernel.md#string).

What only one element needs goes before its list. A link needs an address, and an image needs an address and a text for people who do not see it:

```aiv
main!Print = Html(lang: "en", title: "Lima", head: [], before: [], main: [photo, more], after: []) |> html.render print
photo = html.img("https://example.org/lima.webp", Alt("The coast of Lima from the air"), [html.id("coast")])
more = html.p([html.a("https://example.org/towns/lima", [html.text("More about Lima")])])
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Lima</title></head><body><main><img src="https://example.org/lima.webp" alt="The coast of Lima from the air" id="coast"><p><a href="https://example.org/towns/lima">More about Lima</a></p></main></body></html>
```

If the image is there only to look nice, write `Decoration` in place of `Alt`. An image without either of them does not compile, and neither does `Alt("")`.

A `nav` and an `aside` take a name before the list, as in `html.nav("Contents", [...])`. The page does not show it. A screen reader says it, so a person can tell the menu of the site from the contents of an article.

## Lists of things

`map` builds the rows of a table or the items of a list, as in the guide on [going through a list](going-through-a-list.md). Two dots put them beside what is already there:

```aiv
main!Print = ["Lima", "Quito"] |> page html.render print
page towns = Html(lang: "en", title: "Towns", head: [], before: [], main: [html.ul([html.class("towns"), ..map(towns, item)])], after: [])
item town = html.li([html.text(town)])
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Towns</title></head><body><main><ul class="towns"><li>Lima</li><li>Quito</li></ul></main></body></html>
```

The dots can stand anywhere in the list, so more parts can come after the items.

## What does not go together

A browser does not read every HTML text as it was written. It closes a paragraph where another one starts, for example, so a paragraph inside a paragraph turns into something else. Aiv refuses a page like that:

```aiv
main!Print = Html(lang: "en", title: "Fares", head: [], before: [], main: [note], after: []) |> html.render print
note = html.p([html.text("Note"), html.p([html.text("Prices change on Monday")])])
```

```output
T001 · html.p cannot hold html.p. Take the inner html.p out, or replace the outer html.p with one of these: article, blockquote, div, figure, footer, header, section. html.p takes these parts: a, br, cite, code, em, img, kbd, mark, q, small, span, strong, sub, sup, text, time.
  src/main.aivl:2:15
  | note = html.p([html.text("Note"), html.p([html.text("Prices change on Mond
  |               ^
```

The message names the two elements and what we can do. With a `div` outside, the page compiles. If one element is missing between the two, the message says which one:

```aiv
main!Print = Html(lang: "en", title: "Towns", head: [], before: [], main: [html.ul([html.p([html.text("Lima")])])], after: []) |> html.render print
```

```output
T001 · html.ul cannot hold html.p. Put html.p in html.li.
```

These rules hold however deep an element is:

- `p`, the headings and `pre` take text and inline elements.
- A link takes what the place around it takes, but nothing else that can be pressed: no other link, no form, no button and no `details`.
- `ul` and `ol` take `li`, and `dl` takes `dt` and `dd`.
- `figcaption` goes in `figure` only, and `summary` in `details` only.
- `table` takes `caption`, `thead`, `tbody` and `tfoot`. The last three take `tr`, and `tr` takes `th` and `td`.

A name for a part is good for one kind of place. Here `town` stands in a paragraph and in a `div`:

```aiv
main!Print = "Lima" |> page html.render print
page name =
  town = html.text(name)
  Html(lang: "en", title: "Fares", head: [], before: [], main: [html.p([town]), html.div([town])], after: [])
```

```output
T001 · town stands in two kinds of place, and a name inside an equation is good for one. Make town an equation of its own, or write its value in both places.
```

As an equation, `town` can stand in both, because each call finds its own place:

```aiv
main!Print = "Lima" |> page html.render print
page name = Html(lang: "en", title: "Fares", head: [], before: [], main: [html.p([town(name)]), html.div([town(name)])], after: [])
town name = html.text(name)
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Fares</title></head><body><main><p>Lima</p><div>Lima</div></main></body></html>
```

## Strings from data

Text can hold anything. The browser shows it and never reads it as HTML:

```aiv
main!Print = Html(lang: "en", title: "Note", head: [], before: [], main: [html.p([html.text(note)])], after: []) |> html.render print
note = "<script>alert(1)</script> & more"
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Note</title></head><body><main><p>&lt;script&gt;alert(1)&lt;/script&gt; &amp; more</p></main></body></html>
```

There is no way around this. The module has no function that takes HTML as a string, and none for a script, a style or an event.

## Addresses

An address that stands in the program is a string, and Aiv checks it before the program runs. It starts with `https://`, `http://`, `mailto:` or `tel:`, with `/` for a file of the folder `static`, or with `#` for an element in the same page. Anything else is refused, because a link that leads nowhere looks like any other link:

```aiv
main!Print = Html(lang: "en", title: "Contact", head: [], before: [], main: [html.a("ada@example.org", [html.text("Write to us")])], after: []) |> html.render print
```

```output
H008 · "ada@example.org" is no address. Write "mailto:ada@example.org".
  src/main.aivl:1:85
  | t", head: [], before: [], main: [html.a("ada@example.org", [html.text("Wri
  |                                         ^
```

A string from data is no address, because one such as `javascript:alert(1)` runs code. `html.url` reads it, and its result is a `Result`. So we decide what the page shows if the address is not good:

```aiv
main!Print = Html(lang: "en", title: "Links", head: [], before: [], main: [link("Rules", "https://example.org/rules"), link("Rules", "javascript:alert(1)")], after: []) |> html.render print
link label to = case html.url(to)
  Ok(address) -> html.a(address, [html.text(label)])
  Error(_) -> html.text(label)
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Links</title></head><body><main><a href="https://example.org/rules">Rules</a>Rules</main></body></html>
```

For an `id` from data there is `html.fragment(id)`, and for the name of a file that somebody uploaded `html.path(["uploads", name])`. Both take any string.

The page on [aiv/html](aiv-html.md) describes every element. What a page cannot say yet is in [What you trust and known limits](trust-and-known-limits.md#pages). In the next guide we put several pages together into [a site](a-site.md), with links between them.
