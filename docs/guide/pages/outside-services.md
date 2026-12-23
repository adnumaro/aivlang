# Calling an outside service

In this guide a program calls a service that somebody else runs, such as a shop or a bank. The interesting part is not the call. It is what the program does when the answer does not arrive.

## Describing the service

A program cannot call any address that it likes. The project names the service, its calls and the answers that it understands. This table is for a test server on the same machine. A real service needs [a contract](contracts.md), which somebody else signs.

```toml
entry = "orders"

[modules.orders]
exports = ["main"]
imports = ["aiv/console"]
grants = ["Http<shop>", "Print"]

[outbound.shop]
host = "localhost"
port = 8443
test_loopback = true
timeout_ms = 2000
max_bytes = 4096
secret_env = "SHOP_TOKEN"
error = "Problem"

[outbound.shop.types]
Status = ["accepted", "shipped"]
Order = ["id:String", "status:Status"]
Problem = ["code:String"]

[outbound.shop.calls.place]
method = "POST"
path = "/v1/orders"
headers = { idempotency-key = "key" }
inputs = ["key:String", "sku:String"]
reply = "Order"
refuse = [409]
```

- `Http<shop>` is the grant. Without it, a module cannot reach the service.
- `secret_env` names the variable with the credential. The program never sees its value.
- `types` lists what the program reads of an answer.
- `calls.place` becomes the function `shop.place`. It takes the two inputs and nothing else, so a program cannot choose an address or a header.
- `refuse` lists the status codes with which the service says that it did nothing.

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

```aiv
main!Http<shop>,Print = "k1", "map" |> shop.place describe print
describe result = case result
  Answered(reply: Order(id, ..), ..) -> "Ordered " <> id
  Refused(refusal: Problem(code), ..) -> "Refused: " <> code
  Unsent(_) -> "Not sent"
  _ -> "Something went wrong"
```

```output
T005 · This row also matches Unknown. Add the row Unknown(..) before it and decide what an unanswered request means.
```

Aiv insists on a row of its own. If the program reported a failure here, somebody would try again and order twice.

```aiv
main!Http<shop>,Print = "k1", "map" |> shop.place describe print
describe result = case result
  Answered(reply: Order(id, ..), ..) -> "Ordered " <> id
  Refused(refusal: Problem(code), ..) -> "Refused: " <> code
  Unsent(_) -> "Not sent"
  Unknown(..) -> "We do not know. Look for the order before you try again"
```

```output
Not sent
```

No test server was running, so nothing left the machine. The Kit also reminds us, apart from the output, that this table can reach only a test server.

## Asking twice

Aiv never repeats a call by itself. If you decide to do it, send the same `key`. Many services take a header such as `idempotency-key`, and answer a request with a known key as they did the first time. Read what your service promises, and for how long.

If the service offers a way to search, look for the order first. That is safer than asking again.

## Checking the description

The description can be wrong, and then every answer is `Unknown`. You can keep real answers in the project, in `samples/shop.toml`. `aivk check` reads each one with the same code that will read the live answers, and says where they disagree.

An answer that you have stored does not change when the service does. If the service adds a new status next month, the samples still pass, and the program gets `Unknown`.

## What the host checks

The program does not open a connection. The host does it, and it accepts only HTTPS with a valid certificate for the name in the description. It does not follow a redirect. An answer that is too long, or that repeats the credential, does not reach the program.

This has been tried with servers on the same machine. No real provider has been called.

A program like this one loses what it knows when it stops. If the call is the consequence of something that a person decided, use a queue. The [next guide](delivery-and-recovery.md) is about that.

@checks just outbound-check, tools/cli/tests/outbound.rs, tools/cli/tests/outbound_samples.rs
