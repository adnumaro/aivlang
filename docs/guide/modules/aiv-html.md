# aiv/html

Build a page as a value and write its HTML.

A page is an ordinary value. `render` turns it into a string, which a program can print and compare. The guide on [HTML pages](html-pages.md) builds one step by step, and the one on [a site](a-site.md) links several of them.

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/html grants=Print
```

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Menu", head: [], before: [], main: today, after: [])
today = [html.id("today"), html.text("Fish & "), html.strong("chips")] |> html.p
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Menu</title></head><body><main><p id="today">Fish &amp; <strong>chips</strong></p></main></body></html>
```

An element has the name that it has in HTML and takes its parts in one list. The children stand in that list, and so do the attributes `class`, `id` and `lang`, and [`data`](#data). A single part, or a single string, stands without the list, as in `html.h1("Menu")`. The same holds wherever a function of the program or a field of `Html` takes a list of parts. `nav` and `aside` take a name before the list, `details`, `popover` and `dialog` a `summary`, and `time` a day. `br` and `hr` take no list, so they have no attributes.

What people ask from a page has a guide of its own, [Forms and acts](forms-and-acts.md). The end of this page has a form with [each control](#controls). In the signatures below, `Page`, `Act` and `Look` are types of your program. `ActOrPage` stands for either an act or a page.

This module works on Erlang. The Kits for [browser clients](browser-clients.md) and [Linux ARM64](linux-arm64.md) refuse a program that uses it.

The examples below use a module of our own, `show`:

- `show.part` gives the HTML of one part.
- `show.head` gives what a page adds to its `head`.
- `show.takes` says whether `url` accepts a string.
- `show.pictures` gives the links to uploaded pictures.

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/day,aiv/html,show calls=show.head,show.part,show.pictures,show.takes grants=Print
aivk form modules/show exports=head,part,pictures,takes imports=aiv/html,aiv/json
```

```css
.lead, .wide, [data-part] { margin: 0 }
```

```aiv show
head page = page |> html.render after("</title>") before("</head>")
part one = Html(lang: "en", title: "", head: html.stylesheet("/site.css"), before: [], main: [one], after: []) |> html.render after("<main>") before("</main>")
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

### Case

What a page has to say, for `aivk judge`. `expect` builds one, and the guide on [cases of a page](cases-of-a-page.md) shows how to write it.

### Choice

One of the values that a person can choose, with its words. `option` builds one.

### Done

What a person gets after an act. `done` and `go` build one.

### Field

A field of what a form asks.

Only the function of a form gets one, so no control can stand without its form or name a field that does not exist. `value` is the type of the field.

### Head

Something that belongs in the `head` of the document. `stylesheet`, `description`, `icon` and `preview` build one.

### Html

A whole document. It is the only thing that `render` takes.

`lang` is its language, such as `"en"`, and `title` is its title. The body has what `before` holds, then one `main` element with what `main` holds, and then what `after` holds. No function makes a `main` element, so a page has exactly one. An attribute in the list of `main` belongs to that element, and one in `before` or `after` to the `body`. A page without one of them does not compile. The types do not see whether `lang` is the code of a language or whether `title` says anything. [`aivk judge`](judging-a-page.md) does.

### Node

A text, an element or an attribute.

Aiv knows where each part may stand, and checks it. The signature does not show that. `aivk teach --library=html` and `aivk describe` say it in words, such as `html.ol ul take html.li`, and so does the message about a part in the wrong place. A header does not need this type, and `aivk build` takes it out.

A type of your own that holds a part takes the type of the part as a variable. Read its fields with `case`:

```aiv
Tab(part) = Tab(title String, body List(part))
main!Print = Tab(title: "Fares", body: [html.p("From 30 euros")]) |> tab show.part print
tab one = case one
  Tab(title, body) -> [html.h2(title), ..body] |> html.section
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

It takes what its own place takes, but nothing else that can be pressed: no other link, no form, no button, no `details`, no `popover` and no `dialog`. In a `p` it holds text and inline elements, and in a `div` it can hold a heading or a whole card.

```values
show.part(html.a("https://example.org/", "Prices")) == "<a href=\"https://example.org/\">Prices</a>"
```

### after_done

The page that a person gets after an act that was done, for a case. The words of `done` go to the [page message](#page-message), as they do in a service.

The first value is the page that comes next. With `go`, which has no words, it stays as it is.

### after_refused

The page that a person gets after an act that was refused, for a case. The form of this act comes back with what the act holds, as if somebody had typed it, and with the words of `wrong` or `refused`.

Of several forms it is the one with the same fixed values, such as the key of a record. If the page has no form or button for this act, the words go to the [page message](#page-message).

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

A box to tick, for a Boolean, without its label. `checkbox` of [aiv/ui](aiv-ui.md#checkbox) is the whole field, and this is its control alone.

The last value is the list of its settings, as for every control. It can hold [`hint`](#hint), [`placeholder`](#placeholder), [`autocomplete`](#autocomplete) and [`signed`](#signed), and `class`, `id`, `lang` and `data` for the control itself.

### checkboxes

The box around several boxes to tick, for a list of the values that a person ticks. `checkboxes` of [aiv/ui](aiv-ui.md#checkboxes) is the whole field, and this is its control alone.

The third value is the list of what stands in it: each [`choice`](#choice), the [label](#label-for) and any other part.

### choice

One of the values of `radios` or `checkboxes`, with what shows for it, as in `html.choice(Small, "Small")`.

A person can press the whole of it, so it can hold an icon or an image and holds no link. It stands anywhere in the list of its group, also in an `li` or a `div`.

### choose

A button of a form that fills a field with a value, for a form with several buttons.

`html.choose(view, Map, "Show a map")` takes the field, the value and what the button shows. It has no settings.

### circle

A circle in a [drawing](#svg), as in `html.circle(8.0, 8.0, 6.5)`: how far its middle is from the left and from the top, and its radius.

### cite

A `cite`, the title of a work.

It takes text, inline elements and links.

### class

Gives one or more classes to the element whose list it stands in.

With several of them in one list, the element has all the classes. An empty string adds none. Each class needs [a nonempty rule](html-pages.md#attributes) in a stylesheet the page loads from `static`. Each name stands in the program, also in the rows of a `case` or as the value of a parameter. Aiv refuses a class made from data. Names that begin with `aiv-` belong to the Kit.

```values
show.part(html.p([html.class("lead"), html.class("wide")])) == "<p class=\"lead wide\"></p>"
```

### code

A `code`, a piece of code. Inside a `pre` it keeps its lines.

It takes text, inline elements and links.

### close

A button that closes the [`popover`](#popover) or the [`dialog`](#dialog) that it stands in, as in `html.close("Not yet")`.

It can stand anywhere in their list, however deep, and in a form there too. It sends nothing. Aiv refuses it in any other place.

It takes text and inline elements.

### colspan

Lets a cell go over several columns.

It stands in the list of a `th` or a `td`, and it goes nowhere else. A number below 2 writes nothing, because every cell has one column. If one list has several, the last one counts. [`aivk judge`](judging-a-page.md) counts the columns and refuses a table whose rows do not have the same number.

```values
show.part(html.table(html.tbody(html.tr(html.td([html.colspan(2), html.text("Closed")]))))) == "<table><tbody><tr><td colspan=\"2\">Closed</td></tr></tbody></table>"
```

### current

Whether a link is the chosen one of several, as in `html.current(sort == Due)`. It goes in the list of an [`a`](#a) only.

With `False` it writes nothing. A person who hears the page gets the word "current" with the link.

### data

A value that a stylesheet reads. It goes in the list of any element.

```values
show.part(html.p([html.data("part", "62"), html.text("62 of 100")])) == "<p data-part=\"62\">62 of 100</p>"
```

The rule reads it with `attr(data-part type(<number>), 0)` or finds it with `[data-part]`. The name has lowercase letters, digits and `-`, and it stands in the source. Names that begin with `aiv` belong to the Kit. Aiv refuses a name that no stylesheet of the page reads. See [Icons, states and values](icons-and-states.md#a-value-for-the-stylesheet).

### date

The control for a [`Day`](aiv-day.md#day-type), without its label. `date` of [aiv/ui](aiv-ui.md#date) is the whole field, and this is its control alone.

The day can go into [the state of a page](a-site.md#the-state-of-a-page), as in a search, and not into a record: a record keeps a day as text for now.

### dd

A `dd`, the description of a term in a `dl`.

It takes text and any element that is no part of a list, a table or a figure.

### description

A short description of the page, for search engines. It goes in the `head` of the document.

### details

A `details`, a part that a person opens and closes.

The first value is its `summary`, which always shows. Every `details` has exactly one, and it comes before the list. It starts closed. The Kit opens it to show a refused form, a field with an error or the message of the page or form. It cannot stand in a link.

The list takes text and any element that is no part of a list, a table or a figure.

```values
show.part(html.details(html.summary("Who pays?"), html.p("The sender"))) == "<details><summary>Who pays?</summary><p>The sender</p></details>"
```

If a page has several of them, [`aivk judge`](judging-a-page.md) asks for an `html.id` in the list of each. With it the script of the Kit knows which one a person has opened when the page changes. With the same [`name`](#name) at most one of them is open.

### dialog

A button, and a `dialog` that it opens over the page.

The first value is a `summary`, which becomes the button and gives the dialog its name. While the dialog is open, nothing behind it can be pressed. It closes by an [`html.close`](#close), by the Escape key and after an act from it. [`aivk judge`](judging-a-page.md) refuses one without an `html.close`. It goes where a `details` goes.

The list takes text and any element that is no part of a list, a table or a figure, and `close`.

```values
show.part(html.dialog(html.summary("Rules"), [html.id("rules"), html.close("Close")])) == "<button type=\"button\" commandfor=\"rules\" command=\"show-modal\" popovertarget=\"rules\">Rules</button><dialog popover=\"\" closedby=\"any\" aria-label=\"Rules\" id=\"rules\"><button type=\"button\" commandfor=\"rules\" command=\"close\" popovertarget=\"rules\" popovertargetaction=\"hide\">Close</button></dialog>"
```

Without an `html.id` the Kit writes one. See [Menus and dialogs](menus-and-dialogs.md).

### disabled

Whether nobody can press a button now, as in `html.disabled(full)`. It goes in the list of [`button`](#button), [`submit`](#submit) and [`choose`](#choose).

With `False` it writes nothing. A `button` that is out of use keeps its words and loses its act, so nobody can send it.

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

### error_for

Says where the words about a mistake in a field show, with the parts that stand before them, as in `html.error_for(title, html.class("error"))`.

It shows only while something is wrong with the field, and holds no control. Without it the words go to the [alert for the whole form](#form-error).

In a [`local_form`](#local-form) nobody answers, so its parts are the words, and they are always in the page. The stylesheet shows them for a wrong field.

### expect

Says what a person has to hear on a page. An equation without parameters that calls it is a case, and [`aivk judge`](cases-of-a-page.md) holds it.

Each line has a role and a name, as `heard` writes them, and one more space puts it inside the line above. `no` in front says that nobody hears it, `text` finds whole words in any part, and `item` a part of a list or a table with these words. Aiv refuses a line of the source that no page could have.

### fieldset

Fields of a form that belong together, under a [`legend`](#legend) that shows. A person hears the legend with them.

`html.legend("Your details"), [...] |> html.fieldset` stands in the list of a form and takes what the form takes. Use [`group`](#group) for a name that only a listener needs, or outside a form.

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

### form_error

Places the alert for the whole form, as in `[ui.input(title, "Title", []), html.form_error, html.submit("Rename")]`. It stands where a paragraph can go in a `form` or `sign_in`. Without an alert it writes nothing.

The alert gets the focus. If the form has no `form_error` or has several, the alert appears once at the start of the form.

### fragment

The address of the element with this id in the same page.

```values
show.part(html.a(html.fragment("the end"), [])) == "<a href=\"#the%20end\"></a>"
```

### g

Several shapes of a [drawing](#svg) with one class.

It takes `shape`, `circle`, `rect` and `g`.

### go

The page after an act that changed nothing.

### group

Parts that belong together, with a name that a person hears, as in `html.group("Days", [...])`.

The name stands before the list, as in `nav`. The page does not show it. It is a `section` with the role of a group.

It takes text and any element that is no part of a list, a table or a figure.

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

### heard

What a person hears who does not see the page: the lines that [`aivk judge --tree`](judging-a-page.md#what-a-person-gets) prints.

The time that it needs grows with the length of the page.

```values
html.heard(Html(lang: "en", title: "Fares", head: [], before: [], main: html.h1("Fares"), after: [])) == "page Fares\n language en\n main\n  heading 1 Fares"
```

### hint

A short text that helps with a control. It is one of the settings of the control, as in `ui.input(title, "Title", html.hint("At most 80 letters"))`. A screen reader says it with the control.

### hint_for

Says where the hint of a field shows, with the parts that stand before it, as in `html.hint_for(title, [])`.

The words of the hint are those of [`hint`](#hint). A field without them shows nothing here. It holds no control.

### hr

An `hr`, a line between two parts of a text. It is a value and has no parentheses.

### icon

The small image of the site, which a browser shows in its tab. It goes in the `head` of the document, as in `html.icon("/icon.svg")` for the file `static/icon.svg`. An icon of another site needs [that site in the contract](serving-a-site.md#images-of-another-site), as an image does.

### id

Writes the attribute `id` on the element whose list it stands in.

Every element that takes a list can have one. If one list has several, the last one counts, and an empty string writes no attribute. [`aivk judge`](judging-a-page.md) refuses a page in which two elements have the same id.

```values
show.part(html.p(html.id("fares"))) == "<p id=\"fares\"></p>"
show.part(html.p([html.id("a"), html.id("b")])) == "<p id=\"b\"></p>"
show.part(html.p(html.id(""))) == "<p></p>"
```

### img

An image, with its address, what takes its place and its attributes.

The list takes `size`, `lazy`, `class`, `id` and `lang`. In a site the image is a file of the folder `static`, or it comes from another site that [the contract lists](serving-a-site.md#images-of-another-site).

```values
show.part(html.img("https://example.org/boat.png", Alt("A boat"), [])) == "<img src=\"https://example.org/boat.png\" alt=\"A boat\">"
show.part(html.img("https://example.org/line.png", Decoration, [])) == "<img src=\"https://example.org/line.png\" alt=\"\">"
```

### inline

The drawing of an SVG file in the page itself, with its address, the words for a listener and its attributes, as in `html.inline("/boat.svg", Alt("A boat"), html.class("art"))`.

The source names a file of `static`. The Kit reads it, checks it and writes it anew with ids of its own. It takes shapes, gradients, patterns, masks and filters. A script, a link, an animation, a text, an address outside the file and anything that the Kit does not know give [`H016`](diagnostics.md#h016). So does a drawing whose masks, clips, patterns and filters make a browser draw [more than 10,000 parts](icons-and-states.md#a-drawing-from-a-file). Without a [`size`](#size) the drawing has the one of the file or of the stylesheet. [Icons, states and values](icons-and-states.md#a-drawing-from-a-file) shows one.

### input

The control for a line of text, without its label. `input` of [aiv/ui](aiv-ui.md#input) is the whole field, and this is its control alone.

The second value is the label. A person who hears the page gets it from the control, and [`label_for`](#label-for) shows it.

### kbd

A `kbd`, for keys that somebody presses.

It takes text, inline elements and links.

### label

The words for a link or a button that shows only an icon, a sign or too few words, as in `html.label("Rename Boat")`. It goes in the list of `a`, `button`, `submit`, `choose`, `close`, `summary` and `sign_out`.

A person hears it in place of what shows. So [`aivk judge`](judging-a-page.md) refuses a label without the words that show. A control has its label as a value of its own.

### label_for

Says where the label of a field shows, with the parts that stand before it, as in `html.label_for(title, html.class("name"))`.

The words are the second value of the control, and a press on them goes to the control. It holds no link.

### lang

Says that the text of this element is in another language than the page.

If one list has several, the last one counts.

### lazy

Loads an image only when it comes near the part of the page that a person sees. It is a value and has no parentheses.

It stands in the list of an `img`. Give such an image its `size`, so that the page does not move when it arrives. On a page with a [local form](#local-form), the Kit loads every image with the page. A choice in the form can then reveal it without asking for it.

```values
show.part(html.img("https://example.org/boat.png", Decoration, [html.size(640, 480), html.lazy])) == "<img src=\"https://example.org/boat.png\" alt=\"\" width=\"640\" height=\"480\" loading=\"lazy\">"
```

### legend

The title of a [`fieldset`](#fieldset), which stands before its list. It takes text and inline elements.

### li

An `li`, an item of a `ul` or an `ol`.

It takes text and any element that is no part of a list, a table or a figure.

### local_form

A form that stays in the browser, as in `html.local_form(Slip(name: _, email: _), filling)`. It has no address, so submitting it sends nothing, and no Aiv code gets its fields.

The first value has a type of the program with a control for each field. The second is the name of a function, as in [`form`](#form). The browser refuses an empty or wrong field, and each such field needs its words in an [`error_for`](#error-for). A local form in a `dialog`, a field without words and a button with a value give [`Y029`](diagnostics.md#y029). [What stays in the browser](what-stays-in-the-browser.md) builds one. The Kit [embeds pictures and fonts](what-stays-in-the-browser.md#what-the-site-can-still-learn) in the stylesheets of that page.

### look

Gives a look to the element whose list it stands in, as in `[html.look(Cover), html.text("Workshops")] |> html.h1`.

The value belongs to the type `Look` of the module whose form is in `contracts/looks/`. Put `html.stylesheet("/look.css")` in the head of the page. See [how to describe each look](aiv-style.md#measure-every-pair).

Two calls with the same value of `Look` give equal parts. Give each element at most one look. The judge points to an element with two looks even if they are equal. To combine two looks, give the combination a name in `Look` and a row in `dress`. An element can still have [classes](#class) of its own.

### mark

A `mark`, for words that stand out.

It takes text, inline elements and links.

### name

The group of a [`details`](#details). It goes in the list of a `details` only.

```values
show.part(html.details(html.summary("Who pays?"), [html.name("rent"), html.text("The sender")])) == "<details name=\"rent\"><summary>Who pays?</summary>The sender</details>"
```

Of all `details` with one name in a page at most one is open. When somebody opens another one, the browser closes it.

### named_by

Names a part of the page by the text of one element, usually its heading. Give the element a unique `id` without spaces. A person who jumps from part to part hears it.

It goes in the list of a `section`, an `article` or a form, or of the `header` or the `footer` of the page. `nav`, `aside` and `group` take their name first. Anywhere else, or without words at that `id`, the judge refuses it with [`Y007`](diagnostics.md#y007).

```values
show.part(html.section([html.named_by("news"), html.h2([html.id("news"), html.text("News")])])) == "<section aria-labelledby=\"news\"><h2 id=\"news\">News</h2></section>"
```

### nav

A `nav`, for a group of links.

The first value is the name that a person hears for it, so that they can tell two of them apart. The page does not show it. `html.nav("", [...])` does not compile, and a blank name from data leaves the attribute out.

It takes text and any element that is no part of a list, a table or a figure.

```values
show.part(html.nav("Contents", html.class("wide"))) == "<nav aria-label=\"Contents\" class=\"wide\"></nav>"
```

### number

The control for a whole number, without its label. `number` of [aiv/ui](aiv-ui.md#number) is the whole field, and this is its control alone.

### ol

An `ol`, a list with an order. It takes `li`.

### option

One value of a `select`, with its words, as in `html.option(Small, "Small")`. A browser shows nothing but a text there. `radios` and `checkboxes` take [`choice`](#choice).

### optional

Holds parts that show only if the field can stay empty, as in `html.optional(notes, "Optional")`.

A field can stay empty if [its type](forms-and-acts.md#which-fields-can-stay-empty) says so.

### output

A text that a screen reader says when it is another one on the next page, such as the number of results.

It takes text and inline elements. It goes where a `div` goes, and not in a line, a heading, a link or a button.

### p

A `p`, a paragraph.

It takes text, inline elements and links.

### page_message

Places the message of the page, as in `[html.h1(title), html.page_message, ..parts]`. It can stand in `before`, `main` or `after`, outside a form or link. Without a message it writes nothing.

The words of `done` have the role `status`. A refusal without a matching form or button has the role `alert`. The message gets the focus and appears once at the start of `main` if the page has no `page_message` or has several.

### password

The control for what a person signs in with, without its label. `password` of [aiv/ui](aiv-ui.md#password) is the whole field, and this is its control alone.

### path

The address of something in this site that is no page and that data names, such as a picture that somebody uploaded.

Each string is one part of the address and stays in its folder, whatever characters it has. A part that is empty, `.` or `..` gets a `~`, because a browser would leave the folder there. Aiv does not know whether the address leads to something. For [a page](a-site.md#one-type-lists-the-pages) or a file of the folder `static` there is a shorter way that it checks, and the Kit writes that one if the program names all parts.

```values
show.pictures(["a/b?.png", ".."]) == ["<a href=\"/uploads/a%2Fb%3F.png\"></a>", "<a href=\"/uploads/~..\"></a>"]
```

### placeholder

An example that an empty field shows, as in `ui.input(words, "Words", html.placeholder("Lights on the coast"))`. It goes in the settings of `input`, `textarea` and `number`.

It goes away as soon as somebody types, so what they need to know stands in the label or in a [`hint`](#hint).

### popover

A button, and what opens beside it: a menu, or a short explanation.

The first value is a `summary`, which becomes the button and gives the list its name. A second press, a press beside it, the Escape key and an [`html.close`](#close) close it. A successful act from the menu closes it unless the [confirmation](#page-message) is inside. A refusal keeps it open. It goes where a `details` goes.

The list takes text and any element that is no part of a list, a table or a figure, and `close`.

```values
show.part(html.popover(html.summary("Tide"), [html.id("tide"), html.text("Low")])) == "<button type=\"button\" popovertarget=\"tide\">Tide</button><div popover=\"\" role=\"group\" aria-label=\"Tide\" id=\"tide\">Low</div>"
```

Without an `html.id` the Kit writes one. See [Menus and dialogs](menus-and-dialogs.md).

### pre

A `pre`, which keeps the spaces and the lines of its text.

It takes text, inline elements and links. A browser drops a line break right after `<pre>`, so `render` writes one of its own and the text stays whole.

```values
show.part(html.pre("a\n  b")) == "<pre>\na\n  b</pre>"
```

### pressed

Whether what a button turns on is on, as in `html.pressed(works)`. It goes in the list of [`button`](#button), [`submit`](#submit) and [`choose`](#choose).

Without it nothing says that a button has two states. With `False` a person hears that it is off. For a choice among links there is [`current`](#current).

### preview

The image that a chat or a social network shows for a link to the page.

It goes in the `head` of the document. The first value is the whole address of the image, with `https://` and the name of the site, also if it is a file of the folder `static`. The title and the description beside the image are those of the page. `render` writes all of them in the form that the Open Graph protocol gives them, and asks the network X for a large image.

```aiv
main!Print = Html(lang: "en", title: "Boats", head: [html.description("Boats by the hour"), html.preview("https://example.org/boat.png", Alt("A boat"))], before: [], main: [], after: []) |> show.head print
```

```output
<meta name="description" content="Boats by the hour"><meta name="twitter:card" content="summary_large_image"><meta property="og:title" content="Boats"><meta property="og:description" content="Boats by the hour"><meta property="og:image" content="https://example.org/boat.png"><meta property="og:image:alt" content="A boat">
```

Another website reads this address, and nothing in the program says at which name the site will be. So Aiv refuses a shorter one:

```aiv
main!Print = Html(lang: "en", title: "Boats", head: html.preview("/boat.png", Alt("A boat")), before: [], main: [], after: []) |> show.head print
```

```output
H008 · Another website reads the image of html.preview, and it takes only a whole address. Write the one that the image has on the internet, as "https://example.org/boat.png".
```

Aiv does not know whether an image is at the whole address. If the address comes from data and is not whole, `render` leaves the preview out.

### progress

So much of a whole, as in `html.progress("Berths taken", 62, 100)`: the name that a person hears, the amount and the whole.

```values
show.part(html.progress("Berths taken", 62, 100)) == "<progress aria-label=\"Berths taken\" value=\"62\" max=\"100\"></progress>"
```

An amount above the whole counts as the whole, and one below zero as zero. The page shows a bar and no words. It takes no list, so a class goes on the element around it.

### q

A `q`, a short quote. The browser adds the quotation marks.

It takes text, inline elements and links.

### radios

The box around several values of which a person chooses one, all of them on the screen. `radios` of [aiv/ui](aiv-ui.md#radios) is the whole field, and this is its control alone.

The third value is the list of what stands in it, as for [`checkboxes`](#checkboxes).

### rect

A rectangle in a [drawing](#svg), as in `html.rect(1.0, 2.5, 3.0, 4.0)`: how far it is from the left and from the top, its width and its height. A stylesheet makes its corners round with `rx`.

### refused

Words about the whole form, for an act that was refused.

### render

Writes the HTML of a document, with its type, its character set and the width of the screen.

It accepts every page that compiles. The result has no line break at the end. The time that it needs grows with the length of the result.

### required

Holds parts that show only if the field cannot stay empty, as in `html.required(title, "*")`. A screen reader says it anyway.

### reset

A button that puts each field of a [`local_form`](#local-form) back as it was, as in `html.reset("Clear")`. Give the button a name. An empty button gives `Y011`. In any other form the judge refuses it with [`Y029`](diagnostics.md#y029).

### rowspan

Lets a cell go over several rows of its `thead`, `tbody` or `tfoot`.

It works as [`colspan`](#colspan) does. Each further row that it goes over has one cell less.

### section

A `section`, a part of the page with a heading. With [`named_by`](#named-by) it has the name of that heading.

It takes text and any element that is no part of a list, a table or a figure.

### select

The control for one of several values in a list that opens, without its label. `select` of [aiv/ui](aiv-ui.md#select) is the whole field, and this is its control alone.

The third value is the list of its [options](#option).

### shape

A path in a [drawing](#svg), in [the notation of SVG](https://developer.mozilla.org/en-US/docs/Web/SVG/Reference/Attribute/d), as in `html.shape("M3 9h12")`.

It begins with `M` and has letters, numbers, commas and spaces. Aiv refuses any other character in the source. A path from data that has one draws nothing.

### sign_in

The form for signing in.

The first value has the words for a key that nobody has. The second is the name of a function, which gets one field for `password`. A [service](forms-and-acts.md#signing-in) shows the form only to somebody who has not signed in.

### sign_out

The button for signing out. A service shows it only to somebody who has signed in.

### signed

Says that a number can be negative, so a phone shows all its keys. It is a value and has no parentheses.

### size

The width and the height of an image, in pixels.

It stands in the list of an `img`. A browser that knows both keeps the place free until the image arrives, so the text below it does not move. A stylesheet can still show the image in another size, as with `width: 320px` and `height: auto`. If one of the numbers is below 1, nothing is written.

```values
show.part(html.img("https://example.org/boat.png", Alt("A boat"), html.size(640, 480))) == "<img src=\"https://example.org/boat.png\" alt=\"A boat\" width=\"640\" height=\"480\">"
```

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

On a site with a form in `contracts/looks/`, `"/look.css"` loads the [stylesheet the Kit writes](aiv-style.md#the-stylesheet).

### sub

A `sub`, for text below the line.

It takes text, inline elements and links.

### submit

The button that sends a form.

It takes text and inline elements.

### summary

The part of a [`details`](#details) that always shows, or the button that opens a [`popover`](#popover) or a [`dialog`](#dialog). It goes nowhere else.

A person presses it to open the rest, so it takes text and inline elements, and no link or button. [`aivk judge`](judging-a-page.md) refuses one without words.

### sup

A `sup`, for text above the line.

It takes text, inline elements and links.

### svg

A drawing in the page itself, such as an icon.

The values are the width and the height of its grid, an [`Alt`](#alt-type) and its shapes. It has the same size on the page until a stylesheet gives it another one.

```values
show.part(html.svg(18, 18, Decoration, html.shape("M3 9h12"))) == "<svg width=\"18\" height=\"18\" viewBox=\"0 0 18 18\" aria-hidden=\"true\"><path d=\"M3 9h12\"></path></svg>"
```

It takes `shape`, `circle`, `rect` and `g`. Its colors and lines come from the stylesheet. It holds no text, no address and no script. [`inline`](#inline) takes a drawing with colors of its own from a file. See [Icons, states and values](icons-and-states.md).

### table

A `table`. It takes `caption`, `thead`, `tbody` and `tfoot`, and no `tr` of its own.

### tbody

A `tbody`, the rows with the data. It takes `tr`.

### td

A `td`, a cell of a table.

It takes text and any element that is no part of a list, a table or a figure. Its list also takes `colspan` and `rowspan`.

### text

A string as text.

Whatever the string holds, the browser shows it and never reads it as HTML. A string that is the whole content of an element needs no `text`. In a list with other parts, `aivk build` writes `html.text` around it. The only character that changes is U+0000, which no page can hold. It becomes U+FFFD.

```values
show.part(html.text("<b> & \"")) == "&lt;b&gt; &amp; &quot;"
```

### textarea

The control for a text of several lines, without its label. `textarea` of [aiv/ui](aiv-ui.md#textarea) is the whole field, and this is its control alone.

### tfoot

A `tfoot`, the rows at the end of a table. It takes `tr`.

### th

A `th`, a cell that names its column or its row.

In a `thead` it names the column, and in a `tbody` or a `tfoot` the row. `render` writes that as the attribute `scope`, because a browser that has to guess is sometimes wrong.

It takes text and any element that is no part of a list, a table or a figure. Its list also takes `colspan` and `rowspan`.

```values
show.part(html.table(html.thead(html.tr(html.th([]))))) == "<table><thead><tr><th scope=\"col\"></th></tr></thead></table>"
```

### thead

A `thead`, the rows with the names of the columns. It takes `tr`.

### time

A `time`, for words that say a day.

The first value is a [`Day`](aiv-day.md#day-type). A program that reads the page finds the day in the attribute `datetime`, and a person reads the words in the list:

```aiv
main!Print = Day(year: 2027, month: 1, day: 4) |> opening show.part print
opening day = html.time(day, "the first Monday of the year")
```

```output
<time datetime="2027-01-04">the first Monday of the year</time>
```

It takes text, inline elements and links. Aiv does not compare the words with the day.

### toggle

Put a checkbox in a block outside a form. Its label takes inline text and images. A link or a second control cannot be part of the label. Give it its own ID, the ID of the part it controls and its visible label. Only the open page has the checked state: the box is empty again when the page loads again, and in another tab. Ticking the box does not submit a form or navigate. CSS may load assets when the state changes. A stylesheet can use `:checked` to change what shows.

```aiv
main!Print = "titles", "results", "Titles only" |> html.toggle show.part print
```

```output
<label><input type="checkbox" id="titles" aria-controls="results"> Titles only</label>
```

In the page, give the list `html.id("results")`. For example, `main:has(#titles:checked) #results span { display: none }` hides the summaries in its spans. A class in the list of the toggle goes on its label. A page can have one toggle. Both IDs must be unique on the page, including IDs generated for form fields. A missing target, a repeated ID, a second toggle or a target that holds the box itself gives [Y028](diagnostics.md#y028). The browser check draws the page once with the box empty and once with it ticked. It refuses a box that a press hides, makes transparent or moves off the page, and one whose two states show the same page, 1280 and 390 pixels wide. If a rule for the ticked box waits for something else, such as paper, a width between these two or the mouse, the check has not tried it and refuses nothing. If one call builds the box of several pages, a difference on one of them is enough.

[What stays in the browser](what-stays-in-the-browser.md#three-places) says when a filter is a box and when it is a link.

### tr

A `tr`, a row of a table. It takes `th` and `td`.

### ul

A `ul`, a list without an order. It takes `li`.

### url

Reads an address from a string, or returns `Error(Nil)`.

It accepts an address that starts with `https://` or `http://` and the name of a server, `mailto:`, `tel:`, a single `/` or `#`. It refuses every other scheme, such as `javascript:`, and an address with a space, a control character, a quote, a backslash or a user name before the server. A few of the addresses that it accepts lead nowhere, such as one with a port that is too high.

It does not ask whose site it is. If people write the address, the link can lead to any site, so show where it goes or choose the sites that you accept. An image at such an address shows only if it is on the site itself or on one that [the contract lists](serving-a-site.md#images-of-another-site).

```values
show.takes("https://example.org/a?b=c")
!show.takes("javascript:alert(1)")
!show.takes("//example.org")
!show.takes("example.org")
```

### wrong

Words for a field, for an act that was refused.

The field is a string that stands in the program. Aiv refuses the name of a field that the act does not have.

## Controls

A control stands in the list that the function of a [form](forms-and-acts.md#a-form-and-a-button) gives. Its first value is the field, the second its label and the last one the list of its settings. [aiv/ui](aiv-ui.md) has each of them as a whole field. A program that wants another look [places the parts itself](forms-and-acts.md#the-parts-of-a-field):

```forms
aivk form modules/sitemap exports=none
aivk form modules/main exports=view imports=aiv/html,sitemap
aivk form pages/sitemap view=main.view Trips.path=/ 'Trips.state=town "", cabin Small'
```

```aiv sitemap
Page = Trips(town String, cabin Cabin)
Cabin = Small | Large
```

```aiv
view page = case page
  Trips(town, cabin) -> frame(html.form(Trips(town, cabin), searching))
frame form = Html(lang: "en", title: "Trips", head: [], before: [], main: [html.h1("Trips"), form], after: [])
searching town cabin =
  place = [html.input(town, "Town", []), html.label_for(town, html.optional(town, "(optional) "))] |> html.p
  small = Small, [html.strong("Small"), html.text(" for two")] |> html.choice
  large = Large, [html.strong("Large"), html.text(" for six")] |> html.choice
  ul = [html.li(small), html.li(large)] |> html.ul
  room = html.radios(cabin, "Cabin", [html.label_for(cabin, []), ul], [])
  [place, room, html.submit("Search")]
```

```output
OK · 2 modules · 3 functions · types, architecture, and effects
Judged · 1 page
```

[Forms and acts](forms-and-acts.md#the-controls) says which control a field can have by its type.
