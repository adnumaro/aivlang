# Aiv HTTP templates

`aiv-http` embeds Erlang fragments for the Kit's guarded web worker.

| Constant | Source | Role |
| --- | --- | --- |
| `WEB_CODEC` | [web_codec.hrl](web_codec.hrl) | Project and encode values using the checked schema |
| `WEB` | [web.hrl](web.hrl) | Parse requests and dispatch authorized operations |
| `HTTPS` | [https.hrl](https.hrl) | Open the TLS listener using private deployment files |

The [UI handler](ssr.hrl), [closed decoder](ssr_form.hrl), [presenter](ssr_html.hrl)
and [sessions](ssr_sessions.hrl) are selected only for a checked [web UI](../../docs/research/ssr.md).
Shared pages use the [authorized reader](ssr_sync.hrl), bounded [event streams](ssr_stream.hrl)
and ephemeral [cursor positions](ssr_presence.hrl) on the same HTTPS listener.
The Kit combines these constants with generated routes and the appropriate
[aiv-server](../server/README.md) fragments. Certificates and private keys
stay outside the package. The listener reads them at startup.

[src/lib.rs](src/lib.rs) exports the UTF-8 source constants and `TEMPLATES`,
the inventory of file names and sources in filename order. Assembly order is
chosen by the caller.

```sh
cargo test --locked --offline -p aiv-http
```

The tests check the source inventory, guarded entry points and runtime file
hooks without credentials or sockets. They do not start a listener or perform
a TLS handshake.
