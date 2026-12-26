# Measuring the pages of a site

These scripts repeat the measurements in [the evidence](../../docs/research/evidence.md#the-pages-of-a-site). They need `just build`, Erlang and, for the first one, Node.js.

| Command | What it does |
|---|---|
| `node bench/pages/scale.mjs [pages] [links] [values]` | Writes a program with this many kinds of pages, links and classes in each, and pages of one kind. Prints the time of `aivk check` and `aivk build` |
| `escript bench/pages/address.escript` | Times both directions of an address |
| `cargo test --locked -p aivlang --bin aivk one_page_has` | Writes and reads back the addresses of generated pages, hostile strings included |
