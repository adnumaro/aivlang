# Deployment

In this guide we take a service from the project to a machine where people use it. We go through what it needs and in which order.

> **Preview.** Nobody has audited the security of these services, and there is no automatic recovery if the database fails. Try this with data that you can afford to lose.

## One file

`aivk bundle` puts the whole service into one file, with the client for PostgreSQL in it:

```sh
aivk bundle shop --out build/shop
```

The result is `build/shop/app.escript`. Copy it to the machine that runs the service, which needs Erlang/OTP 29 and nothing else of Aiv. The file does not contain the key, a password or the list of people. This command checks that it can start there, without connecting to anything:

```sh
./app.escript --check
```

`aivk bundle` and `aivk deploy` first search the project for private names that should not be published, and so does `aivk evidence`, which writes a record of the project for the operator. They want to know where the list of those names is, in the variable `AIV_PRIVATE_TERMS`. `aivk teach --error P429` explains it. The person who operates the project decides about that list, and not the agent that writes the program.

## What the service needs

| It needs | In the variable | Who prepares it |
|---|---|---|
| the address of the database, with the service login | `AIV_DATABASE_URL` | the operator |
| the encryption key | the one that `aiv.toml` names | the operator |
| the directory of people and roles, unless [they are in the database](access-and-roles.md#people-in-the-database) | `AIV_IDENTITY_FILE` | the operator |
| the certificate authority of the database, if it is on another machine | `AIV_PG_CA_FILE` | the operator |

None of them belongs in the project. The files can be read only by the user that runs the service.

## In order

1. Create the two logins in PostgreSQL, for deployment and for the service.
2. Run `aivk deploy` with the deployment login. It creates the tables. All access is still closed.
3. Write the directory of people and activate it with `aivk grants`. With the people in the database, run `aivk grants` without a file and add each person with `aivk people add`. Now the service can answer.
4. Check with `aivk audit`, using the service login.
5. Start the service.

The deployment login is not needed any more. Do not leave it on the machine of the service.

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

The connection to a database on another machine has to be encrypted as well, and the certificate has to carry the name of that machine. The service refuses to connect otherwise.

## Changing the program

If only the functions change, replace the file and start the new version. When a form changes that says who can read or do something, the operator has to run `aivk grants` again for the new version. Until then the new service refuses every request. That is on purpose: a person confirms each change of who can see what.

The same holds if the program itself starts to [tell somebody a field](walking-through-a-site.md#it-stands-in-the-contracts) that they may not read. `aivk bundle` and `aivk deploy` look for that. If they find something new, they write it into `contracts/learns/` and say so. Keep these files with the project, because `aivk grants` activates the forms as they lie there. Without `--expect` it prints every line of them and changes nothing.

If the shape of the records changes, the new version needs tables of its own. There is no general way to change stored records while the service runs.

## Several databases

A service with [documents](lists-and-documents.md#documents-with-a-version-of-their-own) can divide its records, such as the boards of this example, among 2 to 8 PostgreSQL servers. Each board lives in one of them. `aiv.toml` names them, because that is a setting and no contract:

```toml
[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_BOARD_KEY"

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
aivk form access/board title=member columns=member | head -1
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

With `rebalance = true`, `aivk rebalance` moves boards from one server to another while the service keeps answering. The servers have to be decided before the first deployment. If one fails, its boards are unavailable until it returns.

## Linux images

The folder `packaging/linux` of the repository builds container images for ARM64 and x86. One has only Erlang and the Kit for console programs, another one the Kit for services. A finished service does not need any of them, only Erlang.

@checks just bundle-check, just portable-check, just moves-check, just shards-check, tools/cli/tests/kit_sources.rs
