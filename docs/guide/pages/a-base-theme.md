# A base theme

If you have no design for a site, you can start with the colors, spacing and layout of `examples/theme`. We will use the same theme for a list of walks and a list of ferry fares, then change the fares page without editing its view.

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

Run `aivk dev "$AIV/examples/theme"` to see the walks. Each walk has a link to its directions. On the next page, **All walks** takes you back. The two links have the same look, `RouteLink`.

## Copy the library

The Kit includes [aiv/style](aiv-style.md). The theme is a source library in the Aiv repository. It consists of two Aiv modules and their [contracts](modules-and-permissions.md).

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

Our site has one page. Its heading, the group of fares and each fare have a look of their own.

```run
aivk form modules/sitemap --project shop exports=none
aivk form modules/looks --project shop exports=none
aivk form modules/main --project shop exports=view imports=aiv/html,sitemap,looks
aivk form modules/brand --project shop exports=dress imports=looks,base/theme calls=base/theme.base,base/theme.cover,base/theme.grid,base/theme.panel
aivk form pages/sitemap --project shop view=main.view Home.path=/
aivk form looks/looks --project shop dress=brand.dress
```

```output
modules/sitemap · 5 of 5 filled.
modules/looks · 5 of 5 filled.
modules/main · 5 of 5 filled.
modules/brand · 5 of 5 filled.
pages/sitemap · 9 of 9 filled.
looks/looks · 1 of 1 filled.
```

Save the next two lines in `shop/src/sitemap.aivl` and `shop/src/looks.aivl`, respectively.

```aiv sitemap
Page = Home
```

```aiv looks
Look = Heading | Fares | Fare
```

In `shop/src/main.aivl`, use [html.look](aiv-html.md#look) for each part. Load the stylesheet at `/look.css`. The Kit writes it when it builds the site.

```aiv main
view page = case page
  Home -> Html(lang: "en", title: "Ferry fares", head: html.stylesheet("/look.css"), before: [], main: [heading, fares], after: [])
heading = [html.look(Heading), html.text("Ferry fares")] |> html.h1
fares = [html.look(Fares), fare("Single", "4 euros"), fare("Return", "7 euros")] |> html.div
fare name price = [html.look(Fare), html.h2(name), html.p(price)] |> html.article
```

## Choose a style for each look

In `shop/src/brand.aivl`, the function `dress` takes one look and gives a list of styles. All three rows use the same settings, `theme.base`.

```aiv brand
site = theme.base
dress look = case look
  Heading -> theme.cover(site)
  Fares -> theme.grid(site)
  Fare -> theme.panel(site)
```

```run
aivk build shop
grep -o 'min([0-9]*rem, 100%)' shop/build/main/look.css
aivk check shop --no-browser | grep '^Contrast'
```

```output
Built · shop/build/main · 1 page · 1 other file
...
min(20rem, 100%)
Contrast · Heading · #ffffff on #174c40 · 9.79:1
Contrast · Fare · #19352d on #ffffff · 13.22:1
```

The two fares fit side by side when there is room for two columns of 20 rem and the gap between them. On a screen narrower than one column, the column takes the available width. The ratios describe the [pairs of colors](aiv-colors.md) in the two rows that have them.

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
  Fares -> theme.grid(site)
  Fare -> theme.panel(site)
```

```run
aivk build shop
grep -o 'min([0-9]*rem, 100%)' shop/build/main/look.css
aivk check shop --no-browser | grep '^Contrast'
```

```output
Built · shop/build/main · 1 page · 1 other file
...
min(42rem, 100%)
Contrast · Heading · #ffffff on #682449 · 10.84:1
Contrast · Fare · #19352d on #ffffff · 13.22:1
```

The heading now has a plum background. The fares need wider columns, have square corners and keep their original colors. The other fields you can set are `canvas`, `paper` and `space`. Each color field takes a pair. The base theme has one pair per field. For a second pair use [colors.dark](aiv-colors.md#dark).

The [limits on styles](aiv-style.md#style-type) apply to the theme too. Try a column of 7 rem in the copy.

```run
cp shop/src/brand.aivl wide
sed 's/column: 42.0/column: 7.0/' wide > shop/src/brand.aivl
aivk check shop --no-browser
```

```output
H015 · brand.dress · Fares · Give Grid least a length from 8 to 90 rem.
```

Restore the width to 42 rem.

```run
cp wide shop/src/brand.aivl
aivk judge shop
```

```output
OK · 1 page
```

You can run `aivk check shop --browser` to [check the pages in Chromium](judging-a-page.md#text-and-background-colors).

In the next guide we [use typed styles with a stylesheet of our own](typed-styles.md).
