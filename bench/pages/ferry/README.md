# Ferry fares and sailings

This two-page site follows [A base theme](../../../docs/guide/pages/a-base-theme.md).
The site owns its routes, ticket prices, seat limit, words and looks. Both
brands use the same five library modules from [Walks from the mill](../../../examples/theme).
Both pages name the crossing from Mill Quay to Gull Island. The site
uses `theme.frame` around the fare table and the sailing cards so that
the white panels stand out against a pale green background. Both brands
use `Scroll` on the container around the table. The Kit generates the
stylesheet.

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
The test checks the table headers and prices and the static text in a
`span` for each sailing. It checks that the stylesheet gives the table
container `overflow-x: auto` and the navigation links `0.75rem` of padding.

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
   must pair Single with 4 and Return with 7. Check that the parent of
   the table has `overflow-x: auto`. If the table is wider than its
   container, scroll to the prices without moving the page.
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
   `#682449`, with white text in both. The links should keep 12 px of
   padding on every side. The heading and sailing cards
   should change from a 12 px radius to square corners. The cards and
   **Seats available** should keep their white background and `#19352d`
   text. On both pages check that the area around the table or cards has
   a `#edf2ec` background with 20 px of padding. The same background
   should be visible in the 20 px gap between the two cards.
5. Switch the emulated color preference to dark. Record any differences
   in color, layout and keyboard navigation.

Save the two browser reports with the observations and captures of both
pages.

## Results

With the Kit built from the scrollable table change, each brand passed
the browser check for two pages and six cases. Chromium measured 62 text
elements in each run and skipped none.

The keyboard trip from **Fares** to **Times** and back worked for all
16 combinations of brand, width and color preference above. Neither
page scrolled sideways. Both links kept 12 px of padding. At 768 CSS
pixels, both green cards began at 190 px from the top of the page.
The plum cards began at 190 and 336 px, rounded to the nearest pixel.

## Limits

Checks in one browser cannot rule out clipping or overlap elsewhere.
A two-column table may fit without scrolling. The six-column test in
[compare.rs](../../../tools/cli/tests/compare.rs) checks that the last
column can scroll into view at 320 CSS pixels.
This example follows the project's own guide and provides no independent
assessment of the design.
