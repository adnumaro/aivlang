# Aiv HTTP templates

`aiv-http` embeds Erlang fragments for the Kit's guarded web worker.

| Constant | Source | Role |
| --- | --- | --- |
| `WEB_CODEC` | [web_codec.hrl](web_codec.hrl) | Project and encode values using the checked schema |
| `WEB` | [web.hrl](web.hrl) | Parse requests and dispatch authorized operations |
| `HTTPS` | [https.hrl](https.hrl) | Open the TLS listener using private deployment files |

The Kit combines these constants with generated routes and the appropriate
[aiv-server](../server/README.md) fragments. Certificates and private keys
stay outside the package. The listener reads them at startup.

[page.mjs](page.mjs) is the script that a page loads in the browser. It is here because the
listener will serve it next to the pages. No constant embeds it yet, since nothing serves it. A
change of the file changes the identity of a Kit like every other source of this package. Run
`just page-check` after each change, and read its
[rules and measurements](../../docs/research/evidence.md#putting-a-page-over-the-open-one).

[src/lib.rs](src/lib.rs) exports the UTF-8 source constants and `TEMPLATES`,
the inventory of file names and sources in filename order. Assembly order is
chosen by the caller.

```sh
cargo test --locked --offline -p aiv-http
```

The tests check the source inventory, guarded entry points and runtime file
hooks without credentials or sockets. They do not start a listener or perform
a TLS handshake.
