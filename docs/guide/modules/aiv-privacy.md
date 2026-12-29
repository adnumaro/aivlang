# aiv/privacy

Show a stored address to its owner, and to nobody else.

This module is for one kind of program. A person asks for the email address that the service keeps about them. The program receives who is asking and the address, and it cannot look inside either of them. It can answer with this address for this person, or refuse.

```toml
entry = "main"

[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_CONTACT_KEY"

[postgres]
role = "aiv_contact"
```

```forms
aivk form modules/main exports=main imports=aiv/privacy
```

```aiv
main viewer email = privacy.reply(viewer, email)
```

```output
OK · 1 module · 1 function · types, architecture, and effects
```

If the address belongs to somebody else, `reply` gives a refusal by itself. So a mistake in the program can hide an address from its owner, and it cannot show one to another person.

A project that imports this module has to be pure from end to end. It cannot print, log or store anything. `main` has to receive the person and the address, and return a `Reply`. Aiv refuses any other shape, such as this one, which returns a string:

```aiv
main viewer email = "The address is secret"
```

```output
P410 · Importing aiv/privacy requires a public main viewer Principal email Email that is pure and returns a Reply.
```

The protection covers this kind of program and nothing more. In another program, an ordinary `String` that holds an address has no such protection.

## Types

### Email

A stored address, together with its owner. The program cannot read it.

### Principal

The person who is asking. The program cannot read it.

### Reply

The answer of the program. Only this module can build one.

## Functions

### deny

Refuses, whoever is asking.

It is a value, so it has no parentheses.

### reply

Answers with the address if the person is its owner, and refuses if not.
