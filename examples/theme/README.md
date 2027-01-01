# Walks from the mill

Choose a walk by distance or time. Each page gives directions from the gate
and a link back to the three walks.

Run from the root of the repository with a built Kit and local OTP.

```sh
bin/aivk build examples/theme
bin/aivk judge examples/theme --tree
bin/aivk dev examples/theme
```

Open the address printed by `dev`. Follow **Start River bend** to the
footbridge directions. In the row at the top, **River bend (here)** marks
the current page. Tab to another link and press Enter to follow it.
The static build also has all four pages, the page for a missing address
and `look.css`.

## Use the same theme elsewhere

The walks use the [theme](src/base/theme.aivl), [settings](src/base/settings.aivl)
and [navigation](src/base/navigation.aivl) of this source library. It also
includes a [table](src/base/table.aivl) with named rows and
[status messages](src/base/status.aivl).

Copy `src/base` and `contracts/modules/base` into another site as shown in
[A base theme](../../docs/guide/pages/a-base-theme.md). The Kit supplies
`aiv/style` and generates the stylesheet. The site names its own
[looks](src/looks.aivl) and chooses a style for each in [dress](src/brand.aivl).

The [view](src/main.aivl) passes `navigation.bar` the name of the navigation,
the current page, the word “here”, two looks and the destinations.
`Links` gives the row room to wrap. `RouteLink`
uses the accent colors. Each destination is a native link. The matching
one has both the visible word and `aria-current="true"`.

## Change the colors and layout

Run these commands from the repository root to try wider columns, square
corners and a plum background for both the heading and the links.

```sh
copy=$(mktemp -d)
cp -R examples/theme/aiv.toml examples/theme/contracts examples/theme/src "$copy"
bin/aivk form modules/brand --project "$copy" imports+=aiv/colors,base/settings
cat > "$copy/src/brand.aivl" <<'END'
plum = colors.pair("#682449", "#ffffff")
site = Theme(..theme.base, accent: plum, column: 42.0, radius: 0.0)
END
sed '1d' examples/theme/src/brand.aivl >> "$copy/src/brand.aivl"
bin/aivk build "$copy"
bin/aivk check "$copy" --browser
cmp examples/theme/src/main.aivl "$copy/src/main.aivl"
bin/aivk dev "$copy"
```

With Chromium, the check includes page width, text colors and keyboard
focus. Use `--no-browser` for the declared color pairs and the page cases
alone. The same five cases check both versions, including every destination.
