# Reviewing a requirement before writing code

Suppose a sign-in provider stops returning an email address. Should an existing person lose their account? The compiler cannot infer the answer from a String. The Kit can check whether the declared product rule has that consequence, even before a program exists.

## Read the warning

```sh
bin/aivk teach --spec --identity
bin/aivk advise examples/review --strict --json
bin/aivk advise examples/review/unsafe.toml
bin/aivk advise --explain ID02
```

The [unsafe specification](../../examples/review/unsafe.toml) deliberately fails. Its linking policy lets a recycled email address identify a different person. The named decision, risk, witness and recommended action let an agent ask a precise question. `--explain` works without a project. A normal review blocks on errors. `--strict` also blocks on warnings. A blocked review exits unsuccessfully with S003. Parse errors use S001 and avoid echoing raw input.

The [rules](../../src/advice.rs) cover identity (ID01–ID12), publication (PUB01–PUB06) and delivery or disclosure choices for a document (DOC01–DOC02). These IDs identify findings. The roadmap's PUB-01 through PUB-03 identify acceptance requirements. A passing review covers only declared choices. It cannot test a provider or guarantee that the implementation honors them.

## Which identity to use

| Decision | Recommended default | Why |
|---|---|---|
| Internal ownership | Immutable, non-reassigned local user ID | Nicknames and addresses can change hands |
| Federated login | Validate the provider response and map the issuer and subject pair to that ID | An email claim can be absent or reused |
| Local password | Use a maintained password hashing library with Argon2id and a fresh salt | Verification should not require recovering a password |
| Contact address | Omit it unless needed. Verify control and encrypt retained addresses | A copied database or backup should disclose as little as possible |
| Login by alias | Allow a nickname or a verified address when product needs it | An alias is a lookup choice. It supplies no proof of identity |
| Recovery and linking | Prove control, rate-limit requests and use generic responses | Matching an address alone is insufficient to join accounts |

See [OpenID Connect identifiers](https://openid.net/specs/openid-connect-core-1_0.html#ClaimStability), [optional claims](https://openid.net/specs/openid-connect-core-1_0.html#ScopeClaims), [OWASP authentication guidance](https://cheatsheetseries.owasp.org/cheatsheets/Authentication_Cheat_Sheet.html) and [password storage](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html). These are deployment decisions. The current [identity directory](access.md) trusts a local operator. Aiv does not implement a password verifier, OIDC provider, account-linking workflow or encrypted email search. Never put real passwords, bearer values or signing keys in a specification.

## Distinguish two policies

The [reviewed example](../../examples/review/product.toml) separates prose and explicit choices. `aivk advise NEW --against OLD --json` searches a finite approval model. It varies independent votes, repeated votes, author participation and freshness up to 64 votes. A changed decision includes a witness. `same_in_model` is limited to these cases. It says nothing about delivery, access, authentication or an arbitrary program.

```sh
bin/aivk teach --document --access --vote
bin/aivk derive examples/review
bin/aivk derive examples/review --change "Require 3 approvals."
```

A draft has two eligible reviews. The earlier threshold allows a new publication. Three required approvals deny it. A committed request is a separate case and keeps its receipt. [The generator](../../src/derive.rs) accepts only a controlled quorum change in English or Spanish with an integer from 1 to 64. Other deltas require explicit changes to the specification and a new review. The free-text requirement is retained as evidence. The preview reports `requirement_interpreted=false`.

## Pin and verify a change

Review the preview, including its access report, rule, operation, witness and external obligations. Give the controller the approved revision separately. The following commands assume it supplies `APPROVED_REVISION` and a trusted parent for the new directory. Use exactly the same change string and service role as in the preview.

```sh
bin/aivk derive examples/review --change "Require 3 approvals." --revision "$APPROVED_REVISION" --output service
bin/aivk check service
bin/aivk derive examples/review --change "Require 3 approvals." --revision "$APPROVED_REVISION" --verify service
```

The generated service contains a manifest, two Aiv sources and `decision.json`. The manifest fixes the type of the single parameter. The resulting rule is small.

```aiv
main next = next.title != "" && next.content != ""
```

[Verification](../../tests/advice.rs) checks the source evidence, generated rule and domain, semantic manifest and absence of additional application modules or infrastructure. It tolerates ordinary TOML comments. Changing prose invalidates the approval even when the executable stays identical. The checked-in example uses a three-argument protocol vote to test another supported form. It is not the generated directory.

A matching digest alone cannot prove that the interpretation was correct. A service can meet the structured decisions and contradict the original request. Keep the approved pin, behavior cases, actual identity issuer and grant directory outside the author's write access. Verify the observable write, denials, retry receipt and [local delivery](dispatch.md) before calling the change accepted.
