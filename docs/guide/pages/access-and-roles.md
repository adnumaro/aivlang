# Access and roles

In this guide we decide who can read, write and find each record. The rules are in [forms](contracts.md), so a person can approve them without reading the program. Who has which role is in [a file of its own or in the database](#where-people-come-from).

A contract about [a service outside](contracts.md) needs a signature. These rules describe our own service. A person confirms them when they [activate the roles](#where-people-come-from), and an operator can also [ask for a signature](#signing-the-rules).

## Three roles

A person has a role for each record, and not one for the whole service:

- The **owner** reads everything and writes the record.
- An **editor** reads the fields that are for editors and members, and writes the record if its form says `write.by=editor`.
- A **member** reads the fields that are for members.

We keep pages. Each one has a title, a draft and some notes:

```toml
[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_SHOP_KEY"

[postgres]
role = "aiv_shop"
```

```forms
aivk form modules/page exports=main,length imports=aiv/tx,domain
aivk form modules/domain exports=none
```

```aiv domain
Page(title String, draft String, notes String)
Ask(limit Int)
Length(fits Bool)
```

```aiv page
main next Page = next.title != ""
length page Heading ask Ask = Length(page.title != "" && ask.limit > 0)
```

The form `access/page` has the name of the record. It lists every field of it, and the owner is the only reader of a field until somebody says otherwise:

```run
cd shop
aivk form access/page
```

```output
publish.field=none
publish.minimum=none
sql.plaintext=none
share.by=none
within.field=none
name.field=none
write.by=owner
public.when=none
title=owner
draft=owner
notes=owner
Give each field of the record its lowest reader, as aivk form access/page title=member. It takes owner | editor | member | public. The owner reads everything.
```

We give the title to members and the draft to editors:

```run
cd shop
aivk form access/page title=member draft=editor
```

```output
access/page · 11 of 11 filled.
Only the owner reads notes.
```

If you add a field to the record and forget to say who can read it, nobody else sees it.

The form says who gets a field from the service. The program can still copy it into a field that others read, or decide by it. [`aivk walk`](walking-through-a-site.md#who-learns-a-field-that-they-may-not-read) names everybody who learns something so.

A field can also have the reader `public`. Then [the pages of the service](pages-of-a-service.md#what-everybody-may-read) show it to somebody who has not signed in. The address of the record in JSON gives them the same fields.

## What a function can read

A service has a form for its address and one for each question that it answers. Here `length` gets one field, the title:

```run
cd shop
aivk form web/pages list=false
aivk form queries/length operation=page.length reads=title
aivk check
```

```output
web/pages · 6 of 6 filled.
queries/length · 3 of 3 filled.
OK · 2 modules · 2 functions · types, architecture, and effects
```

The Kit creates the type `Heading` with that field and no other. If the function reads something else, it does not compile:

```aiv page
main next Page = next.title != ""
length page Heading ask Ask = Length(page.draft != "" && ask.limit > 0)
```

```run
cd shop
aivk check
```

```output
T001 · Unknown record field
  Did you mean `title`?
...
```

We cannot give the draft to that function either. Every query is open to members, so `aivk check` refuses it:

```run exit=1
aivk form queries/length --project shop reads=draft
aivk check shop
```

```output
queries/length · 3 of 3 filled.
H002 · Route length cannot select draft. Use a field that a member may read, with the same nominal type as the stored record.
```

## Finding records

By default a person has to know the key of a record. With `list=true` they can list the keys of the records that they may read. With `owned` as well, each person creates records of their own. Here everybody can have two:

```run
rm -r shop
aivk new shop --web > new.txt
aivk form web/tasks list=true owned=2 --project shop
```

```output
web/tasks · 6 of 6 filled.
access/task · about.whom=owner, because nobody but the owner reads such a record.
```

The second line is about [whom a record is about](#whom-a-record-is-about), which counts when somebody is erased.

Now the service chooses the keys. With `aivk dev shop`, there are two people, `owner` and `second_owner`:

```live
cd shop
curl -q --config $owner $url --data '{"id": "a", "value": {"title": "First", "status": "Open", "effort": 9, "notes": "Mine"}}'
```

```output
{"commit":true,"id":"a","key":"…","version":1}
```

```live
cd shop
curl -q --config $owner "$url?limit=1"
curl -q --config $second_owner $url
curl -q --config $second_owner $url/KEY
```

```output
{"items":[{"key":"…","version":1}],"next":null}
{"items":[],"next":null}
{"error":"denied"}
```

The second person does not see the record in the list, and cannot read it even with its key. The refusal is the same as for a key that does not exist.

`next` says where the following page starts, or `null` if there is none. Send its value back as `after`, without reading anything into it.

## Sharing a record

In the service of the last section each record has one reader for ever. With `share.by` in the form of access, its owner can let other people in. Now others read it too, so we also say that a task is about its owner:

```run
aivk form access/task share.by=owner about.whom=owner --project shop
```

```output
access/task · 13 of 13 filled.
Only the owner reads notes.
task: goes whole when its owner is erased
```

Now each record has the address `people`. The owner creates a task and gives the second person the role of a member. Here the names of the two people are `owner` and `second_owner`:

```live
cd shop
curl -q --config $owner $url --data '{"id": "a", "value": {"title": "First", "status": "Open", "effort": 9, "notes": "Mine"}}'
```

```output
{"commit":true,"id":"a","key":"…","version":1}
```

```live
cd shop
curl -q --config $owner $url/KEY/people --data '{"person": "second_owner", "role": "member"}'
curl -q --config $second_owner $url/KEY
curl -q --config $second_owner $url/KEY/people
```

```output
{"key":"…","person":"second_owner","role":"member"}
{"key":"…","value":{"effort":9,"status":"Open","title":"First"},"version":1}
{"error":"denied"}
```

The member reads the fields that are for members, so the notes are missing. They cannot see who else has the record. The owner can, and takes the role back with `none`:

```live
cd shop
curl -q --config $owner $url/KEY/people --data '{"person": "second_owner", "role": "none"}'
curl -q --config $owner $url/KEY/people
curl -q --config $second_owner $url/KEY
```

```output
{"key":"…","person":"second_owner","role":"none"}
{"items":[{"person":"owner","role":"owner"}],"next":null}
{"error":"denied"}
```

An owner gives the roles `editor` and `member`. With `share.by=editor`, editors can share too, but they give only the role `member`, and they change only members. Nobody can give themselves another role, and the owner of a record never changes. Everybody but the owner can leave a record: they send their own name with the role `none`, whatever `share.by` says. Only the owner writes a record. With `write.by=editor` in the same form, editors write it too, and only the fields that they read: an editor sends the others neither in JSON nor through a page.

The answer is the same for a name that the service does not know. So an owner cannot find out who uses the service, and also does not notice a wrong name. A role can come first: the person has it as soon as somebody adds them.

Sharing has no limit of its own. Whoever may share can add any number of names. Each change adds a row to the history in the database, and each name that nobody had adds a person, who stays on the list of the operator.

A change of a role counts from the next request.

A role can also come from [the record around](several-kinds.md#a-role-counts-for-everything-inside), as the one of the staff of a shop on its products.

## The number of a version

Whoever reads a record gets a number with it, such as `"version":1`, and sends that number with a change. It counts what this person could see. Here the owner of a task changes the notes, which nobody else reads, and then the title:

| What happens | The number of the owner | The number of a member |
|---|---|---|
| the task is new | 1 | 1 |
| it gets other notes | 2 | 1 |
| it gets another title | 3 | 2 |
| somebody stores the same task again | 3 | 2 |

So nobody learns from a number that something hidden has changed, or how often. A hidden change is no reason to refuse another one either. If the owner has changed the notes meanwhile, the service stores what an editor sends and leaves the notes as they are now.

An operator can give a record that they started to another owner. If `write.by=editor`, the owner and the editor get separate ranges of numbers. The first version is 1 for the owner and 500,000,001 for the editor. An owner who becomes an editor must read the record again before changing it. The service refuses the old number even when the editor has seen just as many changes. Send the number as it came, including when you repeat a request.

The service counts for everybody without a role, for members, for editors and for the owner. Where editors [approve a publication](#approving-a-publication), they have the number of the owner, because an approval is for one version and no other. So every change counts for them, also one of a field that they do not read. A draft that everybody can see from now on is version 1 for them, however often it changed before, and so is a comment that lies below it. How many versions there really are stands in the database, and no answer says it.

If another form opens or closes a field, or a record around this one is published or hidden, somebody gets something else and keeps their number until the next change that they see. A program that keeps copies has to read them again after that. For instance, a comment can have another text at the same public number when its parent becomes public again. The same holds after somebody is [erased](erasing-a-person.md).

With people in the database, a version fits in a JavaScript safe integer. While somebody is [closed](erasing-a-person.md#the-days-to-think-again), the number is larger by a multiple of 1,000,000,000 for whoever would read a field about them. When a counter reaches the end of its range, it skips the numbers for closed people. The service refuses a version above 9,007,199,254,740,991. With somebody closed, that can first happen after 500,000,000 visible versions of one record for roles with separate ranges, or 1,000,000,000 otherwise.

The OpenAPI document from `aivk inspect --web` gives the range. On a record that an operator starts, even a service with operations accepts the first value by `PUT` at version 0. After that, use the operations. A change that leaves the value as it was can return version 1 again.

Where a record has [lists that several people change](lists-and-documents.md), the number counts every version and is the same for everybody.

## Where people come from

`aivk dev` invents its people. In a real service there are two places for them, a file or the database. The forms decide which one it is, and a service never uses both.

### People in a file

An operator keeps a private file, the *directory*. It links the fingerprint of each token to a person, and each person to their roles.

The database holds the fingerprint of that file. If the file and the database do not agree, every request is refused. So a change of roles takes two steps: the operator puts the new file in place, and activates it with `aivk grants`. The same command can switch off all access at once. `aivk teach --grants` explains the steps.

Here a person is their name, and nothing else stands for them. So never give a used name to somebody else: the service would take them for the author of what the first person wrote.

### People in the database

As soon as people create records of their own or share them, a file would change all the time. So the people of a service are in PostgreSQL if one of its forms has `owned`, `share.by`, `write.by=editor`, `public.when` or an [operation](several-kinds.md#an-operation-reads-other-records), and in every service with [several kinds of record](several-kinds.md). Each person can own up to 1,000,000 records of a kind.

An existing namespace, the part of the database that belongs to a service, cannot change the place. If the forms do, `aivk deploy` asks for a new namespace.

The operator deploys such a service like any other one:

```sh
aivk deploy shop --postgres shop
aivk grants shop --postgres shop --expect 0
```

`aivk grants` reads no file here. It activates the forms of the project, so a person still confirms each change of who can see what. With `--disable` it closes the service.

A person has a name and one or more tokens. The operator adds a token with its SHA-256, which the command reads from its input:

```sh
printf %s "$TOKEN" | shasum -a 256 | aivk people add bob shop --postgres shop
printf %s "$TOKEN" | shasum -a 256 | aivk people remove bob shop --postgres shop --one-token
aivk people remove bob shop --postgres shop
aivk people list shop --postgres shop
```

To change a token, add the new one and then remove the old one. The last command removes every token of the person. If there was nothing to remove, for example after a wrong name, `aivk people remove` fails. `aivk people list` prints a line for each person, with the number of tokens and of records. A token is 64 hexadecimal digits, and the service stops accepting it as soon as the command ends.

The records and the roles of a person stay when their tokens go, and so does their name. To give it to somebody else, first give the person another one:

```sh
aivk people rename bob bob.gil shop --postgres shop
```

Only the name changes. The records, the roles and the tokens stay theirs, they are still the author of what they wrote, and a request that they repeat is still the same request. If the new name is taken, the command says so and changes nothing. Whoever is added as `bob` after that is somebody else and has nothing of the first one.

`aivk people add` with a name that is there gives that person one token more. It also says how many records, roles and tokens they have already, so you notice if you mean somebody else.

Nothing of a person goes with their tokens. [Erasing a person](erasing-a-person.md) takes what is about them.

The database learns more here: which rows belong to the same person, with which role, and when a role changed. It also sees how many kinds of record there are, which records are of one kind or lie in the same one, and which of them everybody may see. The names of people, kinds and records are encrypted, and the name of a person stands in one row alone. Each row that gives a right also has a seal, made with the key of the service. The service ignores a row whose seal does not fit, for example one that somebody copied to another record. `aivk audit --deep` finds such a row.

A token or a role with a seal that does not fit gives no right, so removing its row takes nothing from anybody. `aivk audit --deep` and `aivk migrate --leaked` name each such row, up to a hundred at a time, as the condition that finds it, such as `tokens WHERE token='\x3f…'`. To remove one in the namespace `shop`, put `DELETE FROM aiv_tx_shop.` before that line and run the statement with the deployment login. The audit runs with the service login, which cannot read the history of the roles, so only `aivk migrate --leaked` names rows of `grant_history`. A line that starts with `ledger` is different: it is a version of a record. If it was a real one, removing it loses that version, so look for it in a backup first.

A seal does not say when it was made. Somebody who can change the tables and has an old copy of a row can put it back: a token that the operator removed, or a role that the owner took away. The seal fits, so the revocation is undone, and `aivk audit --deep` still passes. They can also set back the count of the records that a person owns, and the person can then create more. They cannot change `share.by`, `write.by` or `owned` that way. The service compares them with its own forms at each write and refuses it if they differ, and `aivk audit` reports it. The page about storage lists [what else they can do](storage-keys-and-audit.md#somebody-who-writes-the-tables) and who notices it.

[New keys after a leak](storage-keys-and-audit.md#after-a-leak-of-the-key) end that for the copies made before them: the service no longer accepts them. A row that somebody put back before the change is sealed again like every other one. Whoever has the old key can still read what was copied before the change.

Two more things are the operator's to protect:

- **The key.** Whoever has it and can change the tables can make rows with a seal that fits. [After a leak](#after-a-leak) says what to do.
- **The log of PostgreSQL.** The service never sends a token, but it sends a value made from it. Somebody who reads that value in a log with the parameters of the statements, and also has the password of the service login, can repeat what the person sent. Keep the logging of parameters off.

PostgreSQL ends each statement of a request after 1.5 seconds, and the service sends one only while at least 2.5 of the 5 seconds of the request are left. So a change that the service has refused does not happen later. Only if the connection breaks, or PostgreSQL needs more than a second to write or to answer, can the change be there although the answer was a refusal. Then send the same request again. It changes nothing a second time.

#### After a leak

If somebody could have the key and a copy of the tables, or only of the table `keys`:

1. Take a new key and run `aivk migrate` with `--leaked`. Without that option the service keeps [the keys that encrypt the records](storage-keys-and-audit.md#the-key), and the old key opens them with the copy.
2. Read `aivk people list`. Take away the tokens of every name that you do not know, with `aivk people remove`. The name stays on the list, with no token.
3. Replace every token of the people that you know. `aivk people remove` with only a name takes away all tokens of a person, also one that somebody else added. Then add a new one.
4. Only then start the service again with the new key. A token that somebody else added works until step 3 takes it away.

A role that somebody made with the leaked key is still there. No command finds it. The owner of a record sees it in the list of its people and can take it away.

A client that is reading a list in pages has to start again after the change. The service answers with status 400 and `{"error":"position"}` to a `next` from before.

Services with a publication, columns for reports, lists inside a record, a queue, several databases or [records under a project](records.md) read their people from a file. With lists inside a record, each person can still own up to 64 of these records. The Kit refuses a form that needs the other place:

```run
aivk form access/task --project shop sql.plaintext=effort
```

```output
access/task · 13 of 13 filled.
Only the owner reads notes.
Written, and aivk check refuses it:
...
U017 · contracts/access/task.aivf · sql.plaintext · A service whose people are in the database has no columns for reports yet. Write none.
```

The form was saved. Check the project to see the same refusal.

```run
aivk check shop
```

```output
U017 · contracts/access/task.aivf · sql.plaintext · A service whose people are in the database has no columns for reports yet. Write none.
```

```run
aivk form access/task --project shop sql.plaintext=none share.by=none
```

```output
access/task · 13 of 13 filled.
Only the owner reads notes.
```

### Since when somebody could read a field

Each `aivk grants` leaves a row in the database. With `--history` the command prints them, the oldest first, and changes nothing:

```sh
aivk grants shop --postgres shop --history
```

For each activation it says the number, the time in UTC, whose [approvals of the forms](#signing-the-rules) counted, and the lines that changed, in the words of that review. So the number with the line `+ access/task notes=member` says since when members could read the notes. A line of `learns/` says since when [the program tells them a field](walking-through-a-site.md#it-stands-in-the-contracts) all the same. The history does not say whether anybody did, because Aiv keeps no log of what people read.

Without `--expect` and without `--history`, `aivk grants` prints the lines that the next activation would change. So whoever activates the forms can read them before anybody gets a field. If the people are in the database, it also says [what everybody would see](several-kinds.md#when-the-forms-change).

Closing the service with `--disable` has a number too. So has another file of the people: the history has the SHA-256 of the file and no name that stands in it.

The row is written in the same step that activates the forms, and its time is the one of PostgreSQL right before that step. It is encrypted with the key of the service, and it opens only under its own number and time. The service has no access to the table, and no command deletes a row. If somebody has changed or removed one, the history says which.

A line about who reads or changes a record holds from its number on, because the service refuses every request until its forms are active. A form that needs no activation, such as the one of a page, can have changed earlier, when the new program started.

### Whom a record is about

When somebody is erased, what is about them has to go, and the rest has to stay. A shop keeps the orders of a customer who leaves, and the address in them goes. No type says which is which, so the form of each kind of record says it in `about.whom`:

| Answer | Whom the record is about |
|---|---|
| `owner` | who owns it |
| `above` | who owns the record around it, such as in what others write about somebody |
| `itself` | a person without an account, for whom the record stands, such as a client or a patient |
| a field, such as `client` | the person for whom the record stands whose key is in that field |
| `nobody` | nobody, so the record stays |

With every answer but `nobody` the record goes whole when that person is erased. The Kit lists the answers that a kind can have:

```run
aivk form access/task share.by=owner about.whom=none --project shop
```

```output
access/task · 12 of 13 filled · left: about.whom
about.whom=? owner | nobody | itself | above | field
Only the owner reads notes.
Whom is a record of the kind task about? It has title, status, effort, notes. When somebody is erased:
  about.whom=owner · The record goes whole when its owner is erased, and nothing stays.
  about.whom=nobody · Nothing goes, and every field stays.
  about.whom=itself · The record goes whole when the person for whom it stands is erased, and nothing stays.
  about.whom=nobody FIELD.about=ANSWER · That field goes, and the others stay. Its type is Result(T, Nil), which no field has here.
```

Where nobody but the owner reads a record, the Kit writes `about.whom=owner` by itself. For every other kind it asks, and `aivk check` refuses the project until somebody has answered. No answer is right for every kind, and a wrong `nobody` would never show.

A field can differ from its record. We keep the tasks and let the notes go with their owner:

```run
aivk form access/task about.whom=nobody notes.about=owner --project shop
```

```output
access/task · 14 of 14 filled.
Only the owner reads notes.
task.effort: stays, whoever is erased
task.notes: goes when its owner is erased
task.status: stays, whoever is erased
task.title: stays, whoever is erased
Written, and aivk check refuses it:
U045 · contracts/access/task.aivf · notes.about · notes can go while the record stays, and its type has no room for that. In src/domain.aivl write notes Result(String, Nil), with Ok(..) around each value.
```

The notes can be gone while the task is still there, and every program that reads them has to have an answer for that. In a record that goes whole no field needs it.

```run
sed -i.bak 's/notes String/notes Result(String, Nil)/' shop/src/domain.aivl && rm shop/src/domain.aivl.bak
aivk check shop
aivk contract seal shop | grep erased
```

```output
OK · 2 modules · 2 functions · types, architecture, and effects
  + task.effort: stays, whoever is erased
  + task.notes: goes when its owner is erased
  + task.status: stays, whoever is erased
  + task.title: stays, whoever is erased
```

Whoever [signs the forms](#signing-the-rules) reads these lines, with every field that stays. So a new field in the type of a record needs their approval too, although no form has changed.

An answer has to lead to somebody. Nobody owns a record that the staff creates in another one, so `owner` is refused there with `U046`. `above` skips a record around it that nobody owns, and takes the next one. The Kit guesses nothing from the name of a field, such as `email`.

What is about somebody lies under [a key of their own](storage-keys-and-audit.md#the-key), in every version of a record. The guide on [erasing a person](erasing-a-person.md) shows what happens when that key goes. A service whose people stand in a file has no such line in its forms, and no way to erase anybody.

If a field such as `client` names somebody else from now on, what was about the former client does not stay with the new one. It is `Error(Nil)`, unless the request gives another value. A record that is about a client as a whole never gets another client.

#### Another answer

An answer can be wrong, and nobody notices before there are records. If the forms give another one than the active ones, `aivk grants` activates nothing, also before the first record. It says how many versions lie under the former answer. Make a backup and run two commands:

```sh
aivk migrate shop --postgres shop --about
aivk grants shop --postgres shop --expect 2
```

The first one encrypts these versions again for the people whom the forms name now, in one step, and closes the service. It prints the number for `--expect`. After the second one start the service again with the program of these forms.

A field whose answer is the same stays with the person whom it was about in each version. The others go to whoever has the new answer in that version, or else to whoever has it now. Somebody who sends again a request from before the change is refused, and nothing happens twice.

That can be somebody who is [closed or erased](erasing-a-person.md). Then nobody would get these values any more, although they were never about that person. So the first command changes nothing and says how many values of which fields it would take. `aivk grants` says the same. If an operator can give the record another owner, the message has that command, and the values are about the new owner afterwards. If the values may go, run the command again with their number, as `--about --expect 3`.

### Who a person is

Aiv does not check passwords, and it does not offer a page to sign up. Who a person is, and how they get their token, is up to you.

## Approving a publication

The form of access can also ask for reviews before something is published. `publish.field` names the field with the state, and `publish.minimum` how many people have to agree:

```toml
[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_SHOP_KEY"

[postgres]
role = "aiv_shop"
```

```forms
aivk form modules/chapter exports=main imports=aiv/tx,domain
aivk form modules/domain exports=none
```

```aiv domain
Status = Draft | Published
Chapter(status Status, title String, content String)
```

```aiv chapter
main next Chapter = next.title != "" && next.content != ""
```

```run
aivk form access/chapter publish.field=status publish.minimum=2 status=member title=member content=editor --project shop
aivk form web/chapters list=false --project shop
aivk check shop
aivk inspect shop --web | jq -c '.paths | keys'
```

```output
access/chapter · 11 of 11 filled.
web/chapters · 6 of 6 filled.
OK · 2 modules · 1 function · types, architecture, and effects
["/chapters/{key}","/chapters/{key}/publish"]
```

The service adds the address `publish`. An editor can use it when two editors have approved exactly the current version. The author of that version and the owner do not count, and neither of them can publish it.

`revision` below is [the number that editors get](#the-number-of-a-version) with the text. Every change ends the approvals, also one of a field that editors do not read.

The service has no address for approving. The operator collects the approvals and writes them in the directory, next to the roles for that record. This is the part for one chapter, whose key is `intro`:

```json identity.json
{"records": {"intro": {
  "owner": "alice", "members": ["eva"], "editors": ["bob", "cam", "dan"],
  "revision": 1, "approvals": ["bob", "cam"]
}}}
```

Then they activate the directory with `aivk grants`, as after any change of roles. If the text changes, there is a new version, and the approvals of the old one do not count.

The repository also has an optional program, the *issuer*, with which a second person issues the directory. The service then answers only while the operator, who activates the directory, and that second person, who issues it, agree on the same one.

## Signing the rules

A form is not a text file, so a pull request does not show by itself that a field went from the owner to every member. If an operator names the keys that count, as for [an outside service](contracts.md#signing), the Kit asks for a signature under these forms too. It is one signature for the whole project. Alice is the approver: she creates her keys, and the operator writes the public one down. One person can be both. `PUBLIC` stands for the key that the first command prints:

```run
aivk contract key alice --key alice.key
```

```output
Created alice.key · Only its holder may read it.
Public half, for the trust file of an operator: alice …
```

```text trust.txt
project shop
approver alice PUBLIC
```

`aivk contract seal` without the name of a service shows each form, and under it what it grants, a line for each value. A field that belongs to the owner alone grants nothing, so it has no line. A form whose values are all the ones it starts with has only its own line. How long a browser [stays signed in](pages-of-a-service.md#signing-in-with-a-browser) to a service has a line from the start, with its meaning in words, because the first value grants something too. The [types beside a form](aiv-toml.md#parameters) are in the review too, each on one line with its fields in their order. The line of `modules/chapter` says which modules the rule may use:

```run
AIV_TRUST_FILE=$PWD/trust.txt aivk contract seal shop --key alice.key
```

```output
Review · every form but those of outside services · your first approval, so all of it
  + access/chapter
  + access/chapter content=editor
  + access/chapter publish.field=status
  + access/chapter publish.minimum=2
  + access/chapter status=member
  + access/chapter title=member
  + modules/chapter
  + modules/chapter imports=aiv/tx, domain
  + modules/domain
  + web/chapters
The review has 11 lines above this one. If you see fewer, your view is cut: write it to a file and read all of it.
...
Nothing is signed. To approve exactly this, add --expect …
```

Before the review, the Kit looks at [who learns a field](walking-through-a-site.md#it-stands-in-the-contracts) that these forms keep from them. If the program hands one on, a line of `learns/` stands among the others. It says who learns it and by what, and Alice signs it with the rest. This program has no such line, and the last lines of the review say that this proves nothing. If the program does not pass `aivk check`, or needs more than a minute for this, the review says that nobody has looked at all of it. The lines of `learns/` then stay as they were.

Alice repeats the command with the option from the last line. `DIGEST` stands for its value. The lines go into `contracts/project.seal`, which is text, and [her signature](contracts.md#signing) into `contracts/project.alice.sig`. Both files belong in the repository:

```run exit=1
AIV_TRUST_FILE=$PWD/trust.txt aivk contract seal shop --key alice.key --expect DIGEST
aivk form access/chapter content=member --project shop
AIV_TRUST_FILE=$PWD/trust.txt aivk build shop
```

```output
Signed contracts/project.seal · alice …
access/chapter · 11 of 11 filled.
U006 · contracts/project.seal · The forms are not as they were approved:
  - access/chapter content=editor
  + access/chapter content=member
  Undo what you did not mean. An operator reviews the forms with aivk contract seal --key FILE.
```

The signature is about the forms and not about the program, so most changes of the source need no new one. A change that tells somebody a field changes a line of `learns/`, and that needs one. Every other change of a form needs one too, also a change that takes a right away, and so does a form that somebody adds or removes. The approval also has no end: an older one stays valid. If an author puts back old forms with the seal that was signed for them, the Kit accepts both. Whoever takes a permission away has to look at the forms that are deployed. Without `AIV_TRUST_FILE` the Kit asks for no signature here. An operator sets that variable where the program is built, deployed and started. Then `aivk build`, `bundle`, `run`, `serve`, `generate`, `deploy`, `migrate`, `grants`, `rebalance`, `repartition`, `provision` and `dispatch` refuse to go on if the approval is missing or does not fit the forms. `aivk audit` and `aivk grants --disable` never ask for one, so an operator can always look and stop the service. The seal also helps if an editor has damaged a form: the message then has the command that fills it again with the values of the seal. The next build compares them with the signature.

@checks tools/cli/tests/access_offline.rs, tools/cli/tests/access_roles.rs, tools/cli/tests/project_seal.rs, tools/cli/tests/people_postgres.rs, just publication-check
