# aiv/style

Describe how a part of a page should look. A project can name its looks with a type of its own. For a set of styles to start with, see [A base theme](a-base-theme.md).

The console program here and the site below are separate projects. For each, start in a fresh directory with `aivk` on the path. Create the project from that directory.

```sh
mkdir -p shop/src
printf 'entry = "main"\n' > shop/aiv.toml
cd shop
```

Run the `aivk form` commands inside `shop`. Save the following program in `src/main.aivl` and run `aivk run` there.

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/list,aiv/colors,aiv/style grants=Print
```

```aiv
Look = Card | Gallery
dress look = case look
  Card -> [On(paper), Bold, Padding(1.0), Round(0.25)]
  Gallery -> [Grid(least: 12.0, gap: 1.0)]
paper = colors.pair("#ffffff", "#17324d")
main!Print =
  count = Card |> dress list.length
  print(f"$count:d choices for a card")
```

```output
4 choices for a card
```

The result of `dress` is a list of values. On a site the Kit can turn those lists into a stylesheet.

## Measure every pair

A [site](a-site.md) can ask the Kit to check the list for every look. The optional form in `contracts/looks/` has the name of the module that declares `Look`. Its one field names the function that gives each look its styles.

Repeat the setup above in a new directory. Inside the new `shop`, run these commands. Save the four following blocks in `src/sitemap.aivl`, `src/main.aivl`, `src/looks.aivl` and `src/brand.aivl`, in that order.

```forms
aivk form modules/sitemap exports=none
aivk form modules/looks exports=none
aivk form modules/main exports=view imports=aiv/html,sitemap,looks
aivk form modules/brand exports=dress imports=looks,aiv/colors,aiv/style
aivk form pages/sitemap view=main.view Home.path=/
aivk form looks/looks dress=brand.dress
```

```aiv sitemap
Page = Home
```

```aiv main
view page = case page
  Home -> Html(lang: "en", title: "Workshops", head: html.stylesheet("/look.css"), before: [], main: title, after: [])
title = [html.look(Cover), html.text("Workshops")] |> html.h1
```

```aiv looks
Look = Cover | Card
```

```aiv brand
paper = colors.pair("#ffffff", "#777777")
ink = "#000000", "#ffffff" |> colors.pair colors.dark("#111111", "#ffffff")
dress look = case look
  Cover -> [On(ink), Bold]
  Card -> [On(paper), Padding(1.0)]
```

```run exit=1
aivk check shop
```

```output
H015 · brand.dress · Card · The text #777777 on #ffffff has a contrast of 4.47:1, and a text needs 4.5:1. Write #767676, the nearest shade of this text that has it, or change the color behind it.
```

The gray of `Card` is too light to read on white. We write the shade that the message names:

```aiv brand
paper = colors.pair("#ffffff", "#767676")
ink = "#000000", "#ffffff" |> colors.pair colors.dark("#111111", "#ffffff")
dress look = case look
  Cover -> [On(ink), Bold]
  Card -> [On(paper), Padding(1.0)]
```

The function must take a `Look`, return a `List(Style)` and have no effects. `aivk inspect` and an ordinary `aivk check` can reuse the rows for the same program and Kit. Builds, served sites and `aivk check --browser` evaluate them again. The Kit tries each constructor, even one no page uses. A constructor with fields is refused. Run `cd ..` once before the remaining commands so that `shop` names the project.

```run
aivk check shop | grep -E '^Contrast · (Cover|Card) '
```

```output
Contrast · Cover · #ffffff on #000000 · 21.00:1
Contrast · Cover (dark) · #ffffff on #111111 · 18.88:1
Contrast · Card · #767676 on #ffffff · 4.54:1
```

Each ratio compares the relative luminance of the two sRGB colors in `On`. Each color needs a `#` and six hexadecimal digits. Only `Cover` asks for a second pair. When the browser asks for a dark theme, the heading changes and `Card` keeps its gray text on white. The `contrast` list of `aivk check shop --json` gives the ratios before rounding.

The measurement describes the declared pair, even when no page uses it. Each pair needs a contrast of 4.5:1, also the one for a dark theme, large letters and a pair that no page uses. This check needs no browser. A design that was made elsewhere can have less, and then [aiv.toml](aiv-toml.md#the-contrast-of-a-text) names its pair. The [browser check](judging-a-page.md#text-and-background-colors) samples the colors that reach the page after the browser applies the stylesheets.

## The stylesheet

The Kit writes `look.css` for the whole site from the same lists. Only pages with `html.stylesheet("/look.css")` in the head load it directly. The second pair of `Cover` gives the stylesheet its rule for a dark theme.

```run
aivk build shop
grep -o '<link rel="stylesheet"[^>]*>' shop/build/main/index.html
grep '^@media' shop/build/main/look.css
```

```output
Built · shop/build/main · 1 page · 1 other file
...
<link rel="stylesheet" href="/look.css?v=…">
@media (prefers-color-scheme: dark) {
```

The heading has the look `Cover`. To change its colors, change `ink` in `brand`. The page stays the same. The Kit measures `Card` too, even though no part of the page uses it.

An empty list writes no rule. If a page uses that look, `aivk check` reports `H009` even if a separate stylesheet names the same class. Give the look a style or remove its use from the page.

In a site with a form in `contracts/looks/`, leave the name `look.css` free at the root of `static/`. Other stylesheets can stand beside the generated one or import it with `@import "/look.css";`. Put imports at the top of the stylesheet, outside any block, with only `@charset` or a layer order such as `@layer base, theme;` before them. The file check follows the import without evaluating its media condition. A sheet imported only for print can still leave the screen unstyled.

A page that uses `html.look` must load the generated sheet, even if a rule in another sheet uses the same class name. Both `aivk check` and `aivk build` report `H009` for a missing sheet on a page they render.

Inside a part with `On`, links inherit the surrounding text color. A link can set its own color through a look or a custom stylesheet. The generated colors apply to the part. They leave the rest of the page alone. A look can also be the one of [the whole page](#the-color-of-the-page).

A button with `html.look(Cover)` inherits the surrounding font just like a link with the same look. Then `Bold` sets the weight. The font rule applies only to a `button`, `input`, `select` or `textarea` whose look has at least one style.

## Any other declaration

The other styles say what most parts need. `Css` takes the rest as a stylesheet has it, with a name, a colon and a value for each declaration. We give `Card` another padding and some air between its letters:

```aiv brand
paper = colors.pair("#ffffff", "#767676")
ink = "#000000", "#ffffff" |> colors.pair colors.dark("#111111", "#ffffff")
dress look = case look
  Cover -> [On(ink), Bold]
  Card -> [On(paper), Css("padding: 12px 24px; letter-spacing: 0.02em")]
```

```run
aivk build shop
grep '^.aiv-look-card' shop/build/main/look.css
```

```output
Built · shop/build/main · 1 page · 1 other file
...
.aiv-look-card { background-color: #ffffff; color: #767676; padding: 12px 24px; letter-spacing: 0.02em; }
```

The declarations stand behind those of the other styles in the same rule, so `Css("padding: 0 24px")` wins over `Padding(1.0)` in any order. Write a text inside them with single quotation marks, as in `Css("font-family: 'Fira Sans', sans-serif")`. An address names a file of `static/`, as in any other stylesheet.

- `Css` takes nothing but declarations. A `{`, a `}`, an `@`, a comment, a bracket or a text without its end gives `H015`. So a look cannot change another one.
- A row with `On` keeps out of `Css` what would put another color in the place of its pair: `color`, `background`, `background-color`, `-webkit-text-fill-color` and `all`. The Kit measures that pair. In a row without `On` they are allowed.
- Only the [browser check](judging-a-page.md#text-and-background-colors) measures a color in `Css`, and what a gradient, a shadow, an `opacity` or a `filter` there makes of a pair.
- A browser leaves out a declaration that it does not understand, such as `gpa: 12px`. If Chromium draws the pages, `aivk check` names it with [`Y030`](diagnostics.md#y030). A value with `var()` passes whatever it holds, and so does a declaration for another browser, such as `-moz-osx-font-smoothing`. Without Chromium nobody notices the slip.

## States and screens

`When` gives a look more styles while a condition holds. The condition is a state or a drawn part of the element itself, such as `":hover"`, `":focus-visible"`, `"[aria-current]"` or `"::before"`, or a screen, such as `"@media (max-width: 40rem)"` or `"@media print"`:

```aiv brand
paper = colors.pair("#ffffff", "#767676")
ink = "#000000", "#ffffff" |> colors.pair colors.dark("#111111", "#ffffff")
dress look = case look
  Cover -> [On(ink), Bold]
  Card -> [On(paper), Padding(1.5), over, narrow]
over = When(":hover", [On(ink)])
narrow = When("@media (max-width: 40rem)", [Padding(0.5)])
```

```run
aivk check shop | grep -E '^Contrast · Card '
aivk build shop
grep -A 3 '^.aiv-look-card {' shop/build/main/look.css
```

```output
Contrast · Card · #767676 on #ffffff · 4.54:1
Contrast · Card ":hover" · #ffffff on #000000 · 21.00:1
Contrast · Card ":hover" (dark) · #ffffff on #111111 · 18.88:1
Built · shop/build/main · 1 page · 1 other file
...
.aiv-look-card { background-color: #ffffff; color: #767676; padding: 1.5rem; }
.aiv-look-card:hover { background-color: #000000; color: #ffffff; }
@media (prefers-color-scheme: dark) {
  .aiv-look-card:hover { background-color: #111111; color: #ffffff; }
```

Each `When` stands behind the rest of its row and behind the second pair of `On`, so it wins over both. Of two that hold at once a state wins over a screen, as in any stylesheet, and of two states or two screens the later one wins. A `When` inside another holds while both do.

- The Kit measures a pair in a `When` as any other. No picture of the browser check shows `:hover`, so write its colors with `On` and not with `Css`. Where the look has an `On`, a `When` cannot change one half of the pair with `Css`.
- A pair in `When(":disabled", [...])` needs no contrast, because a button that is [out of use](icons-and-states.md#chosen-on-and-out-of-use) needs none.
- A condition with a space, a comma or a `>` outside its brackets gives `H015`, because a look says nothing about other elements. Give a part inside its own look.
- If Chromium draws the pages, `aivk check` names a condition that it does not understand, such as `":hovr"` or `"@media (max-widht: 40rem)"`, with [`Y030`](diagnostics.md#y030).

## The color of the page

What stands in `before` of [`Html`](aiv-html.md#html-type) belongs to the `body`. So a look there is the one of the whole page, and its color reaches every edge of the screen:

```aiv main
view page = case page
  Home -> Html(lang: "en", title: "Workshops", head: html.stylesheet("/look.css"), before: html.look(Card), main: title, after: [])
title = [html.look(Cover), html.text("Workshops")] |> html.h1
```

```run
aivk build shop
grep -o '<body[^>]*>' shop/build/main/index.html
```

```output
Built · shop/build/main · 1 page · 1 other file
...
<body class="aiv-look-card">
```

## Fonts and movement

`Face` names the file of a font in `static/`, with the same declarations as `@font-face` in a stylesheet. `Css` then uses the font by its name. Several looks can have the same `Face`, and the stylesheet holds it once:

```aiv brand
letters = Face("font-family: Archivo; src: url('/archivo.woff2'); font-weight: 400 900")
appears = Moves("200ms ease-out", [#("from", [Css("opacity: 0; translate: 0 1rem")])])
dress look = case look
  Cover -> [letters, Css("font-family: Archivo, sans-serif")]
  Card -> [appears, Padding(1.0)]
```

```run exit=1
aivk check shop
```

```output
H008 · brand.dress · Cover · No file is at "/archivo.woff2". Put one in static/, or correct the address.
```

We still have to put the file into `static/`. A page loads a font only from its own site.

`Moves` takes what CSS says of an animation without its name, and then the steps. A step is `"from"`, `"to"` or a part such as `"50%"`, with the styles that the look has there. Without `"to"` it ends in the look itself. Whoever asks the browser for less motion sees no movement, so write nothing in a step that the page needs.

For the movement from one state to another, such as a slower `:hover`, `Css("transition: background-color 200ms")` is enough.

## Types

### Style

One choice for a part of a page. All lengths are in rem, except in `Css`.

| Value | Meaning |
|---|---|
| `On(paper)` | A [set of colors](aiv-colors.md) for the background and text |
| `Bold` | Bold text |
| `Padding(1.0)` | Space inside the part on all sides |
| `Round(0.25)` | The radius of the corners |
| `Row(0.5)` | A row with a gap between items |
| `Scroll` | Allow a block to scroll sideways when its contents are wider than the space available |
| `Grid(least: 12.0, gap: 1.0)` | A grid with a minimum column width and a gap between cells |
| `Css("margin: 0 auto")` | [Any other declarations](#any-other-declaration) of CSS |
| `When(":hover", [Bold])` | More styles [in a state or on a screen](#states-and-screens) |
| `Moves("200ms", [#("from", [Css("opacity: 0")])])` | [An animation](#fonts-and-movement) |
| `Face("font-family: Archivo; src: url('/archivo.woff2')")` | [A font](#fonts-and-movement) of `static/` |

In the dress of a site each choice can appear once in a row. A row can have `Row` or `Grid`. Padding and gaps range from 0 to 8 rem, the radius from 0 to 4 rem and the column width from 8 to 90 rem.

Put `Scroll` on a block around the wide part, as in the [fare table](a-base-theme.md#compare-fares-in-a-table). The block can shrink to the width of its parent, including its own padding. The table keeps its columns.
