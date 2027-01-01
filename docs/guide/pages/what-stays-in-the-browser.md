# What stays in the browser

Some of what a person does on a page concerns nobody else: they open an answer, hide the summaries or fill in a slip to print it. In this guide we choose the place for each thing that a person does, and write a form that asks nobody.

## Three places

One question decides where it belongs: who has to know it?

| Who has to know it | Where it stands | How we write it |
|---|---|---|
| The server, whoever gets the link, or the page after it loads again | in the address | a field of the page, with [a link or a form to another state](a-site.md#the-state-of-a-page) |
| Everybody, because the service stores it | in the service | [an act](forms-and-acts.md) |
| Nobody. The browser shows, hides or checks what is already on the page | in the browser | [`details`](aiv-html.md#details), [`popover`](aiv-html.md#popover), [`dialog`](aiv-html.md#dialog), [`toggle`](aiv-html.md#toggle) or [`local_form`](aiv-html.md#local-form) |

A filter shows the difference. If the whole list is on the page, a checkbox can hide a part of it, and the browser needs nobody for that. If the page has only the first rows of a long list, the browser cannot show the others, so the filter is a field of the page. The same holds if somebody wants to send the filtered list to a friend.

Do not count on such a part staying as it was. When the page loads again, the box of an `html.toggle` is empty, and a local form starts with the values its author gave it. No Aiv code can read either of them.

## A form that asks nobody

A studio wants a slip that visitors fill in, print and leave at the desk. Nothing of it goes to a service, so it is an `html.local_form`:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/html grants=Print
```

```css
.error { display: none }
input:user-invalid + .error { display: block }
```

```aiv
Slip(name String)
main!Print = page |> html.render print
page =
  slip = html.local_form(Slip(_), filling)
  Html(lang: "en", title: "Slip", head: html.stylesheet("/site.css"), before: [], main: [html.h1("Slip"), slip], after: [])
filling name =
  nobody = name, [html.class("error"), html.text("Enter your name.")] |> html.error_for
  [html.label_for(name, []), html.input(name, "Name", []), nobody, html.submit("Check"), html.reset("Clear")]
```

```output
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="font-src data:; img-src data:"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Slip</title><link rel="stylesheet" href="/site.css?v=b30944c0b9f6"></head><body><main><h1>Slip</h1><form method="dialog" autocomplete="off" id="slip"><label for="slip-name">Name</label><input type="text" id="slip-name" name="name" required="" aria-describedby="slip-name-error" value="" pattern=".*\S.*"><span class="error" id="slip-name-error">Enter your name.</span><button>Check</button><button type="reset">Clear</button></form></main></body></html>
```

The first value has a type of the program, and each of its fields gets a control, as in [a form with an act](forms-and-acts.md#a-form-and-a-button). `_` stands for what the person gives. The function gets the fields in their order. A value such as `Slip("Ana")` fills in the name at the start. Reset restores that value. Even an optional field needs a control.

The Kit writes a form without an address, and `method="dialog"` tells the browser to send nothing. The type says what the browser asks for: a `String` needs a sign that is no space, an `Int` a whole number, a `Day` a day, and a `Result(String, Nil)` can stay empty. With `html.autocomplete("email")` the browser wants an address with an @ sign.

## The words of a mistake

Nobody answers a local form, so its words are on the page from the start. `html.error_for` holds them, and the Kit ties them to their field for a person who hears the page. Giving an ordinary span the same ID leaves the field without that connection. The stylesheet decides when the words show. `:user-invalid` finds a field that is wrong after somebody has typed or pressed the button, and the two rules above are enough.

`form:valid` finds a form whose fields are all right. A rule with it can show a sentence such as "Ready to print". The page has no button that prints, because that needs a script.

A field that can be wrong and does not say why is refused:

```aiv main
Slip(name String)
main!Print = page |> html.render print
page = Html(lang: "en", title: "Slip", head: [], before: [], main: [html.h1("Slip"), html.local_form(Slip(_), filling)], after: [])
filling name = [html.label_for(name, []), html.input(name, "Name", []), html.submit("Check")]
```

```run exit=1
aivk judge shop
```

```output
Y029 · The browser refuses a wrong name, and this form does not say why. Write the words behind the control, as in html.error_for(name, [html.class("error"), html.text("Enter your name.")]), and show them with a rule such as input:user-invalid + .error { display: block }.
  src/main.aivl:4:43 · main.filling · main.page
  | filling name = [html.label_for(name, []), html.input(name, "Name", []), ht
  |                                           ^
1 finding in 1 page
```

`aivk check --browser` fills in each local form in a window 1280 pixels wide: empty, with a wrong text in each field that can have one, with every field right, and cleared. It fails if the words show at the wrong time in one of these four states.

## What the site can still learn

Submitting a local form sends nothing. `Y029` proves that without a browser: the form has no address and no button that names one, and `method="dialog"` tells the browser to stay.

A stylesheet can ask for a picture only when a box is ticked. It can also hide a panel that uses a picture, or load a font when a visitor types a particular letter. Each request can tell the site what changed.

On a page with a local form, the Kit puts those pictures and fonts into the stylesheets as `data:` URLs, including files named by imported stylesheets. The page links to its own copies when the files change. Other pages can still use the original sheets. `aivk check` reports the size in KB for each local page it judges, including imports. The files travel with the styles even if nobody opens the panel.

The browser gets the resource policy before the first stylesheet. The service sends it in the response too. Fonts must come from the sheet itself. An image from `html.img` loads with the page, even with `html.lazy`. The policy allows the origins of those images and of the [icon](aiv-html.md#icon) of the page. A picture from another site still needs [permission](a-site.md) and that site sees its initial request.

A `filter`, `mask` or `clip-path` that names part of a file, as in `url(art.svg#frame)`, can lose its shape when embedded. The Kit reports the file and line with `H008`. Put the shape in an inline drawing or remove the rule.

An ordinary `html.form` on the same page still sends its own fields when submitted. Following a link still opens its destination.

## What it does not do

- It computes nothing. No Aiv code gets the fields, so a price, a count of letters or two fields that have to agree need an act.
- It stands in no `html.dialog`, because a browser closes the dialog when somebody submits the form. A `popover` or a `details` can hold it.
- The Kit asks the browser to keep nothing that somebody types. What a browser offers to fill in by itself, and what it stores or synchronizes, no page can decide. So a sentence such as "Nothing is sent" says nothing about the browser.
- It is a form for the host too. The page of a site on a server gets [the script of the Kit](serving-a-site.md#what-comes-with-each-page), also if a local form is its only one, and the policy lets that script ask the site. Before the browser keeps the page for a step back, the script restores the initial values of the form. A field that started with a value gets that value back. It sends nothing of the form.
- Chromium does not tell a screen reader that a field is wrong. The focus goes to the first wrong field, and its description has the words.

In the next guide we give several pages an address and link them to [a site](a-site.md).

@checks tools/cli/tests/pages/local.rs, tools/cli/tests/compare/local.rs, tools/cli/tests/page_script.rs
