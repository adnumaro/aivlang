# Measuring the pages of a site

These scripts repeat the measurements in [the evidence](../../docs/research/evidence.md#the-pages-of-a-site). They need `just build`, Erlang and, for the scripts in `.mjs`, Node.js. The one for the host also needs Docker, `curl` and `openssl`.

| Command | What it does |
|---|---|
| `node bench/pages/scale.mjs [pages] [links] [values]` | Writes a program with this many kinds of pages, links and classes in each, and pages of one kind. Prints the time of `aivk check` and `aivk build` |
| `node bench/pages/host.mjs [kit]` | Starts a service and a site with a certificate, and prints what [an answer of the host](../../docs/research/evidence.md#the-host-of-the-pages) costs |
| `escript bench/pages/address.escript` | Times both directions of an address |
| `cargo test --locked -p aivlang --bin aivk one_page_has` | Writes and reads back the addresses of generated pages, hostile strings included |
