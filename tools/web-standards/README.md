# Web standards review

Maintainers can run `sh tools/web-standards/check.sh` from the repository root with curl and jq. Run `sh tools/web-standards/test.sh` for offline fixtures. Builds, generated services and offline tests never need the online command.

| Exit | Meaning |
|---|---|
| 0 | The tracked identifiers and data match the snapshot. |
| 1 | Review the reported changes before manually editing the snapshot and fixtures. |
| 2 | Evidence unavailable or unexpected. Inspect the sources and extraction before retrying. |

The initial snapshot was read on 21 December 2026. A new [HTML commit](https://html.spec.whatwg.org/multipage/) or [CSS Snapshot publication](https://www.w3.org/TR/css/) calls for a review of relevant markup and styles. A revision alone gives no evidence that either profile must change.

[MDN browser-compat-data](https://github.com/mdn/browser-compat-data/tree/main/css) is sampled separately for desktop Chrome, Firefox and Safari. The baseline uses [Grid repeat and minmax](https://github.com/mdn/browser-compat-data/blob/main/css/properties/grid-template-columns.json). Modern also tracks [@container](https://github.com/mdn/browser-compat-data/blob/main/css/at-rules/container.json) and [inline-size containment](https://github.com/mdn/browser-compat-data/blob/main/css/properties/container-type.json). The numbers record the current unqualified support statement, not browser floors. MDN groups auto-fit with repeat. Review partial support history and test the actual layout, including the fallback with container queries disabled. This sample cannot establish conformance or exhaustive browser support.
