# aiv/style

Describe how a part of a page should look. A project can name its looks with a type of its own.

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/list,aiv/colors,aiv/style grants=Print
```

```aiv
Look = Card | Gallery
dress look = case look
  Card -> [On(paper), Bold, Padding(1.0), Round(0.25)]
  Gallery -> [Grid(least: 12.0, gap: 1.0)]
paper = colors.pair("#ffffff", "#17324d")
main!Print =
  count = Card |> dress list.length
  print(f"$count:d choices for a card")
```

```output
4 choices for a card
```

The result of `dress` is a list of values. This module does not write a stylesheet.

## Types

### Style

One choice for a part of a page. All lengths are in rem.

| Value | Meaning |
|---|---|
| `On(paper)` | A [set of colors](aiv-colors.md) for the background and text |
| `Bold` | Bold text |
| `Padding(1.0)` | Space inside the part on all sides |
| `Round(0.25)` | The radius of the corners |
| `Row(0.5)` | A row with a gap between items |
| `Grid(least: 12.0, gap: 1.0)` | A grid with a minimum column width and a gap between cells |
