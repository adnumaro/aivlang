# Icons, states and values

A design shows things that no text says: an icon, the chosen one of several links, a button that is out of use, a bar that is as long as an amount. In this guide each of them gets a part of the page, with the words for a person who cannot see it.

## An icon

`html.svg` draws in the page itself. It takes the width and the height of a grid, what a person hears for the drawing, and its shapes:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/html grants=Print
```

```css
.icon { fill: none; stroke: currentColor; stroke-width: 2 }
.bar { display: block; height: 8px; background: green; width: calc(attr(data-part type(<number>), 0) * 1%) }
[data-tide=high] { color: blue }
```

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Boats", head: html.stylesheet("/site.css"), before: [], main: seek, after: [])
seek = "https://boats.example/search", glass |> html.a html.p
glass = 16, 16, Alt("Search"), [html.class("icon"), html.circle(7.0, 7.0, 5.0), html.shape("M11 11l3.5 3.5")] |> html.svg
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Boats</title><link rel="stylesheet" href="/site.css?v=91ea7dae9ddf"></head><body><main><p><a href="https://boats.example/search"><svg width="16" height="16" viewBox="0 0 16 16" role="img" aria-label="Search" class="icon"><circle cx="7" cy="7" r="5"></circle><path d="M11 11l3.5 3.5"></path></svg></a></p></main></body></html>
```

`html.shape` is a path in [the notation of SVG](https://developer.mozilla.org/en-US/docs/Web/SVG/Reference/Attribute/d), as drawing tools export it. Aiv refuses a path with a character that no path has, because a browser would leave out the rest of the drawing without a word. `html.circle` takes the middle and the radius, `html.rect` a corner, the width and the height, and `html.g` gives several shapes one class. A drawing holds nothing else: no text, no address and no script.

Its colors and lines come from the stylesheet, because each of them is a property of CSS. `currentColor` is the color of the text around the icon. Without a rule a browser fills each shape with black.

As for an image, we write `Alt` with the words that a person hears, or `Decoration` if the text beside the icon says the same.

## A drawing from a file

A designer hands over a larger drawing as an SVG file. We put it in `static`, and `html.img` shows it. A browser draws such a file into a box of whole pixels, so fine lines and noise can look a little different from the same drawing in the page. `html.inline` takes the same file and puts the drawing into the page itself:

```text shop/static/boat.svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
  <defs><linearGradient id="sea"><stop stop-color="#0b5f6a"/><stop offset="1" stop-color="#ffffff"/></linearGradient></defs>
  <path fill="url(#sea)" d="M2 20h20v2H2z"/>
  <path style="mix-blend-mode:multiply" d="M4 18L12 3l8 15z"/>
</svg>
```

```aiv main
main!Print = page |> html.render print
page = Html(lang: "en", title: "Boats", head: [], before: [], main: boat, after: [])
boat = "/boat.svg", Alt("A boat at sea"), html.id("boat") |> html.inline html.p
```

```run
aivk run shop
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Boats</title><link rel="stylesheet" href="/drawing.css?v=8f6558c987a3"></head><body><main><p><svg role="img" aria-label="A boat at sea" viewBox="0 0 24 24" id="boat"><defs><linearGradient id="aiv-draw-1-sea"><stop stop-color="#0b5f6a"></stop><stop offset="1" stop-color="#ffffff"></stop></linearGradient></defs><path fill="url(#aiv-draw-1-sea)" d="M2 20h20v2H2z"></path><path d="M4 18L12 3l8 15z" class="aiv-draw-multiply"></path></svg></p></main></body></html>
```

The Kit gives each `id` a name of its own, so the same drawing can stand in a page twice. No page of Aiv loads a style that stands in it. So the Kit turns a style of the drawing into attributes, and what no attribute can say goes into `/drawing.css`, which it writes and which the page loads by itself.

An SVG with just `width="24"` keeps that width. The `viewBox` supplies the proportions. An icon with both dimensions set to `1em` follows the size of the text. Use `html.size` to set both dimensions yourself. A gradient or pattern with both `href` and `xlink:href` uses `href` in either order.

A rule inside `<style media="print">` is for paper only. Move it to an `@media print` rule in the page stylesheet before using `html.inline`. The Kit refuses a conditional style in the file with `H016`. Use `html.img` to keep the drawing in its own file.

A drawing in a page could do more than draw. So the Kit takes only shapes, gradients, patterns, masks and filters, and refuses everything else with the line of the file:

```text shop/static/boat.svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
  <a href="https://boats.example/"><path d="M4 18L12 3l8 15z"/></a>
</svg>
```

```run
aivk check shop
```

```output
H016 · "static/boat.svg" · line 2 · The drawing has the element a. It is a link inside a drawing, which nobody sees as one. Take it out, and put html.a around html.inline.
  src/main.aivl:3:8
  | boat = "/boat.svg", Alt("A boat at sea"), html.id("boat") |> html.inline h
  |        ^
```

Some short files keep a browser busy for minutes: a mask of ten shapes, each with a mask of ten shapes, and so on. The page stays empty meanwhile. So the masks, clips, patterns and filters of a drawing may make a browser draw at most 10,000 parts, counted each time that one is used, and they use each other at most 64 deep. Chromium on one computer drew 10,000 in half a second. The Kit does not look into a file of `html.img`, and a browser can stop at the same drawing there.

Each visit loads the drawing again with its page, and a browser keeps a file. So write `html.img` unless the design shows a difference or the stylesheet has to color the parts. The Kit cannot tell whether a rule such as `path { fill: none }` changes the drawing. [A comparison with the design](comparing-with-a-design.md) shows it.

## Words for a sign

A button that shows only an icon or a sign needs words. `html.label` gives them, and a link and a `summary` take it too:

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Boats", head: [], before: [], main: more, after: [])
more = [html.label("More about Lark"), html.text("…")] |> html.summary html.popover("Built in 1962.")
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Boats</title></head><body><main><button type="button" popovertarget="popover::29020304964710" aria-label="More about Lark">…</button><div popover="" role="group" aria-label="More about Lark" id="popover::29020304964710">Built in 1962.</div></main></body></html>
```

The label takes the place of the text for a person who hears the page. So it has to hold every word that shows: `aivk judge` refuses a button that shows "Keep" and says "Delete". The label can add words, as in `html.label("Rename Lark")` for a button that shows "Rename" in each row.

## Chosen, on and out of use

Three functions take a `Bool`, so the state comes from the data without a `case`:

| Function | Where | What a person hears |
|---|---|---|
| `html.current(on)` | in the list of a link | that this link is the chosen one of several |
| `html.pressed(on)` | in the list of a button | that what the button turns on is on, or that it is off |
| `html.disabled(off)` | in the list of a button | that nobody can press the button now |

A tab, or a filter that a link has to say, is a link to [another state of the page](a-site.md#the-state-of-a-page). [What stays in the browser](what-stays-in-the-browser.md#three-places) has the rule for the others. `html.group` holds the links together and gives them a name:

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Boats", head: [], before: [], main: filters("late"), after: [])
filters now = "Show", [show("All", "all", now), show("Late", "late", now)] |> html.group
show words one now = html.path(["boats", one]), [html.current(one == now), html.text(words)] |> html.a
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Boats</title></head><body><main><section role="group" aria-label="Show"><a href="/boats/all">All</a><a href="/boats/late" aria-current="true">Late</a></section></main></body></html>
```

A stylesheet finds them with `[aria-current]`, `[aria-pressed=true]` and `:disabled`. A button that is out of use may be pale: [the browser check](judging-a-page.md#text-and-background-colors) asks for no contrast there. Write its pair of colors in [`When(":disabled", [...])`](aiv-style.md#states-and-screens). A pair in any other place of a dress needs the contrast, because the Kit does not know where the look is used.

A button of [an act](forms-and-acts.md) that is out of use keeps its words, and nothing of the act stays in the page. So the service has not offered the act, and `aivk walk` says so if no other page does. In an `html.form` only the button is out of use, and the form is still there. Neither keeps anybody from an act for good: if nobody may do it, that belongs in [the rule](transactions-and-votes.md).

A service with [several kinds of record](several-kinds.md#acts-name-their-kind) leaves out a button whose operation refuses, also one that is out of use. To say there that something is sold out, use a text and no button.

## An amount

`html.progress` shows so much of a whole. Every browser draws a bar, and a person hears the words and the amount:

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Boats", head: [], before: [], main: html.progress("Berths taken", 62, 100), after: [])
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Boats</title></head><body><main><progress aria-label="Berths taken" value="62" max="100"></progress></main></body></html>
```

## A value for the stylesheet

A look that depends on a number needs that number in the stylesheet. `html.data` writes it, and the rule `.bar` above reads it with `attr`:

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Boats", head: html.stylesheet("/site.css"), before: [], main: [bar(62), tide("high")], after: [])
bar taken = [html.class("bar"), html.data("part", f"$taken:d")] |> html.span
tide now = [html.data("tide", now), html.text("The tide is " <> now)] |> html.p
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Boats</title><link rel="stylesheet" href="/site.css?v=91ea7dae9ddf"></head><body><main><span class="bar" data-part="62"></span><p data-tide="high">The tide is high</p></main></body></html>
```

The value can come from data. The name stands in the source, and a stylesheet of the page has to read it. If none does, the Kit refuses the value, as it does with a class:

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Boats", head: html.stylesheet("/site.css"), before: [], main: bar(62), after: [])
bar taken = [html.class("bar"), html.data("share", f"$taken:d")] |> html.span
```

```output
H009 · The value "share" does nothing, because static/site.css has no rule that reads it. Write one with attr(data-share) or [data-share] in a rule, or take the value out.
  src/main.aivl:3:43
  | bar taken = [html.class("bar"), html.data("share", f"$taken:d")] |> html.s
  |                                           ^
```

A person who cannot see the page hears nothing of the value, so the text has to say it too.

## A text that changes

When a page changes, a screen reader goes on where it was. `html.output` marks a text that it says at once if it is another one on the next page, such as how many boats a filter leaves:

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Boats", head: [], before: [], main: html.output("2 boats are late"), after: [])
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Boats</title></head><body><main><output>2 boats are late</output></main></body></html>
```

It stands on its own, and not in a line, a heading or a link.

## Which browsers

Everything here works in the browsers that run [menus and dialogs](menus-and-dialogs.md#which-browsers), with one exception. A rule that reads a number with `attr(... type(<number>), ...)` needs Chrome 133, Firefox 155 or Safari 27.3, by the [data of MDN](https://github.com/mdn/browser-compat-data) of 28 December 2026. An older browser leaves out that rule. So a bar has its full width there, or the one of a rule before it. For an amount `html.progress` needs no such rule. A selector such as `[data-tide=high]` works in every browser.

In the next guide we link [several pages](a-site.md) to a site.
