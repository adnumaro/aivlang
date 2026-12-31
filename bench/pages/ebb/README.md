# Implementing Ebb Press

This replay uses the [two supplied designs](reference/README.md). The brief, model and prompt are missing, so we cannot establish the designer's independence. The site uses Aiv, the supplied CSS and artwork, and what a browser does by itself. It has no application script, and neither has the design.

From the repository root, with a built Kit, local Chromium and jq, run this comparison.

```sh
sh bench/pages/ebb/compare.sh
```

The script patches a copy of the design, verifies both SHA-256 digests and changes one workshop value and its expected words in a copy of the site. It checks both sites and prints for each walk how many pictures are the same, the reasons of those that are not, and the controls skipped under `not_pressed`. The directory it names holds four reports.

- `original.json` and `changed.json` cover the automatic visits.
- `original-filter.json` and `changed-filter.json` start separate walks at 390 and 1440. Each requires a press on *Only show available places* in both the design and the site before the first picture. A missing visit or a mismatch in any report fails the script.

To try the pages, run `bin/aivk serve bench/pages/ebb/site` or serve the printed directory's `site` for the change.

## Pictures

The total is the number of pictures that the design has at 390 and 1440 CSS pixels. The command walks the design for it, so a page that fails early cannot make it smaller. Each of the four walks has 132 pictures: 90 of what a press, the mouse and the keyboard change, and seven of each slip at each width, filled in badly, with spaces and well, sent, printed, cleared and sent again.

| Walk, on Chromium 160.0.8195.19 on macOS | First delivery, the same | Waiting list, the same |
| --- | ---: | ---: |
| From the page as it opens | 132 of 132 | 132 of 132 |
| From the filtered list | 132 of 132 | 132 of 132 |

The comparison tolerates small color differences inside an image, as [the guide](../../../docs/guide/pages/comparing-with-a-design.md#what-counts-as-the-same) says. Nobody has compared the pages in another browser, on a phone or on paper.

### The way there

The earlier Kit, including the filter-only candidate at `48fa128d`, counted only the states it reached. A state that differed ended the walk, so the total was 9 or 10. These rows keep the counts of their time.

| Site and Kit | First delivery, alike | Waiting list, alike | Y021, first / changed | Y022, first / changed |
| --- | --- | --- | --- | --- |
| Starting site, dev.3 | 0 of 9 | 0 of 9 | 82 / 80 | 1 / 1 |
| Inline thumbnails and date, dev.3 | 0 of 9 | 0 of 9 | 82 / 81 | 1 / 1 |
| Filter-only candidate, before the drawings and slips | 0 of 10 | 0 of 10 | 93 / 94 | 0 / 0 |
| The same candidate, counted from the design | 0 of 132 | not counted | 93 findings in all | |

Four causes were in the way, and each one alone failed every picture that it was in. At 390 and 1440 the large print differed in 31,472 and 67,413 pixels of the first picture, because a browser draws an SVG file into a box of whole pixels. The words of the note differed in 2,761 and 3,177, and the edge of the mark in 30 and 33. The slips were missing.

## What the site has now

- **Drawings.** The print, the three thumbnails, the mark and the arrow of the button are files of `static/`, and `html.inline` puts them into the page. The shapes and the colors are those of the design. The mark got a clipping path in place of the `symbol` of the design, because the Kit takes no `use`. The Kit moves the one style that the print has, `mix-blend-mode:multiply`, into `/drawing.css`, because the policy of the host drops a style in the page.
- **Slips.** Each workshop has an `html.local_form` with the two fields of the type `Slip`, their words, an `html.reset` and the heading that shows only on paper. The page asks for nothing while somebody fills one in, and its address stays.
- **Names.** The two sections and the footer have the name of their heading, with `html.named_by`. Each slip has the name of its workshop, as "Ebb Press · First impressions". The design says "Register interest in First impressions", which no part of the page shows as one text.
- **Stylesheet.** [`site.css`](site/static/site.css) is the `style` element of the design with two differences. Aiv has no `b`, so the two rules for `.day b` are written for `.day .number`, a class on a `span`. One rule is new: `.arrow::before` draws the arrow of the note with an empty text for a listener, because Aiv has no `aria-hidden`.

What no picture shows still differs in two places: the postal address is a paragraph and no `address`, and Aiv has no limit for the length of a text, which the design sets to 70 and 120 letters.

## What the controls do

1. Tab to *Only show available places*. Space leaves *First impressions* and *Cut a coastline*, or just *First impressions* after the change. Space again restores all three. The Aiv view uses `html.toggle` with the supplied CSS rule for `#available:checked`.
2. Tab to each summary and press Enter. Each opens its description and closes the previous one. Enter again closes the open one.
3. Filter while the last workshop is open. It disappears and returns open when the filter clears. Opening another while it is hidden closes it.
4. Fill in a slip. *Check my slip* shows the words beside each field that is empty or wrong. Once both are right, the page says that the slip is ready and shows no button to check it. The browser prints the slip of the open workshop alone. *Clear details* empties it.

These actions keep the same address and make no requests. The checks of the script fill in every slip empty, wrong, right and cleared, and fail if a request leaves.

Both `check --browser` runs pass five cases and draw eighteen views: the page and five cases with the filter off, with the filter on and with the slips filled in. There are no width findings at 320, 390, 768 and 1440. The longer-text simulation reports four overflows per view, 48 per run.

## What the trial does not say

The page has no act, no search and nothing that computes while somebody types. It is one design from one handoff, and the agent that wrote the site also changed the Kit for it. The names that the Kit got for this design are `html.toggle`, `html.inline`, `html.local_form`, `html.reset`, `html.fieldset`, `html.legend` and `html.named_by`.
