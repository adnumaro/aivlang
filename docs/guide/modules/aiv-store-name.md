# aiv/store/NAME

A store in memory for one kind of data, with its own keys and its own permissions.

Choose the name in the import. `aiv/store/pages` creates the store `pages`, and the module that uses it needs the grants `Read<pages>` and `Write<pages>`:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/store/pages 'grants=Print,Read<pages>,Write<pages>'
```

```aiv
main!Print,Read<pages>,Write<pages> =
  key = pages.key("7")
  receipt = pages.put(key, "Map")
  print(pages.value(receipt) <> " / " <> show(pages.get(key)))
show found = case found
  Ok(text) -> text
  Error(Nil) -> "nothing"
```

```output
Map / Map
```

Each store has its own type of key and of receipt. A key of another store does not work here, as [Effects](effects.md#one-store-for-each-kind-of-data) shows.

Like [aiv/store](aiv-store.md), it is empty again the next time the program runs. In a service the store with the name of a kind of record is another one: it holds those records, and [the views of the pages](pages-of-a-service.md) read them. [Several kinds of record](several-kinds.md#what-a-view-reads) has all its functions.

## Types

### Key

A key of this store. Build one with `key`.

### Receipt

Proof that a string was stored. Only `put` returns one.

## Functions

### get

Looks for the string stored under a key.

The result is `Ok` with the string, or `Error(Nil)` if there is none.

### key

Turns a string into a key of this store.

### key_of

Returns the key of a receipt.

### put

Stores a string under a key and returns a receipt.

A second string under the same key takes the place of the first one.

### value

Returns the string that a receipt stands for.

It is the string that was stored at that moment. If somebody has stored another one since then, the receipt does not change.
