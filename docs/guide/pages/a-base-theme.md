# A base theme

The walking guide in `examples/theme` gives us a starting point for a ferry site with two pages. We will change the theme of both pages without editing their views, then add a fare table and show which sailings have seats.

Start in the root of the Aiv repository with `bin/aivk` built. Save its location and move to an empty directory.

```sh
AIV="$PWD"
export PATH="$AIV/bin:$PATH"
cd "$(mktemp -d)"
```

```run
aivk judge "$AIV/examples/theme"
```

```output
OK · 5 pages · 5 cases
```

Run `aivk dev "$AIV/examples/theme"` to see the walks. Follow **Start River bend**. In the row at the top, **River bend (here)** tells you which page is open. **All walks** takes you back.

## Copy the library

The Kit includes [aiv/style](aiv-style.md). The theme is a source library in the Aiv repository. The two `base` folders hold the Aiv modules and their [contracts](modules-and-permissions.md).

For a new project called `shop`, start with these files.

```run
mkdir -p shop/src shop/contracts/modules
printf 'entry = "main"\n' > shop/aiv.toml
```

For an existing site, check that the two destinations are free. Copy just the two `base` folders.

```run
cp -R "$AIV/examples/theme/src/base" shop/src/
cp -R "$AIV/examples/theme/contracts/modules/base" shop/contracts/modules/
```

You can now use the theme without the walks or their views. To update it later, compare the two folders with the ones in the newer repository.

## Give the parts names

Our site has two pages. It has a look for the row of links, another for each link and three for the rest of the page.

```run
aivk form modules/sitemap --project shop exports=none
aivk form modules/looks --project shop exports=none
aivk form modules/main --project shop exports=view imports=aiv/html,sitemap,looks,base/navigation calls=base/navigation.bar,base/navigation.item
aivk form modules/brand --project shop exports=dress imports=looks,base/theme calls=base/theme.base,base/theme.cover,base/theme.grid,base/theme.panel,base/theme.row,base/theme.action
aivk form pages/sitemap --project shop view=main.view Home.path=/ Times.path=/times/
aivk form looks/looks --project shop dress=brand.dress
```

```output
modules/sitemap · 5 of 5 filled.
modules/looks · 5 of 5 filled.
modules/main · 5 of 5 filled.
modules/brand · 5 of 5 filled.
pages/sitemap · 11 of 11 filled.
looks/looks · 1 of 1 filled.
```

Save the next two lines in `shop/src/sitemap.aivl` and `shop/src/looks.aivl`, respectively.

```aiv sitemap
Page = Home | Times
```

```aiv looks
Look = Heading | Columns | Panel | Crossings | Destination
```

## A row of links

In `shop/src/main.aivl`, put the links before the main part of both pages. Each `navigation.item` takes a destination and the words for its link. Both pages load `/look.css`, the stylesheet that the Kit writes.

```aiv main
view page = case page
  Home -> frame(Home, "Ferry fares", fares)
  Times -> frame(Times, "Sailings", hours)
frame page title body =
  heading = [html.look(Heading), html.text(title)] |> html.h1
  before = navigation.bar("Ferry", page, "this page", Crossings, Destination, links)
  Html(lang: "en", title, head: html.stylesheet("/look.css"), before, main: [heading, body], after: [])
links = [navigation.item(Home, "Fares"), navigation.item(Times, "Times")]
hours = [html.look(Columns), html.p("9 am"), html.p("10 am")] |> html.div
fares = [html.look(Columns), fare("Single", "4 euros"), fare("Return", "7 euros")] |> html.div
fare name price = [html.look(Panel), html.h2(name), html.p(price)] |> html.article
```

The first three arguments of `navigation.bar` name the [navigation](aiv-html.md#nav), give the page that is open and supply the words to add to its link. The last three give the [looks](aiv-html.md#look) of the row and its links, then the list of items in order.

Use each destination once. The bar compares addresses and marks every match. If the list omits the open page, no link is current.

Give the marker a word that readers can see. The links share one look. An empty marker leaves only `aria-current` to distinguish the open page.

## Choose a style for each look

In `shop/src/brand.aivl`, the function `dress` takes one look and gives a list of styles. Each row uses the same settings, `theme.base`.

```aiv brand
site = theme.base
dress look = case look
  Heading -> theme.cover(site)
  Columns -> theme.grid(site)
  Panel -> theme.panel(site)
  Crossings -> theme.row(site)
  Destination -> theme.action(site)
```

```run
aivk build shop
grep -o 'min([0-9]*rem, 100%)' shop/build/main/look.css
aivk check shop --no-browser | grep '^Contrast'
```

```output
Built · shop/build/main · 2 pages · 1 other file
...
min(20rem, 100%)
Contrast · Heading · #ffffff on #174c40 · 9.79:1
Contrast · Panel · #19352d on #ffffff · 13.22:1
Contrast · Destination · #ffffff on #174c40 · 9.79:1
```

Both pages use `Columns` to lay out the fares and sailing times. Each pair fits side by side when there is room for two columns of 20 rem and the gap between them. On a screen narrower than one column, the column takes the available width.

The ratios describe the [pairs of colors](aiv-colors.md) in the rows that have them. The Kit refuses a pair with less than 4.5:1 and names the nearest shade that has it, so a new brand can be read too.

See how [html.current](aiv-html.md#current) and the visible words move together. Each link keeps its address, including the link to the page that is open.

```run
grep -o '<a [^>]*aria-current="true"[^>]*>[^<]*</a>' shop/build/main/index.html
grep -o '<a [^>]*aria-current="true"[^>]*>[^<]*</a>' shop/build/main/times/index.html
```

```output
<a href="/" aria-current="true" class="aiv-look-destination">Fares (this page)</a>
<a href="/times/" aria-current="true" class="aiv-look-destination">Times (this page)</a>
```

Each function below takes a `Theme`. Add the functions you choose to the `calls` of the module that defines `dress`, as in `base/theme.cover`.

| Function | What it gives a part |
|---|---|
| `theme.frame` | The canvas colors and space inside the edges |
| `theme.cover` | The accent colors, space and rounded corners |
| `theme.panel` | The paper colors, space and rounded corners |
| `theme.grid` | As many columns as fit, with space between them |
| `theme.row` | A row that wraps, with space between items |
| `theme.action` | The accent colors, bold text, 0.75 rem of padding and rounded corners |

For a link with `theme.action`, put it in a row as in `examples/theme`. This gives the padding room above and below the link. The view still chooses the words and destination.

## Change the theme

Import the type `Theme` from `base/settings` and the function for a pair of colors from `aiv/colors`.

```run
aivk form modules/brand --project shop imports+=base/settings,aiv/colors
```

```output
modules/brand · 5 of 5 filled.
```

Replace `site = theme.base` with the first two lines below. The rows for `dress` stay the same.

```aiv brand
plum = colors.pair("#682449", "#ffffff")
site = Theme(..theme.base, accent: plum, column: 42.0, radius: 0.0)
dress look = case look
  Heading -> theme.cover(site)
  Columns -> theme.grid(site)
  Panel -> theme.panel(site)
  Crossings -> theme.row(site)
  Destination -> theme.action(site)
```

```run
aivk build shop
grep -o 'min([0-9]*rem, 100%)' shop/build/main/look.css
aivk check shop --no-browser | grep '^Contrast'
```

```output
Built · shop/build/main · 2 pages · 1 other file
...
min(42rem, 100%)
Contrast · Heading · #ffffff on #682449 · 10.84:1
Contrast · Panel · #19352d on #ffffff · 13.22:1
Contrast · Destination · #ffffff on #682449 · 10.84:1
```

The heading and the links now have a plum background. Both pages need wider columns. The fare panels have square corners and keep their original colors.

The other fields you can set are `canvas`, `paper` and `space`. The base theme has one pair per color field, so a site looks the same for somebody who asks for a dark theme. Use [colors.dark](aiv-colors.md#dark) on the fields you want to change. For example, give `accent` a second pair and keep `canvas` and `paper` the same in both themes. The page around them keeps the color of the browser until you give it [a look too](aiv-style.md#the-color-of-the-page).

The [limits on styles](aiv-style.md#style-type) apply to the theme too. Try a column of 7 rem in the copy.

```run
cp shop/src/brand.aivl wide
sed 's/column: 42.0/column: 7.0/' wide > shop/src/brand.aivl
aivk check shop --no-browser
```

```output
H015 · brand.dress · Columns · Give Grid least a length from 8 to 90 rem.
```

Restore the width to 42 rem.

```run
cp wide shop/src/brand.aivl
aivk judge shop
```

```output
OK · 2 pages
```

## Compare fares in a table

We can put the same prices in a [table](aiv-html.md#table). Use `+=` to let `main` call `table.view` and keep its permission to build the row of links.

```run
aivk form modules/main --project shop imports+=base/table calls+=base/table.view
aivk form modules/brand --project shop imports+=aiv/style
```

```output
modules/main · 5 of 5 filled.
modules/brand · 5 of 5 filled.
```

Four columns can already exceed a 320 pixel screen. The limit depends on the words and padding. Give the block around the table its own look in `shop/src/looks.aivl`. In `shop/src/brand.aivl`, use [Scroll](aiv-style.md#style-type) to let readers move the table sideways without moving the whole page.

```aiv looks
Look = Heading | Columns | Panel | Crossings | Destination | ScrollArea
```

```aiv brand
plum = colors.pair("#682449", "#ffffff")
site = Theme(..theme.base, accent: plum, column: 42.0, radius: 0.0)
dress look = case look
  Heading -> theme.cover(site)
  Columns -> theme.grid(site)
  Panel -> theme.panel(site)
  Crossings -> theme.row(site)
  Destination -> theme.action(site)
  ScrollArea -> [Scroll]
```

Save these two lines in `fares.aivl` beside the `shop` folder. We use `Heading` for the column and row headers and `Panel` for the prices. Both keep the styles we chose in `dress`.

```text fares.aivl
rows = [#("Single", ["4"]), #("Return", ["7"])]
fares = table.view(ScrollArea, Heading, Panel, "Prices in euros", ["Ticket", "Price"], rows, "No fares available.")
```

Replace the last two equations of `shop/src/main.aivl` with these lines. The **Times** page keeps its grid of sailing times.

```run
sed '/^fares =/,$d' shop/src/main.aivl > pages.aivl
cat pages.aivl fares.aivl > shop/src/main.aivl
aivk judge shop --tree
```

```output
...
  heading 1 Ferry fares
  table Prices in euros
   row
    columnheader Ticket
    columnheader Price
   row
    rowheader Single
    cell 4
   row
    rowheader Return
    cell 7
...
OK · 2 pages
```

Give the table a caption that names it. The Kit accepts an empty caption, which leaves it unnamed. Each [tuple](lists-and-tuples.md#tuples) gives the name of a row and a list of text cells. A link, a button or a status in a cell needs a view of your own. With `rows = []`, the page shows “No fares available.” in place of the table.

To add a column, add a heading and one string to each list of cells. The [judge](judging-a-page.md) reports [`Y006`](diagnostics.md#y006) if the rows have different numbers of columns.

## Show a result in words

Which sailings still have seats? On the **Times** page we will label two crossings. The site decides when a crossing is full and what each label says.

```run
aivk form modules/main --project shop imports+=base/status calls+=base/status.show
aivk form modules/brand --project shop imports+=base/status calls+=base/status.style
```

```output
modules/main · 5 of 5 filled.
modules/brand · 5 of 5 filled.
```

Add two looks in `shop/src/looks.aivl`.

```aiv looks
Look = Heading | Columns | Panel | Crossings | Destination | ScrollArea | Plain | Notice
```

In `shop/src/brand.aivl`, use the paper colors for “Seats available” and the plum accent for “Sold out”. Both labels take the corner radius and a fifth of the spacing of our theme.

```aiv brand
plum = colors.pair("#682449", "#ffffff")
site = Theme(..theme.base, accent: plum, column: 42.0, radius: 0.0)
dress look = choose(site, look)
choose t look = case look
  Heading -> theme.cover(t)
  Columns -> theme.grid(t)
  Panel -> theme.panel(t)
  Crossings -> theme.row(t)
  Destination -> theme.action(t)
  ScrollArea -> [Scroll]
  Plain -> status.style(t, t.paper)
  Notice -> status.style(t, t.accent)
```

Save these lines in `times.aivl` beside `fares.aivl`. Each crossing has 40 seats.

```text times.aivl
availability booked =
  booked >= 40 -> status.show(Notice, "Sold out")
  _ -> status.show(Plain, "Seats available")
crossing time booked = [html.look(Panel), html.h2(time), availability(booked)] |> html.article
hours = [html.look(Columns), crossing("9 am", 39), crossing("10 am", 40)] |> html.div
```

The function `status.show` puts a static label in [html.span](aiv-html.md#span). With `""` it leaves out the span and its padding.

Replace the old `hours` equation in `shop/src/main.aivl`. Build both pages and check the table caption on one and the grid with both labels on the other.

```run
sed '/^hours =/d' shop/src/main.aivl > with-fares.aivl
cat with-fares.aivl times.aivl > shop/src/main.aivl
aivk build shop
grep -o '<caption>[^<]*</caption>' shop/build/main/index.html
grep -o '<div class="aiv-look-columns">' shop/build/main/times/index.html
grep -oE '<span class="aiv-look-(plain|notice)">[^<]*</span>' shop/build/main/times/index.html
```

```output
Built · shop/build/main · 2 pages · 1 other file
...
<caption>Prices in euros</caption>
<div class="aiv-look-columns">
<span class="aiv-look-plain">Seats available</span>
<span class="aiv-look-notice">Sold out</span>
```

Try `t.paper` for both looks. The words still tell us which crossing has seats.

The repository has a complete example in `bench/pages/ferry`. Its two brands use the same views and six page cases. Follow its README to compare both versions.

You can run `aivk check shop --browser` to [check the pages in Chromium](judging-a-page.md#text-and-background-colors).

For sites that already have a stylesheet, see [typed styles](typed-styles.md).
