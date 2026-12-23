# Contracts

In this guide we describe a service outside our program, such as one that takes payments, and somebody else approves that description.

> **Experiment.** Contracts have been tried only with invented data and with servers on the same machine, never with a real provider.

## Why a contract

A program that calls another service needs to know its address, which credential to use, what to send and what comes back. In Aiv an agent writes the program. If the same agent wrote that description, nobody would have agreed to where the data goes.

So the description lives in files of its own, in the folder `contracts`. Another person or another agent reads it and signs it, with a key that the author does not have. Without the signature, the program can talk to a test server on the same machine and to nothing else.

## What belongs in a contract

| Question | Where the answer is |
|---|---|
| Which services outside does the program call, with what and for what? | a contract, in `contracts/outbound` |
| What may each module use and do? | `aiv.toml` |
| Who can read and write the records of our own service? | `aiv.toml` |
| Who has which role? | [the directory of the operator](access-and-roles.md#where-people-come-from) |

## Filling in the form

The first file is a form. Only the Kit writes it, so an author cannot invent a field or misspell one. `aivk form` shows what is missing. We ask for a service that we call `gateway`:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console"]
grants = ["Print"]
```

```aiv main
main!Print = print("Ready")
```

```run
cd shop
aivk form gateway
```

```output
host=? lowercase.dns.name
port=? 1..65535
timeout_ms=? 1..60000
max_bytes=? 1..1048576
secret_env=? TOKEN_ENV_NAME | none
test_loopback=? true | false
body=? json | form
fixed=? request-header "text", .. | none
keep=none
error=? Record | none (a Record if any call lists refuse)
Fill in one command: aivk form gateway host=.. Ask about a field: aivk form gateway host. An operator approves all but keep, error.
```

A `?` marks a field without a value, and after it comes what the field accepts. The same command fills it in. Here we describe the service and one call, `charge`:

```run
cd shop
aivk form gateway host=pay.example.com port=443 timeout_ms=5000 max_bytes=65536 secret_env=GATEWAY_KEY test_loopback=false body=json fixed=none error=Problem
aivk form gateway charge.method=POST charge.path=/v1/charges charge.reply=Charge charge.accept=200 charge.refuse=402
```

```output
gateway · 10 of 10 filled.
No call yet. Give one a name: aivk form gateway CALL.method=..
gateway · 17 of 17 filled.
```

`secret_env` is the name of the variable that will hold the credential. The credential itself never goes into the project.

## Declaring what is sent and read

The types of the call are ordinary Aiv, in a file next to the form. `ChargeInput` is what we send, `Charge` is a good answer and `Problem` is a refusal:

```text shop/contracts/outbound/gateway.aivl
Order(String)
ChargeInput(order Order, amount Int)
Charge(id String, status Status)
Status = Succeeded | Failed
Problem(code String)
```

```run
aivk check shop
```

```output
Claimed · gateway · 7 without a recording: Charge.id String, Charge.status Status, Status.succeeded, Status.failed, Problem.code String, charge.accept 200, charge.refuse 402
Advisory · gateway · Your part is done. An operator reviews and signs before anything is sent or shipped.
OK · 1 module · 1 function · types, architecture, and effects · no recorded reply for gateway.charge 200, gateway.charge 402
```

The project is correct. The Kit adds two remarks. *Claimed* lists what we say about the service and no stored answer shows. *Advisory* says that the author has finished, and that the next step belongs to somebody else.

An operator can record real answers of the service with `aivk contract record`. Then `check` compares them with the types, and the list of claims gets shorter.

## Using it in the program

`--use` prints a function that makes the call, with a row for everything that can happen:

```run
cd shop
aivk form gateway.charge --use
```

```output
In aiv.toml the module that calls it needs grants = ["Http<gateway>"]. That brings gateway and outbound, without an import. A function that also prints declares !Http<gateway>,Print. aivk check says if another module shares one of these names.
charge order amount!Http<gateway> =
  let result = order |> Order gateway.charge(amount)
  charge_told(result)

charge_told result = case result
  Answered(reply, ..) -> charge_told_status(reply)
  Refused(refusal: Problem(code), ..) -> code
  Unsent(_) -> "not sent"
  Unknown(..) -> "unknown"

charge_told_status reply Charge = case reply.status
  Succeeded -> "succeeded " <> reply.id
  Failed -> "failed " <> reply.id
```

Look at the last two rows. `Unsent` means that the request never left the machine, so it is safe to try again. `Unknown` means that it left and there is no clear answer. The payment may have been made. A program has to decide what to do in that case, and sending it again could charge twice.

## Signing

The approver creates a pair of keys, outside the project. The private one stays in the file, and the command prints the public one:

```run
aivk contract key alice --key alice.key
```

```output
Created alice.key · Only its holder may read it.
Public half, for the trust file of an operator: alice …
```

An operator writes down which keys count, and how many signatures are needed. `PUBLIC` stands for the key that the command printed:

```text trust.txt
project shop
approver alice PUBLIC
approvals 1
```

The variable `AIV_TRUST_FILE` says where that file is. The next command does not sign yet. It shows everything that the signature would cover:

```run
AIV_TRUST_FILE=$PWD/trust.txt aivk contract seal gateway shop --key alice.key
```

```output
Review · gateway · your first approval, so all of it
What may leave the program, and where to:
  host pay.example.com
  port 443
...
Claimed by the author. No recording shows these:
  Charge.id String
...
The program. Open each of these files:
  aiv.toml · …
  src/main.aivl · …
...
Nothing is signed. To approve exactly this, add --expect …
```

After reading it, and the files that it names, the approver repeats the command with the number at the end:

```run
AIV_TRUST_FILE=$PWD/trust.txt aivk contract seal gateway shop --key alice.key --expect DIGEST
AIV_TRUST_FILE=$PWD/trust.txt aivk check shop
```

```output
Signed contracts/outbound/gateway.seal · alice …
Claimed · gateway · …
Approved · gateway · alice …
OK · 1 module · 1 function · …
```

The signature covers the contract and the program. Here somebody changes the address afterwards:

```run
cd shop
aivk form gateway host=pay.example.org
AIV_TRUST_FILE=$PWD/../trust.txt aivk build .
```

```output
gateway · 17 of 17 filled.
U006 · contracts/outbound/gateway.aivf · host · Sealed as pay.example.com, now pay.example.org. Undo what you did not mean. An operator decides on the rest.
```

The Kit does not build the program until the approver has seen the difference and signed again.

## What a contract does not do

A signature says that somebody agreed. It does not say that the description is true. The provider can change its service tomorrow, and only a new recording would show it.

The keys protect the program as long as the author cannot reach them. If the agent that writes the program can read the private key or change the list of keys, the signature means nothing.
