# Serving a site

In this guide we serve the pages of a site, also the ones that no file can hold. We see what a browser may keep, what a view may do and what a person gets when a view fails.

## A page for each request

A travel agency has a front page, a page for each town and a list of trips. The front page says how old the prices are, so it reads the clock. The list has several parts, and its address says which one is open:

```forms
aivk form modules/sitemap exports=none
aivk form modules/main exports=view,lost,sorry imports=aiv/clock,aiv/html,sitemap grants=Clock
```

```css
.menu { list-style: none }
```

```aiv sitemap
Page = Home | Town(name String) | Trips(part Int)
```

```aiv main
view!Clock page = case page
  Home -> clock.now() |> front Ok
  Town("Lima") -> "Lima", more(1, "All trips") |> frame Ok
  Town(_) -> Error(Nil)
  Trips(part) -> f"Trips, part $part:d", more(part + 1, "More") |> frame Ok
more part label = Trips(part), label |> html.a html.p
front time Int = frame("Prices", html.p(f"Read at $time:d"))
lost = frame("Nothing here", html.p("No page is at this address."))
sorry = frame("Something went wrong", html.p("Try again in a minute."))
frame title parts = Html(lang: "en", title, head: html.stylesheet("/site.css"), before: [], main: [html.h1(title), ..parts], after: [])
```

```run
aivk form pages/sitemap --project shop view=main.view missing=main.lost failed=main.sorry Home.path=/ Town.path=/towns/{name}/ Trips.path=/trips/ 'Trips.state=part 1'
```

```output
pages/sitemap · 13 of 13 filled.
```

This command serves the site until you press Ctrl-C. It needs Erlang and nothing else, because a site has no database:

```sh
aivk dev shop
```

It prints a line of JSON with the address. In another terminal, copy the address into a variable and ask for the pages:

```site
curl $url/towns/Lima/ | grep -o '<main>.*</main>'
curl "$url/trips/?part=3" | grep -o '<main>.*</main>'
curl $url/towns/Atlantis/ | grep -o '<h1>.*</h1>'
```

```output
<main><h1>Lima</h1><p><a href="/trips/">All trips</a></p></main>
<main><h1>Trips, part 3</h1><p><a href="/trips/?part=4">More</a></p></main>
<h1>Nothing here</h1>
```

A page for which the view gives an `Error` has the status 404, and the person sees the page that the contract names in `missing`. So does an address that leads to no page.

Each page has one path. If somebody leaves the `/` at the end out, or writes the path in another way, the host, which is the program that answers the requests, sends the browser to the right one:

```site
curl -o /dev/null -w '%{http_code} %{redirect_url}' $url/towns/Lima | sed "s#$url##"
curl -o /dev/null -w '%{http_code}' "$url/trips/?part=3&from=newsletter"
```

```output
308 /towns/Lima/
200
```

What stands after the `?` is answered as it is, also with an unknown name, a value at its start or a number such as `007`. Newsletters and other sites add names to their links. The line with `canonical` in the head of the page has its one address, so a search engine knows that these are the same page.

## Changing it while it runs

`aivk dev` watches the folders `src`, `static` and `contracts` and the file `aiv.toml`. When we save a change, it builds the program again and puts the new version in the place of the old one, at the same address. The open page in the browser shows the change by itself.

If the new version does not compile, the terminal has the message and the version from before keeps running.

If it compiles but cannot start, the Kit tries to start the previous version again at the same address. For a service it checks the previous rules against the temporary database and restores them if needed. If recovery fails, the command stops and tells you.

For this, `aivk dev` puts [the script of the Kit](#what-comes-with-each-page) into every page. This and [the pages that come ahead](#pages-that-come-ahead) are the only differences from a site on a server.

## What a browser may keep

We never say which page a cache may keep. The host knows it from the effects of the view:

```site
for page in /towns/Lima/ /; do curl -o /dev/null -w '%header{cache-control}' $url$page; done
```

```output
public, max-age=0, s-maxage=60
no-cache
```

| The view of the page | A browser | A shared cache in front of the site |
|---|---|---|
| has no effects, or only `Abort` | keeps the page and asks each time whether it is still the one | gives it to everybody for 60 seconds without asking |
| has the effect `Clock` or `Trace` | keeps the page and asks each time | keeps it and asks each time |
| reads a [record of a service](pages-of-a-service.md), for a person | keeps the page and asks each time | does not keep it |
| reads a [public field](pages-of-a-service.md#what-everybody-may-read), for a visitor | keeps the page and asks each time | keeps it and asks each time |

If nothing has changed, the answer is the status 304 without the page. For a page without effects the host knows that without calling the view. So after a new version everybody sees the new page at once, except from a shared cache, which can be a minute behind, and for a page that [came ahead](#pages-that-come-ahead).

The rule counts for the whole page. If every page has a footer with the year from the clock, every page has the effect `Clock`: none of them becomes a file, and a cache asks each time for all of them. The same holds for a menu that reads a record. Put such a part only on the pages that need it.

A file of the folder `static` has a digest in its address. With the digest of the file that is there, a browser keeps it for a year:

```site
address=$(curl $url/ | grep -o '/site.css[^"]*')
curl -o /dev/null -w '%header{cache-control}' $url$address
curl -o /dev/null -w '%header{cache-control}' $url/site.css
```

```output
public, max-age=31536000, immutable
no-cache
```

## Pages that come ahead

A browser can fetch a page while the pointer rests on its link, so that it is there on the click. The host allows it for the pages that are the same for everybody each time, in the header `Speculation-Rules` and in a file with their addresses. A page that reads something is left out, also if its address looks like one of the others: with `/blog/{slug}/` and `/blog/new/` the file names both cases.

Nobody writes these rules, and a new page is in them by itself. Chromium follows them and keeps such a page for about five minutes, which we measured in version 160. Other browsers ignore the header. `aivk dev` does not send it, because the page could be one of the version before.

## A view only looks

A browser asks for a page whenever it likes: twice, or before the person has pressed the link. So a view may look at something, and it may not change anything. Aiv refuses a view that does:

```run exit=1
cp shop/src/main.aivl main.txt
sed 's/-> "Lima"/-> noted("Lima")/; s/^view!Clock page/view!Clock,Write page/' main.txt > shop/src/main.aivl
printf 'noted name =\n  _ = store.put("last", name)\n  name\n' >> shop/src/main.aivl
aivk form modules/main --project shop imports+=aiv/store grants+=Write
aivk check shop
```

```output
modules/main · 5 of 5 filled.
H011 · main.view has the effect Write for the page Town (main.view → main.noted → aiv/store.put), and a browser can ask for a page at any time, also twice. A view only reads. Take it out.
...
```

```run
cp main.txt shop/src/main.aivl
aivk form modules/main --project shop imports-=aiv/store grants-=Write
```

```output
modules/main · 5 of 5 filled.
```

The effects that a view may have are `Clock`, [`Trace`](aiv-observe.md) and `Abort`. In a service it can also [read the record](pages-of-a-service.md). The message names the page and the way from the view to the call.

## When a view fails

A view can stop, and it can take too long. After one second the host ends it, as it ends a question of [a service](first-web-service.md). It also ends a view that needs too much memory. The person then sees the page that the contract names in `failed`, with the status 500 or 503:

```run
sed 's/  Trips(part) -> f"Trips, part $part:d"/  Trips(part) -> heading(part)/; s/^view!Clock page/view!Abort,Clock page/' main.txt > shop/src/main.aivl
printf 'heading part =\n  part < 1000 -> f"Trips, part $part:d"\n  _ -> panic as "no such part"\n' >> shop/src/main.aivl
aivk form modules/main --project shop grants+=Abort
```

```output
modules/main · 5 of 5 filled.
```

```site
curl "$url/trips/?part=7" | grep -o '<h1>.*</h1>'
curl -w ' %{http_code}' "$url/trips/?part=5000" | grep -o '<h1>.*</h1>\|...$'
```

```output
<h1>Trips, part 7</h1>
<h1>Something went wrong</h1>
500
```

`aivk dev` shows a line for whoever runs the site: the page, whether the view stopped, took too long or needed too much memory, and the function in which it stopped. On one computer a table with 8,000 rows of three cells, 0.8 MB, had enough memory, and one with 9,000 rows did not. `aivk build` has no such limit for the pages that it writes as files. The line has no address and no text of a person, also if the message of a `panic` holds one.

The page in `failed` has no effects, and the host builds it when it starts. So it is there when nothing else works. Without one the person sees only `500 Internal Server Error`, or `503 Service Unavailable` if the view took too long or needed too much memory.

## What comes with each page

The host sends a policy that tells the browser what the page may load. An author writes nothing for it, because `aiv/html` has no script, no style in the page and no frame:

- Styles and fonts come from the site itself. Aiv refuses the address of a stylesheet of another site.
- Images and icons come from the site itself, and from [the sites that the contract lists](#images-of-another-site).
- Nobody can show the page in a frame of another site.
- A page runs no script, with one exception. A page with a state or a form, also a [local one](what-stays-in-the-browser.md), loads a small script of the Kit, which shows the next page without loading everything again. So does [a page of one person](pages-of-a-service.md#what-nobody-keeps), where it asks again when the browser takes the page out of its memory. For a page with that script the policy allows scripts of the site and requests to it. Every page works without the script.

The header `X-DNS-Prefetch-Control` asks the browser not to look up the names of the sites in the links before somebody presses one.

A link on another website leads to a page as usual. Nothing else of another website gets an answer, so nobody can load the images of our site into theirs. A program that is no browser, such as the one that makes the preview of a link in a chat, still gets each file.

## Images of another site

A browser asks for the images of a page as soon as somebody opens it. If an image is on another site, that site gets the address of the image, with everything that the program has written into it. In [a service](pages-of-a-service.md) this can be a field that only the person who opened the page may read.

So a page shows only the images of its own site, unless the contract lists another one. If the address stands in the program, Aiv refuses it before the program runs:

```run
sed 's/-> "Lima", more(1, "All trips")/-> "Lima", [photo, more(1, "All trips")]/' main.txt > shop/src/main.aivl
echo 'photo = html.img("https://pictures.example/lima.webp", Alt("The coast of Lima"), [])' >> shop/src/main.aivl
aivk check shop
```

```output
H008 · "https://pictures.example/lima.webp" is an image of another site, and a page shows only those of the sites that its contract lists. Put the file in static/ and write its address there, or list that site: aivk form pages/sitemap img+=https://pictures.example
  src/main.aivl:11:18
  | photo = html.img("https://pictures.example/lima.webp", Alt("The coast of L
  |                  ^
```

A file in `static` tells nobody anything, so that is the better repair. If the image has to stay on the other site, we list the site in the field `img`. An operator [signs the contract](contracts.md), and so decides whether that site may learn what stands in the addresses:

```run
aivk form pages/sitemap --project shop img+=https://pictures.example
```

```output
pages/sitemap · 13 of 13 filled.
```

```site
curl -o /dev/null -w '%header{content-security-policy}' $url/towns/Lima/ | grep -o "img-src[^;]*"
```

```output
img-src 'self' https://pictures.example
```

In `img` each site stands with `https://` and its name, and with its port if that is not 443. A path, a `*` and `http://` are refused.

An address can also come from data, through [`html.url`](aiv-html.md#url). `aivk check` cannot see it. If the contract does not list the site, the policy stops it all the same: the browser does not ask for the image. [`aivk judge`](judging-a-page.md) and [`aivk walk`](walking-through-a-site.md) name such an image in the pages that they compute. `aivk build` refuses it in a page that it writes as a file, because the host of the files does not send this policy.

A stylesheet can refer to files in `static` and, on a site that declares its looks, to [the generated stylesheet](aiv-style.md#the-stylesheet) at `/look.css`. Even if the contract allows images from another site, CSS cannot load them. The rule below would tell that site whether a field starts with B.

```css
.menu { list-style: none }
input[value^="B"] { background: url("https://pictures.example/b.png") }
```

```run
aivk check shop
```

```output
H008 · "static/site.css" · line 2 · "https://pictures.example/b.png" is no file of static/. A stylesheet can name nothing else: a page loads no data:, and a rule could tell another site what a field holds. Put the file in static/ and write its address, as "/image.svg".
```

## On a server

`aivk serve shop --port 8080` serves the site on the same computer. For a server, `aivk bundle` puts the program, the pages and the files into one file, which needs Erlang/OTP and nothing else of Aiv:

```sh
aivk bundle shop --out build/shop
./app.escript --site --port 8443 --https /run/aiv/https.json
```

`aivk bundle` first looks for private names, and needs [the list of the operator](deployment.md) for it. Without the list it stops with [`P429`](diagnostics.md#p429). The file `https.json` names the certificate, or only the name of the site if a proxy on the same machine has the certificate, as in [Deployment](deployment.md#https). With this file the host knows the name of the site, so each page has its whole address in the line with `canonical`.

The host keeps a connection open for the next page or image, for 15 seconds and for up to 512 connections. All files of `static` are in memory while it runs.

A page with an effect or a state has no file, and this host serves it. In the next guide the Kit [judges the pages](judging-a-page.md) for somebody who hears them.

@checks tools/cli/tests/serve_site.rs, tools/cli/tests/pages.rs, just site-check
