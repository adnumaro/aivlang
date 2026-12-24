# aiv/outbound

What can happen when a program calls an outside service.

The guide on [calling an outside service](outside-services.md) shows how to describe a service and call it. Every call returns an `Outcome`. You do not import this module: it comes with the grant for the service.

The program has to say what it does with `Unknown`, in a row of its own. Aiv refuses a `case` that hides it under `_`.

## Types

### Cause

Why the outcome is not known.

- `Timeout`: there was no answer in time.
- `Interrupted`: the connection broke after the request began to leave.
- `TooLarge`: the answer was longer than the description allows.
- `RecordFull`: the answer arrived, but the record that should keep it would be too large. This happens only in [a queue](delivery-and-recovery.md).
- `Unexpected`: the answer does not have the shape that we described. One example is a web page where we described JSON. That holds also when the contract lists the status code of the answer.
- `Status`: the service answered with a status code that the contract does not list.

### Outcome

The result of a call.

- `Answered` has the answer in `reply`.
- `Refused` means that the service answered with one of the status codes that the [contract](contracts.md#filling-in-the-form) lists in `refuse`, so it did nothing. It has that code, and in `refusal` what the service said.
- `Unsent` has a reason. Nothing left the machine, so it is safe to try again.
- `Unknown` has a cause. The request left, and it may have worked.

`kept` holds the headers of the answer that the description asks to keep.

### Reason

Why nothing was sent.

- `Denied`: the host did not allow the call, for example because the credential is missing.
- `Unreachable`: there was no connection.
- `Tls`: the certificate was not valid for this service.
- `Exhausted`: an answer asked for one more call than the project allows. This happens only in a queue.

## Functions

### header

Looks for a header among the ones that were kept.

The result is `Ok` with its value, or `Error(Nil)`. Write the name in lowercase.
