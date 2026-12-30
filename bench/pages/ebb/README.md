# Implementing Ebb Press

The [first design and the designer's change](reference/README.md) are the two references. Each has a separate SHA-256 digest. The implementation uses Aiv, the supplied CSS and artwork, and native disclosure groups. There is no application script.

From the repository root with a built Kit and local Chromium, run the following.

```sh
bin/aivk check bench/pages/ebb/site
bin/aivk serve bench/pages/ebb/site
```

In another terminal, run `sh bench/pages/ebb/compare.sh`. It keeps both reports in a new temporary directory and exits unsuccessfully while either comparison differs. The changed copy has one workshop value and one expectation changed. The other three cases stay the same.

## What happened

On the 0.3.1-dev.2 Kit both implementations passed four cases for the visit link and three workshop descriptions. Changing the workshop without changing the case first produced `Y019`. With Tab and Enter, each workshop opened and closed the last one. The changed page showed *Waiting list* on the second and third workshops. Neither version exceeded the viewport at 320, 390, 768 or 1440 CSS pixels in local Chromium.

| Design | Widths | Pictures alike | Appearance findings | Interaction findings |
| --- | --- | --- | --- | --- |
| First delivery | 390 and 1440 | 0 of 9 | 82 | 1 |
| Waiting list | 390 and 1440 | 0 of 9 | 80 | 1 |

These are grouped findings on one machine. Several describe the same missing control or a resulting change in position. The comparison also lists controls it could not exercise. It does not cover every transition.

## What is missing

- **A local filter.** In the reference, checking *Only show available places* hides the full workshop, then two after the change. The Aiv view omits this filter. A standalone `html.checkbox("available", "Places only", [])` gives `T001` because the first argument must be a Boolean field. The page has no form target. The missing row accounts for a shorter page on narrow screens, by 51 pixels at 390 and 70 at 320.
- **Local interest slips.** The reference validates two fields, shows a print instruction and clears both inputs without navigating or sending them to a service. `html.form("dialog", html.p("No delivery"))` gives `P003` because a form needs an act or a page. An unbound name input gives `T001`, as does `html.reset("Clear")`. The implementation omits the slips and their promises in the copy. Neither the filter nor the slips need a server in the design.
- **Drawing and semantics.** The view loads the four supplied illustrations as SVG files. The original uses inline SVG with filters beyond the shapes of `html.svg`. The large print and some edges rasterize differently. The two small line icons use the original paths with stroke settings in the stylesheet. The date uses `strong` instead of `b`, with the same style. The postal address is a paragraph, and the section headings lack the design's explicit `aria-labelledby` associations.

The initial implementation needed `html.path` for the variable image URL (`H008`) and stable IDs on the repeated disclosure groups (`Y009`). Spaces between inline parts keep adjacent words separate in the judge's output.
