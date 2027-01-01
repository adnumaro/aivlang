# Storage, keys and audit

In this guide we look at what the service leaves in PostgreSQL, who can read it there, and how to check that nobody has changed the rules.

## What the database holds

Every version of a record is a row of its own. The service adds rows and never changes one. The record itself is encrypted before it leaves the service. A copy of the database without the key does not show it.

The database does learn some things:

- how many records and versions there are, about how large they are and when each one is used. A row has the number of its version, which counts all of them. Whoever asks the service gets [another number](access-and-roles.md#the-number-of-a-version). The service makes every text a little longer before it encrypts it, by less than an eighth, so many texts have the same size
- how large the first of the [pieces](#the-key) of a version is. That tells about how long the key of the record is, how many fields it has and, with the people in the database, about how many people have a piece in it
- which rows belong to the same record, without knowing which record it is
- whether two copies of the database have the same [key](#the-key), and nothing about the key itself
- how many times the service has got [new keys after a leak](#after-a-leak-of-the-key)
- how often somebody has [activated the forms](access-and-roles.md#since-when-somebody-could-read-a-field) or closed the service, when that was, and whether the forms were other ones than before
- in a service with pages, how many browsers have [signed in](pages-of-a-service.md#signing-in-with-a-browser) and when the session of each ends, and not whose session it is
- the fields that the form of [access](access-and-roles.md) lists in `sql.plaintext`. Without that list, every field is encrypted

With [the people in the database](access-and-roles.md#people-in-the-database), the service has more tables, because PostgreSQL itself checks the roles and makes the lists. Whoever has a copy of the database and not the key learns this from them:

| Table | What it tells |
|---|---|
| `kinds` | how many kinds of record there are, which kind lies in which other one, the values of `write.by` and `share.by`, how many records each person may have, whether it has a `public.when` or a `name.field` and when one of them changed, and about how long the description of the type is |
| `records` | of which kind each record is, in which records it lies, in what order all of them were created, and whether everybody may see it now. If the kind has a `name.field`, which records have a name, and that a record has again a name that it or another one in the same place had before |
| `people` | how many records of each kind a person owns |
| `keys` | how many people the service knows, and how many records [stand for a person](access-and-roles.md#whom-a-record-is-about). Two copies also show whose row is another one in between. It got another name, or somebody was closed, taken back or [erased](erasing-a-person.md), and the table does not say which. They show too that somebody has a name that another person had before |
| `tokens` | which tokens belong to the same person |
| `grants` | who has which role on which record, and in what order they got it |
| `grant_history` | each change of a role: when, by the clock of the service, on which record, for whom, to which role and by whom |

A person, a record, a kind and a name are numbers there that only the key connects with what they stand for. The names of people and of kinds, the keys of the records and their names in addresses stand in no table as text. Two records in different places with the same name look different. After [a leak and new keys](#after-a-leak-of-the-key) every one of these numbers is another one, but not that of a person.

The number of a person is random. One table alone has their name, and that is `keys`, where it is encrypted. Every row there has the same size, so none says how long a name is.

The Kit encrypts records for every transaction project. The [project settings](aiv-toml.md#settings) name the database role.

## The key

Keep the *root key* for each namespace in a file outside every project and repository. Make a new one only for a new namespace or a planned key change. Here we work in a private folder that contains the project folder `shop`.

```run
aivk key new shop.key --postgres shop
```

```output
Created shop.key with the root key of the namespace shop. Only this account can read it.
Set AIV_KEY_FILE to its absolute path, and keep a copy apart from the backups of the database. Without this key the records are lost.
```

The variable `AIV_KEY_FILE` holds the absolute path of the file. The service needs it, and so does each command that opens the records.

```sh
export AIV_KEY_FILE="$PWD/shop.key"
aivk deploy shop --postgres shop
```

Without the key even you lose access to the records. `aivk key new` refuses to overwrite an existing file.

```run
aivk key new shop.key --postgres shop
```

```output
IO02 · Could not create the key file · File exists (os error 17)
```

On macOS we have seen other programs of the same account read the environment of a running service with `ps`. With the key in a file, they see only its path there. Give the service [its own account](deployment.md#where-the-root-key-comes-from), because other programs of that account can read the file too.

The file normally has one line with the name of the [namespace](#different-logins), a space and 64 hexadecimal digits in lower case. The name prevents `aivk deploy` from creating a namespace with the key of another one by mistake. The final line feed can be missing, as in a value from a store of secrets.

The Kit refuses a file in the project, its repository or another working tree of that repository. On Linux and macOS the host follows a link and checks that it opened a regular file.

If you copy a working tree or a submodule to a server without its repository, the `.git` in it names a folder that is not there. Then the Kit refuses only a file in the copy or in a repository around it.

Use mode `0600` or `0400`. The host refuses any access for the group or others, with one exception. A file owned by root may grant read access to its group, as with `0640` or `0440`.

If the host refuses the file, it writes the reason to standard error and exits with status 79. The Kit reports that message as `P403`. For example, an extra line feed at the end gives `It has an empty line. Take it out.`

The service reads the file at startup. Removing or replacing it leaves that process running with the same keys. Restart to load another file.

Take another key for each installation. If a test installation has the same key and the same name of the namespace, its tables open in the real one, with every role that somebody has there.

Your key encrypts no record. `aivk deploy` makes random keys for the service, encrypts them with yours and puts them into the table `keys`. The service reads that row when it starts and never writes it. With another key than yours the row does not open, and the service does not start. Without the row nobody opens a record either, so make sure that your backups have it.

With [the people in the database](access-and-roles.md#people-in-the-database), each person has a row in `keys` too. It has their name, a key that encrypts what is [about them](access-and-roles.md#whom-a-record-is-about), and 16 random bytes that stand for the person wherever the service needs more than their number. A record that stands for a person without an account has such a row as well, with a key and without a name. A key of the service encrypts these rows, and not yours. Each request opens the row of whoever asks. Without it their token gives no right.

The row of the service has four keys. Beside each one stands a number that says what it is for:

| Number | What the key is for |
|---|---|
| 1 | it encrypts every value, except what is about a person |
| 2 | it makes the numbers by which the database finds a request, a record, a token and a name |
| 3 | it makes the references `actor` and `author`, which [stand for a person](several-kinds.md#an-operation-reads-other-records) in one record. With the people in the database they come from the 16 bytes of the person and this key, and otherwise from the name and this key |
| 5 | it encrypts the rows of people in `keys`, and nothing else |

In the row of a person, 4 stands beside the name. If the person is [closed](erasing-a-person.md#the-days-to-think-again), 7 stands beside the time until which that can be undone. In the row of somebody who is erased, 6 stands beside the day of that, and the row has no key and no name any more. A program that finds a number there that it does not know takes nothing from the row, because a later version can mean something by it that changes the rest.

Each value is encrypted with a key of its own, which follows from the first one and from 24 random bytes that lie beside the value. The cipher is [XAES-256-GCM](https://c2sp.org/XAES-256-GCM). So one service can encrypt far more values than any database holds. A value also belongs to its place, which is the namespace, the table and the row. If somebody moves it to another place or changes one byte of it, it does not open.

A version of a record is encrypted in pieces. The first one says who wrote the version and when, and has the names of its fields and [the number that each reader gets](access-and-roles.md#the-number-of-a-version). The second one has the fields. With the people in the database it has only the fields about nobody, and there is one more piece for each person whom other fields are about, under the key of that person. The first piece says which fields are in which one, so the service asks only for the keys that an answer needs. The list of the documents in a project opens only the first piece of each, however large the documents are.

With the people in the database, the first piece also has a digest of the request that wrote the version, so that the service knows the same request if it comes again. The digest is made with random bytes from every other piece. So only whoever opens all of them can test a guess about what the request said, and once one of these people is erased nobody can. Sometimes a request says more than the program stores. Then whoever sent it and everybody whom the record is about, before the change or after it, have a piece in the version, also without a field in it.

### Moving an existing key into a file

Keep the key that already opens the namespace. If `aiv.toml` still has an `[encryption]` section, the Kit reports `A000`. When `key_env` names a variable in upper case, the message includes a command to copy the key from that variable.

1. Use the command outside the repository while the variable still holds the key. Replace `NAMESPACE` with the exact namespace name and `FILE` with a new absolute path. The command writes the hexadecimal digits in lower case.
2. Remove `[encryption]` from `aiv.toml`. Replace the old variable in the deployment settings with `AIV_KEY_FILE` pointing to the new file. Give every primary of the same namespace that file.
3. If the project has [signed contracts for outside services](contracts.md#signing), review and sign each destination again. The signature covers `aiv.toml`.
4. Rebuild the service and run `aivk audit` with `--deep`. For forms in `contracts/records/`, run `aivk grants` again with `--expect` and the current epoch. Restart the service with the new settings.

Moving the same key leaves the stored records and the storage format unchanged. Keep a separate copy of the key apart from the database backups.

If the old key repeats one byte 32 times, the host refuses it as the first key because it is easy to guess. Before the audit, put it on the second line under a new random key and follow the steps [after a leak](#after-a-leak-of-the-key).

### Another key

For both kinds of key change, `aivk migrate` needs a file with two lines for the same namespace. We make a new file and add the line of the old one below the new key.

```sh
aivk key new next.key --postgres shop &&
  cat shop.key >> next.key &&
  export AIV_KEY_FILE="$PWD/next.key"
```

During a key change, only `aivk migrate` uses the old key to open the row of the service. The service and other commands that need the key use the first line and warn about the second.

For `aivk repartition` the two lines serve a different purpose. One names the original namespace and its key, the other the new namespace and its own key.

For either kind of key change, run `aivk migrate` on every [primary](deployment.md#several-databases) before removing the second line. Keep the old file apart from the backups for as long as you keep any backup from before the change.

If the key may have leaked with a copy of the database, go straight to [the next section](#after-a-leak-of-the-key). For a regular change, for example when somebody who knew the key leaves, run this command.

```sh
aivk migrate shop --postgres shop
```

The command encrypts the row of the service in `keys` again with your new key. It touches no record and no person. A running service goes on.

Give the service the new key before its next start, because the old one does not open the row any more. The timer that [ends erasures](erasing-a-person.md#the-end) needs it from now on.

Another key is no help against somebody who has the old one and the row of the service from before. That one row is enough, and every copy of the database has it. The old key opens it, and the service still uses the keys that are in it, so both together open the records of today too.

For the same reason they are your way back. If you lose the new key, put the row of the service from a backup into `keys` again and start the service with the old key.

### After a leak of the key

If somebody may have both the old key and a copy of the database, or had access inside the service, replace the keys of the service too. Use the [file with both keys](#another-key) and add `--leaked`.

```sh
aivk migrate shop --postgres shop --leaked
aivk audit shop --postgres shop --deep
```

It makes new random keys and writes the whole history and the rows of the activations again, in one step, so plan a pause. With [the people in the database](access-and-roles.md#people-in-the-database), it also gives each person and each record that stands for one another key, and encrypts every kind, the place of every record, every token, every role and the history of the roles again. Only the third key stays, because with another one the author of an old record would be somebody else. The 16 bytes of a person stay for the same reason. Their number stays too, because the history of the roles knows them by it.

PostgreSQL commits all the changes on one primary together. If it rolls them back, the old key still works.

If the command stops or cannot confirm the commit, keep both keys and run `aivk audit` before retrying. With `P406` the commit is already confirmed and the final check failed. Audit the namespace before restarting the service.

While the command runs, the service refuses every request. After the change it goes on refusing them until you restart it with the new key.

With the people in the database, the roles stay active. A key change alone needs no new `aivk grants`. The guide on access says [what else to do](access-and-roles.md#after-a-leak) about tokens and roles.

The old key and an older row of `keys` open none of these records any more. So there is no way back either: if you lose the new key, the records are lost.

At the end the command lets PostgreSQL write the table `keys` anew, because its file still has the old row of the service, and that one opens every version from before. With the people in the database, `aivk deploy` also switches off the statistics of PostgreSQL for the columns `sealed` and `name` of that table, because they would hold copies of old rows. The files of the other tables keep old versions until PostgreSQL writes their pages again, and the log of PostgreSQL for as long as you keep it. So a copy of the files from before the change opens with the old key, like any backup.

### Restoring a backup

For a planned restore, use the key that opened the backup when it was made. To change it on the restored database, put the new key above the old one and run [`aivk migrate`](#another-key).

If only the second key fits, the service stops and says so. If you have already changed the key and did not restore a backup, somebody may have put older tables in place of yours. Bring back the tables from after the change to avoid putting a leaked key back in use.

## How the key travels

Make the root key on the computer that uses it. If it has to go to another one, use a connection with a [hybrid key exchange](deployment.md#the-connection-to-the-database), or carry it there without a network. Never let it cross any other connection. Somebody can record that connection today and open it when a quantum computer exists. With the key they then read every record in every copy of the database that they have.

This is how to recognise a hybrid one:

| The key travels with | It is hybrid if |
|---|---|
| OpenSSH | `ssh -v` writes `kex: algorithm: mlkem768x25519-sha256` or `kex: algorithm: sntrup761x25519-sha512`. With the option `-o KexAlgorithms=mlkem768x25519-sha256`, `ssh` and `scp` refuse every other key exchange |
| a browser, into the page of a provider | the developer tools of Chrome show the key exchange `X25519MLKEM768` for the address of that page, in the panel about security |
| a program that asks a store of secrets | the documentation of the program says so, and the store has it too. It has it if `openssl s_client -connect HOST:443 -groups X25519MLKEM768` connects, with OpenSSL 3.5 or later |

OpenSSH uses a hybrid one by itself since its version 9.0, if both sides know it.

## Different logins

Two logins of the database keep two kinds of work apart:

- The **deployment** login creates the tables and activates the roles. It is for a person, and only for that moment.
- The **service** login can add rows and read them. It cannot change a row, delete one or change the rules of the tables. In the table with [the sessions of browsers](pages-of-a-service.md#signing-in-with-a-browser) it can delete a row, to end a session. It has no access to the table `activations`.

With the people in the database, the service login cannot even add a version of a record by itself. It reads the tables and calls three functions that `aivk deploy` installs: one writes a version, one creates a record and one shares it. Each function checks the token and the role in the same step in which it writes. The first two also check that whoever owned a record when the service took their key still owns it, and that everybody with a piece in the version still has the row in `keys` that the service has read. So nothing goes under the key of somebody who was [erased](erasing-a-person.md) in the meantime. The one that shares also adds a row to `keys` if nobody has the name yet, and only together with the role. The one that creates adds the row of a record that stands for a person, and only together with the record. No function changes or deletes a row there.

```sh
aivk deploy shop --postgres shop
aivk serve shop --postgres shop --port 8080
```

The name after `--postgres` is the *namespace*, the part of the database that belongs to this service. You choose it for the first `deploy`, and the other commands have to repeat it. The address of the database is not in the command. It comes in a variable, as the guide on [deployment](deployment.md#what-the-service-needs) explains.

The [root key](#the-key) comes in the file that `AIV_KEY_FILE` names. `aivk deploy` generates the tables and their permissions from the forms, `aiv.toml` and the types. With `--dry-run` it prints the SQL and changes nothing.

If two deployments both find the same name free, only one can create the namespace. When the other asks you to retry, check which project took the name. Run `aivk deploy` again for that project to check the installed tables and keys.

With [people in the database](access-and-roles.md#people-in-the-database), activating new forms can change the names or visibility of stored records. Keep the same PostgreSQL session for the deployment connection throughout `aivk grants --expect`. When the Kit checks those records on a second connection, it verifies that the first session still holds the lock on the `contract` table.

## Inspecting the storage format

The Kit writes **storage format 1** when it creates a PostgreSQL transaction namespace. This number describes the tables of the Kit. The type of a record and the version of an individual record have separate checks.

The server Kit shows the number it needs in the field `required_storage_format` of `aivk inspect shop --json`. A successful deployment and a full `audit --json` return `storage_format`. A service checks the format at startup on each primary.

Each request checks that the service and the namespace agree. The value they compare includes the format. Build all services that share a namespace with the same Kit.

Only format 1 opens. Deployment leaves a namespace with a different number or no number untouched. A backup keeps its original format.

At startup the service reports `Aiv ledger closed. Unsupported storage format (77).` for a namespace that declares 77. A table without a format column gives `(unnumbered)`. If `aivk migrate` refuses the format before changing any rows, it reports `P404` and says that nothing changed. If the Kit cannot confirm a commit, check the installed keys and audit the namespace before trying again.

Keep the old database and the Kit that wrote it. Use a fresh namespace for new data. Neither `aivk migrate` nor adding a number by hand converts an older format.

Deployment also refuses to reuse a name in a plaintext history, which this Kit cannot import.

Use the service login to read the declaration on one database without the root key.

```sh
aivk audit shop --postgres shop --format-only --json
```

The command reads the PostgreSQL catalog in a read-only transaction. It neither opens the rows nor checks whether this Kit can use them. The JSON report gives `namespace`, `key_exchange` and `scope` (`catalog declaration only`). It has no `ok` field.

`declared_storage_format` is the number in the check constraint on the `contract` table. It is `null` for an unnumbered table. A missing table or a malformed declaration fails the command.

For a service with one database, connect to the primary for a current result. The command can read a standby in this case and its copy can lag behind.

For a service with several primaries, select one with `AIV_SHARD` and its matching connection address. In this case `--format-only` refuses a standby replica with `P404`. Repeat the command for each primary.

The field `requested_shard` repeats the name you supplied in `AIV_SHARD`. It cannot tell you which primary answered. Use a full audit with the key to check whether the address belongs to that name.

## Checking

`aivk audit` compares what is installed with what the project says: roles, permissions, tables, columns, policies and functions. With `--deep` it also opens every version of every record, the row of every person and of every record that stands for one, and the seal of every token and role. If a version needs the key of somebody whose row is gone, it names both. It compares what `records` says about the name and about who may see a record with its last version, and it looks for tokens and roles of a person who has no row. That needs the key:

```sh
aivk audit shop --postgres shop --deep
```

The audit also says [which key exchange](deployment.md#the-connection-to-the-database) its own connection to the database has.

The service itself refuses to work if the tables do not have the rules that it expects.

With the people in the database it also says how many of them are [closed or erased](erasing-a-person.md), and `--erased` compares the list of everybody who is erased with the tables.

An audit looks at one moment. It does not repeat the decisions, so it cannot tell whether a rule was right.

### Somebody who writes the tables

The seal of a row covers the columns by which PostgreSQL chooses it. We take a service with [several kinds of record](several-kinds.md) and somebody who can write its tables and does not have the key. Whatever they change, the service gives nothing for a row whose seal does not fit, not even to the owner of the record. The name of a record has no seal, so the service compares it with the record before it shows a page or says that a name is taken. `aivk audit --deep` names every such row.

They can still take things away and bring old ones back:

| What they do | What happens | Who notices it |
|---|---|---|
| change who may see a record, its kind or its place, or those of a role | the row gives nothing to anybody | the service, and the audit |
| take the name from a record, or give it to another one | nobody finds the page under that name | the service, if somebody asks for the name while another record has it. The audit in each case |
| copy a row from another namespace | it gives nothing | the audit |
| change the row of a person in `keys`, put the one of another person there, or remove it | the person is refused, and nobody gets anything by it. Whoever is added with the name after that is somebody else. A record with something about them is not shown to whoever would read that, and nobody writes over it | the service, if the person asks for something or somebody asks for such a record, and the audit |
| do the same with the row of a record that stands for a person | that record and what is about that person elsewhere are not shown, and nobody writes over them | the service, and the audit |
| exchange the digests by which `keys` finds two names | whoever signs in is still the same person. A role or a token for one of these names is refused | the service, if somebody shares with one of them, and the audit |
| do the same with two records that stand for a person | what is there still says whose it is. A new record about one of them is refused | the service, if somebody creates one, and the audit |
| take that digest away | the person goes on. A role for their name goes to somebody new with the same name | the audit |
| put back the row of a person from before they got another name | they have the old name again | nobody |
| put back the row of a person from before they were closed or erased | they are back, and so is what they had in the versions that are still as they were then | the audit, if it gets [the list](erasing-a-person.md#after-a-restore) |
| put back an older row of `records` | what lies in a hidden record is visible to everybody again, such as the comments on a draft. The draft itself is not | the audit |
| put back an older role or token | the person has it again | nobody |
| put back the row of a session of a browser that has ended | the cookie of that session signs the person in again, until [its time](pages-of-a-service.md#signing-in-with-a-browser) is over | nobody |
| change a piece of a version of a record | nobody who would read something in it gets the record, and nobody writes over it. If it is the first piece, a list with this record gives nothing either | the service, if somebody asks for something in it and it is not the first piece, and the audit |
| remove the last versions of a record | the record says what it said before | nobody |
| remove a role | the person loses it | nobody |
| remove a row of `records` | nobody gets the record any more. What lies in it stays for people with a role | nobody |
| change `seq` | a list has another order | nobody |
| change the number in `people` | the person can create more records than the limit, or none any more. [New keys after a leak](#after-a-leak-of-the-key) count them again | nobody |
| put a version that the service had encrypted and the database had refused in the place of the one that it stored | the record says what that request wanted. A log with the parameters of the statements has such versions | nobody |
| change the time of a row in `grant_history`, or anything else in it | the row does not open any more. The service never reads this table | `aivk migrate --leaked`, which stops and names the row |
| remove a row of `grant_history`, or put it there twice | the history says less or the same again | nobody |
| change or remove a row of `activations` | the history of [the forms](access-and-roles.md#since-when-somebody-could-read-a-field) lacks what it said | `aivk grants --history`, which names the row, also one that is gone. A row that does not open stops `aivk migrate --leaked` too |
| put back older tables together with their `keys` | the service does not start with a key that you have made since. With the key of that day it goes on from that day, after a leak with the leaked keys. So if it asks for a key, never give one from before your last change | the service at its next start, if your key is another one by now. Otherwise nobody |
| put back an older row of `kinds` | nothing in a running service, which never takes a value from it. The next `aivk grants` compares the forms with the older type | nobody |

The audit does not read `grant_history` or `activations`, because its login cannot. What else it does not notice, it cannot: every seal fits, and nothing says that a newer row was there. Give the deployment login to few people, and keep a copy of the database where they cannot write.

## A table that others can read

Sometimes another program needs some fields in ordinary columns. For that, a project can describe tables in `infra/entities.aivl`. Each field says how much of it the database may see:

```forms
aivk form modules/main exports=main imports=aiv/console grants=Print
```

```aiv main
main!Print = print("Ready")
```

```text shop/infra/entities.aivl
entity User
  id Id(UUID)

entity Document
  id Id
  owner UserId
  title String(160) Exp
  status Draft | Published Exp
  editor_note String
  contact_email String PII

storage
  index owner
```

```run
aivk generate shop > report.json
cat shop/build/aiv_infra/schema.sql
```

```output
CREATE TABLE "user" (
    "id" UUID DEFAULT pg_catalog.uuidv4() PRIMARY KEY CHECK (pg_catalog.uuid_extract_version(id) IS NOT DISTINCT FROM 4)
);
REVOKE ALL ON TABLE "user" FROM PUBLIC;
CREATE TABLE "document" (
    "id" UUID DEFAULT pg_catalog.uuidv7() PRIMARY KEY CHECK (pg_catalog.uuid_extract_version(id) IS NOT DISTINCT FROM 7),
    "owner" UUID NOT NULL,
    "title" TEXT CHECK (pg_catalog.char_length("title") <= 160) NOT NULL,
    "status" TEXT COLLATE "C" CHECK ("status" IN ('Draft', 'Published')) NOT NULL
);
REVOKE ALL ON TABLE "document" FROM PUBLIC;
CREATE INDEX ON "document" ("owner");
ALTER TABLE "document" ADD FOREIGN KEY ("owner") REFERENCES "user" ("id");
```

Only the fields with `Exp` become columns, besides the identities and the references. `editor_note` has no mark, so it stays out. `contact_email` is marked as personal data with `PII`. It stays out too, and Aiv refuses to give it both marks or to index it.

Forgetting a mark leaves a field out of the database. That mistake is easy to notice, and the opposite one would not be.

This part is young. The Kit generates the tables, and does not yet have a command that installs them or moves data into them.

## Showing an email address to its owner

There is a small kind of program for one purpose: a person asks for the email address that the service keeps about them. The rule can refuse, and it can never show the address to anybody else. The module [aiv/privacy](aiv-privacy.md) describes it.

@checks just test, tools/cli/tests/entity_contract.rs, tools/cli/tests/seal_lookup.rs, tools/cli/tests/storage_policy.rs, tools/cli/tests/privacy.rs, tools/cli/tests/people_postgres.rs, tools/cli/tests/native_host.rs, tools/cli/tests/shards.rs
