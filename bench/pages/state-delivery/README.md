# Three ways to show only titles

Three public workshops start with descriptions. Hide the descriptions, restore them and repeat. The headings, descriptions and order must agree after each change. For this small page prefer a local control if it adds less than 1 KiB on entry, needs no further requests and beats both links with added latency. A separate address for the short list would require a link.

Run from the root with a built server Kit, OTP, jq, Node, the Playwright module and Chromium. Set `AIV_CHROMIUM` to use an installed executable. The last command prints medians on stderr and individual observations on stdout.

```sh
d=bench/pages/state-delivery
bin/aivk check "$d" --browser
sh "$d/compare.sh"
node "$d/measure.js" > "$d/build/visits.jsonl"
```

[The comparison](compare.sh) checks the initial and checked views at 390 and 1440 CSS pixels. Its [handwritten reference](reference/Workshops.html) uses a sibling selector independently of the Aiv layout. All ten pictures matched in Chromium. Removing the hiding rule in a test copy gave `Y021` on the checked view. This tests appearance after activation. It cannot establish keyboard behavior or network use.

[The site](src/main.aivl) runs on loopback with `aivk serve`. The two link trials use the same pages. One run activates the link directly. The other hovers for 500 ms first and requires a native prefetch response before the click. The local page uses `html.toggle` and CSS. No page ships an application script. The [measurement](measure.js) activates each control with the same DOM click. A pointer click sometimes started a prefetch even without a pause. Each visit compares the visible titles and descriptions in order with the two results from the first direct visit.

## Chromium 160 with the development Kit for 0.3.1-dev.4

[Both measurements](visits.json) group the seven visits in order. Each row of `ms` gives entry and four changes in milliseconds rounded to tenths. `bytes` and, on the second pass, `attempts` were the same across each group of seven visits. The table shows the first run, with seven fresh browser contexts per row. The three modes take turns. Times are medians in ms to a task after the next animation frame on page show or checkbox change. Entry starts at navigation. Changes start at the click, excluding the hover. The last column pools 21 changes.

| Added latency | Delivery | Entry | First change | Later changes |
| ---: | --- | ---: | ---: | ---: |
| 0 | Request | 47.0 | 6.7 | 6.6 |
| 0 | Hover | 50.4 | 8.7 | 6.1 |
| 0 | Local | 52.2 | 0.5 | 0.5 |
| 80 | Request | 204.1 | 90.5 | 88.0 |
| 80 | Hover | 204.2 | 8.6 | 5.9 |
| 80 | Local | 204.5 | 0.5 | 0.5 |

Entry alone took three HTTP responses for HTML, CSS and the Kit’s speculation rules. The links cost 1,922 bytes and the local control 1,980. Hovering without clicking already raised the cost to four responses and 2,945 bytes. With four changes either link took seven responses and 3,713 bytes in total, including three 304 responses of 256 bytes. The local control stayed at three responses and 1,980 bytes.

Bytes include response headers and encoded bodies. Request headers and transport overhead are excluded. The script also counts attempted loads, including cache hits, and fails on a loading error or any new attempt on a local change. In a second run with these counters, each change produced three load attempts on demand, four with hover and zero locally. No loads failed. The script waits 50 ms after reading each result.

The first full repository check found that a build would rewrite three nested calls in the view. The checked-in source now uses those three chains directly. The original measurements used the Kit’s automatic correction.

The local control met the criterion for these public rows. Use it when both views can share one document and address. Authors still choose a link or a checkbox. The Kit does not rewrite links or send every value of a closed type automatically. Both states are available to everyone who loads the page. These times in headless Chromium approximate display time. This test covers one browser, one small site and a successful hover, with no limit on bandwidth.
