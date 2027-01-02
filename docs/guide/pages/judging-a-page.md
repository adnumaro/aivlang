# Judging a page

In this guide we ask the Kit what somebody gets from a page who hears it or uses it with a keyboard, and we repair what is wrong. We see which pages it judges and what it cannot know.

## The first defect

The types of [aiv/html](aiv-html.md) refuse a part in the wrong place. They do not see that a heading is missing or that two links say the same. `aivk judge` does. This [site](a-site.md) has a front page with a list of towns, and a page for each town:

```forms
aivk form modules/sitemap exports=none
aivk form modules/main exports=view,towns,lost imports=aiv/html,sitemap
```

```aiv sitemap
Page = Home | Town(name String)
```

```aiv main
view page = case page
  Home -> frame("Towns", list)
  Town(name) -> frame(name, back)
names = ["Lima", "Quito"]
towns = map(names, Town)
item name = [html.text(name), html.text(" "), html.a(Town(name), "More")] |> html.li
list = names |> map(item) html.ul
back = Home, "All towns" |> html.a html.p
lost = frame("Nothing here", html.p("No page is at this address."))
frame title parts = Html(lang: "en", title, head: [], before: [], main: [html.h1(title), ..parts], after: [])
```

```run exit=1
aivk form pages/sitemap --project shop view=main.view write=main.towns missing=main.lost Home.path=/ Town.path=/towns/{name}/
aivk judge shop
```

```output
pages/sitemap · 11 of 11 filled.
Y003 · Two links say "More" and lead to "/towns/Lima/" and "/towns/Quito/". In a list of links nobody can tell them apart. Put in each text what the link is about, such as the name of the item.
  src/main.aivl:6:47 · main.item · /
  | item name = [html.text(name), html.text(" "), html.a(Town(name), "More")] 
  |                                               ^
1 finding in 4 pages
```

A screen reader can list the links of a page without the text around them, and then this page is a list of "More". The message says what is wrong and what to write. The line below it has the place of the call that built the part, the function that it stands in and the address of the page.

We put the name of the town into the link:

```aiv main
view page = case page
  Home -> frame("Towns", list)
  Town(name) -> frame(name, back)
names = ["Lima", "Quito"]
towns = map(names, Town)
item name = name |> Town html.a(name) html.li
list = names |> map(item) html.ul
back = Home, "All towns" |> html.a html.p
lost = frame("Nothing here", html.p("No page is at this address."))
frame title parts = Html(lang: "en", title, head: [], before: [], main: [html.h1(title), ..parts], after: [])
```

```run
aivk judge shop
```

```output
OK · 4 pages
```

The command ends with an error as long as there is a finding, so a script can stop there. It never gives advice: each finding has to be repaired. If the same call has the same defect in several pages, such as a menu that all of them share, the message comes once. It names the first page and says how many more there are.

## Which pages it judges

The four pages are the front page, the two towns and the page for a wrong address, `404.html`. `aivk judge` computes these pages:

- each page without a field in its path, and with its state at the start
- the values that `write` names in the contract
- the page that `missing` names there

It cannot know every town that somebody can ask for, and a page that reads something has no content before a request. It names what it did not judge:

```text shop/src/main.aivl
view!Clock page = case page
  Home -> front(clock.now())
  Town(name) -> frame(name, [])
towns = []
lost = frame("Nothing here", [])
front time = frame("Towns", html.p(f"Read at $time:d"))
frame title parts = Html(lang: "en", title, head: [], before: [], main: [html.h1(title), ..parts], after: [])
```

```run
aivk form modules/main --project shop imports+=aiv/clock grants=Clock
aivk judge shop
```

```output
modules/main · 5 of 5 filled.
Home · Not judged, because the data comes from an effect: Clock. Put what builds the page into a function without effects that takes the data, and call it with sample values in an equation without parameters, as sample = tasks([Task("Paint")]).
Town · Not judged, because the address has a field, and main.towns has no value for it. Add one there, or judge one address with --page.
OK · 1 page · 2 not judged
```

These lines are no findings, and the last one counts them. A page with an effect is judged through an equation that calls its function with sample values, here `front`. The Kit judges every equation without parameters that gives an `Html` and that no page uses:

```run
echo 'sample = front(1700000000)' >> shop/src/main.aivl
aivk judge shop
aivk judge shop --page /towns/Cusco/
```

```output
Home · Not judged, because the data comes from an effect: Clock. Put what builds the page into a function without effects that takes the data, and call it with sample values in an equation without parameters, as sample = tasks([Task("Paint")]).
Town · Not judged, because the address has a field, and main.towns has no value for it. Add one there, or judge one address with --page.
OK · 2 pages · 2 not judged
OK · 1 page
```

The page itself is still not judged with its real data, because the judge does not ask [a site that runs](serving-a-site.md). With `--page` the command judges the page at one address, also if no file is written for it. The address can have a state, as in `--page '/tasks/?sort=price'`.

## The check judges too

In a project with a site `aivk check` judges the pages as `aivk judge` does, and a finding fails the check. The pages of a service it judges as each person gets them, with the records of [`aivk walk`](walking-through-a-site.md). It names the pages that it cannot judge, and they fail nothing.

Of each kind of page a check gets 60 for each person, and `aivk walk` up to 1,000. If there are more, the check says how many it has judged and how many it knows. Where the address has the key of a record, one record of each state comes first, so no state is left out because its records come late. Pages that only a link leads to come in the order of the links. `aivk build` does not run the judge.

In a service the check also fails on what the walk finds between pages, such as a link that leads nowhere for one person. It leaves two things to `aivk walk`, because other records could show that nothing is wrong: titles that are the same, and an act that no page offers. Who learns a field that they may not read stays there too.

The Kit can keep a successful judgment in the folder `aivk` of your cache, `~/.cache/aivk` or the one in `XDG_CACHE_HOME`. It needs a directory private to your account. Any change of the source, a form, a stylesheet or the Kit makes the check judge all pages again. Browser measurements have a separate cache.

Without drawing the pages, a check of a site with 500 simple pages took 11.5 seconds, and between 8.3 and 52.6 on a busy computer. If nothing had changed, it took 3.3. Compiling and linking the program were two thirds of what the judge added. A service with 676 records took between 13 and 20 seconds, and between 40 and 49 with the 1,226 pages that `aivk walk` gets.

## Text and background colors

```sh
aivk check examples/styled --browser
```

The server Kit uses a local Chromium or Google Chrome. It opens the HTML that the judge has already written at 1280 × 800 pixels. The pictures used for contrast keep that window size, even for text further down the page. They cover at most the first 16,000 CSS pixels of the page height.

The browser applies the [generated stylesheet](aiv-style.md#the-stylesheet) when the page loads `/look.css` directly or through `@import`. The same holds when you [compare an equation with a design](comparing-with-a-design.md#which-page).

The line for each pair gives its [contrast ratio](https://www.w3.org/TR/WCAG22/#dfn-contrast-ratio), text color, background color, count and the places in the source and pages where it occurs. With `--json`, look in `judged.browser.pairs`.

For opaque colors within the sRGB gamut, the check reads both `rgb(...)` and `color(srgb ...)` from Chromium and uses `#rrggbb` only when it preserves all three channels exactly.

Black on white gives `21.00:1`. A text with less than `4.5:1` fails the check with [`Y025`](diagnostics.md#y025), whatever its size. The gray `#777777` on white has `4.478:1`, so it is refused, and the message names `#767676`, the nearest shade that passes. The check compares before it rounds any number. If a design that was made elsewhere has such a pair, [aiv.toml](aiv-toml.md#the-contrast-of-a-text) can name it.

A button that is [out of use](icons-and-states.md#chosen-on-and-out-of-use) needs no contrast, as in [WCAG](https://www.w3.org/TR/WCAG22/#contrast-minimum), and browsers draw it pale by themselves. The check leaves its text out of both counts, so look yourself whether somebody can still read it.

If a stylesheet says anything for a dark theme, the check draws each page a second time for somebody who asks for one. Both `@media (prefers-color-scheme: dark)` and `@media (PREFERS-COLOR-SCHEME: dark)` count. A finding there names the page with `[dark]` behind it.

The check measures visible HTML elements with text directly inside them. Through transparent boxes it looks for the nearest solid background behind the text, including the page background. On a plain light canvas the default is white. It uses the [relative luminance](https://www.w3.org/TR/WCAG22/#dfn-relative-luminance) of the two sRGB colors. Other states, other window sizes and the pages that only a service request produces stay outside the measurement.

Styles alone do not always say what is behind a text, as in a box with a shadow, over a gradient or in a translucent part. Then the check takes pictures of the page: without its letters, and with the color of each text right behind where they were. Where somebody sees a letter, it compares the two. A shadow of the text counts if it helps. So it also finds a text in the color of what is behind it. Where that changes from letter to letter, the check takes nearly the worst place.

The check counts the elements that it skips. No picture shows some texts, because another part covers them or somebody has to scroll inside a box first. Letters with an outline are skipped too, and a pale text behind a translucent part, such as the page behind a window. The check leaves out the values and the examples in the fields of a form, and the count does not have them. Inspect the skipped count before relying on the result.

For a local checkbox the Kit first compares the page with its disclosures as they open on arrival. It also checks the expanded content, where a press could hide the checkbox itself. A filter may hide just the closed parts.

By default the server Kit tries Chromium for pages and cases that load a stylesheet or have an [`html.toggle`](aiv-html.md#toggle) or an [`html.local_form`](aiv-html.md#local-form). The browser check visits the initial page and the state with the box checked. In `--json`, `judged.browser.pages` names the second visit with the ID of the box and `checked`. Both visits include the width, text and keyboard checks. If both states draw the same page, or a press hides the box, that is a finding. A rule for the box that [waits for something else](aiv-html.md#toggle), such as paper, is none. One more visit fills in every local form of the page [empty, wrong, right and cleared](what-stays-in-the-browser.md#the-words-of-a-mistake). A browser finding fails the check. If Chromium is missing, the report says so and the same project can pass. Drawing the pages adds time on the first run.

- Use `aivk check --browser` to require a fresh measurement of every rendered page or case. This needs a site, at least one such view and a working Chromium. Even then, some text can remain unmeasured.
- Use `aivk check --no-browser` to skip Chromium and its saved measurements. The Kit still judges the pages and checks declared pairs.
- A repeated default check can reuse a successful judgment and complete browser results separately. Changing a static asset or replacing the browser executable invalidates its measurements. A launcher script can start a different browser on each call, so the Kit draws again in that case. After changing system fonts, use `--browser` to replace the earlier measurements.

## Page width

The same browser check measures the document at 320, 390, 768 and 1440 CSS pixels, with an 800 pixel height. Run `aivk check --browser` to require Chromium. The JSON result lists the widths in `judged.browser.widths`.

If the document scrolls horizontally, [`Y026`](diagnostics.md#y026) gives the screen width and the width of the document. For example, an image can be wider than a phone. Give it a maximum width or let the surrounding layout wrap. For a table, make its container scroll without widening the page.

A visible box or text at the outer edge can give the finding a source line. A rule that draws something by itself can widen the document without such a line. The check leaves out overflow that the viewport clips with `overflow-x: hidden` or `clip`. Clipping can still hide content.

## Longer text and zoom

On screens where the page fits, `aivk check --browser` also tries two changes. A wider document in a trial leaves the check successful if the original had no findings. The text report names the trial, the first affected view and both widths. It groups identical measurements at the same location and counts the other views. The JSON report lists every view. The JSON list is `judged.browser.simulated_overflow`.

- `long-text` adds a fixed phrase with spaces to visible text and measures the document again. It visits at most 6,000 nodes, changes at most 256 texts of up to 2,000 characters, and restores them after the measurement. It leaves values of form fields alone. An unbroken identifier and a translation can give different results.
- `zoom-200` tries the space available when a 1440 × 800 window is enlarged to 200%. The viewport is 720 × 400 CSS pixels at twice the pixel density. The trial changes the available space and the media queries that apply. It does not operate the browser's zoom control.

A list of differences can help choose what to try by hand. It cannot say whether every word remains visible inside a box.

## Keyboard focus

The browser check follows up to 32 presses of Tab at 1280 × 800 CSS pixels. It does not click, submit a form or open a disclosure. It reports how many visible native controls it reached in the initial state and how many boxes it could measure. A reached control whose box cannot be judged makes the sample partial. The text report groups matching counts and coverage. The JSON map `judged.browser.keyboard` has the measurements for each page, including the number of presses and whether the sample was partial.

A group of radio buttons or a control with keys of its own needs a separate trial. A partial sample or a control the sample did not reach gives no finding by itself.

[`Y027`](diagnostics.md#y027) means a control took keyboard focus and its entire box stayed outside the screen, or a link stayed clipped to at most one CSS pixel in both dimensions, over two further frames. Bring it into view when it receives focus. A link that appears on focus can pass. The check leaves out uncertain cases such as a separate label that acts for a control or an offscreen box with generated content. It cannot establish the intended order, whether a control is covered or whether the focus ring has enough contrast.

## Pages without a site

A program can build a page without being a site, such as one that a command writes into a file. Then the Kit judges only equations: every one without parameters and without effects that gives an `Html`. For a function such as `page` we write one that calls it with example values. The case without data is worth one of its own. Here that is `empty`:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/html grants=Print
```

```aiv main
main!Print = front |> html.render print
front = page(["Lima", "Quito"])
empty = page([])
page towns =
  list = towns |> map(html.li) html.ul
  Html(lang: "en", title: "Towns", head: [], before: [], main: [html.h1("Towns"), list], after: [])
about town = Html(lang: "en", title: town, head: [], before: [], main: html.h1(town), after: [])
```

```run
aivk judge shop
```

```output
Y008 · html.ul is empty, so nobody can tell whether there is nothing or something is missing. When the list has no items, write a sentence in its place, as html.p("No results").
  src/main.aivl:5:32 · main.page · main.empty
  |   list = towns |> map(html.li) html.ul
  |                                ^
Y010 · main.about gives an Html, and no page that was judged comes from it. Call it with example values in an equation without parameters.
2 findings in 2 pages
```

`Y010` says that nobody has judged `about`, because no example calls it.

## What a person gets

`--tree` prints the page as a screen reader gives it, one part in each line, with its role and its name. We repair both findings and ask for the pages:

```aiv main
main!Print = front |> html.render print
front = page(["Lima", "Quito"])
empty = page([])
page towns =
  start = "https://example.org", "Start" |> html.a html.header
  Html(lang: "en", title: "Towns", head: [], before: start, main: [html.h1("Towns"), list(towns)], after: [])
list towns = case towns
  [] -> html.p("There are no towns yet.")
  _ -> towns |> map(html.li) html.ul
```

```run
aivk judge shop --tree
```

```output
page Towns
 language en
 banner
  link Start
   to https://example.org
 main
  heading 1 Towns
  text There are no towns yet.
page Towns
 language en
 banner
  link Start
   to https://example.org
 main
  heading 1 Towns
  listitem
   text Lima
  listitem
   text Quito
OK · 2 pages
```

What is inside a part stands below it, one space further in. That can be another part, a text, or something about the part itself, such as `to` with the address of a link, `required` or `wrong` for a control, and `value` with what it holds. A text that is the name of its part stands only there. A part that says nothing to a person, such as a `div`, has no line, and neither has an image with `Decoration`. A page of a site also has its `address`.

No browser runs for this. The module aiv/html reads the HTML that it writes and follows the rules by which browsers give roles and names to its elements. A test of the repository compares the roles, the names and these lines with Chromium. A program gets the same lines from `html.heard(page)`.

## What it refuses

| Code | What is wrong |
|---|---|
| [`Y001`](diagnostics.md#y001) | A blank title, a language that does not exist, or more than 512 elements inside each other |
| [`Y002`](diagnostics.md#y002) | No `h1` or a second one, a heading without text, or one that skips a level |
| [`Y003`](diagnostics.md#y003) | A link without a name, one text for two addresses or for two buttons that ask or open different things, or a link to an `id` that is not in the page |
| [`Y004`](diagnostics.md#y004) | An `Alt` whose text from data is blank, of an image or of a drawing, or an `html.lazy` for a drawing that is in the page already |
| [`Y005`](diagnostics.md#y005) | The same `id` on two parts, or two forms, menus or dialogs that nothing tells apart |
| [`Y006`](diagnostics.md#y006) | A table without rows or without `th`, rows with different numbers of columns, a `th` without text or in the wrong group, or parts of a table in another order |
| [`Y007`](diagnostics.md#y007) | A `nav`, an `aside` or an `html.group` whose name from data is blank, two of them with the same name, a second `header` or `footer` of the whole page, or an [`html.named_by`](aiv-html.md#named-by) without its heading or in a part that takes no name |
| [`Y008`](diagnostics.md#y008) | An empty list, menu or dialog, a `dt` without a `dd`, or two `figcaption` in one `figure` |
| [`Y009`](diagnostics.md#y009) | An item of a list that holds what somebody typed or opened, and has no `id` |
| [`Y010`](diagnostics.md#y010) | A page that nothing judged |
| [`Y011`](diagnostics.md#y011) | A control, a group, a button, a choice, a `summary`, a `legend` or an `html.progress` without words, an `html.label` that leaves out a word that shows, two controls with the same words in one form, a label or a hint that [nothing shows](forms-and-acts.md#the-parts-of-a-field), nothing to choose from, or a purpose that no browser knows |
| [`Y012`](diagnostics.md#y012) | A form without a button, with two controls or two labels for one field, or with a field that nothing fills, or a dialog without an `html.close` |
| [`Y015`](diagnostics.md#y015) | A view that takes more than a second or too much memory |
| [`Y028`](diagnostics.md#y028) | A second [local checkbox](aiv-html.md#toggle), another control in its label, or a missing, repeated or invalid ID for the checkbox or its target. Include IDs that a form gives its fields. A target that holds the box itself. In Chromium, a box that changes nothing or hides itself. |
| [`Y029`](diagnostics.md#y029) | A [local form](what-stays-in-the-browser.md) in a dialog, with an address, with a field that has no words for a mistake or no control, or with a button that gives a value. An `html.reset` in another form. In Chromium, words that show at the wrong time, and a request in one of [the states that the check tries](what-stays-in-the-browser.md#what-the-site-can-still-learn). |
| [`Y030`](diagnostics.md#y030) | In Chromium, a declaration in [`Css`](aiv-style.md#any-other-declaration), [`Moves` or `Face`](aiv-style.md#fonts-and-movement) or a condition in [`When`](aiv-style.md#states-and-screens) of a look that the browser does not understand |
| [`H008`](diagnostics.md#h008) | An image or an icon whose address comes from data and leads to a site that [the contract does not list](serving-a-site.md#images-of-another-site) |
| [`H009`](diagnostics.md#h009) | The stylesheets of this page lack [a nonempty rule for a class](html-pages.md#attributes) or a rule that reads [a value](icons-and-states.md#a-value-for-the-stylesheet) |

[`aivk walk`](walking-through-a-site.md#what-it-finds) has more rules, which need several pages. [`Y019`](diagnostics.md#y019) is for a case that does not hold.

The Kit sees that a text is there, and not whether it is true. An `Alt` that describes another image passes.

These rules are the same for every page. What this one has to say, only its author knows: that a task has a button to finish it, or which words come after a refusal. A program says that in [cases](cases-of-a-page.md), and `aivk judge` holds them too. So a view that throws its content away passes the rules and fails its cases.

## What it cannot know

The judge looks for rules in the CSS of the application. It does not apply them. Even a [browser measurement](#text-and-background-colors) in `aivk check` does not say whether every part is visible or easy to read. [What you trust and known limits](trust-and-known-limits.md#pages) has the whole list.

In the next guide we write [cases of a page](cases-of-a-page.md).
