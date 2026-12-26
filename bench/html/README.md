# Checking aiv/html

These scripts repeat the measurements in [the evidence](../../docs/research/evidence.md#a-page-as-a-value). They need `just build`, Erlang and Node.js. No package is part of this repository.

| Command | What it does |
|---|---|
| `PARSE5=/path/to/node_modules/parse5 node bench/html/check.mjs [pages] [seed]` | Writes pages that the types accept, renders them and compares the tree that [parse5](https://github.com/inikulin/parse5) reads with the value. Checks that the Kit refuses every other pair of parent and child. Gives random strings to `html.url` and `html.path` and asks the `URL` of Node.js where a browser would go |
| `sh bench/html/time.sh` | Times `html.render` for a table and for a deep page |
| `elixir -pa EBIN … bench/html/heex.exs` | The same table with the templates of Phoenix LiveView |
| `PACKAGES=/path/to/node_modules NODE_ENV=production node bench/html/vue.mjs` | The same table with the server renderer of Vue |
| `cargo test --locked -p aivlang --test html one_list -- --nocapture` | The tokens of three pages with one list for each element, and with two |
