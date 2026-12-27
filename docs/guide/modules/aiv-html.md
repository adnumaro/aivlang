# aiv/html

Build a page as a value and write its HTML.

A page is an ordinary value. `render` turns it into a string, which a program can print and compare. The guide on [HTML pages](html-pages.md) builds one step by step, and the one on [a site](a-site.md) links several of them.

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/html grants=Print
```

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Menu", head: [], before: [], main: [html.p([html.id("today"), html.text("Fish & "), html.strong([html.text("chips")])])], after: [])
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Menu</title></head><body><main><p id="today">Fish &amp; <strong>chips</strong></p></main></body></html>
```

An element has the name that it has in HTML and takes one list. The children stand in that list, and so do the attributes `class`, `id` and `lang`. `nav` and `aside` take a name before the list. `br` and `hr` take no list, so they have no attributes.

What people ask from a page has a guide of its own, [Forms and acts](forms-and-acts.md). In the signatures below, `Page` and `Act` are the types of your program with those names, and `ActOrPage` stands for both.

This module works on Erlang. The Kits for [browser clients](browser-clients.md) and [Linux ARM64](linux-arm64.md) refuse a program that uses it.

The examples below use a module of our own, `show`. `show.part` gives the HTML of one part, and `show.takes` says whether `url` accepts a string, and `show.pictures` gives the links to uploaded pictures:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/html,show calls=show.part,show.pictures,show.takes grants=Print
aivk form modules/show exports=part,pictures,takes imports=aiv/html,aiv/json
```

```css
.lead, .wide { margin: 0 }
```

```aiv show
part one = Html(lang: "en", title: "", head: [], before: [], main: [one], after: []) |> html.render after("<main>") before("</main>")
after text mark = case json.split(text, mark)
  [_, rest] -> rest
  _ -> text
before text mark = case json.split(text, mark)
  [first, ..] -> first
  _ -> text
pictures names = map(names, picture)
picture name = html.path(["uploads", name]), [] |> html.a part
takes text = case html.url(text)
  Ok(_) -> True
  Error(_) -> False
```

## Types

### Alt

What takes the place of an image for somebody who does not see it.

`Alt("A boat at anchor")` is a text. `Decoration` says that the image adds nothing to the page, and then a screen reader skips it. `Alt` needs a word in its text:

```aiv
main!Print = html.img("https://example.org/boat.png", Alt(""), []) |> show.part print
```

```output
T001 · Alt needs the words that a person hears in place of the image. Write them, or write Decoration if the image adds nothing to the page.
```

A text from data can still be blank. Then `render` writes no `alt`, because the image is not decoration and nobody has said what it shows.

### Choice

One of the values that a person can choose, with its words. `option` builds one.

### Done

What a person gets after an act. `done` and `go` build one.

### Field

A field of what a form asks.

Only the function of a form gets one, so no control can stand without its form or name a field that does not exist. `value` is the type of the field.

### Head

Something that belongs in the `head` of the document. `stylesheet` and `description` build one.

### Html

A whole document. It is the only thing that `render` takes.

`lang` is its language, such as `"en"`, and `title` is its title. The body has what `before` holds, then one `main` element with what `main` holds, and then what `after` holds. No function makes a `main` element, so a page has exactly one. An attribute in the list of `main` belongs to that element, and one in `before` or `after` to the `body`. A page without one of them does not compile. The types do not see whether `lang` is the code of a language or whether `title` says anything. [`aivk judge`](judging-a-page.md) does.

### Node

A text, an element or an attribute.

Aiv knows where each part may stand, and checks it. The signature does not show that. `aivk teach --library=html` and `aivk describe` say it in words, such as `html.ol ul take html.li`, and so does the message about a part in the wrong place. A header does not need this type, and `aivk build` takes it out.

A type of your own that holds a part takes the type of the part as a variable. Read its fields with `case`:

```aiv
Tab(part) = Tab(title String, body List(part))
main!Print = Tab(title: "Fares", body: [html.p([html.text("From 30 euros")])]) |> tab show.part print
tab one = case one
  Tab(title, body) -> html.section([html.h2([html.text(title)]), ..body])
```

```output
<section><h2>Fares</h2><p>From 30 euros</p></section>
```

### Refusal

Why an act was refused, in words for a person. `wrong` and `refused` build one.

### Secret

What a person signs in with. Only `password` takes a field of this type, and no act can have one.

### Trouble

What the Kit finds wrong in a form before the program gets an act, and an answer that never arrives.

- `Empty`: a field that has to be filled has no word in it.
- `NoNumber`: the text is no whole number.
- `NoDay`: the text is no day of the calendar.
- `NoChoice`: nobody chose one of the values.
- `Stale`: the form comes from a page that is out of date.
- `SentBefore`: the form was sent before, and comes again with something else in it.
- `Unknown`: no answer came, so nobody knows whether the act was done.

### Url

An address, for a link, an image or a stylesheet.

Two other values can stand wherever a function or a field takes a `Url`, and Aiv turns them into one. The first is [a page of the program](a-site.md#one-type-lists-the-pages), a value of its type `Page`. The second is a string that stands in the program, such as `"https://example.org"`, `"mailto:ada@example.org"`, `"/boat.png"` for the file `static/boat.png` or `"#top"`. Aiv checks it before the program runs, and refuses one that leads nowhere. Both can also stand beside a list of `Url` values, as in `["#top", ..more]`. For a string from data there are `url`, `path` and `fragment`.

## Functions

### a

A link to an address, around its children.

It takes what its own place takes, but no other link. In a `p` it holds text and inline elements, and in a `div` it can hold a heading or a whole card.

```values
show.part(html.a("https://example.org/", [html.text("Prices")])) == "<a href=\"https://example.org/\">Prices</a>"
```

### article

An `article`, a part that makes sense on its own, such as a post.

It takes text and any element that is no part of a list, a table or a figure.

### aside

An `aside`, for something beside the main text.

The first value is the name that a person hears for it. It works as in [`nav`](#nav).

It takes text and any element that is no part of a list, a table or a figure.

### at

The place with this `id` in another page or file.

```values
show.part(html.a(html.at("https://example.org/rules", "part 2"), [])) == "<a href=\"https://example.org/rules#part%202\"></a>"
```

### autocomplete

Says what a control asks about a person, such as `"email"` or `"postal-code"`, so that a browser can offer it.

The words are those of the HTML standard, and [`aivk judge`](judging-a-page.md) refuses others. With `"email"`, `"tel"` and `"url"` a phone shows the keys for it.

### blockquote

A `blockquote`, for a long quote.

It takes text and any element that is no part of a list, a table or a figure.

### br

A `br`, a line break. It is a value and has no parentheses.

### button

A button that asks an act. It is a whole form.

It takes text and inline elements. Inside a form there is [`submit`](#submit).

### caption

The `caption` of a table.

It takes text, inline elements and links.

### checkbox

A box to tick, for a Boolean.

The last value is the list of its settings, as for every control. It can hold `hint`, `autocomplete` and `signed`, and `class`, `id` and `lang` for the part around the control.

### checkboxes

Several boxes, for a list of the values that a person ticks.

### choose

A button of a form that fills a field with a value, for a form with several buttons.

### cite

A `cite`, the title of a work.

It takes text, inline elements and links.

### class

Gives one or more classes to the element whose list it stands in.

With several of them in one list, the element has all the classes. An empty string adds none. Each class needs a rule in a stylesheet of the folder `static`, and each text for it stands in the program, also in the rows of a `case` or as the value of a parameter. Aiv refuses a class without a rule and one that is made of data.

```values
show.part(html.p([html.class("lead"), html.class("wide")])) == "<p class=\"lead wide\"></p>"
```

### code

A `code`, a piece of code. Inside a `pre` it keeps its lines.

It takes text, inline elements and links.

### date

A control for a [`Day`](aiv-day.md#day-type).

### dd

A `dd`, the description of a term in a `dl`.

It takes text and any element that is no part of a list, a table or a figure.

### description

A short description of the page, for search engines. It goes in the `head` of the document.

### div

A `div`, a group without a meaning of its own.

It takes text and any element that is no part of a list, a table or a figure.

### dl

A `dl`, a list of terms and their descriptions. It takes `dt` and `dd`.

### done

The page and the words after an act that changed something.

### dt

A `dt`, a term of a `dl`.

It takes text, inline elements and links.

### em

An `em`, for words that you stress.

It takes text, inline elements and links.

### figcaption

A `figcaption`, the caption of a `figure`. It goes in no other element.

It takes text and any element that is no part of a list, a table or a figure.

### figure

A `figure`, for an image, a listing or a quote with its caption.

It takes text, `figcaption` and any element that is no part of a list or a table.

### footer

A `footer`, for the end of the page or of a part of it.

It takes text and any element that is no part of a list, a table or a figure.

### form

A form for an act, or for the state of a page.

The second value is the name of a function, which gets the fields of the first one in their order. The guide on [forms and acts](forms-and-acts.md#a-form-and-a-button) explains it.

### fragment

The address of the element with this id in the same page.

```values
show.part(html.a(html.fragment("the end"), [])) == "<a href=\"#the%20end\"></a>"
```

### go

The page after an act that changed nothing.

### h1

An `h1`, a heading of level 1.

It takes text, inline elements and links.

### h2

An `h2`, a heading of level 2.

It takes text, inline elements and links.

### h3

An `h3`, a heading of level 3.

It takes text, inline elements and links.

### h4

An `h4`, a heading of level 4.

It takes text, inline elements and links.

### h5

An `h5`, a heading of level 5.

It takes text, inline elements and links.

### h6

An `h6`, a heading of level 6.

It takes text, inline elements and links.

### header

A `header`, for the start of the page or of a part of it.

It takes text and any element that is no part of a list, a table or a figure.

### hint

A short text that helps with a control. A screen reader says it with the control.

### hr

An `hr`, a line between two parts of a text. It is a value and has no parentheses.

### id

Writes the attribute `id` on the element whose list it stands in.

Every element that takes a list can have one. If one list has several, the last one counts, and an empty string writes no attribute. [`aivk judge`](judging-a-page.md) refuses a page in which two elements have the same id.

```values
show.part(html.p([html.id("fares")])) == "<p id=\"fares\"></p>"
show.part(html.p([html.id("a"), html.id("b")])) == "<p id=\"b\"></p>"
show.part(html.p([html.id("")])) == "<p></p>"
```

### img

An image, with its address, what takes its place and its attributes.

The list takes `class`, `id` and `lang` only.

```values
show.part(html.img("https://example.org/boat.png", Alt("A boat"), [])) == "<img src=\"https://example.org/boat.png\" alt=\"A boat\">"
show.part(html.img("https://example.org/line.png", Decoration, [])) == "<img src=\"https://example.org/line.png\" alt=\"\">"
```

### input

A control for a line of text.

The second value is its label, which stands beside it.

### kbd

A `kbd`, for keys that somebody presses.

It takes text, inline elements and links.

### lang

Says that the text of this element is in another language than the page.

If one list has several, the last one counts.

### li

An `li`, an item of a `ul` or an `ol`.

It takes text and any element that is no part of a list, a table or a figure.

### mark

A `mark`, for words that stand out.

It takes text, inline elements and links.

### nav

A `nav`, for a group of links.

The first value is the name that a person hears for it, so that they can tell two of them apart. The page does not show it. `html.nav("", [...])` does not compile, and a blank name from data leaves the attribute out.

It takes text and any element that is no part of a list, a table or a figure.

```values
show.part(html.nav("Contents", [html.class("wide")])) == "<nav aria-label=\"Contents\" class=\"wide\"></nav>"
```

### number

A control for a whole number.

A phone shows the keys for digits, which can lack a minus. Give it [`signed`](#signed) if a number can be negative.

### ol

An `ol`, a list with an order. It takes `li`.

### option

One value of a `select`, of `radios` or of `checkboxes`, with its words.

### p

A `p`, a paragraph.

It takes text, inline elements and links.

### password

The control for what a person signs in with. The page never shows it again.

### path

The address of something in this site that is no page and that data names, such as a picture that somebody uploaded.

Each string is one part of the address and stays in its folder, whatever characters it has. A part that is empty, `.` or `..` gets a `~`, because a browser would leave the folder there. Aiv does not know whether the address leads to something. For [a page](a-site.md#one-type-lists-the-pages) or a file of the folder `static` there is a shorter way that it checks, and the Kit writes that one if the program names all parts.

```values
show.pictures(["a/b?.png", ".."]) == ["<a href=\"/uploads/a%2Fb%3F.png\"></a>", "<a href=\"/uploads/~..\"></a>"]
```

### pre

A `pre`, which keeps the spaces and the lines of its text.

It takes text, inline elements and links. A browser drops a line break right after `<pre>`, so `render` writes one of its own and the text stays whole.

```values
show.part(html.pre([html.text("a\n  b")])) == "<pre>\na\n  b</pre>"
```

### q

A `q`, a short quote. The browser adds the quotation marks.

It takes text, inline elements and links.

### radios

Several values of which a person chooses one, all of them on the screen.

### refused

Words about the whole form, for an act that was refused.

### render

Writes the HTML of a document, with its type, its character set and the width of the screen.

It accepts every page that compiles. The result has no line break at the end. The time that it needs grows with the length of the result.

### section

A `section`, a part of the page with a heading.

It takes text and any element that is no part of a list, a table or a figure.

### select

Several values of which a person chooses one, in a list that opens.

If the value at the start is none of them, nothing is chosen. The choices from data do not limit what somebody can send, so the rule of the service has to decide.

### sign_in

The form for signing in.

The first value has the words for a key that nobody has. The second is the name of a function, which gets one field for `password`. A [service](forms-and-acts.md#signing-in) shows the form only to somebody who has not signed in.

### sign_out

The button for signing out. A service shows it only to somebody who has signed in.

### signed

Says that a number can be negative, so a phone shows all its keys. It is a value and has no parentheses.

### small

A `small`, for the small print.

It takes text, inline elements and links.

### span

A `span`, a piece of a line without a meaning of its own.

It takes text, inline elements and links.

### strong

A `strong`, for words that matter.

It takes text, inline elements and links.

### stylesheet

Loads a file with CSS, such as `"/site.css"` for the file `static/site.css`. It goes in the `head` of the document.

### sub

A `sub`, for text below the line.

It takes text, inline elements and links.

### submit

The button that sends a form.

It takes text and inline elements.

### sup

A `sup`, for text above the line.

It takes text, inline elements and links.

### table

A `table`. It takes `caption`, `thead`, `tbody` and `tfoot`, and no `tr` of its own.

### tbody

A `tbody`, the rows with the data. It takes `tr`.

### td

A `td`, a cell of a table.

It takes text and any element that is no part of a list, a table or a figure.

### text

A string as text.

Whatever the string holds, the browser shows it and never reads it as HTML. If a string stands in a list by itself, `aivk build` writes `html.text` around it. The only character that changes is U+0000, which no page can hold. It becomes U+FFFD.

```values
show.part(html.text("<b> & \"")) == "&lt;b&gt; &amp; &quot;"
```

### textarea

A control for a text of several lines.

### tfoot

A `tfoot`, the rows at the end of a table. It takes `tr`.

### th

A `th`, a cell that names its column or its row.

In a `thead` it names the column, and in a `tbody` or a `tfoot` the row. `render` writes that as the attribute `scope`, because a browser that has to guess is sometimes wrong.

It takes text and any element that is no part of a list, a table or a figure.

```values
show.part(html.table([html.thead([html.tr([html.th([])])])])) == "<table><thead><tr><th scope=\"col\"></th></tr></thead></table>"
```

### thead

A `thead`, the rows with the names of the columns. It takes `tr`.

### tr

A `tr`, a row of a table. It takes `th` and `td`.

### ul

A `ul`, a list without an order. It takes `li`.

### url

Reads an address from a string, or returns `Error(Nil)`.

It accepts an address that starts with `https://` or `http://` and the name of a server, `mailto:`, `tel:`, a single `/` or `#`. It refuses every other scheme, such as `javascript:`, and an address with a space, a control character, a quote, a backslash or a user name before the server. A few of the addresses that it accepts lead nowhere, such as one with a port that is too high.

```values
show.takes("https://example.org/a?b=c")
!show.takes("javascript:alert(1)")
!show.takes("//example.org")
!show.takes("example.org")
```

### wrong

Words for a field, for an act that was refused.

The field is a string that stands in the program. Aiv refuses the name of a field that the act does not have.
