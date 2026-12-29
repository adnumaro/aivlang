# Aiv HTTP templates

`aiv-http` embeds the Erlang fragments of the Kit's hosts: the guarded web worker and the host of pages.

| Constant | Source | Role |
| --- | --- | --- |
| `WEB_CODEC` | [web_codec.hrl](web_codec.hrl) | Project and encode values using the checked schema |
| `WEB` | [web.hrl](web.hrl) | Parse requests and dispatch authorized operations |
| `HTTPS` | [https.hrl](https.hrl) | Open the TLS listener using private deployment files |
| `LISTEN` | [listen.hrl](listen.hrl) | Accept connections, read requests and give turns, for every host |
| `PAGES` | [pages.hrl](pages.hrl) | Serve the pages and files of a program |
| `SCRIPT` | [page.mjs](page.mjs) | Update an open page in the browser |

The Kit combines these constants with generated routes and the appropriate
[aiv-server](../server/README.md) fragments. Certificates and private keys
stay outside the package. The listener reads them at startup.

The host of pages serves [page.mjs](page.mjs) at `/aiv/page.mjs` with its digest, and only a page
with a state in its address, a page with a form and a page of one person load it. Run `just page-check` after each change of the script, and
read its [rules and measurements](../../docs/research/evidence.md#putting-a-page-over-the-open-one).

A host brings `http_request/5` and `respond/3` for the listener. `http_request` gives `kept` if the
answer left the connection open, `handed_off` if another process has the socket now, and anything
else to close it. `pages.hrl` says at its start which functions the Kit generates for it. Run
`just site-check` after a change of either file.

[src/lib.rs](src/lib.rs) exports the UTF-8 source constants and `TEMPLATES`,
the inventory of file names and sources in filename order. Assembly order is
chosen by the caller.

```sh
cargo test --locked --offline -p aiv-http
```

The tests check the source inventory, guarded entry points and runtime file
hooks without credentials or sockets. They do not start a listener or perform
a TLS handshake.
