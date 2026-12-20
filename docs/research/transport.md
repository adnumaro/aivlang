# HTTPS for a guarded web service

Aiv can terminate TLS in the same BEAM process tree that runs the [task service](web.md). Existing `serve` commands still select HTTP on `127.0.0.1`. Only a checked `[web]` service with its access contract and PostgreSQL host can select HTTPS. The file ledger, other transaction entries, generated read plans and the authenticated pipe gain no network authority.

## Start the listener

Prepare the service login, storage key and [active identity directory](access.md#activate-a-directory) as usual. Keep deployment files outside the project. Give the service user a private directory and three regular files. Each file must have an absolute path, one link, the service user's UID, mode `0600` and a size from 1 byte to 1 MiB. The [existing identity reader](../../runtime/identity.hrl) checks the path and opened file. The operator controls the parent directories. Avoid symlinks.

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
- Keep secret values out of the manifest, descriptor, command line and logs. Unknown or repeated JSON keys fail startup. The [listener](../../runtime/https.hrl) passes the checked bytes to [OTP ssl](https://www.erlang.org/doc/apps/ssl/ssl.html) and reads them once. Restart after replacing files.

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

This is a controlled-network preview. There is no certificate provisioning, hot reload, client certificate identity, IPv6 listener, rate limiter or protection against sustained connection exhaustion. The database connection still uses the local PostgreSQL path. No public Internet deployment or production capacity was validated.

## Reproduce the checks

The [CLI and artifact checks](../../tests/web.rs) run without sockets. The [transport tests](../../tests/access_postgres/transport.rs) use a disposable PostgreSQL instance, temporary OpenSSL credentials and real sockets. Use the existing test database setup with `AIV_TEST_DATABASE_URL` restricted to a disposable local cluster and OpenSSL 3 available on PATH.

```sh
just driver
. runtime/postgres/env
cargo test --locked --test web
cargo test --locked --test access_postgres web:: -- --test-threads=1
```

## Observations on this branch

With OTP 29 and disposable PostgreSQL 19, an OpenSSL 3 client verified a temporary RSA certificate for `localhost`, wrote a task as the owner and read the member projection without private notes. A separate local run used a P-256 certificate for `127.0.0.1` with `bind` omitted. An owner write returned version 1 and the member estimate returned three days.

A manual run used the generated escript on a non-loopback IPv4 interface inside an internal Docker network. No web port was published. A second container rejected the first self-signed leaf. With a temporary CA and a separately issued leaf, the verifying OTP client received 403 for a request without credentials. Both `--port 8443` with a port in Host and `--port 443` without it worked. This checks an isolated path with the existing Postgrex libraries. The automated suite exercises both the Kit listener and the bundled service with external driver paths removed from the latter.
