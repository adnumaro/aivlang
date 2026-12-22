# PostgreSQL for Aiv

Aiv 0.3.0-dev.3 embeds its PostgreSQL protocol 3.0 client in every generated
BEAM database service, including collections, publication, documents, rooms
and sharded deployments. Use the server Kit and OTP 29. No database profile
downloads Postgrex or needs Elixir, Mix or Hex. The Kit still uses its
[Rust client](src/endpoint.rs) for deployment and grants.

## Service connections

The [transaction host](../server/postgres.hrl) starts four workers per pool
by default. Each connects on first use. A transaction holds one connection
through the commit reply. The pool queues at most 64 requests for up to five
seconds and discards a connection after an error, a timeout or a lost borrower.
The [room listener](../server/collaboration.hrl) uses a separate connection
and resubscribes after a disconnect. Clients must reread state after a gap.

Regenerate old bundles with the new Kit. Check the service credentials and
database TLS setup before deploying. A previously built executable still
uses its original driver. Run `aivk prepare PROJECT --plan` to see which
optional libraries the application actually uses.

## Connection and queries

Supply the restricted login through `AIV_DATABASE_URL`. Keep the separate
`AIV_ADMIN_DATABASE_URL` out of the service. Without `AIV_PG_CA_FILE`, only
`127.0.0.1` and `localhost` are accepted over plaintext. For [database TLS](../../docs/research/transport.md),
use a DNS hostname and an absolute path to trusted PEM roots. OTP requires
TLS 1.2 or 1.3, verifies the chain and hostname, and refuses a plaintext
downgrade. Restart after changing trust roots.

[Startup](connect.hrl) requires UTF-8 and [SCRAM-SHA-256](https://www.postgresql.org/docs/19/sasl-authentication.html)
with server proof verification. Passwords must contain 1–1,024 printable
ASCII bytes. Channel binding is unsupported. The default isolation level
is read committed with synchronous commits enabled.

The [query client](query.hrl) sends generated SQL in Parse and separate
binary values in Bind using the [extended query protocol](https://www.postgresql.org/docs/19/protocol-flow.html#PROTOCOL-FLOW-EXT-QUERY).
The supported types include boolean, signed integers, name, text, bytea,
OID, selected one-dimensional arrays, void and null results. Each call
allows up to 32 parameters, 32 columns and 65,536 rows. A 17 MiB Bind
limit, a 3 MiB row limit and a 48 MiB cumulative result budget also apply.
The history audit fetches successive batches. A lost commit response leaves
the outcome uncertain. The driver never retries a write.

## Verification

Run `just editor-check` with Docker, OpenSSL and OTP 29. It uses disposable
PostgreSQL 19 instances for the [HTTPS editor and relocated bundle](../../tools/cli/tests/access_postgres/ssr.rs)
and [embedded client checks](../../tools/cli/tests/embedded_postgres.rs).
The [OTP probe](../../tools/cli/tests/fixtures/embedded_postgres.escript)
exercises parameter round trips, integer overflow, cancelled writes,
connection loss, wrong credentials, TLS refusal and hostname mismatch.
Use `just workspace-check` for offline Kit selection and bundle inspection.
