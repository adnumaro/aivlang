# Fresh lemonade

Choose one, two, four or eight glasses. The recipe scales all three ingredients.
The form puts the choice in the address, so you can share a batch without saving anything.

Run from the repository root with a built Kit and local OTP.

```sh
bin/aivk check examples/looks
bin/aivk build examples/looks
bin/aivk judge examples/looks --tree
bin/aivk dev examples/looks
```

Open the address printed by `dev`. Choose **8 glasses** for 240 ml of juice,
120 g of sugar and 1360 ml of water. **Change the batch size** takes you back.
The recipe at `/jug/?size=eight` needs the site host to read the query.
An absent or unknown size gives two glasses. The static build writes the
picker, the error page and `look.css`. No database or service is required.

## Change the look

Stop the host. Change only `src/brand.aivl` in a temporary copy.

```sh
copy=$(mktemp -d)
cp -R examples/looks/aiv.toml examples/looks/contracts examples/looks/src "$copy"
sed -e 's/#ffdf49/#ffac96/' -e 's/#f4bc40/#e2a1e5/' \
    -e 's/least: 23\.0/least: 48.0/' -e 's/Round(1\.5)/Round(0.0)/g' \
    examples/looks/src/brand.aivl > "$copy/src/brand.aivl"
bin/aivk build "$copy"
bin/aivk judge "$copy"
cmp examples/looks/src/main.aivl "$copy/src/main.aivl"
grep -E 'aiv-look-(counter|cover) ' examples/looks/build/main/look.css "$copy/build/main/look.css"
bin/aivk dev "$copy"
```

At 1280 pixels with the default text size, compare the two panels side by
side with the stacked panels in the copy. The copy has square corners and a
peach cover, lilac in dark mode. The stylesheet URL changes with the colors
and layout. `cmp` checks the view source byte for byte. The seven cases check
what a reader hears. Contrast ratios describe the declared color pairs.
Inspect the layout and controls in a browser.
