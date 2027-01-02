# aiv/colors

Keep the background and the text on it together. A [style](aiv-style.md) takes the whole set.

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/colors grants=Print
```

```aiv
main!Print =
  paper = colors.pair("#ffffff", "#17324d")
  ink = colors.dark(paper, "#17324d", "#ffffff")
  print(ink.fill <> " with " <> ink.text)
```

```output
#ffffff with #17324d
```

The two colors are strings. When a site's [dress](aiv-style.md#measure-every-pair) uses them in `On`, the Kit checks their spelling and measures their contrast. The minimum is 4.5:1 unless [the project sets another limit or names an exception](aiv-toml.md#the-contrast-of-a-text). Identical colors always fail. Give a look a second pair with `colors.dark` when you want its colors to change. Other looks keep their own colors.

## Types

### Colors

A set of colors. Its `fill` is the background, `text` is the color of the words, and `night` says whether the set has a second pair.

### Night

The choice for a dark theme. `OnePair` keeps the same colors. `Dark` gives the other background and text.

## Functions

### pair

Makes a set with one pair.

```values
colors.pair("#ffffff", "#17324d") == Colors(fill: "#ffffff", text: "#17324d", night: OnePair)
```

### dark

Returns a set with a pair for a dark theme. It keeps the original background and text and replaces any previous dark pair.

```values
colors.dark(colors.pair("#ffffff", "#17324d"), "#17324d", "#ffffff") == Colors(fill: "#ffffff", text: "#17324d", night: Dark(fill: "#17324d", text: "#ffffff"))
```
