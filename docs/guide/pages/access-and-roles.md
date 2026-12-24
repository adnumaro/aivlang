# Access and roles

In this guide we decide who can read, write and find each record. The rules are in `aiv.toml`, so a person can approve them without reading the program. Who has which role is in [a file of its own](#where-people-come-from).

This is not the job of a [contract](contracts.md). A contract describes a service outside our program. The table `access` describes our own, and a person confirms it when they [activate the roles](#where-people-come-from).

## Three roles

A person has a role for each record, and not one for the whole service:

- The **owner** reads everything and writes the record.
- An **editor** reads the fields listed for editors and members, and writes where `aiv.toml` says so.
- A **member** reads the fields listed for members.

The table `access` puts each field under the lowest role that may read it:

```toml
[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_SHOP_KEY"

[postgres]
role = "aiv_shop"

[access]
member = ["title"]
editor = ["draft"]
owner = ["notes"]

[web]
service = "page"
base = "/pages"
queries.length = ["title"]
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

```run
aivk check shop
```

```output
OK · 2 modules · 2 functions · types, architecture, and effects
```

A field that no list mentions is for the owner alone. If you add a field and forget to say who can read it, nobody else sees it.

## What a function can read

`queries.length = ["title"]` gives the function `length` one field. The Kit creates the type `Heading` with that field and no other. If the function reads something else, it does not compile:

```aiv page
main next Page = next.title != ""
length page Heading ask Ask = Length(page.draft != "" && ask.limit > 0)
```

```run
aivk check shop
```

```output
T001 · Unknown record field
  Did you mean `title`?
...
```

`aiv.toml` does not let us give the draft to that function either, because every query is open to members:

```toml
[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_SHOP_KEY"

[postgres]
role = "aiv_shop"

[access]
member = ["title"]
editor = ["draft"]
owner = ["notes"]

[web]
service = "page"
base = "/pages"
queries.length = ["draft"]
```

```aiv domain
Page(title String, draft String, notes String)
Ask(limit Int)
Length(fits Bool)
```

```aiv page
main next Page = next.title != ""
length page Heading ask Ask = Length(page.draft != "" && ask.limit > 0)
```

```run
aivk check shop
```

```output
H002 · Route length cannot select draft. Use a member field with the same nominal type as the stored record.
```

## Finding records

By default a person has to know the key of a record. With `collection = true` they can list the keys of the records that they may read. With `owned` as well, each person creates records of their own. Here everybody can have two:

```run
rm -r shop
aivk new shop --web > new.txt
sed -i.old 's/^service = "task"/service = "task"\ncollection = true\nowned = 2/' shop/aiv.toml
sed -n '/^\[web\]/,$p' shop/aiv.toml
```

```output
[web]
base = "/tasks"
service = "task"
collection = true
owned = 2
queries.estimate = ["effort", "status"]
```

Now the service chooses the keys. With `aivk dev shop`, there are two people, `owner` and `second_owner`:

```live
curl -q --config $owner $url --data '{"id": "a", "value": {"title": "First", "status": "Open", "effort": 9, "notes": "Mine"}}'
```

```output
{"commit":true,"id":"a","key":"….01","version":1}
```

```live
curl -q --config $owner "$url?limit=1"
curl -q --config $second_owner $url
curl -q --config $second_owner $url/KEY
```

```output
{"items":[{"key":"….01","version":1}],"next":null}
{"items":[],"next":null}
{"error":"denied"}
```

The second person does not see the record in the list, and cannot read it even with its key. The refusal is the same as for a key that does not exist.

## Where people come from

`aivk dev` invents its people. In a real service, an operator keeps a private file, the *directory*. It links the fingerprint of each token to a person, and each person to their roles.

The database holds the fingerprint of that file. If the file and the database do not agree, every request is refused. So a change of roles takes two steps: the operator puts the new file in place, and activates it with `aivk grants`. The same command can switch off all access at once. `aivk teach --grants` explains the steps.

Aiv does not check passwords, and it does not offer a page to sign up. Who a person is, and how they get their token, is up to you.

## Approving a publication

`access` can also ask for reviews before something is published. `publish` names the field with the state, and `minimum` how many people have to agree:

```toml
[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_SHOP_KEY"

[postgres]
role = "aiv_shop"

[access]
publish = "status"
minimum = 2
member = ["status", "title"]
editor = ["content"]

[web]
service = "chapter"
base = "/chapters"
```

```aiv domain
Status = Draft | Published
Chapter(status Status, title String, content String)
```

```aiv chapter
main next Chapter = next.title != "" && next.content != ""
```

```run
aivk check shop
aivk inspect shop --web | jq -c '.paths | keys'
```

```output
OK · 2 modules · 1 function · types, architecture, and effects
["/chapters/{key}","/chapters/{key}/publish"]
```

The service adds the address `publish`. An editor can use it when two editors have approved exactly the current version. The author of that version and the owner do not count, and neither of them can publish it.

The service has no address for approving. The operator collects the approvals and writes them in the directory, next to the roles for that record. This is the part for one chapter, whose key is `intro`:

```json identity.json
{"records": {"intro": {
  "owner": "alice", "members": ["eva"], "editors": ["bob", "cam", "dan"],
  "revision": 1, "approvals": ["bob", "cam"]
}}}
```

Then they activate the directory with `aivk grants`, as after any change of roles. If the text changes, there is a new version, and the approvals of the old one do not count.

The repository also has an optional program, the *issuer*, with which a second person issues the directory. The service then answers only while the operator, who activates the directory, and that second person, who issues it, agree on the same one. A [chapter of the product book](https://github.com/adnumaro/aivlang/blob/v{{version}}/docs/research/issuer.md) describes it.

@checks tools/cli/tests/access_offline.rs, tools/cli/tests/access_roles.rs, just publication-check
