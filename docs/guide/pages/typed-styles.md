# Typed styles

The site in this guide uses the `plain` example and a stylesheet of its own. Its Aiv code names styles. Its CSS sets the colors.

To write the colors and layout in Aiv, see [aiv/style](aiv-style.md) and the recipe in `examples/looks`. Run `aivk dev examples/looks` from the repository root and choose a batch size. Change `brand.aivl` to change the appearance while keeping the same views.

## A working example

The site in `examples/styled` lists three workshops. It gives a full workshop a gold badge and says "Full" in words. The three [cases](cases-of-a-page.md) check the places left, the links and the directions for a workshop.

Start at the root of the Aiv repository with `bin/aivk` built. We save the path to the repository in `AIV` and work in an empty directory.

```sh
AIV="$PWD"
export PATH="$AIV/bin:$PATH"
cd "$(mktemp -d)"
```

Check the example from there.

```run
aivk judge "$AIV/examples/styled"
```

```output
OK · 5 pages · 3 cases
```

The list and the three workshop pages use the library. The page for an unknown address has no stylesheet.

## Use the library in another site

We start with a site called `shop` that has a page of its own for prices. Run all the commands from the directory above `shop`.

```run
mkdir -p shop/src shop/static
printf 'entry = "main"\n' > shop/aiv.toml
aivk form modules/sitemap --project shop exports=none
aivk form modules/main --project shop exports=view imports=aiv/html,sitemap
aivk form pages/sitemap --project shop view=main.view Home.path=/ Prices.path=/prices/
```

```output
modules/sitemap · 5 of 5 filled.
modules/main · 5 of 5 filled.
pages/sitemap · 11 of 11 filled.
```

Write the type of the pages and our own stylesheet.

```run
printf 'Page = Home | Prices\n' > shop/src/sitemap.aivl
printf 'h1 { font-family: system-ui, sans-serif }\n' > shop/static/site.css
```

The library consists of two Aiv modules, their [contracts](modules-and-permissions.md) and a stylesheet. To install it, copy the three `plain` folders into your project. Check that the destination folders do not already contain a `plain` folder, and create `static` if it does not exist.

```run
lib="$AIV/examples/styled"
cp -R "$lib/src/plain" shop/src/
cp -R "$lib/contracts/modules/plain" shop/contracts/modules/
cp -R "$lib/static/plain" shop/static/
aivk form modules/main --project shop imports+=plain/look,plain/styles calls+=plain/look.head,plain/look.style
```

```output
modules/main · 5 of 5 filled.
```

You can edit these files in your project. To update the library, compare them with the same folders in a newer copy of the repository.

Write the view in `shop/src/main.aivl`. The start page takes both stylesheets. The prices page takes only our own.

```run
cat > shop/src/main.aivl <<'END'
view page = case page
  Home -> frame("Fares", [look.head, html.stylesheet("/site.css")], link)
  Prices -> frame("Prices", html.stylesheet("/site.css"), html.p("All trips cost 90 euros."))
frame title head part = Html(lang: "en", title, head, before: [], main: [html.h1(title), part], after: [])
link = Prices, [look.style(Action(Ink)), html.text("See prices")] |> html.a
END
```

Build the site and check the link on the start page and the stylesheet on the prices page.

```run
aivk build shop
grep -o '<a [^>]*>[^<]*</a>' shop/build/main/index.html
grep -o '<link rel="stylesheet"[^>]*>' shop/build/main/prices/index.html
```

```output
Built · shop/build/main · 2 pages · 2 other files
...
<a href="/prices/" class="plain-action plain-ink">See prices</a>
<link rel="stylesheet" href="/site.css?v=…">
```

## Choosing a style

`look.head` gives the page its link to `/plain/look.css`. `look.style` takes a `Style` and gives the element its [class](html-pages.md#attributes). The view chooses the element, the words and where a link goes.

| Style | What it does |
|---|---|
| `Frame` | Sets a white background, dark text, a system font, automatic side margins and a maximum width of `64rem` |
| `Row` | Distributes spare space between items (`justify-content: space-between`) and lets them wrap onto more lines (`flex-wrap: wrap`) |
| `Grid` | Fits columns into the width available |
| `Panel(Ink)` | Gives a section or another part space and a border |
| `Badge(Mint)` | Marks a few words with a rounded background |
| `Action(Gold)` | Gives a link or button a border and padding. Both inherit the surrounding font and line height and use a weight of 600 |

The last three take a `Tone`, one of `Paper`, `Ink`, `Mint` and `Gold`. Each gives a pair of colors for the text and its background. We can change the link to `Action(Mint)` without changing the address.

```run
sed 's/Action(Ink)/Action(Mint)/' shop/src/main.aivl > main.txt
cp main.txt shop/src/main.aivl
aivk build shop
grep -o '<a [^>]*>[^<]*</a>' shop/build/main/index.html
```

```output
Built · shop/build/main · 2 pages · 2 other files
...
<a href="/prices/" class="plain-action plain-mint">See prices</a>
```

## What the types check

A link can take two styles. We give the same link both `Action(Mint)` and `Badge(Gold)`.

```run
sed 's/, html.text/, look.style(Badge(Gold)), html.text/' main.txt > shop/src/main.aivl
aivk check shop
aivk build shop
grep -o '<a [^>]*>[^<]*</a>' shop/build/main/index.html
```

```output
OK · 4 modules · 7 functions · types, architecture, and effects
Judged · 2 pages
Contrast · Chromium drew …
...
Built · shop/build/main · 2 pages · 2 other files
...
<a href="/prices/" class="plain-action plain-mint plain-badge plain-gold">See prices</a>
```

The Kit writes all four classes without warning about the two tones. CSS decides which rules take effect. Use one style per element to avoid competing tones.

A string cannot take the place of a `Tone`.

```run
sed 's/Action(Mint)/Action("ink")/' main.txt > shop/src/main.aivl
aivk check shop
```

```output
T001 · Expected Tone and found String.
  src/main.aivl:5:35
  | link = Prices, [look.style(Action("ink")), html.text("See prices")] |> htm
  |                                   ^
```

If we leave out `look.head`, the class has no rule on the page even when the file is in `static`.

```run
sed 's/look.head, //' main.txt > shop/src/main.aivl
aivk check shop
```

```output
H009 · The class "plain-action" does nothing, because this page does not load static/plain/look.css, which has a rule for it. Put html.stylesheet("/plain/look.css") into head of Html, or take the class out.
...
```

The Kit checks class names in the stylesheets the page loads. With Chromium, `aivk check` also [samples contrast](judging-a-page.md#text-and-background-colors) for text over solid backgrounds. Giving the gold badge the same color for its words and its background makes `Full` disappear and gives `Y025`, as does any text with a contrast below 4.5:1. Every other choice of style is yours.

Restore the view with `look.head` and just the mint action, then rebuild the site.

```run
cp main.txt shop/src/main.aivl
aivk build shop
grep -o '<a [^>]*>[^<]*</a>' shop/build/main/index.html
```

```output
Built · shop/build/main · 2 pages · 2 other files
...
<a href="/prices/" class="plain-action plain-mint">See prices</a>
```

In the next guide we [serve a site](serving-a-site.md).
