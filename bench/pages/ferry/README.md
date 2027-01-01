# Ferry fares and sailings

This two-page site follows [A base theme](../../../docs/guide/pages/a-base-theme.md).
The site owns its routes, ticket prices, seat limit, words and looks. Both
brands use the same five library modules from [Walks from the mill](../../../examples/theme).
Both pages name the crossing from Mill Quay to Gull Island. The site
uses `theme.frame` around the fare table and the sailing cards so that
the white panels stand out against a pale green background. The Kit
generates the stylesheet.

## Compare the two builds

From the repository root, with the server Kit and OTP available, run the
integration test in [styles.rs](../../../tools/cli/tests/styles.rs).

```sh
cargo test --locked -p aivlang --features javascript --test styles the_ferry_keeps_both_pages_when_only_the_brand_changes -- --exact
```

The test assembles a temporary site from this folder and the library. It
runs six Aiv cases per brand, checks the generated rules and checks each
page against the first 12 hexadecimal digits of the stylesheet's SHA-256
digest. The two builds must have different stylesheet URLs and identical
HTML after replacing that single verified link on each page. The view,
cases, routes, looks, contracts and library must stay the same. Each
build must also preserve the supplied `src/brand.aivl` byte for byte.

Two cases supply extra data to the same page functions. An empty price
list must replace the table with “No fares available.” A sailing with 41
bookings for 40 seats must still say “Sold out” and one with no bookings
must say “Seats available”. These cases add no routes.

## Check the result in Chromium

Use a fresh directory. Keep this shell open for the second build.

```sh
fixture=bench/pages/ferry
work=$(mktemp -d)
site="$work/site"
mkdir "$site"
cp -R "$fixture/aiv.toml" "$fixture/src" "$fixture/contracts" "$site/"
cp -R examples/theme/src/base "$site/src/"
cp -R examples/theme/contracts/modules/base "$site/contracts/modules/"
bin/aivk check "$site" --browser --json > "$work/green.json"
bin/aivk dev "$site"
```

Open the printed address. Use 100% zoom, a 16 px default font and a
viewport height of 800 CSS pixels. Record the browser version. Follow the
steps below for green, stop the host with Ctrl+C, then run these commands
and repeat for plum at the new address.

```sh
cp "$fixture/plum/brand.aivl" "$site/src/brand.aivl"
bin/aivk check "$site" --browser --json > "$work/plum.json"
bin/aivk dev "$site"
```

1. On `/`, confirm **Fares (this page)** is the only link with
   `aria-current="true"`. Check the heading **Ferry fares from Mill Quay
   to Gull Island**. In **Prices in euros**, the Ticket and Price columns
   must pair Single with 4 and Return with 7.
2. Use Tab to focus **Times** and press Enter. Check the address ends in
   `/times/`. Only **Times (this page)** should be current. Check the
   heading **Sailings from Mill Quay to Gull Island**. Read one result
   per sailing. **9 am** has **Seats available** and **10 am** is **Sold
   out**. Tab to **Fares** and press Enter to return.
3. At each width below, check both pages for horizontal scrolling, clipped
   text and overlapping controls. Record the number of cards in the first
   row on **Times**. At 768 px, compare the cards' top edges in DevTools.
   They should align in green and differ in plum.

| Width in CSS pixels | Green cards per row | Plum cards per row |
|---|---|---|
| 320 | 1 | 1 |
| 390 | 1 | 1 |
| 768 | 2 | 1 |
| 1440 | 2 | 2 |

4. At 768 px inspect the computed styles of the heading, links and
   **Sold out**. Their background should change from `#174c40` to
   `#682449`, with white text in both. The heading and sailing cards
   should change from a 12 px radius to square corners. The cards and
   **Seats available** should keep their white background and `#19352d`
   text. On both pages check that the area around the table or cards has
   a `#edf2ec` background with 20 px of padding. The same background
   should be visible in the 20 px gap between the two cards.
5. Switch the emulated color preference to dark. Neither brand
   requests a second pair, so the declared colors should stay the same.

Save the two browser reports with the observations and captures of both
pages.

## Results

The project checked both brands with the `0.3.1-dev.5` Kit.
Changing only `src/brand.aivl` changed the stylesheet digest. Each page
kept the same HTML across brands apart from that digest.

For each brand, `aivk check --browser` visited both pages and all six
cases with no findings. At 1280 × 800 it measured 62 text elements,
skipped none and reached both links in every view. White text on the
accent measured 9.79:1 in green and 10.84:1 in plum.

In Chromium 160.0.8195.19, all 16 combinations of brand, width and light
or dark preference completed the keyboard trip from **Fares** to **Times**
and back. The current link followed the page. Neither page scrolled
horizontally. At 768 CSS pixels, the cards sat side by side in green,
both at 190 px from the top. In plum they stacked at 190 and 336 px.
The card radius changed from 12 to 0 px. Switching the color preference
left the card positions, radii and **Fares** link background unchanged.

These measurements cover one browser. They cannot rule out clipping or
overlap elsewhere. This example follows the project's own guide and
provides no independent assessment of the design.
