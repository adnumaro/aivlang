# Typed styles

In this guide we give a link a style from an Aiv library and keep a stylesheet of our own. We use the library on one page of [a site](a-site.md).

## A working example

The site in `examples/styled` lists three workshops. It gives a full workshop a gold badge and says "Full" in words. The three [cases](cases-of-a-page.md) check the places left, the links and the directions for a workshop.

Set `AIV` to the root of the Aiv repository.

```run
aivk judge "$AIV/examples/styled"
```

```output
OK · 5 pages · 3 cases
```

The list and the three workshop pages use the library. The page for an unknown address has no stylesheet.

## Use the library in another site

We start with a site called `shop` that has a page of its own for prices.

```forms
aivk form modules/sitemap exports=none
aivk form modules/main exports=view imports=aiv/html,sitemap
aivk form pages/sitemap view=main.view Home.path=/ Prices.path=/prices/
```

```aiv sitemap
Page = Home | Prices
```

```css
h1 { font-family: system-ui, sans-serif }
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

Here is `shop/src/main.aivl`. The start page takes both stylesheets. The page of prices takes only our own.

```aiv main
view page = case page
  Home -> frame("Fares", [look.head, html.stylesheet("/site.css")], link)
  Prices -> frame("Prices", html.stylesheet("/site.css"), html.p("All trips cost 90 euros."))
frame title head part = Html(lang: "en", title, head, before: [], main: [html.h1(title), part], after: [])
link = Prices, [look.style(Action(Ink)), html.text("See prices")] |> html.a
```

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
| `Frame` | Sets a maximum width, margins and font for the content inside it |
| `Row` | Puts parts side by side and lets them wrap |
| `Grid` | Fits columns into the width available |
| `Panel(Ink)` | Gives a section or another part space and a border |
| `Badge(Mint)` | Marks a few words with a rounded background |
| `Action(Gold)` | Makes a link or button stand out |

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

Putting `look.head` back gives the same link as the repair in the message. The Kit checks the names of the classes. It does not measure contrast or decide which style suits an element. Another stylesheet can change the result.

In the next guide we [serve a site](serving-a-site.md).
