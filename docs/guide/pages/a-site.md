# A site

In this guide we list the pages of a site in one type, link them to each other and write them as files that any web server can deliver. [HTML pages](html-pages.md) shows how to build one page.

## One type lists the pages

The site of a travel agency has a front page, a page with prices and a page for each town. We write them as the alternatives of a type `Page`, in a module of its own:

```forms
aivk form modules/sitemap exports=none
aivk form modules/main exports=view,towns,lost imports=aiv/html,sitemap
```

```css
.menu { list-style: none }
```

```aiv sitemap
Page = Home | Prices | Town(name String)
```

One function gives the HTML of every page. Here it is `view`, and it has a row for each alternative:

```aiv main
view page = case page
  Home -> frame("Trips", visit)
  Prices -> frame("Prices", html.p("Every trip costs 90 euros."))
  Town(name) -> frame(name, cost)
towns = [Town("Lima"), Town("São Paulo")]
lost = frame("Nothing here", html.p("No page is at this address."))
frame title parts = Html(lang: "en", title, head: html.stylesheet("/site.css"), before: menu, main: [html.h1(title), ..parts], after: [])
visit = "Lima" |> Town html.a("Visit Lima") html.p
cost = Prices, "What it costs" |> html.a html.p
menu =
  trips = Home, "Trips" |> html.a html.li
  prices = Prices, "Prices" |> html.a html.li
  items = [html.class("menu"), trips, prices] |> html.ul
  html.nav("Main", items)
```

A link takes a page: `html.a(Town("Lima"), ...)`. So a link to a page that we do not have cannot be written, and neither can one that leaves the name of the town out. If we add a page to the type, Aiv asks for its row in `view`.

## The address of each page

The type does not say at which address a page is. That is a [contract](contracts.md), because other people keep the addresses of a site. Its form has the name of the module with the type:

```run
aivk form pages/sitemap --project shop view=main.view write=main.towns missing=main.lost Home.path=/ Town.path=/towns/{name}/
```

```output
pages/sitemap · 11 of 11 filled.
Written, and aivk check refuses it:
H006 · contracts/pages/sitemap.aivf · Prices has no address yet. Give one, as aivk form pages/sitemap Prices.path=/prices/.
```

`{name}` stands for the field of `Town`. We left `Prices` out, and the Kit proposes an address for it. We take it:

```run
aivk form pages/sitemap --project shop Prices.path=/prices/
aivk build shop
```

```output
pages/sitemap · 13 of 13 filled.
Built · shop/build/main · 4 pages · 404.html · 1 other file
```

`write` names the towns that we want as files. `missing` names the page for somebody who follows a wrong address. These are all the fields of the form. `view` and each `PAGE.path` need a value, and the others start with one:

| Field | What it says |
|---|---|
| `view` | the function that gives the HTML of every page |
| `write` | the pages with fields that become files |
| `missing` | the page for a wrong address |
| `failed` | the page for [a view that fails](serving-a-site.md#when-a-view-fails) |
| `sign_in` | the page on which a person [signs in](forms-and-acts.md#signing-in) |
| `session_minutes` | how long a browser [stays signed in](pages-of-a-service.md#signing-in-with-a-browser) to a service. A site without one has no use for it |
| `img` | the other sites whose [images](serving-a-site.md#images-of-another-site) a page can show |
| `PAGE.path` | the address of a page |
| `PAGE.state` | the fields of a page that [stand after the `?`](#the-state-of-a-page) |

The program has no `main`. The pages are the program, and `aivk build` writes each of them as a file:

```run
find shop/build/main -type f | sort
grep -o '<main>.*</main>' shop/build/main/index.html
grep -o '<link[^>]*>' shop/build/main/index.html
```

```output
shop/build/main/404.html
shop/build/main/index.html
shop/build/main/prices/index.html
shop/build/main/site.css
shop/build/main/towns/Lima/index.html
shop/build/main/towns/São Paulo/index.html
<main><h1>Trips</h1><p><a href="/towns/Lima/">Visit Lima</a></p></main>
<link rel="stylesheet" href="/site.css?v=6b86664cef62">
<link rel="canonical" href="/">
```

The page for a wrong address is `404.html`, which web servers for files show in that case. An address ends with `/`, and its page is the file `index.html` in the folder of that name. A web server that delivers files finds it without any setting. The value `São Paulo` is one part of the address, whatever characters it has, and a link to it writes them with `%`. The line with `canonical` tells a search engine the one address of the page.

If somebody gives a page another name in the type, its address stays as it is in the contract. The Kit says which command keeps it.

## The files of a site

Stylesheets, images and other files stand in the folder `static` of the project, and `aivk build` copies them. A program names one by its address, as `"/site.css"`. Aiv refuses the name of a file that does not exist:

```text shop/src/main.aivl
view page = case page
  Home -> frame("Trips")
  Prices -> frame("Prices")
  Town(name) -> frame(name)
towns = [Town("Lima")]
lost = frame("Nothing here")
frame title = Html(lang: "en", title, head: html.stylesheet("/style.css"), before: [], main: [], after: [])
```

```run
aivk check shop
```

```output
H008 · "/style.css" is no page and no file of this program. Put the file at static/style.css, or write a value of the type Page for a page.
  src/main.aivl:7:61
  | ang: "en", title, head: html.stylesheet("/style.css"), before: [], main: [
  |                                         ^
```

In the page, the address of the stylesheet had `?v=` and twelve characters after it. They come from the content of the file. So a server can tell the browser to keep the file for ever: if the file changes, its address changes too. The addresses in a stylesheet stay as they are. Each of them has to lead to a file of the folder `static`, and Aiv refuses any other, [also one of another site](serving-a-site.md#images-of-another-site).

Write the value of a page or the address of a file wherever you can, because Aiv checks both. You need `html.path` only for something in the site that is no page and whose name comes from data, such as a picture that a visitor uploaded: `html.path(["uploads", name])`.

## The state of a page

A list of trips can be sorted, and a visitor can be on its second page. That is the same page in another state. The fields for it go into `state`, each with its value at the start:

```text shop/src/sitemap.aivl
Page = Home | Trips(sort Sort, page Int)
Sort = Date | Price
```

```text shop/src/main.aivl
view which = case which
  Home -> frame("Welcome", html.a(Trips(sort: Price, page: 1), "The cheapest trips"))
  Trips(sort, page) -> f"Trips, page $page:d", [html.text(sorted(sort)), html.a(Trips(sort, page: page + 1), "More")] |> frame
towns = []
lost = frame("Nothing here", [])
sorted sort = case sort
  Date -> "The next trips first"
  Price -> "The cheapest trips first"
frame title parts = Html(lang: "en", title, head: [], before: [], main: parts, after: [])
```

```run
aivk form pages/sitemap.Town --remove --project shop
aivk form pages/sitemap.Prices --remove --project shop
aivk form pages/sitemap --project shop Trips.path=/trips/ 'Trips.state=sort Date, page 1'
aivk build shop
grep -o '<main>.*</main>' shop/build/main/index.html
```

```output
pages/sitemap.Town · removed.
pages/sitemap.Prices · removed.
pages/sitemap · 11 of 11 filled.
Built · shop/build/main · 1 page · 404.html · 1 other file
Trips · No file, because its address has a state, and a host of files does not read one.
<main><a href="/trips/?sort=price">The cheapest trips</a></main>
```

The state stands after the `?`, and a field with its value at the start is left out. So every link of the site writes a page in one state in the same way. A person can write it differently, as `/trips/?page=1`, and gets the page too. Its line with `canonical` then says `/trips/`, the one address of this state. `Trips` has no file, because a server of files gives the same file for every state. The next guide [serves such pages](serving-a-site.md).

An address carries a string, an integer, a Boolean, a [`Day`](aiv-day.md) or a type whose alternatives have no fields. It can also carry a type with one of the first three in it, if that type stands in a module without functions. A field of the state can be a list or a `Result(T, Nil)` of these.

The type of a field says how its value at the start is written:

| Type of the field | At the start |
|---|---|
| `String` | a text in quotes, as `words ""` |
| `Int` | a number, as `page 1` |
| `Bool` | `true` or `false`, as `free false` |
| `Day` | a day in quotes, as `since "2027-01-04"` |
| alternatives without fields | the name of one, as `sort Date` |
| a type with one value in it | that value, as `who "Ada"` for `Who(String)` |
| `Result(T, Nil)` or `List(T)` | `none`, as `until none` |

A search in which nobody has to give a day has a field of the type `Result(Day, Nil)`.

## A search

A person can change the state of a page too. `html.form` takes the page and the name of a function, which gets the fields of the page in their order. A control stands for each field that a person can change, and `_` for one that stays. [Which control a field can have](forms-and-acts.md#the-controls) depends on its type:

```text shop/src/sitemap.aivl
Page = Home | Trips(sort Sort, words String)
Sort = Date | Price
```

```text shop/src/main.aivl
view which = case which
  Home -> frame("Welcome", html.form(Trips(sort: Price, words: ""), searching))
  Trips(words, ..) -> frame(f"Trips with $words", [])
searching _ words = [html.input(words, "Search", []), html.submit("Search")]
towns = []
lost = frame("Nothing here", [])
frame title parts = Html(lang: "en", title, head: [], before: [], main: parts, after: [])
```

```run
aivk form pages/sitemap --project shop 'Trips.state=sort Date, words ""'
aivk build shop
grep -o '<form.*</form>' shop/build/main/index.html
```

```output
pages/sitemap · 11 of 11 filled.
Built · shop/build/main · 1 page · 404.html · 1 other file
Trips · No file, because its address has a state, and a host of files does not read one.
<form action="/trips/" id="trips"><input type="hidden" name="sort" value="price" autocomplete="off"><div><label for="trips-words">Search</label><input type="text" id="trips-words" name="words" value=""></div><button>Search</button></form>
```

The page stands written out in `html.form`, with a value for each field. A name that holds the page is refused with `P003 · html.form needs its act or its page written out here`, because the function gets the fields and not the page.

The browser writes what somebody types into the address, as `/trips/?sort=price&words=lima`. So a search is a page like any other, and people can share it. In the state of a page a `String` can be empty. Somebody who asks a service to change something fills a form for an act, and there [an empty field](forms-and-acts.md#which-fields-can-stay-empty) is a mistake, unless its type says otherwise.

A value that cannot be read counts as one that nobody gave. `/trips/?sort=cheapest` shows the trips by `Date`, the value at the start. An `Int` with letters and a day that the calendar does not have also give the value at the start. The status is 200, and nothing tells the program or the person that a value was left out. In the path, such a value leads to the page for a wrong address.

## A page that does not exist

The name of a town can be any string, so somebody can ask for a town that we do not have. Then `view` gives a `Result`, with `Ok` for a page and `Error(Nil)` for none:

```text shop/src/sitemap.aivl
Page = Home | Town(name String)
```

```text shop/src/main.aivl
view page = case page
  Home -> "Trips" |> frame Ok
  Town("Lima") -> "Lima" |> frame Ok
  Town(_) -> Error(Nil)
towns = [Town("Lima"), Town("Atlantis")]
lost = frame("Nothing here")
frame title = Html(lang: "en", title, head: [], before: [], main: [], after: [])
```

```run
aivk form pages/sitemap.Trips --remove --project shop
aivk form pages/sitemap --project shop Town.path=/towns/{name}/
aivk build shop
```

```output
pages/sitemap.Trips · removed.
pages/sitemap · 11 of 11 filled.
H010 · main.towns holds the page "/towns/Atlantis/", and main.view gives an Error for it. Take the page out of main.towns, or give it a view.
```

`aivk build` writes the pages without fields and those in the value that `write` names. It also follows every link in them. A link to a town that is not in `towns` is refused, because in the finished site it would lead nowhere. A link that stands in the program with all its values, such as `html.a(Town("Atlantis"), ...)`, is refused on every page if `view` gives an `Error` for it, also on a page that is no file. If the name of the town comes from data, `aivk build` finds the wrong link only on the pages that it writes. `aivk check` follows no link.

## What each page needs

A page can also read something, such as the time. `aivk inspect` lists the effects of each page and not only those of `view`:

```text shop/src/main.aivl
view page!Clock = case page
  Home -> frame("Trips", now())
  Town(name) -> frame(name, "")
towns = [Town("Lima")]
lost = frame("Nothing here", "")
now!Clock =
  time = clock.now()
  f"$time:d"
frame title text = Html(lang: "en", title, head: [], before: [], main: text, after: [])
```

```run
aivk form modules/main --project shop imports+=aiv/clock grants=Clock
aivk inspect shop
aivk build shop
```

```output
modules/main · 5 of 5 filled.
main · direct grants {"Clock"}
      frame ! {}
  pub lost ! {}
      now ! {Clock}
  pub towns ! {}
  pub view ! {Clock}
sitemap · direct grants {}
pages/sitemap · the effects of each page
  Home / ! {Clock}
  Town /towns/{name}/ ! {}
Built · shop/build/main · 1 page · 404.html · 1 other file
Home · No file, because its view has the effect Clock.
```

A page without effects becomes a file. One with effects needs [a program that answers each request](serving-a-site.md).

The project `examples/pages` in the repository is a site with four pages: a front page, an article with code and images, a page of a wiki with a table, and a search. In the next guide we [serve a site](serving-a-site.md), also the pages that no file can hold.
