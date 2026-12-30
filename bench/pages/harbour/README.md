# Harbour search regression

[Search.html](Search.html) is a hand-written test fixture for the [Harbour example](../../../examples/pages). Its text, navigation, field and styles come from the example sources and the [form field guide](../../../docs/guide/modules/aiv-ui.md). It makes no claim of independent design.

Run the check from the repository root with a built server Kit, Chromium and jq.

```sh
sh bench/pages/harbour/compare.sh
```

The script checks a temporary copy and compares `/search/` at 390 CSS pixels. An empty search shows an article and a wiki topic, each with a summary. The second comparison explicitly presses *Titles only* on both sides. The links must stay visible and both summaries must disappear.

The script then removes the hiding rule from the **temporary copy**. The box still ticks. The comparison must now report `Y021` and pixel differences confined to the checked state. The printed directory keeps `search.json` and `inert.json`. Counts can include other controls and repeated visits to the same state. The test does not check the result of submitting a query.
