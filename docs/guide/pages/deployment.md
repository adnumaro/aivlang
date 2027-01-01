# Deployment

In this guide we take a service from the project to a machine where people use it. We go through what it needs and in which order.

> **Preview.** Nobody has audited the security of these services, and there is no automatic recovery if the database fails. Try this with data that you can afford to lose.

## One file

`aivk bundle` puts the whole service into one file, with the client for PostgreSQL in it:

```sh
aivk bundle shop --out build/shop
```

The result is `build/shop/app.escript`. Copy it to the machine that runs the service, which needs Erlang/OTP 29 and nothing else of Aiv. The file does not contain the root key, a password or the list of people. This command checks that it can start there, without connecting to anything:

```sh
./app.escript --check
```

`aivk bundle` and `aivk deploy` first search the project for private names that should not be published, and so does `aivk evidence`, which writes a record of the project for the operator. They want to know where the list of those names is, in the variable `AIV_PRIVATE_TERMS`. `aivk teach --error P429` explains it. The person who operates the project decides about that list, and not the agent that writes the program.

## What the service needs

| It needs | In the variable | Who prepares it |
|---|---|---|
| the address of the database, with the service login | `AIV_DATABASE_URL` | the operator |
| the absolute path of the file with [the root key](storage-keys-and-audit.md#the-key) | `AIV_KEY_FILE` | the operator |
| the directory of people and roles, unless [they are in the database](access-and-roles.md#people-in-the-database) | `AIV_IDENTITY_FILE` | the operator |
| the certificate authority of the database, if it is on another machine | `AIV_PG_CA_FILE` | the operator |
| only if it should accept nothing but a [hybrid key exchange](#the-connection-to-the-database): the word `hybrid` | `AIV_PG_KEY_EXCHANGE` | the operator |

None of them belongs in the project. Let only the user that runs the service read the files.

### Where the root key comes from

`aivk key new` creates a file with mode `0600` outside the project and its repository. For an existing namespace, keep the key that opens it. If that key still comes from a variable, [move it into a file](storage-keys-and-audit.md#moving-an-existing-key-into-a-file) before you deploy.

On Linux and macOS the service checks the permissions of the file it opened and reads it once at startup. We tested the file directly. The systemd, Docker and Kubernetes configurations below have not been tested with Aiv.

| Where | How the file gets there |
|---|---|
| a server with systemd | the unit has the lines `LoadCredential=root:/etc/aiv/shop.key` and `Environment=AIV_KEY_FILE=%d/root`. systemd puts [a copy](https://systemd.io/CREDENTIALS/) into memory that does not go to the disk. Only the user of the service can read it |
| Docker | Mount the secret with `mode: 0400` and the `uid` of the service. Set `AIV_KEY_FILE=/run/secrets/shop_key`. The default mode `0444` is refused. Check the actual permissions of the mounted file |
| Kubernetes | Mount a Secret as a [volume](https://kubernetes.io/docs/tasks/inject-data-application/distribute-credentials-secure/) with `defaultMode: 0400`. A non-root service can use `0440` on a root-owned file with `fsGroup` in the [security context](https://kubernetes.io/docs/tasks/configure-pod-container/security-context/). Set `AIV_KEY_FILE` to the mounted path. The default `0644` is refused |
| the computer of an author | `aivk dev` makes a key for its database and deletes both at the end |

Give the service its own account. Other programs under that account can read its files. The host checks [which permissions the file grants](storage-keys-and-audit.md#the-key) without requiring its owner to be the service account.

Protect the directory too. The host does not check who can replace the file in it. A replacement can prevent a restart or give a new namespace a different key.

The runtime cannot guarantee that memory holding the key is wiped after startup. Database connection strings, queue and follower keys and tokens for external services still use environment variables.

## In order

1. Create the two logins in PostgreSQL, for deployment and for the service.
2. For a new namespace, make the root key with `aivk key new` and set `AIV_KEY_FILE` to the absolute path of the file. Run `aivk deploy` with the deployment login. It creates the tables and [the keys of the service](storage-keys-and-audit.md#the-key). All access is still closed.
3. Write the directory of people and activate it with `aivk grants`. With the people in the database, run `aivk grants` without a file and add each person with `aivk people add`. Now the service can answer.
4. Check with `aivk audit`, using the service login.
5. Start the service.

The deployment login is not needed any more. Do not leave it on the machine of the service.

Check the [storage format](storage-keys-and-audit.md#inspecting-the-storage-format) before replacing the Kit. Two services can open one namespace with the same format and matching contracts. When two deployments both find a free name, one creates the namespace. If the second reports that the name is now taken, run it again to check the installed contract. A different format requires a new namespace.

## HTTPS

By default, the service listens with plain HTTP and only on the same machine. For other machines it needs a certificate, and a small file that names it:

```json https.json
{
  "bind": "192.0.2.10",
  "host": "tasks.example.com",
  "cert_file": "/run/aiv/chain.pem",
  "key_file": "/run/aiv/server.pem"
}
```

`bind` is the address of the machine on which the service listens, and `host` is the name that people use, which has to be in the certificate. The option `--https` takes the path of that file:

```sh
./app.escript --postgres shop --port 8443 --https /run/aiv/https.json
```

If a proxy on the same machine already has the certificate, the file names only the host:

```json https.json
{ "host": "tasks.example.com" }
```

The service then listens without encryption, on the same machine and at the port that `--port` gives. It answers as if it had the certificate itself: it takes requests for this name and forms from this name, and a browser sends the cookie of a session only over HTTPS. The proxy has to pass the headers `Host` and `Origin` on as they came. Without the file, no form of a page works behind a proxy, because the service knows itself only as `127.0.0.1`.

## The connection to the database

The connection to a database on another machine has to be encrypted as well, and the certificate has to carry the name of that machine. The service and the Kit refuse to connect otherwise.

Somebody can record this connection today and open the recording when a quantum computer exists. The records in it stay encrypted with [the keys of the service](storage-keys-and-audit.md#the-key). Everything else has only the protection of the connection: the proof of the password, which rows a request reads and when, and how large they are.

Whether that works depends on the *key exchange*, the step in which both sides agree on the keys of a connection. The service and the Kit offer `X25519MLKEM768` before any other. It joins a usual key exchange, called *classical*, with one that was made against quantum computers, and such a pair is called *hybrid*. PostgreSQL does not have it by itself. Put this line into its configuration and reload the server:

```text postgresql.conf
ssl_groups = 'X25519MLKEM768:X25519:prime256v1'
```

The last two names are what PostgreSQL has without the line. They stay for the other programs that use the server. The line needs PostgreSQL 18 and OpenSSL 3.5 or later. The Erlang of the service needs that OpenSSL too, and `crypto:info_lib().` in `erl` shows which one it has. If the OpenSSL of the server does not know a name in it, PostgreSQL says so in its log. After a reload it goes on with the settings that it had, and it does not start with such a line.

Without the line everything works, with a classical key exchange. A command of the operator that connects, such as `aivk deploy`, says so in one line, with what to do. `aivk audit` also names the key exchange of its connection. The word `none` in that place means that the database is on the same machine and the connection has no encryption.

To accept only the hybrid one, set `AIV_PG_KEY_EXCHANGE=hybrid` in the environment of the service and of each command. On a server without the line a service then does not start, and a command that connects ends with `P440` and changes nothing. Both say what to do. A service with several databases names the variable with the address of the one that refused. If the line goes away while the service runs, it refuses requests as with any other fault of its database, and `aivk audit` says why. The variable has no other value.

Nobody on the way can take the hybrid key exchange away unnoticed. If somebody changes what a client offers, no connection comes of it.

## Changing the program

If only the functions change, replace the file and start the new version. When a form changes that says who can read or do something, the operator has to run `aivk grants` again for the new version. Until then the new service refuses every request. That is on purpose: a person confirms each change of who can see what.

The same holds if the program itself starts to [tell somebody a field](walking-through-a-site.md#it-stands-in-the-contracts) that they may not read. `aivk bundle` and `aivk deploy` look for that. If they find something new, they write it into `contracts/learns/` and say so. Keep these files with the project, because `aivk grants` activates the forms as they lie there. Without `--expect` it prints every line of them and changes nothing.

If the shape of the records changes, the new version needs tables of its own. There is no general way to change stored records while the service runs.

## Several databases

A service with [documents](lists-and-documents.md#documents-with-a-version-of-their-own) can divide its records, such as the boards of this example, among 2 to 8 PostgreSQL servers. Each board lives in one of them. `aiv.toml` names them, because that is a setting and no contract:

```toml
[postgres]
role = "aiv_board"
shards = ["east", "west"]
```

```forms
aivk form modules/board exports=main imports=aiv/tx,domain
aivk form modules/domain exports=none
```

```aiv domain
Board(title String, columns List(Column))
Column(id String, name String)
```

```aiv board
main next Board = next.title != ""
```

```run
cd shop
aivk form access/board title=member columns=member | sed -n '1p'
aivk form web/boards list=true
aivk form collections/columns limit=8 write=editor document=true
cd ..
```

```output
access/board · 10 of 10 filled.
web/boards · 6 of 6 filled.
collections/columns · 6 of 6 filled.
```

The Kit can tell where a board will go, without connecting to any of them:

```run
aivk placement shop --postgres boards --key trip
aivk placement shop --postgres boards --key garden
```

```output
{"algorithm":"aiv/shards/v1","namespace":"boards","shard":"west"}
{"algorithm":"aiv/shards/v1","namespace":"boards","shard":"east"}
```

All the primaries of a namespace use the same root key. To [change it](storage-keys-and-audit.md#another-key), select each primary in turn with `AIV_SHARD` and its deployment connection. Keep both keys in the file until the change has succeeded on every primary.

With `rebalance = true`, `aivk rebalance` moves boards from one server to another while the service keeps answering. The servers have to be decided before the first deployment. If one fails, its boards are unavailable until it returns.

## Linux images

The folder `packaging/linux` of the repository builds container images for ARM64 and x86. One has only Erlang and the Kit for console programs, another one the Kit for services. A finished service does not need any of them, only Erlang.

@checks just bundle-check, just portable-check, just moves-check, just shards-check, just embedded-check, just remote-check, tools/cli/tests/kit_sources.rs
