# Implementing Ebb Press

This replay uses the [two supplied designs](reference/README.md). The brief, model and prompt are missing, so we cannot establish the designer's independence. The site uses Aiv, the supplied CSS and artwork, and native disclosure groups. It has no application script.

**Target fixed before the dev.4 edits.** Match all nine pictures of each design, including the illustrations. Check behavior separately. Neither site matched any of the nine or the additional picture with the filter at 1440.

From the repository root, with a built Kit, local Chromium and jq, run this comparison.

```sh
sh bench/pages/ebb/compare.sh
```

The script patches a copy of the design, verifies both SHA-256 digests and changes one workshop value and its expected badge in a copy of the site. It checks both sites and prints each differing state and the controls skipped under `not_pressed`. The directory it names holds four reports.

- `original.json` and `changed.json` cover the automatic visits counted below.
- `original-filter.json` and `changed-filter.json` start separate walks at 390 and 1440. Each requires a press on *Only show available places* in both the design and the site before the first picture. A missing visit or a mismatch in any report fails the script.

To try the pages, run `bin/aivk serve bench/pages/ebb/site` or serve the printed directory's `site` for the change.

## Pictures

On 0.3.1-dev.2 both sites passed four cases for the visit link and workshop descriptions. Changing the workshop without changing the case first produced `Y019`. The keyboard opened one workshop at a time and neither site exceeded the viewport at the four widths below.

On Chromium 160.0.8195.19 on macOS, the dev.3 replay reproduced the dev.2 counts at 390 and 1440 CSS pixels. There were two initial views and six views with one workshop open. The filter added a ninth comparison at 390. At 1440 the site lacked a control the Kit could press (`Y022`). With `html.toggle` the Kit now compares that tenth state too.

| Site and Kit | First delivery, alike | Waiting list, alike | Y021, first / changed | Y022, first / changed |
| --- | --- | --- | --- | --- |
| Starting site, dev.3 | 0 of 9 | 0 of 9 | 82 / 80 | 1 / 1 |
| Inline thumbnails and date, dev.3 | 0 of 9 | 0 of 9 | 82 / 81 | 1 / 1 |
| Filter added, dev.4 test build | 0 of 10 | 0 of 10 | 93 / 94 | 0 / 0 |

The [comparison](../../../docs/guide/pages/comparing-with-a-design.md) tolerates small color differences. It groups and limits its findings, so removing one can bring another into the report. These are the pixel differences it counted after adding the filter.

| State | First at 390 | Changed at 390 | First at 1440 | Changed at 1440 |
| --- | ---: | ---: | ---: | ---: |
| Initial | 34,263 | 34,263 | 70,623 | 70,623 |
| Only show available places | 34,263 | 34,263 | 70,623 | 70,623 |
| First impressions open | 479,597 | 479,602 | 784,704 | 784,589 |
| Cut a coastline open | 433,789 | 433,824 | 697,356 | 697,356 |
| Two inks, three colours open | 390,621 | 390,621 | 731,018 | 731,018 |

Before the edits the initial pictures differed by 123,285 and 123,131 pixels at 390, and by 72,178 each at 1440. The large print alone accounts for 31,472 remaining differences at 390 and 67,413 at 1440.

Separately, we counted every color change in full-page screenshots, rounding each bounding box to whole pixels. At 1440 the first design's thumbnails went from 210, 268 and 250 differing pixels to zero each. Both sites matched the thumbnails at 768 and 1440 and hid them at 320 and 390. The filter matched at all four widths. At 390 it restored 51 pixels of page height. At 320 the shorter note still leaves the page 19 pixels shorter.

## What the controls do

The four named filter visits all ran. At each width the separate walk compared the filtered list, the list after clearing the filter and each remaining workshop opened from the filtered list. Two workshops remained in the first design and one after the change. These walks matched 0 of 8 pictures and 0 of 6 respectively, with 68 and 42 `Y021` findings. They repeat some automatic visits and are counted separately. On a copy of the earlier site without the checkbox, both named widths returned zero states and a reason under `not_compared`. The visit check failed.

Each report lists two covered skip links and eleven links that left the picture unchanged under `not_pressed`, counting both widths. The comparison stops exploring a state that differs, so it reports missing slip fields without trying to fill them. We checked each reference and site separately by keyboard with Playwright in the same Chromium at 320, 390, 768 and 1440.

1. Tab to *Only show available places*. Space leaves *First impressions* and *Cut a coastline*, or just *First impressions* after the change. Space again restores all three. The Aiv view uses `html.toggle` with the supplied CSS rule for `#available:checked`. The earlier attempt with `html.checkbox` gave `T001` because that control needs a Boolean field.
2. Tab to each summary and press Enter. Each opens its description and closes the previous one. Enter again closes the open one.
3. Filter while the last workshop is open. It disappears and returns open when the filter clears. Opening another while it is hidden closes it. These actions kept the same address and made no requests.

Both `check --browser` runs passed five cases and drew twelve views, the page and five cases with the filter off and on. There were no width findings at the four widths. The longer-text simulation still reported four overflows per view, 48 per run against 20 over five views before the edits.

## What is missing

- **Local interest slips.** In both references each slip rejected empty fields, a name of only spaces and an invalid email. Valid entries showed the print instruction. Clearing restored empty fields without navigation or a request. Aiv omits the slips and their promises in the summaries and note. In dev.2, `html.form("dialog", html.p("No delivery"))` gave `P003` because a form needs an act or a page. An unbound name input and `html.reset("Clear")` gave `T001`.
- **Drawing.** The thumbnails use the supplied paths and circles in `html.svg`, with their colors and transforms in CSS. The large [Afterwater III](site/static/afterwater.svg) keeps the supplied SVG unchanged apart from indentation. Its filters, pattern and clipping path exceed the shapes of `html.svg`. Loaded as an image, it paints differently. The edges of the Ebb mark also differ.
- **Semantics.** A styled span draws the day without marking it as important. The design uses `b`. The postal address is a paragraph, the arrow in the note lacks `aria-hidden`, and the two sections and footer lack their explicit `aria-labelledby` associations.

## Source and repairs

The initial implementation needed `html.path` for the variable image URL (`H008`) and stable IDs on the repeated disclosure groups (`Y009`). Spaces between inline parts keep adjacent words separate in the judge's output.

From `v0.3.1-dev.3` to this site, the Aiv sources including cases grew from 2,249 tokens to 2,874. CSS and SVG fell from 8,962 to 8,441. We counted the files in `site/src` and `site/static` separately with tiktoken 0.14.0, `o200k_base`. The Kit converted three rows of circle coordinates to floats and put the toggle in pipeline form. Source counts exclude the work of those repairs, tools and author time. Total cost was unmeasured.
