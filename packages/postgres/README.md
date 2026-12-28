# PostgreSQL for Aiv

Aiv 0.3.0-dev.44 embeds its PostgreSQL protocol 3.0 client in every generated
BEAM database service, including collections, publication, documents, rooms
and sharded deployments. Use the server Kit and OTP 29. A service needs no
other database library. The Kit uses its [Rust client](src/endpoint.rs) for
deployment and grants.

## Service connections

The [transaction host](../server/postgres.hrl) starts four workers per pool
by default. Each connects on first use. A transaction holds one connection
through the commit reply. The pool queues at most 64 requests for up to five
seconds and discards a connection after an error, a timeout or a lost borrower.
The [room listener](../server/collaboration.hrl) uses a separate connection
and resubscribes after a disconnect. Clients must reread state after a gap.

An executable keeps the client of the Kit that built it. Bundle the service
again after changing the Kit. Check the service credentials and database TLS
setup before deploying. Run `aivk prepare PROJECT --plan` to see which
optional libraries the application actually uses.

## Connection and queries

Supply the restricted login through `AIV_DATABASE_URL`. Keep the separate
`AIV_ADMIN_DATABASE_URL` out of the service. Without `AIV_PG_CA_FILE`, only
`127.0.0.1` and `localhost` are accepted over plaintext. For [database TLS](../../docs/guide/pages/deployment.md#the-connection-to-the-database),
use a DNS hostname and an absolute path to trusted PEM roots. Both clients
verify the chain and hostname and refuse a plaintext downgrade. They offer TLS
1.3 and 1.2, and the hybrid key exchange `X25519MLKEM768` before the classical
ones. With `AIV_PG_KEY_EXCHANGE=hybrid` they offer nothing else. Restart after
changing trust roots.

A server without it answers such an offer with an alert. At the first
connection of a program the client then writes the variable with the address
and what to repair to the standard error, and ends with the status 78, which
the Kit reports as `P440`. A service that has been connected goes on, and its
requests fail as with any other fault.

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

A statement that requests repeat goes through `pg_cached` and is prepared
once on each connection. Its first use costs two round trips. Every later
one sends Bind, Describe, Execute and Sync in one write and costs one. The
connection remembers the complete text and its parameter types. It asks for
the columns on every use. The name of the statement contains a digest of the
text. A connection remembers up to 64 statements of up to 16 KiB and parses
any other on every use. When a table or a function changes so that a prepared
statement returns other types, PostgreSQL refuses the statement, the request
fails, and the pool opens a new connection. `pg_query` parses on every use.
Operator commands use it for statements that run once.

## Verification

Run `just embedded-check` with Docker, OpenSSL and OTP 29. It uses a disposable
PostgreSQL 19 instance for the [embedded client checks](../../tools/cli/tests/embedded_postgres.rs).
The [OTP probe](../../tools/cli/tests/fixtures/embedded_postgres.escript)
exercises parameter round trips, integer overflow, cancelled writes,
connection loss, wrong credentials, TLS refusal and hostname mismatch. The
same test drives the Kit and a service against a server with and without the
hybrid key exchange.
Use `just workspace-check` for offline Kit selection and bundle inspection.
