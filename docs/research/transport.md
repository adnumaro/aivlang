# Network deployment with HTTPS and PostgreSQL TLS

Aiv can terminate TLS in the same BEAM process tree that runs the [task service](web.md). Existing `serve` commands still select HTTP on `127.0.0.1`. Only a checked `[web]` service with its access contract and PostgreSQL host can select HTTPS. The file ledger, other transaction entries, generated read plans and the authenticated pipe gain no network authority.

With [server-rendered Aiv UI](ssr.md), the listener requires `--https` even on loopback. Reserve the entire hostname for that service. All BEAM database services use the [embedded PostgreSQL client](../../packages/postgres/README.md) and a bounded connection pool.

## Connect to a PostgreSQL host

The database connection and the public HTTP listener have separate identities. A service listening as `tasks.example.test` can connect to PostgreSQL as a client of `db.example.test`. Configure credentials and trust at deployment. The Aiv source, policy, encrypted storage shape and grant directory stay unchanged.

The [embedded client](../../packages/postgres/connect.hrl) requires a UTF-8 database, SCRAM-SHA-256 authentication and a password of 1–1,024 printable ASCII bytes. Check these settings before replacing a service built with an earlier Kit.

1. Enable TLS at PostgreSQL. Issue a valid server certificate with a DNS subject alternative name matching the database URL. Mount the issuing CA certificates in a trusted, operator-controlled PEM file. Use only root certificates needed for this deployment. The server supplies the leaf and required intermediates.
2. Supply `AIV_PG_CA_FILE=/run/aiv/database-ca.pem` in each process that connects. Inject the connection URL through the existing private variable. Its format is `postgresql://USER:$PASSWORD@db.example.test:5432/DB`. Percent-encode reserved characters in credentials. Use one lowercase ASCII DNS name with a letter starting the final label. Omit query parameters, fragments and additional hosts. The certificate check uses the URL hostname, including on reconnect.
3. Use `AIV_ADMIN_DATABASE_URL` for deployment, grants and migration. Supply only `AIV_DATABASE_URL` to an ordinary service or audit. A [distributed service](shards.md) uses one URL per primary and one CA bundle covering them all. The [dispatcher](dispatch.md) also uses `AIV_DISPATCH_DATABASE_URL` for its sender. Supply the trust file to standalone [bundles](bundle.md) too. Rebuild older bundles first.
4. Verify the restricted login with `aivk audit examples/tasks --postgres tasks --active --deep --json` using the active directory and storage key for that deployment. See `aivk teach --postgres` for the short connection card. Keep administrator credentials out of the service and its image.

| Deployment input | Behavior |
|---|---|
| CA file supplied | TLS 1.2 or 1.3 required. Verify the peer against these roots and its DNS name. Numeric addresses are rejected. |
| CA file omitted | Only `127.0.0.1` and `localhost` are accepted. Use plaintext only for trusted local connections. |
| `localhost` with a CA file | Connect to `127.0.0.1` and require a certificate for `localhost`. |

The [Kit administrative client](../../packages/postgres/src/endpoint.rs) uses Rustls. The [service, verification and maintenance hosts](../../packages/server/postgres.hrl) use OTP peer verification. Both require the chain and hostname checks described in [PostgreSQL server identity verification](https://www.postgresql.org/docs/19/libpq-ssl.html). Neither consults the system root store for this connection. The Kit reads the CA file for each administrative connection. A running pool keeps a snapshot of the trust roots. Restart the service after a CA change. Client certificates and online trust rotation are outside this preview. The separate native read projection prototype and local `aivk dev` launcher remain loopback-only.

Keep the DNS name stable across address changes. When lending a connection the pool can replace a closed socket and resolve the name again. After the first statement the client never reconnects within that transaction or replays it. Requests during the outage can fail, including a request whose commit succeeded before its response was lost. An API client can retry the original intent with its original request ID. For an [Aiv UI form](ssr.md), first reload and check the stored revision. A new submission creates a new request ID. Recovery requires the same database state, credentials and trusted server identity. DNS propagation and connection timeouts affect recovery time. This mechanism neither promotes a standby nor restores a lost database.

## Start the listener

Prepare the service login, storage key and [active identity directory](access.md#activate-a-directory) as usual. Keep deployment files outside the project. Give the service user a private directory and three regular files. Each file must have an absolute path, one link, the service user's UID, mode `0600` and a size from 1 byte to 1 MiB. The [existing identity reader](../../packages/server/identity.hrl) checks the path and opened file. The operator controls the parent directories. Avoid symlinks.

For example, place this JSON in `/run/aiv/https.json`. Replace the example address with an IPv4 address assigned to the service on an isolated network.

```json
{
  "bind": "192.0.2.10",
  "host": "tasks.example.test",
  "cert_file": "/run/aiv/chain.pem",
  "key_file": "/run/aiv/server.pem"
}
```

- Omit `bind` to keep HTTPS on `127.0.0.1`. A different binding requires an explicit dotted-decimal IPv4 address. Choosing `0.0.0.0` listens on every IPv4 interface. Assess reachability before enabling it.
- Set `host` to one lowercase ASCII DNS name with a letter starting the final label, or one IPv4 address other than `0.0.0.0`. Leave out the scheme, credentials, port, path and wildcards. The name must match the leaf certificate. No DNS lookup chooses the bind address.
- Provide a PEM certificate chain with the leaf first and a separate PEM file with one unencrypted RSA or EC private key. The startup check compares public fields decoded by [OTP public_key](https://www.erlang.org/doc/apps/public_key/public_key.html). An EC key needs its public point. The operator must supply a usable chain, monitor expiry and rotate credentials. Clients must verify trust, validity and the expected server identity.
- Keep secret values out of the manifest, descriptor, command line and logs. Unknown or repeated JSON keys fail startup. The [listener](../../packages/http/https.hrl) passes the checked bytes to [OTP ssl](https://www.erlang.org/doc/apps/ssl/ssl.html) and reads them once. Restart after replacing files.

```sh
bin/aivk serve examples/tasks --postgres tasks --port 8443 --https /run/aiv/https.json
```

The example prints `https://tasks.example.test:8443/`. Send exactly `Host: tasks.example.test:8443`. With port 443 the authority is just the host. With port 0 the URL includes the assigned port unless it is 443. The listener compares the parsed value byte for byte. It rejects missing and duplicate Host headers, duplicate Authorization headers and folded header lines. Forwarding headers cannot change the authority. TLS authenticates the server. The existing bearer credential and directory determine the actor and permissions.

The [bundled service](bundle.md) accepts the same deployment file in this argument order. The service environment supplies the credentials and identity file. OTP must include `ssl`, `public_key` and their dependencies. Rebuild old artifacts before enabling HTTPS. No TLS material is packaged. Static inspection describes the default loopback transport and cannot attest to a running deployment.

```sh
./app.escript --postgres tasks --port 8443 --https /run/aiv/https.json
```

## Failure and scope

A deployment or binding failure stops startup before printing a URL. Check paths, permissions, certificate name, key pairing and the address if the host reports `Aiv HTTPS unavailable`. A failed TLS handshake never reaches HTTP parsing. There is no plaintext fallback or redirect. The listener accepts TLS 1.3 and serves one HTTP/1.1 request per connection. Its 16 acceptors allow five seconds for each handshake, then five seconds total for request reads. The socket send timeout is five seconds and TLS close uses one second. These limits do not bound database work, application execution, total memory or aggregate load.

This is a controlled-network preview. There is no certificate provisioning, hot reload, client certificate identity, IPv6 listener, rate limiter or protection against sustained connection exhaustion. No public Internet deployment or production capacity was validated.

## Reproduce the checks

Run `just remote-check` for the [isolated network trial](../../packages/postgres/remote.sh). Three bundled applications serve HTTPS through a TCP proxy. The trial uses disposable certificates, checks a mismatched database name and an untrusted issuer, and restarts the database on another IP with the same volume. It uses its own Docker network and ignores ambient database credentials. After PostgreSQL becomes ready, the proxy routes one read to each instance. Every first read must succeed. The trial then checks for three distinct TLS clients on the new primary, advances the task, retries the original request and audits both stored revisions.

The [CLI and artifact checks](../../tools/cli/tests/web.rs) run without sockets. The [transport tests](../../tools/cli/tests/access_postgres/transport.rs) use a disposable PostgreSQL instance, temporary OpenSSL credentials and real sockets. Use the existing test database setup with `AIV_TEST_DATABASE_URL` restricted to a disposable local cluster and OpenSSL 3 available on PATH.

```sh
cargo test --locked --test web
cargo test --locked --test access_postgres web:: -- --test-threads=1
```

## Earlier observations with Postgrex

With OTP 29 and disposable PostgreSQL 19, an OpenSSL 3 client verified a temporary RSA certificate for `localhost`, wrote a task as the owner and read the member projection without private notes. A separate local run used a P-256 certificate for `127.0.0.1` with `bind` omitted. An owner write returned version 1 and the member estimate returned three days.

A manual run used the generated escript on a non-loopback IPv4 interface inside an internal Docker network. No web port was published. A second container rejected the first self-signed leaf. With a temporary CA and a separately issued leaf, the verifying OTP client received 403 for a request without credentials. Both `--port 8443` with a port in Host and `--port 443` without it worked. These historical observations concern the previous Postgrex setup. Use the checks above for the embedded client.
