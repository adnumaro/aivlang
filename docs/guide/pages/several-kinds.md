# Several kinds of record

In this guide one [service](first-web-service.md) keeps a shop with its products, the carts of its customers and their orders. We see how one record names another one, who may do what with each kind, and how an order takes the prices from the products itself.

The repository has this shop with all its pages, so we take a copy:

```run
cp -R "$AIV/examples/shop" shop
cat shop/src/domain.aivl
```

```output
Role = Owner | Editor | Member
Shop(name String, open Bool)
Sale = Selling | SoldOut
Product(shop shop.Key, name String, price Int, cost Int, sale Sale)
Line(product product.Key, count Int)
Cart(shop shop.Key, lines List(Line))
Bought(product product.Key, name String, count Int, price Int)
Stage = Placed | Sent | Cancelled
Order(shop shop.Key, lines List(Bought), total Int, stage Stage)
Place(cart cart.Key)
Open(shop shop.Key)
Put(product product.Key, count Int)
Taken(product product.Key)
Acting(role Role)
```

A record names another one by its key. `product.Key` is the type of the key of a product, and it comes with the store of that kind, as in [the pages of a service](pages-of-a-service.md#a-view-reads-a-record). A line of a cart with the key of a cart in the place of the product does not compile.

## A kind has a rule and a form

Every kind has a form in `contracts/access/`, and its rule is `main` in the module with its name:

```run
cat shop/src/product.aivl
aivk form access/product --project shop
```

```output
main next Product = next.name != "" && next.price > 0 && next.cost >= 0
publish.field=none
publish.minimum=none
sql.plaintext=none
share.by=none
within.field=shop
name.field=none
write.by=editor
public.when=none
about.whom=nobody
cost=editor
name=public
price=public
sale=public
shop=public
Give each field of the record its lowest reader, as aivk form access/product shop=member. It takes owner | editor | member | public. The owner reads everything.
product.cost: stays, whoever is erased
product.name: stays, whoever is erased
product.price: stays, whoever is erased
product.sale: stays, whoever is erased
product.shop: stays, whoever is erased
```

`aiv.toml` names no `entry` in a service with such forms, because the name of the form already says where the rule is.

Three lines are new here. `within.field=shop` says that a product lies in the record whose key is in its field `shop`. `write.by=editor` says that an editor may change it, and not its owner alone. `about.whom=nobody` says that a product is about no person, so it stays when somebody is erased. A cart goes with its customer. [Every kind has such a line](access-and-roles.md#whom-a-record-is-about).

## A role counts for everything inside

A person has a role on a record, and it counts for all that lies in that record too. Somebody with several of them has the highest one. An owner of the shop counts as an editor of what lies in it. So in this shop:

| Person | Role | What they do |
|---|---|---|
| Visitor | none | reads what is `public`, on the pages |
| Customer | owner of a cart and of orders | reads and changes their own |
| Staff | editor of the shop | changes products, reads and sends the orders |
| Shopkeeper | owner of the shop | the same, and decides who is staff, by `share.by=owner` of the shop |

The lines of a cart have the reader `owner` in their form. The shopkeeper is an editor of every cart in the shop and not its owner, so a cart stays between the service and its customer. The fields of an order are for editors, so the staff sees them.

## Records that each person creates

Customers create carts and orders. Their forms in `contracts/web/` say how many each person may have:

```run
aivk form web/carts --project shop
aivk form web/orders --project shop
```

```output
record=cart
list=true
first=oldest
owned=1
create=cart.open
update=drop cart.drop, put cart.put
record=order
list=true
first=newest
owned=100000
create=order.place
update=cancel order.cancel, send order.send
```

`record` is the kind, and the form has the name of the address, `/carts`. A form for [a question](first-web-service.md#asking-a-question) names its kind with `record` too. With `owned=1` each person may create one cart and owns it. Without `owned`, whoever writes in the record around creates one. So the staff adds the products.

`create` and `update` name functions of the program. Without them a person sends the whole record, and the rule decides. With them the functions are the only way to create or to change one.

## An operation reads other records

An order must not take a price from the browser. `order.place` gets the cart and the products from the service:

```run
sed -n '/^place/,/^priced/p' shop/src/order.aivl
```

```output
place input Place cart Cart shop Shop products =
  lines = map(cart.lines, bought(products))
  !shop.open -> Error("closed")
  !all(lines, priced) -> Error("sold_out")
  _ -> Ok(Order(shop: cart.shop, lines, total: fold(lines, 0, more), stage: Placed))
bought line Line products = case dict.get(products, line.product)
  Ok(Product(name, price, sale: Selling, ..)) -> Bought(product: line.product, name, count: line.count, price)
  _ -> Bought(product: line.product, name: "", count: line.count, price: 0)
priced line Bought = line.price > 0
```

The service fills each parameter by what it is:

- `input` has what the person sends, here `Place(cart cart.Key)`.
- `cart` is the record whose key stands in the field `cart` of something before it, and `shop` the one that the cart names.
- `products` is a [dictionary](dictionaries.md) with every product whose key stands in something before it.
- `old` in an operation that changes a record is that record.
- A record with some of the fields `role`, `actor`, `author`, `key`, `now` and `created` gets who acts and when. `role` has the type `Role`.

The person has to be able to read each of these records. If one is missing or is not for them, the request is refused, and the answer is the same for both.

`actor` is a reference to whoever acts, and `author` one to whoever created the record. They are no names, and the same person has another one in each record. So `ctx.actor == ctx.author` asks whether they are the same person, and an operation can compare `actor` with a reference that it stored in this record before. One that comes from another record is never equal, and nothing says so. To know who somebody is in the record around this one, ask for `role`, because a role there counts here too. Nobody finds out from a reference whose it is, but it does tell [which changes come from the same person](trust-and-known-limits.md#services).

`now` and `created` are whole seconds since 1 January 1970 at midnight UTC. PostgreSQL gives `now` at the start of the first query that reads the records for an attempt. A retry takes a fresh reading. When an order is placed, `created` equals `now`. When the order changes, `created` keeps the original value.

The service can wait before it stores the order. A check of `now` alone cannot guarantee that the order will be stored before a deadline.

The function gives the new record, or a `Result` with it. The rule of the kind looks at the result as at every other change.

We try it. `aivk dev shop` starts a shop with the key `main` for four people: its owner, an editor, a member, and `second_owner`, who has no role in it. The owner gives the shop its first value, the editor adds a product, and the customer orders two of them:

```live
api=${url%/shops/main}
curl -q --config $owner -X PUT $url --data '{"id": "open", "version": 0, "value": {"name": "Tea", "open": true}}'
curl -q --config $editor $api/products --data '{"id": "a", "value": {"shop": "main", "name": "Green", "price": 5, "cost": 1, "sale": "Selling"}}' | tee green
green=$(sed 's/.*"key":"\([^"]*\).*/\1/' green)
curl -q --config $second_owner $api/carts --data '{"id": "a", "input": {"shop": "main"}}' | tee cart
cart=$(sed 's/.*"key":"\([^"]*\).*/\1/' cart)
curl -q --config $second_owner $api/carts/$cart/put --data '{"id": "b", "version": 1, "input": {"product": "'$green'", "count": 2}}'
curl -q --config $second_owner $api/orders --data '{"id": "c", "input": {"cart": "'$cart'"}}'
```

```output
{"commit":true,"id":"open","key":"main","version":1}
{"commit":true,"id":"a","key":"…","version":1}
{"commit":true,"id":"a","key":"…","version":1}
{"commit":true,"id":"b","key":"…","version":2}
{"commit":true,"id":"c","key":"…","version":1}
```

`KEY` stands for the key of the order. The customer and the staff read it, and the member does not learn that it is there:

```live
api=${url%/shops/main}
curl -q --config $second_owner $api/orders/KEY
curl -q --config $member $api/orders/KEY
curl -q --config $member $api/orders/nothing
curl -q --config $second_owner $api/orders/KEY/send --data '{"id": "d", "version": 1}'
curl -q --config $editor $api/orders/KEY/send --data '{"id": "d", "version": 1}'
```

```output
{"key":"…","value":{"lines":[{"count":2,"name":"Green","price":5,"product":"…"}],"shop":"main","stage":"Placed","total":10},"version":1}
{"error":"denied"}
{"error":"denied"}
{"error":"denied"}
{"commit":true,"id":"d","key":"…","version":2}
```

The customer owns the order and still cannot send it. `order.send` asks for the role `Editor`, and an owner of the shop has that role in an order too.

If something changes between the moment in which the operation reads it and the one in which the service stores the result, the service runs the operation again. So an order never has a price that was not the one of the product when the order was stored. After three times it stops and stores nothing. The person then reads what they read when somebody else has changed the record: it comes as it is now, with their own text still in the form.

`aivk check-rule` [compares such a function with cases](decisions.md) that somebody else has written. A case has each record under the name of its parameter, and the dictionary as an object with the keys.

## When a state ends

A shop can hold a seat until a given second. Suppose `state` has the alternatives `Held`, `Available` and `Confirmed`. Give `ends` the type `Result(Int, Nil)`. An integer is a Unix second in UTC. The other choice, `Error(Nil)` in Aiv and `null` in JSON, leaves the hold open.

```sh
aivk form access/seat deadline.at=state.Held,ends,Available --project shop
```

This example needs a shop with that kind of seat. At the first read at or after `ends`, the host proposes `Available` with `ends` cleared. It runs the kind's rule with the previous and proposed values. An earlier confirmation cancels the end. Storing another future second while the seat stays held replaces it.

Suppose the hold is version 1. The next reader sees the available seat at version 2, even if nobody ran a timer. The list shows the same version. Reading leaves the stored version alone. When somebody books the seat at version 2, one transaction stores the end as version 2 and the new hold as version 3. Each role still counts only changes it can see. The service checks PostgreSQL time again while it holds the locks, before asking for a commit. If a deadline was crossed, it rolls back and tries the decision again. A lost reply can be checked by reading again or repeating the same request with the same id.

The rule can refuse the end or fail to decide, for example if a free seat may have no note and the hold has one. Then the seat is neither held nor free. Whoever reads the state gets no such seat, on a page or in JSON. An operation that asks for it as another record is refused. The other seats stay in the list. The log has a line with `deadline_refused` and the kind. Somebody who may write the seat still finds its key and its stored version in the JSON list. They can end the hold themselves with a value that the rule accepts, such as `Available` without the note. The host gives their operation the stored hold and refuses every result in another state or with a time. So nobody confirms or renews the hold after its end. If the rule is wrong, correct it and activate the forms again.

The end acts under the active form. Review the rule, the operations of the kind and their imports before approving it. Their digest appears in `aivk inspect --json` under `records.deadline_rules_sha256`. Changing those sources needs a new activation. The end has its own author in the history. It needs no token from whoever held the seat.

Use this form only for a record and fields about nobody. Give the state and time the same readers and keep both out of `public.when`. Share the shop around the seat. The seat itself has neither `share.by` nor `owned`. This form has no delivery to an outside service. The second stays inside the sealed value in storage format 1.

An operator can run a pass from a timer with the deployment login and the key of the namespace.

```sh
aivk people expire seat shop --postgres tickets --limit 50
```

`checked` counts the records examined and `expired` the ends stored. If `next` is a number, pass it to the next call with `--after`. Stop at `null`. The limit is 1 through 100 and defaults to 50. It bounds how many records the host opens. PostgreSQL may have to sort more rows to find them.

Each page has its own transaction. After an interruption repeat the page. A stored end will not run twice. Start each new pass at the beginning. A concurrent creation may have committed behind the cursor, and earlier records can have reached their end.

A page with an end that the rule refuses stores nothing. End that hold in the service, or correct the rule, and repeat the page.

Other forms can take the deadline away with `deadline.at=none` or give another one. A seat whose end nobody has stored would then be held again, although people have seen it free. So `aivk grants` counts these records, says how many there are and activates nothing until `aivk people expire` has stored each end with the former forms. It looks again when no request can read any more. If holds end all the time, close the service with `aivk grants --disable` first. `aivk people expire` still works then, with the forms that were active before. Without `--expect` the command also counts the holds that end later. With the new forms they last until somebody changes them.

In a service with a deadline the host refuses a reading from before a previous observation or more than one minute away from its own clock. Look for `database_clock` in the log. Each service process and each operator invocation starts a fresh comparison. A restart loses the earlier reading.

## What a view reads

A view asks for each kind that its form [grants](modules-and-permissions.md), as `Read<product>`. The store of a kind has the functions that its forms allow:

```run
aivk context site shop --types | grep 'store/product\.[a-z]\|store/order\.[a-z]'
```

```output
  aiv/store/order.get  fn(order.Key) -> Result(order.Found, Nil) ! {Read<order>}
  aiv/store/order.key  fn(String) -> order.Key ! {}
  aiv/store/order.list  fn(shop.Key, Result(String, Nil)) -> order.Listed ! {Read<order>}
  aiv/store/order.many  fn(List(order.Key)) -> List(order.Found) ! {Read<order>}
  aiv/store/order.mine  fn(Result(String, Nil)) -> order.Listed ! {Read<order>}
  aiv/store/product.get  fn(product.Key) -> Result(product.Found, Nil) ! {Read<product>}
  aiv/store/product.key  fn(String) -> product.Key ! {}
  aiv/store/product.list  fn(shop.Key, Result(String, Nil)) -> product.Listed ! {Read<product>}
  aiv/store/product.many  fn(List(product.Key)) -> List(product.Found) ! {Read<product>}
  aiv/store/product.public  fn(shop.Key, Result(String, Nil)) -> product.Listed ! {Read<product>}
```

- `list` has the records in this shop on which the person has a role: all orders for the staff, and their own for a customer.
- `mine` has the ones that the person owns, in every shop. It exists for a kind with `owned`.
- `public` has the ones that everybody may see, the same for each person. It exists if a field is `public`.
- `many` takes up to 100 keys and leaves out what is not for this person.

A page of the cart asks `product.get` for each line. That is one question to the database and not one for each line: the service has read the cart, so it knows which products it names, and it fetches all of them with the first one.

On one computer that also had the database, a read of a product took about 2 ms, a change 7 ms, an order with five products 9 to 10 ms and a list of 20 products 4 to 5 ms. A read and a list are one question to the database, a change is two, and the order is three. If a record has something [about somebody else](access-and-roles.md#whom-a-record-is-about) than whoever asks, their keys take one question more. Nobody has measured a large shop or many people at once.

## Acts name their kind

In [the form of the acts](forms-and-acts.md#what-each-act-does) each act says of which kind its operation is, as `Rename.does=shop.change` and `Buy.does=order.create`. An operation of the form in `contracts/web/` has its name there: `Send.does=order.send`. The fields of the act are those of its input. For the record that changes it has `key`.

```run
cat shop/src/asks.aivl
aivk form acts/asks --project shop
```

```output
Act = Start(shop shop.Key) | Pick(key cart.Key, product product.Key, count Int) | Drop(key cart.Key, product product.Key) | Buy(cart cart.Key) | Send(key order.Key) | Cancel(key order.Key) | Stock(shop shop.Key, name String, price Int, cost Int, sale Sale) | Reprice(key product.Key, price Int, sale Sale) | Rename(key shop.Key, name String, open Bool)
...
```

A page shows a form only to somebody whose role allows the act. A button has all its values already, so the service can do more: it runs the operation with them and leaves the button out if the operation refuses. So a customer sees no button to send an order, and nobody sees one for an order that is already sent.

For a button that asks for `now`, the preview uses the time when the page first read that record. Pressing the button runs the operation again with a fresh reading. An offer can expire while the page is open.

The service never guesses. A form in which the person still has to write something stays, and so does a button whose operation needs another record, asks who acts or when the record was made. If the operation then refuses, the words of `refused` say why.

## Drafts and names in the address

The repository has a second example, a blog. Its form for posts has two more lines:

```run
aivk form access/post --project "$AIV/examples/blog" | grep 'name.field\|public.when'
```

```output
name.field=slug
public.when=status.Published
```

`public.when=status.Published` keeps a post from everybody without a role in the blog until its field `status` says `Published`. The comments on a draft are hidden with it. Whoever wrote one still reads their own.

`name.field=slug` makes the text of the field `slug` the name of a post, and no other post in the same blog has it. Another blog can have a post with the same name. The store finds a post by its name, so the address holds `first` and not a key:

```run
cat "$AIV/examples/blog/src/sitemap.aivl"
grep 'post.named' "$AIV/examples/blog/src/site.aivl"
```

```output
Page = Home(after Result(String, Nil)) | One(slug String, after Result(String, Nil)) | Remark(key comment.Key) | Desk(after Result(String, Nil))
  One(slug, after) -> case post.named(place, slug)
```

A kind that lies in no other one has a name too, and `named` takes the text alone. A record without a text in this field has no name.

The name can change later, and the key stays. The comments name the post by its key, so they stay with it, and the old address leads nowhere. If the name belongs to another post in the blog, the person reads the refusal `taken`, also if that post is a draft that they cannot see.

The rule says which names are right. `text.matches` looks for its pattern anywhere in a text, so the pattern needs `^` and `$`, as in `text.matches(next.slug, "^[a-z0-9-]{1,80}$")`.

## The same in JSON

A person gets the same fields from the address of a record in JSON as from its page. For a public field nobody needs a token. A list in JSON has the keys and the [numbers of the versions](access-and-roles.md#the-number-of-a-version). `within` names the record above, and `public=true` asks for the ones that everybody may see. With the shop from before:

```live
api=${url%/shops/main}
curl "$api/products?within=main&public=true"
curl $api/shops/main
curl "$api/orders?within=main"
```

```output
{"items":[{"key":"…","version":1}],"next":null}
{"key":"main","value":{"name":"Tea","open":true},"version":1}
{"error":"denied"}
```

## The first record

Nobody can create a shop in the service, because it lies in no other record and its form has no `owned`. The operator starts it and names its owner:

```sh
aivk people own ana shop=main shop --postgres shop
```

Ana then stores its first value with the version 0. The source of the pages names the shop as `shop.key("main")`. If a shop with that key is there already, the same command gives it to Ana, and who owned it before has no role in it any more. Its values stay. If a field was [about the former owner](access-and-roles.md#whom-a-record-is-about), one more version has it for Ana, and the command says which fields those are. The versions before it stay with the former owner, and so does what lies in the shop until somebody changes it.

These services keep [their people in the database](access-and-roles.md#people-in-the-database).

## When a type changes

The database knows each kind by its name and its type. After a change of `Cart`, the new carts are another kind. The other kinds do not notice.

A change that every stored record already satisfies is no change of the kind: another order of the fields, one more state such as `Returned` in `Stage`, or a new field of the type `Result(T, Nil)`, which is `Error(Nil)` in the old records.

For every other change, `aivk grants` stops and says how many records the service would no longer find. The version before goes on. If you can do without them, name the kind:

```sh
aivk grants shop --postgres shop --expect 1 --leave cart
```

No command moves records from one type to another. What you leave stays in the database, encrypted, and nobody gets it.

## When the forms change

Another `public.when` or `name.field` counts for the records that are there already. `aivk grants` reads the last version of each of them and corrects what the database says about it. Another answer to [whom something is about](access-and-roles.md#another-answer) needs a command of its own before that. Another [deadline](#when-a-state-ends) reads the last version of each record of that kind and can stop the command. No other change of the forms reads the records again.

Without `--expect` the command changes nothing. It says what everybody would see, and which number to give:

```sh
aivk grants blog --postgres blog
```

For a blog with one draft that has one comment, a change to `public.when=none` prints `1 record of the kind post becomes visible to everybody.` and the same for the comment. The last line has the whole command with the number for `--expect`.

With that number it reads the records and activates the forms in one step. If two posts in one blog would get the same name, the command stops and names one of them, and the version before goes on.

## What this cannot do

- A list has the order in which the records were created. It cannot be sorted or searched by a field. A shop with 10,000 products cannot show one category without reading all of them.
- An operation changes one record. It cannot take a piece from the stock and store the order together, so two people can buy the last one. The shop here has `SoldOut` for that, which the staff sets.
- An operation gets at most 100 records. The order of a cart that names more products is refused with `too_many`, and the operator gets a line with the name of the operation and this limit. If a rule accepts a record with more, `aivk walk` [says so](walking-through-a-site.md#what-it-finds) before a person finds out.
- `aivk grants` refuses the very rare case in which two kinds get the same number in the database.
- A record stays in the one in which it was created, and nothing can be deleted.
- Records lie at most four deep in each other.
- [Publications](access-and-roles.md#approving-a-publication), [queues](delivery-and-recovery.md), [lists inside a record, documents](lists-and-documents.md), [records under a project](records.md), several databases and columns for [reports](storage-keys-and-audit.md) work only in a service with one kind whose people stand in a file. `aivk check` refuses a form for them here.

`aivk walk` [goes through the pages](walking-through-a-site.md) of such a service as each of these people. In the next guide one record has [lists of its own](lists-and-documents.md).

@checks tools/cli/tests/people_postgres.rs, tools/cli/tests/walk.rs
