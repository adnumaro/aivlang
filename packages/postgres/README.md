# PostgreSQL for Aiv

Aiv 0.3.0-dev.1 embeds a PostgreSQL protocol 3.0 client in the generated
BEAM service for a checked `[web.ui]` application. The [editor](../../examples/editor/aiv.toml)
uses the server Kit and OTP 29. Its `aivk prepare examples/editor --plan`
report lists no optional downloads. The browser talks to the Aiv HTTPS
listener. Only the server connects to PostgreSQL.

## Driver selection

The [compiler](../../compiler/transition/src/manifest.rs) limits this profile
to one guarded edition 4 resource on one primary. Collections, publication,
child records, collaboration and sharding are outside this profile.
The [transaction host](../server/postgres.hrl) opens a fresh connection per
transaction and closes it on success or failure. Other BEAM transaction
services retain their Postgrex pool. The editor never falls back to Postgrex.
The Kit uses its [Rust client](src/endpoint.rs) for deployment and grants.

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
It accepts the ledger's boolean, signed integer, name, text, bytea, void
and null results. Each call accepts up to 32 parameters, 32 columns and
16 rows. The history audit fetches successive batches. A lost commit
response leaves the outcome uncertain. The driver never retries a write.

## Verification

Run `just editor-check` with Docker, OpenSSL and OTP 29. It uses disposable
PostgreSQL 19 instances for the [HTTPS editor and relocated bundle](../../tools/cli/tests/access_postgres/ssr.rs)
and [embedded client checks](../../tools/cli/tests/embedded_postgres.rs).
The [OTP probe](../../tools/cli/tests/fixtures/embedded_postgres.escript)
exercises parameter round trips, integer overflow, cancelled writes,
connection loss, wrong credentials, TLS refusal and hostname mismatch.
Use `just workspace-check` for offline Kit selection and bundle inspection.
