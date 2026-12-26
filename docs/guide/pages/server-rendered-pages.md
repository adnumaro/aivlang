# Server-rendered pages

In this guide a service shows a page with a form. The page is written in Aiv, the service turns it into HTML, and it works in a browser without scripts.

## A project with a page

```run
aivk new shop --ui
aivk check shop
```

```output
Created a server-rendered Aiv UI editor. Inside the project, run aivk prepare --plan to confirm the server Kit needs no optional components. Review the routes with aivk inspect --web. Serving requires HTTPS, PostgreSQL and active grants. Its lessons: aivk teach --syntax --library --service --access --encryption --starter --ui
OK · 3 modules · 3 functions · types, architecture, and effects
```

It is a service with one more module, `screen`, and a form that says which functions make the page:

```run
aivk form pages/pages --project shop
cat shop/src/screen.aivl
```

```output
view=screen.view
update=screen.update
row=none
shared=true
multiline=body
view page Summary =
  title = Field(style: "field", name: "title", label: "Page title", value: page.title, hint: "")
  body = Area(style: "area", name: "body", label: "Page text", value: page.body, hint: "Up to 4,096 UTF-8 bytes")
  options = [Option(value: "draft", label: "Draft"), Option(value: "review", label: "In review"), Option(value: "ready", label: "Ready")]
  stage = Select(style: "field", name: "stage", label: "Editorial stage", value: page.stage, options)
  progress = case page.stage
    "ready" -> 3
    "review" -> 2
    _ -> 1
  guide = Text(style: "hint", value: "Changes to separate fields can be saved together. If another writer edits the same field, compare the versions before saving again.")
  help = Details(label: "Editing together", children: [guide])
  save = Action(style: "primary", label: "Save changes", name: "save", key: 0, value: "", pressed: False, children: [])
  Box(style: "panel", children: [Text(style: "eyebrow", value: "Shared notebook"), Text(style: "heading", value: page.title), title, body, stage, Meter(completed: progress, total: 3), help, save])

update page Summary edit Edit = Summary(title: edit.title, body: edit.body, stage: edit.stage)
```

The form has the name of the service, `pages`. `view` receives the fields that a member can read, and returns the page. The values that it builds come from the module [aiv/ui](aiv-ui.md): `Box`, `Text`, `Field` and so on. `update` receives the page as it was and what the person wrote, and returns the new one. Both functions are pure.

You do not write HTML. The service does, so a title with `<script>` in it is shown as text and never runs.

## What the service adds

```run
aivk inspect shop --json | jq -c '.web.ui | {path, transport, shared}'
```

```output
{"path":"/pages/{key}/ui","transport":"https","shared":true}
```

The service needs HTTPS for a page, even on your own machine. It takes care of the rest of what a form needs:

- a page to sign in with a token, and a session that ends after 15 minutes or when the service stops. A token has up to 16 sessions, and one more ends the oldest. Somebody with two tokens has 16 for each
- a hidden value in each form, so that another website cannot send it
- the version that the person saw. If somebody has saved another one since then, both are shown and nothing is lost
- the stylesheet

`aivk dev` does not start this kind of service, because it has no certificate. From the repository of Aiv, this command creates one for the occasion, with a database that lasts until you stop it:

```sh
just editor /path/to/shop
```

It prints the address, and the files with the tokens of the owner and of an editor.

## Working together

With `shared = true`, editors can change the fields that members can read. The page also loads a small script that the service brings along. Then the page shows the changes of other people without reloading, and where their cursors are. Without the script, the form still works. The changes reach up to 8 pages for each token, and one more ends the oldest connection.

When two people save different fields, both changes stay. When they save the same field, the second one sees the original, their own text and the saved one, and decides.

## A list of pages

If you fill in `aivk form pages/pages row=screen.row`, the service also shows a list of the records that the person may read, 20 at a time. `row` is a function that builds one line of that list.

## What it does not do

The page can show and edit records that exist. To create one you need the JSON interface of the service. A form has up to 16 fields, and all of them are strings. There is no editor for rich text.

A field of the form holds up to 4,096 bytes. Only a field in `multiline` can have line breaks, and none can have a tab. The JSON interface can store such a value. The page then shows it as text that nobody can edit there, and saving the page leaves it as it is. A choice that is not among the options of a `Select` is shown in the same way.

A link to a page works from the pages of the same service, from a bookmark and in the address bar. If somebody follows it from another website, the browser says so and the service answers `{"error":"invalid"}`.

The tests run it in Chromium and in no other browser.

@checks just editor-check, just rows-check, just live-check, tools/cli/tests/live_browser.rs
