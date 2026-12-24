# Aiv UI

In this guide we build a control that has the same layout and behavior in a browser and on a screen without one. Aiv UI is a small library in Aiv. It is separate from the pages that [a service renders](server-rendered-pages.md).

> **Experiment.** The library is at version 0.1.0. It has two examples, and no product uses it.

## Installing the library

The library is source code, and the installer copies it into the project. We write `$AIV` for the folder of the repository:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "ui", "design", "compose", "layout"]
grants = ["Print"]
```

```aiv main
main!Print = print("Ready")
```

```run
bash $AIV/packages/ui/install.sh shop
ls shop/src
```

```output
Installed Aiv UI 0.1.0.
compose.aivl
design.aivl
layout.aivl
main.aivl
ui.aivl
```

From now on those four files belong to the project, like the ones that you write. The installer also adds a table for each of them to `aiv.toml`. They are pure, so they need no grants. The names in the `imports` of `main` are ours.

| Module | Has |
|---|---|
| `ui` | the pieces of a page, with fewer kinds than [aiv/ui](aiv-ui.md) |
| `design` | sizes, colors and positions |
| `compose` | functions for buttons, headings, groups and rows of choices |
| `layout` | where each piece goes, and which control is under a point |

## A row of two buttons

A view is a function that returns pieces. This one lets us choose between a day and a week. Each piece has the name of a style, and `rules` says what each style looks like:

```aiv main
main!Print = print(press(30, 20) <> ", " <> press(130, 20))
view selected =
  let day = compose.segment("Day", "view", 1, "day", selected == 1)
  let week = compose.segment("Week", "view", 2, "week", selected == 2)
  compose.group("period", [day, week])
rules =
  let row = compose.rule("period")
  let on = compose.rule("segment.selected")
  let off = compose.rule("segment")
  [Rule(..row, axis: Across, fill: compose.rgb(237, 235, 229)), Rule(..on, fill: compose.rgb(0, 101, 84)), Rule(..off, fill: compose.rgb(255, 255, 255)), compose.rule("segment.selected.label"), compose.rule("segment.label")]
press x y =
  let items = 1 |> view layout.project(rules, 200, 40)
  case layout.hit(items, x, y)
    Press(name, value, ..) -> f"$name: $value"
    Miss -> "nothing"
```

```run
aivk run shop
```

```output
view: day, view: week
```

There is no browser and no screen here. `layout.project` places the pieces in an area of 200 by 40 points, and `layout.hit` says which control is under a point. So we can test what a press means with an ordinary program.

## Showing it

To see it, a host has to draw the pieces and send back the presses. The repository has two:

- A packer turns the program into one HTML file. It needs Node.js and the Kit for [browser clients](browser-clients.md).
- An adapter for [Linux ARM64](linux-arm64.md) draws the picture itself, point by point.

Our two buttons are not a complete page yet. The packer expects a module `app` that says how to start, what to show and what to do after a press, and a file with settings for the web. The folder `examples/prisma` has both, and `just ui` builds it. Prisma makes geometric prints. The same Aiv code decides the layout and the presses in both hosts. The letters are not equal, because each host has its own.

## What it does not have

The portable part has groups, text on one line and buttons. There are no fields to write in, and no connection to a screen reader outside the browser. It is made for small screens, because the time to place the pieces grows faster than their number.

@checks just ui-check, just ui-native, just ui-otp
