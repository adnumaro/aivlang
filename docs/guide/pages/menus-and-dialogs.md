# Menus and dialogs

A page can hold more than it shows at first. In this guide we build a menu that opens beside its button, a dialog that opens over the page, and questions of which one at most is open. The browser opens and closes them, so nobody writes a script or an `id` for that.

## A menu

`html.popover` takes a `summary` and a list, as [`html.details`](aiv-html.md#details) does. The `summary` is a button, and what stands in the list shows after somebody presses it:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/html grants=Print
```

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Boats", head: [], before: [], main: menu, after: [])
menu =
  boat = html.a("https://boats.example/lark", "Its history")
  html.summary("More about Lark"), [html.p("Built in 1962."), boat] |> html.popover
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Boats</title></head><body><main><button type="button" popovertarget="popover::@https%3A%2F%2Fboats.example%2Flark;295716879887373">More about Lark</button><div popover="" role="group" aria-label="More about Lark" id="popover::@https%3A%2F%2Fboats.example%2Flark;295716879887373"><p>Built in 1962.</p><a href="https://boats.example/lark">Its history</a></div></main></body></html>
```

The Kit writes the button, the name of the list for a screen reader, and an `id` that ties the two together. A second press, a press beside the menu or the Escape key closes it. If the focus was in the menu, it goes back to the button.

Opening a menu is no [act](forms-and-acts.md). It changes nothing in the service, and the service does not hear of it. What stands in the menu can be links, forms and buttons for acts, and any other part that stands in a `div`.

Two buttons with the same words that open different things are [refused](judging-a-page.md), so "More" in each row of a list is not enough. The words of the link or the button inside can be the same in each menu, because nobody meets two menus at once.

## A dialog

While a dialog is open, nothing behind it can be pressed. It takes the same two values. `html.close` is a button that closes it:

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Boats", head: [], before: [], main: rent, after: [])
rent = html.summary("Rent Lark"), [html.p("Call us, and bring your licence."), html.close("Close")] |> html.dialog
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Boats</title></head><body><main><button type="button" commandfor="dialog::70429093577968" command="show-modal" popovertarget="dialog::70429093577968">Rent Lark</button><dialog popover="" closedby="any" aria-label="Rent Lark" id="dialog::70429093577968"><p>Call us, and bring your licence.</p><button type="button" commandfor="dialog::70429093577968" command="close" popovertarget="dialog::70429093577968" popovertargetaction="hide">Close</button></dialog></main></body></html>
```

The Escape key closes a dialog too, and in most browsers a press outside it. A person with a phone may have neither, so `aivk judge` asks for an `html.close` in each dialog. The first button or link in the list gets the focus. If the dialog asks before something that nobody can undo, put `html.close` first. The guide on [forms and acts](forms-and-acts.md#asking-before-an-act) has such a dialog.

A popover takes an `html.close` as well. Anywhere else it closes nothing, and Aiv refuses it:

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Boats", head: [], before: [], main: rent, after: [])
rent = [html.p("Call us."), html.close("Close")] |> html.section
```

```output
T001 · html.close goes in html.dialog or html.popover only, however deep, and closes the one around it.
  src/main.aivl:2:69
  | e: "Boats", head: [], before: [], main: rent, after: [])
  |                                         ^
```

A dialog can stand in a menu. It opens over the menu, and once it closes the menu is still there.

## One of several

A `details` shows its list below its `summary`, in the page itself. With `html.name` several of them belong together, and the browser closes one when somebody opens another:

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Questions", head: [], before: [], main: [pays, rains], after: [])
pays = html.summary("Who pays?"), [html.name("rent"), html.id("pays"), html.p("Whoever rents the boat.")] |> html.details
rains = html.summary("What if it rains?"), [html.name("rent"), html.id("rains"), html.p("You get your money back.")] |> html.details
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Questions</title></head><body><main><details name="rent" id="pays"><summary>Who pays?</summary><p>Whoever rents the boat.</p></details><details name="rent" id="rains"><summary>What if it rains?</summary><p>You get your money back.</p></details></main></body></html>
```

## Their look

Each part takes classes of its own. Those in the list of `html.summary` belong to the button, and those in the second list to what opens:

```css
.dots { border: 0 }
.menu { margin: 0; inset: auto; position-area: bottom span-right }
.sure::backdrop { background: rgb(0 0 0 / 40%) }
```

```aiv
main!Print = page |> html.render print
page = Html(lang: "en", title: "Boats", head: html.stylesheet("/site.css"), before: [], main: menu, after: [])
menu =
  more = [html.class("dots"), html.text("More about Lark")] |> html.summary
  more, [html.class("menu"), html.p("Built in 1962.")] |> html.popover
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Boats</title><link rel="stylesheet" href="/site.css?v=f4a7b8aaa453"></head><body><main><button type="button" popovertarget="popover::89858995615862" class="dots">More about Lark</button><div popover="" role="group" aria-label="More about Lark" class="menu" id="popover::89858995615862"><p>Built in 1962.</p></div></main></body></html>
```

Without a stylesheet a browser puts both in the middle of the window. A popover knows its button, so `position-area` places it beside the button and needs no name for it. `inset: auto` and `margin: 0` take away what the browser sets. `::backdrop` is the page behind an open dialog, and `:popover-open` and `dialog[open]` say that one is open. `html.popover` gives a `div` and `html.dialog` a `dialog`, right after their button.

## When the page changes

The script of the Kit updates the open page. An open menu or dialog can stay open when other rows come or go. After a successful act, the menu or dialog and those around it normally close. A menu stays open if it contains the [confirmation](aiv-html.md#page-message). If the service refuses the act, the menu or dialog stays open with the reason in it.

The Kit makes the `id` from what somebody can do in the list: each form with the values that it fixes, such as the key of a record, and where each link leads. At its end stands a number made of all that the list says. So two buttons open the same one only if both lists do the same and say the same. If a text changes, an open one stays open with the new text and with what somebody typed. It closes if a form or a link changes. It also closes when its text changes and nothing else tells it from another one, because both do the same or have no form and no link. An `html.id` in the list takes the place of all this.

## Which browsers

The parts work without the script of the Kit. The table has the first version of each browser, from the [data of MDN](https://github.com/mdn/browser-compat-data) of 28 December 2026:

| | Chrome | Firefox | Safari |
|---|---|---|---|
| A menu opens and closes | 114 | 125 | 17 |
| A dialog opens, and the page behind it is blocked | 135 | 144 | 26.2 |
| One `details` of several is open | 120 | 130 | 17.2 |
| A press outside closes a dialog | 134 | 141 | 27.3 |
| `position-area` finds the button | 133 | 147 | 26 |

An older browser that knows menus opens a dialog like one: over the page, but the page behind it can still be pressed. A browser that knows neither opens nothing, and then nobody reaches an act that stands only in a dialog. We have tried the parts in Chromium 160, with a keyboard and a mouse, and also as such an older browser. Nobody has tried them in Firefox or Safari.

A person who hears the page gets the button, and after a press the menu or the dialog with its name. A menu here is a group of links and buttons that the Tab key goes through. It has no movement with the arrow keys.

In the next guide a page gets [icons, states and values](icons-and-states.md).
