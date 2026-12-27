# aiv/person

Ask whether somebody has signed in.

The answer belongs to one request, so only the pages of a [service](pages-of-a-service.md) can ask. The module needs the grant `Person`:

```run
aivk new shop --web > new.txt
```

```text shop/src/sitemap.aivl
Page = Home
```

```text shop/src/site.aivl
view page!Person = case page
  Home -> frame("Desk", hello(person.signed_in()))
hello there =
  there -> "Welcome back"
  _ -> "Welcome"
frame title text = Html(lang: "en", title, head: [], before: [], main: [html.h1([html.text(title)]), html.p([html.text(text)])], after: [])
```

```run
aivk form modules/sitemap --project shop exports=none
aivk form modules/site --project shop exports=view imports=aiv/html,aiv/person,sitemap grants=Person
aivk form pages/sitemap --project shop view=site.view Home.path=/
aivk check shop
```

```output
modules/sitemap · 5 of 5 filled.
modules/site · 5 of 5 filled.
pages/sitemap · 7 of 7 filled.
OK · 4 modules · 5 functions · types, architecture, and effects
The page is not judged yet. aivk judge looks at those that need no request, and aivk walk goes through all of them as each person does.
```

Ask once, in the view, and pass the answer on. `hello` stays pure, so [`aivk judge`](judging-a-page.md) can judge a page that it builds.

Outside the pages of a service nobody can be there, and the Kit says so:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/person grants=Person,Print
```

```aiv
main!Person,Print = case person.signed_in()
  True -> print("Welcome back")
  False -> print("Welcome")
```

```output
H011 · main.main has the effect Person (main.main → aiv/person.signed_in), and nobody opens a page there. Ask for it in the view of the pages.
  src/main.aivl:1:26
  | main!Person,Print = case person.signed_in()
  |                          ^
```

## Functions

### signed_in

Says whether whoever asks for the page has signed in.

It is `False` for a token that the service does not know, or not any more. It does not say who the person is.
