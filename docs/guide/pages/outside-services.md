# Calling an outside service

In this guide a program calls a service that somebody else runs, such as a shop or a bank. The interesting part is not the call. It is what the program does when the answer does not arrive.

## Describing the service

A program cannot call any address that it likes. A [contract](contracts.md) names the service, its calls and the answers that we understand. In this guide we use one for a test server on the same machine, which needs no signature.

The module gets the grant `Http<shop>`. Without it, it cannot reach the service:

```toml
entry = "orders"
```

```forms
aivk form modules/orders exports=main imports=aiv/console 'grants=Http<shop>,Print'
```

These are the types of what we send and of what we read in an answer:

```text shop/contracts/outbound/shop.aivl
PlaceInput(key Key, sku Sku)
Key(String)
Sku(String)
Order(id String, status Status)
Status = Accepted | Shipped
Problem(code String)
```

And this fills in the form with one call, `place`:

```run
cd shop
aivk form outbound/shop host=localhost port=8443 test_loopback=true timeout_ms=2000 max_bytes=4096 secret_env=SHOP_TOKEN body=json fixed=none error=Problem
aivk form outbound/shop place.method=POST place.path=/v1/orders place.reply=Order place.accept=200 place.refuse=409 PlaceInput.key="header idempotency-key" | sed -n '1p'
```

```output
outbound/shop · 10 of 10 filled.
No call yet. Give one a name: aivk form outbound/shop CALL.method=..
outbound/shop · 17 of 17 filled.
```

- `secret_env` names the variable with the credential. The program never sees its value.
- `place` becomes the function `shop.place`. It takes the key and the article and nothing else, so a program cannot choose an address or a header.
- A value that goes into the path or into a header has up to 256 bytes. As a segment of the path it cannot be empty, `.` or `..`. A call with another value is `Unsent`, with the reason `Denied`, and trying again does not help.
- `place.accept` lists the status codes of a good answer. The form refuses 204 and 205, because HTTP gives them no body and the program reads an answer from its body. A service that answers with one of them gives `Unknown`.
- `place.refuse` lists the status codes with which the service says that it did nothing.

## Four outcomes

A call returns one of four things, and they come from the module [aiv/outbound](aiv-outbound.md):

| Outcome | Meaning |
|---|---|
| `Answered` | the service accepted, and the answer has the shape that we described |
| `Refused` | the service said no, in the way that we described |
| `Unsent` | the request never left the machine |
| `Unknown` | the request left, and we do not know what happened |

`Unknown` covers everything else: no answer in time, a connection that breaks, a status that nobody described, an answer with another shape. The order may exist. It may not.

It is tempting to treat that as one more error:

```aiv orders
main!Http<shop>,Print = Key("k1"), Sku("map") |> shop.place describe print
describe result = case result
  Answered(reply: Order(id, ..), ..) -> "Ordered " <> id
  Refused(refusal: Problem(code), ..) -> "Refused: " <> code
  Unsent(_) -> "Not sent"
  _ -> "Something went wrong"
```

```run
aivk check shop
```

```output
T005 · This row also matches Unknown. Add the row Unknown(..) before it and decide what an unanswered request means.
  src/orders.aivl:6:3
  |   _ -> "Something went wrong"
  |   ^
```

Aiv insists on a row of its own. If the program reported a failure here, somebody would try again and order twice.

```aiv orders
main!Http<shop>,Print = Key("k1"), Sku("map") |> shop.place describe print
describe result = case result
  Answered(reply: Order(id, ..), ..) -> "Ordered " <> id
  Refused(refusal: Problem(code), ..) -> "Refused: " <> code
  Unsent(_) -> "Not sent"
  Unknown(..) -> "We do not know. Look for the order before you try again"
```

```run
aivk run shop
```

```output
Claimed · shop · 7 without a recording: Order.id String, Order.status Status, Status.accepted, Status.shipped, Problem.code String, place.accept 200, place.refuse 409
Advisory · shop · Your part is done. Until an operator reviews and signs, it reaches only a test double, with the credential aiv-test-credential.
Not sent
```

The first two lines are the remarks of the Kit about [the contract](contracts.md#declaring-what-is-sent-and-read). The last one is our program. No test server was running, so nothing left the machine.

## Asking twice

Aiv never repeats a call by itself. If you decide to do it, send the same `key`. Many services take a header such as `idempotency-key`, and answer a request with a known key as they did the first time. Read what your service promises, and for how long.

If the service offers a way to search, look for the order first. That is safer than asking again.

## Checking the description

The description can be wrong, and then every answer is `Unknown`. An operator can record real ones with `aivk contract record`, and they stay in the project, in `samples/shop.toml`. `aivk check` reads each one with the same code that will read the live answers, and says where they disagree.

Before an operator has recorded one, an author can [write an answer by hand](contracts.md#an-answer-written-by-hand), for example from the documentation of the service. `aivk contract show shop.place.paid` prints a stored answer whole. Here `paid` is the name that somebody gave it.

An answer that you have stored does not change when the service does. If the service adds a new status next month, the samples still pass, and the program gets `Unknown`.

## What the host checks

The program does not open a connection. The *host* does it, which is the part of Aiv that runs the program. It is not the field `host` of the form, which names the other service. The host of Aiv accepts only HTTPS with a valid certificate for the name in the description, and it does not follow a redirect.

An answer that is too long ends as `Unknown`. So does an answer that repeats the credential in a value that the program reads. If the credential is in another part of the answer, the host leaves that part out.

Outside our own tests, console programs have called three public services this way. Nobody has tried it with a service that takes payments.

A program like this one loses what it knows when it stops. If the call is the consequence of something that a person decided, use a queue. The [next guide](delivery-and-recovery.md) is about that.

@checks just outbound-check, tools/cli/tests/contracts.rs, tools/cli/tests/outbound_samples.rs
