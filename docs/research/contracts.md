# Contracts that somebody else approves

**Unreleased experiment.** An [outbound destination](outbound.md) in `aiv.toml` is a table that its author writes, and nobody has to approve it. A project can declare its destinations in `contracts/` instead. Each statement there rests on a definition of the Kit, on a recorded reply or on the signature of an approver whose key the author cannot reach. Without that signature the program holds no address of a real place.

Projects without `contracts/` keep their meaning. No existing example was migrated. The [gateway example](../../examples/gateway/contracts/outbound/gateway.seal) declares the same destination as the [payments example](../../examples/payments/aiv.toml). Every key, provider and reply is synthetic. No real provider was contacted, and who holds the keys of a real project is not decided.

**Twelve defects are known and open.** A review on 23 December 2026 found that the Kit accepts forms that it would not write, takes values that it later refuses and does not show an approver every change. No review found a way to send without a trusted signature where a key is trusted. Read [the open defects](#open-defects) before you use this or sign with it.

## Files

The folder and the extension say what a file is, so no line inside can say otherwise.

| File | Who writes it | What it holds |
|---|---|---|
| `contracts/outbound/NAME.aivf` | The Kit, with the values that the author gives | The destination with ten fields, each call with six, and where the provider has a value that its name does not find |
| `contracts/outbound/NAME.aivl` | The author | What the calls send and which parts of a reply the program reads, as Aiv types |
| `contracts/outbound/NAME.seal` | The Kit | Every value of the form, every claim, what the program reads, and the signatures |
| `samples/NAME.toml` | The Kit records, or somebody writes | Replies, each with its origin |

### A form that the Kit reads for you

A form was a text at first. An author could delete a name or invent a line, and `check` said so one round later. Now only the Kit writes one, and the file describes itself: each field has its name, what it takes, its details, an example and its value.

```text
$ aivk form gateway.charge
method=? GET | POST | PUT | PATCH | DELETE
path=? /segment/{input}?name={input}
inputs=ChargeInput
reply=? Record
accept=? 200..299, ..
refuse=? 400..599, .. | none (needs error in the outbound form)
$ aivk form gateway.charge method=POST path=/v1/charges reply=Charge accept=200 refuse=400,402
gateway.charge · 6 of 6 filled.
```

- `aivk form gateway` lists the destination, and `aivk form gateway.charge` one of its calls. A call that does not exist yet is made when somebody fills it, and `--remove` takes one out.
- `aivk form gateway.charge refuse` tells the details of one field.
- An answer keeps the right values and names them, reports the wrong ones together and says what is left. A fill already refuses some of what `check` refuses: a path without its input, a header that `fixed` has, a place that a recording contradicts. **It does not refuse all of it**, so a form can be filled without a word and fail in the next `check`. [C15](#open-defects) lists seven such values.
- `aivk form gateway.charge --use` prints the grant and the call with a row for each outcome. A test pastes it into a program and checks it.
- A text tool cannot edit the file. After a changed byte it is no form.

**The Kit compares the file with what it would write.** It reads the values, writes the form again and compares the bytes. A difference is U000. The mark at the end of the file has no key, so anybody can compute it, and it proves nothing. The words about a field are those of the Kit, because the comparison refuses any other.

**The comparison is not complete.** It takes the number of fields from the file and does not ask whether a value is one that `aivk form` would keep. So three kinds of file pass that the Kit never writes: one with fields missing at the end of a list, which stops `check` with a panic, one with a place that the name says already, and one with a header where only a text can choose. See [C12 and C13](#open-defects).

A place that the Kit took has the mark of its recording. U009 refuses a mark whose recording does not show that place.

**The cost of this rule:** when a new Kit changes a text of the definition, it refuses each form that an older one wrote, and somebody removes it and fills it again. The seal has every value as text. The approval still holds if only an explanation or an example changed. An operator signs again if the Kit changed the name of a field, what it accepts, its order or whether it needs an approval.

**The format prevents mistakes. Only the signature of an approver prevents lies**, because an author with a script can write any file, also a valid one with a false value.

`gateway` is a name and never a path. The Kit reads and writes `contracts/outbound/gateway.aivf` of the project, and refuses a symbolic link on the way. It does not refuse a hard link, and `aivk form` waits for ever if a pipe lies there.

**To see what changed in a form between two commits, use `git diff` in a clone where `git config diff.aiv.textconv "aivk form --file"` ran once, and on GitHub, which shows a form as binary, read the text of the `.seal`.** The seal has every value of the form and every field that the program reads. A version that this Kit would not write shows as one line with its digest.

### Types are Aiv

The types of a contract were a notation of their own, a `.shape`. A second spelling for a type is a second thing to learn, so they are Aiv declarations now and Aiv's own parser reads them. The file holds nothing else. Only the parser reads them and not the type checker, so two declarations of one name [are accepted](#open-defects), and an attribute has no effect and no refusal.

```text
pub type Order { Order(String) }
pub type Status { Succeeded Failed }
pub type Charge { Charge(id: String, status: Status, amount: Int, order: String) }
```

Two inputs of one call never share `String`, `Int` or `Bool`, because Aiv passes them by position. `Order(String)` keeps an order from taking the place of a key. The provider sees no difference.

A type cannot say where a value is. The Kit looks under the name of the field, and for `Failed` it expects the text `failed`. What is elsewhere stands in the form:

| Given to `aivk form` | Meaning |
|---|---|
| `gateway.Charge order=metadata.order` | The value under those keys |
| `gateway.ChargeInput key="header idempotency-key"` | The input travels in that header |
| `gateway.Part id={key} text={value}` | The key of an entry, and the whole value beside it |
| `gateway.Datum by=type Note=string Note.text=value` | The text at `type` says the constructor, and `Note` is the text `string` |

An input that the path of its call names is in the path and nowhere else.

**The Kit fills a place that a recording shows.** After a recording it prints a declaration of what arrived, and the author keeps what the program reads. What no type can hold, such as a number with a fraction, is named beside it. If the reply has no `order` and one key called `order` further in, the Kit writes that place into the form with the mark of the recording. A listing shows its name, and `git diff` the start of the mark:

```text
$ aivk contract fill gateway
Filled contracts/outbound/gateway.aivf from 1 recording:
Charge.order=metadata.order · from charge.paid
```

With two such keys, or with none, the author says it. A place that the author gave is never changed. **A recording shows that a value is there, and not that it is the right one.** So the seal lists everything that the program reads, as `Charge.order String at metadata.order` and `Status.Failed is failed`. An approver reads it there, because the form is no text.

### What a plain record cannot say

Two forms of a reply are common, and `aiv.toml` can declare neither. Each becomes an ordinary Aiv type. `aivk teach --alternatives` is the lesson.

```text
pub type Found { Found(parts: List(Part)) }
pub type Part { Part(id: String, facts: List(Fact)) }
pub type Fact { Fact(name: String, datum: Datum) }
pub type Datum { Quantity(amount: Int) Note(text: String) Unknown }

aivk form parts.Part id={key}
aivk form parts.Datum by=type Quantity.amount=value.amount Note=string Note.text=value
```

- **Object keys that are data.** `"parts": {"-1": {…}, "44469": {…}}` is a `List(Part)`. The field with the place `{key}` reads the key. `{value}` reads the whole value beside it, if that is no object. JSON gives entries no order, so the host sorts them by key. It reads `[]` as an object without entries, because some providers write that.
- **A form that a text chooses.** A `case` that leaves out a constructor of `Datum` does not compile, and [no row `_` may stand in for it](#a-form-that-the-provider-adds). A text without a constructor makes the whole reply `Unknown`. One more constructor, `Other(String)`, gives the program that text instead.

**The author names every constructor.** The provider can send `unknown`, `ok` or `string`, and a new recording can bring a text that some module already uses as a name. In `aiv.toml` such a text becomes the constructor itself. In a contract the author picks a free name and gives the text.

The Kit finds `by` if every object has a text there and each text is called like a constructor. Before anybody declares the type, it says which keys look like data and which text seems to choose. Both are guesses, and the recording judges the declaration.

A field that a recording contradicts is refused with what the reply has there. `fill` refuses too, and it never turns a contradiction into a claim.

```text
U005 · contracts/outbound/parts.aivl · line 1 · Found.parts · find.two has an object and no list. If its keys are data, give the field of Part that holds one the place {key}.
```

### A form that the provider adds

A new text of the provider makes the whole reply `Unknown`, until somebody declares a constructor for it. Then the compiler asks each `case` that decides by the type. A row `_` would answer in its place, and a disputed charge could count as a paid one. So `T007` refuses such a row where another row names a constructor of the type:

```text
T007 · This row would also take a form that the provider adds later, and nobody would decide about it. Name each one that has no row of its own: gateway.Quantity(_), gateway.Unknown.
```

- The question is whether the rows would still cover everything with one more constructor. So it also finds `[_, ..rest]` after `[gateway.Fact(_, gateway.Note(text)), ..rest]`, and it accepts `[_, _, ..]`, which is about the length of the list.
- A `case` that only passes the value on is free, and so is a type that only the program sends.
- It holds for the types of a contract, closed sets too, and not for a table in `aiv.toml`.
- A comparison with a constructor, as `charge.status == gateway.Failed`, is refused as such. To it a new form is one of the others, and there is no row to add. Two values that arrived can be compared.
- It does not follow a constructor under another name, as in `let bad = gateway.Failed`.
- `Other(String)` stays the way to go on with a text that nobody declared. The program asks for that by name.

### How far a mismatch reaches

A mismatch refuses the whole reply. The type of a list can say otherwise:

| Type | One item does not fit |
|---|---|
| `facts: List(Fact)` | The reply is `Unknown` |
| `facts: List(Result(Fact, Nil))` | The program receives `Error(Nil)` for that item, and the others as they are |

It is the type that Aiv already has for a value that may be missing, so the program needs a row for it. Nothing is dropped without a word: `aivk check` prints how many recorded items are lost and why the first one is.

```text
Lost · parts · Part.facts · 1 of 3 recorded items arrive as Error(Nil). In find.two, Datum has no constructor for "colour".
```

- **It is no way to pass with a wrong type.** If no recorded item fits, U005 refuses the field, and `fill` does too.
- **An approver sees it.** The seal lists each such list by value, and each type with a constructor for any other text.
- **A reflected credential is no lost item.** It refuses the whole reply, if the host reaches it. In an item whose earlier field does not fit, the host stops there: the item arrives as `Error(Nil)`, and the program does not see the credential.
- A lost entry loses its key, so the program cannot say which one it was.

The Kit judges a field in Rust, and the host decodes a reply in Erlang. A test changes every value of one reply in turn, 432 replies in all, and requires both to refuse the same ones and to lose the same number of items. Its first run found a reply that was `null` as a whole, which the Kit had passed over. Two probes with random damage ran on 23 December 2026: 1,061 projects with changed types and places, and 1,743 with random recorded replies. The first found that a field of type `Float` stopped `fill` and `seal` with a crash. The second found suggested declarations that the Kit itself refused. Both are fixed, and each suggestion is now accepted as it stands. The scripts are not in the repository.

### What still has no notation

A form that is chosen by the presence of a key, without a text that says so, has no notation. A chain of types may be six long. A [live test](../../tools/cli/tests/delivery_postgres.rs) sends both forms through the queue, where the program reads them in a process without the credential.

## What each statement rests on

A statement about the provider, such as a status, a field or an accepted reply, rests on a recording or is a claim. `aivk contract record shop.place.paid --input key=k1` sends one request through the host's own client and stores the reply as it came. The Kit works out from the types and the recordings what is a claim, each time a command reads the contract. No file says it, so none can say it wrong or be out of date. `check` lists the claims, and the seal has each one that somebody approved. `aivk form gateway.Charge` also says what arrived and nothing reads.

A reply that somebody wrote by hand has the origin `written` and proves nothing. A recording from another host or port proves nothing here either, and `check` says so.

## What may send

There is one rule, and the host's client is generated from its answer. It does not depend on the command.

| Situation | What the program can do |
|---|---|
| A trusted approval covers the contract and the program | Reach the place, with the credential from the environment |
| No key is trusted here, and the place is a loopback test double | Reach the double, with the credential `aiv-test-credential` that the Kit makes up |
| No key is trusted here, and `aiv.toml` declares the place in edition 4 | What it always could. `check` says that nobody signed for a real place |
| Anything else | Nothing. The client holds no address, and each call is `Unsent` |

From edition 5 on, `aiv.toml` asks like a contract does. That edition is not part of this Kit yet.

`run`, `build`, `bundle`, a delivering `dispatch` and `record` say why before they refuse. A refused `build` also removes the artifact of an earlier one, so nobody ships it by mistake. It stays in three cases: `aiv.toml` does not parse, it names another `entry`, or `contracts/` is gone. A command that forgot to ask would still produce a program without an address. `check` never needs an approval. It ends with `Advisory` when the author's part is done.

The host refuses a reply that carries the credential in a field or header that the program reads. The outcome is `Unknown(Unexpected)`, and nothing says why. In a part that nobody reads, the credential disappears without a word. `aivk contract record` does say it.

An unapproved contract never reads a variable of the environment. The author names the variable, so otherwise a test double could receive any secret of the machine.

Every command reads the contracts in one place, and the program is built from the bytes that were judged. A project whose recordings contradict its contract is refused by all of them. Three commands only look or stop: `audit`, `grants --disable` and a `dispatch` pass that does not deliver.

## The approver

Set `AIV_TRUST_FILE` to an absolute path. The file names one project and the public keys that count:

```text
project shop
approver alice PUBLIC
recorder rita PUBLIC
approvals 1
```

`aivk contract seal shop PROJECT --key FILE` signs nothing. It prints what the key would approve: all of it the first time, and later every entry that differs from what the same key signed last. Repeat it with the `--expect` value that it prints to sign that text and no other. `aivk teach --approval` is the lesson. `aivk check` then prints a line that starts with `Approved`, with the approver, the start of the public key and the trust file in force. No other line of the Kit starts with that word at the margin, and no text of a project or of a recorded reply can write one there. A refusal can show a line of a source, behind two spaces and a `|`. What `aivk run` prints is the output of the program, and a program can print any line.

The review is what an approver decides on. Two rules hold for it, and **it does not show every change in words**. When two fields of a type change places, it prints two digests of the client and no name. For the inputs of a call that reverses the values that are sent. An approver who sees a changed `contracts/outbound/NAME` compares the `.aivl` with the signed version by hand.

- **It compares whole digests.** A file appears with the first eight digits of its digest as a label. Two programs with the same eight digits take 0.2 seconds to make. If two labels agree, the review prints both digests in full.
- **It shows no text of a file as it came.** A name is an identifier or it is refused. Any other text appears as itself only if it is plain ASCII, and in quotes with escapes otherwise. The Kit's own marks, such as `·`, are escaped too.

An approval covers this and nothing else:

- every value and claim of the contract and every field that the program reads, by value, and the order of the fields by digest
- each recorded or written reply, by name and digest
- which modules may call the destination, and what the queue sends, when and until which deadline, by value
- `aiv.toml`, each file of `src/` and `infra/`, and the client of every destination, by digest
- the name of the project in the trust file

It does not cover the Kit, OTP, the credential, the database or the provider. It has no end: an older approval of an older tree stays valid. Any change to a source file needs a new signature. A new recording does not.

A recording is signed for one project and one contract. Where a key is trusted, every recording needs the signature of a trusted recorder.

**The review shows a changed value of the form as a value, and a changed order as a digest.** A digest also stands for each file, which the approver opens. The operator approves the name in `secret_env` too. The Kit refuses names of the runtime and of Aiv, as `PATH`, `ERL_FLAGS` or `AIV_…`. It takes `LD_PRELOAD` and `DYLD_INSERT_LIBRARIES`, and it cannot know that `DATABASE_URL` is no credential for this place.

### What outside means

A trust file or a private key is refused when one of these holds. Nothing else is checked.

- It is no regular file, or a symbolic link.
- It has a second name, a hard link.
- It lies in the project, or in the outermost repository around it: the highest folder that holds `.git`. A repository that an author makes inside another one does not bring the line closer.
- Another account can change the trust file, or read the private key.

**The operator keeps the trust file where the author cannot write.** The Kit cannot know where that is. An author who may write above the project, or who removes the outer `.git`, moves the line. `AIV_TRUST_FILE` set to nothing is refused, because somebody meant to name a file.

A process of the same account can still change the environment, replace the Kit or read the key. Keep the author under another account or on another machine.

## Refusals and their cost

Each code has a repair, as `aivk teach --error U006`. A refusal names the file, the reason and the repair once. None prints the value that would clear it. The tokens are `o200k_base`.

| Text | Tokens |
|---|---|
| Lesson for an author, `teach --contract` | 481 |
| Lesson for data keys, choices and lost items, `teach --alternatives` | 269 |
| Lesson for an operator, `teach --approval` | 268 |
| `aivk form gateway`, ten fields and seven places | 127 |
| `aivk form gateway.charge`, six fields | 32 |
| `aivk form gateway.Charge`, five fields and what nothing reads | 40 |
| `aivk form gateway.charge --use`, the grant, the call and its states | 190 |
| The details of one field | 77 to 108 |
| The answer to a fill that leaves nothing open | 11 |
| The answer to a fill that leaves four fields open | 62 |
| One wrong value in a fill | 55 |
| Three wrong values in a fill | 124 |
| Four open fields, U001 | 90 |
| A field that a recording contradicts, U005 | 28 to 58 |
| No approval, U006 or U011 | 23 to 26 |
| Five values that differ from the seal, U006 | 119 |

The types of the gateway take 123 tokens in this edition, and an author writes 46 more for the places that the Kit cannot find. The `.shape` that they replace took 123 for both. The gain is one spelling for a type and fewer rules to learn, and no shorter contract.

### Two fresh authors

On 22 December 2026 one Opus 5.6 agent got the Kit, a page of documentation of the synthetic gateway and no other source. It wrote the forms as text. On 23 December another one got the same words with the Kit of the `.aivf` and of the types in Aiv. A wrapper logged each command. Both ran in the harness of this repository and were told to ignore its instructions, so these are pilots and no audited trial. **One author each proves nothing about the next one.**

| Up to the first accepted `check` | Text forms | `.aivf` |
|---|---|---|
| Rounds of `check` | 4 | 2 |
| Refusals, of `record` or `form` too | 4 | 2 |
| Tokens of everything read | 4,429 | 4,256 |
| Tokens written | 1,690 | 1,501 |
| Tokens of output from the Kit | 2,166 | 2,590 |

**The format has not earned its place by these numbers.** Rounds fell by half, and the output of the Kit rose by a fifth. The three failed checks of the first author were all in the program: `match` for `case`, an invented import and a missing annotation. The second one had none of them, because it pasted what `aivk form gateway.charge --use` prints. That help does not need the format. The second author read 264 tokens of `teach --alternatives` and 268 of `teach --approval` that the task did not need.

Both met the same refusal: one value that goes to two places. The first author's report had led to a text in the details of `inputs`, and the second one never asked for them. The lesson and the refusal say it now.

The second author also found that the printed example read the id of any answer, although `Status` has `Failed`. Pasted as it stood, it would have printed an id for a charge that did not go through. The example has a row for each state now. It failed one check for the order of two effects, which the example now shows. No fresh author has tried the changed texts. The second author never opened the raw `.aivf`. It saw the form only through `aivk form`.

## Open defects

A review of commit `509778ed` found these twelve on 23 December 2026. C17 holds two. Each one replays with `sh bench/escapes/replay.sh`, and [the review record](escapes.md#two-copies-of-one-rule) says how they came about. None of them lets a program send without a trusted signature where a key is trusted. C11 can make an approver sign something that the review did not say.

| Case | What the Kit does today | What to do until it is fixed |
|---|---|---|
| C11 | The review shows two digests and no name when two fields of a type change places. For `MoveInput(from, to)` that reverses the values that are sent | Compare the `.aivl` with the signed version before signing |
| C12 | A form with fields missing at the end of a list passes `aivk form`, and `check` stops with a panic. Nothing is built | Remove the form and fill it again |
| C13 | A form with a place that the name says already passes, so two files have the same meaning. `aivk form` lists a header where only a text can choose, and `check` refuses it | None needed. The values that count are the ones that `aivk form` lists |
| C14 | A sentence that somebody wrote into a seal, with the digest computed again, appears in `check` between the Kit's own words and without quotes. A refusal prints a name of any length | Read a line about a seal that differs as text of the author |
| C15 | `aivk form` takes values that `check` refuses in the finished form: an `Int` in the path or in a header, `inputs=none` for a call that has inputs, one text for two constructors, the calls `type` and `move_`, a reply that is a closed set while other fields are open. It also takes a destination called `type` or `case` | Run `aivk check` after each fill |
| C16 | Two declarations of one type pass. The last one counts for a reply. A second record of inputs is ignored | Declare each type once |
| C17 | `aivk form --use` defines one function twice if the reply has a state in a field called `told`. A state inside another record gets no row | Rename the function. Write the rows for the inner state |
| C18 | `secret_env` takes `LD_PRELOAD` and `DYLD_INSERT_LIBRARIES`, which tell the system what code to load | The approver reads the name |
| C19 | `aivk form` writes through a hard link, so its other name outside the project gets the new content | None. It needs somebody who can already make the link |
| C20 | `aivk form` waits for ever if a pipe lies in the place of the form | Remove the pipe |
| C21 | `check` accepts `test_loopback=true` with a host that is not `localhost`. The host then sends nothing | Use `localhost` for a test double |

## Limits

- In edition 4 the author chooses which form to use. Without a trust file, a project can still declare a real place in `aiv.toml` and send there. An operator who wants the guarantee sets a trust file, and then every form is refused without a signature.
- A mark on a recording has no key. An author can compute one, which passes the author's own check and no environment that trusts a key.
- An approval has no order. Restoring an older tree with its seal passes.
- A contract cannot state a limit on a value. The approver has to find `amount` in the program.
- A key with a space, a dot or a letter outside ASCII is no place that the form can name. No constructor can stand for a text that does not start with a letter.
- The example is not signed, because a signature in this repository would need a public private key.

## Admission questions

These are the [questions for admitting a feature](principles.md#questions-for-admitting-a-feature).

1. **Which problem does it prevent?** The author of a program also writes what it may send and where. A review of `aiv.toml` is the only guard, and no command asks whether it happened.
2. **What exactly does it prevent, and what remains?** Without a trusted signature over these contracts and this program, no command or artifact of the Kit holds the address of a real place. The [open defects](#open-defects) and the [limits](#limits) remain. Reviewers [found four ways past the first version](escapes.md#a-contract-that-nobody-approved), [two ways to deceive an approver](escapes.md#what-the-approver-saw) and a third one that is open, C11.
3. **How will the AI know what to fix?** Each refusal points at a value. `Advisory` says that the author is done and who decides.
4. **What is derived and what does product engineering decide?** The Kit derives the markers, the seal and what changed. The author names things and chooses what to read. An approver decides on the place, the limits, the inputs and the claims.
5. **Would a library or the Kit suffice?** The Kit does all of it. The language has no new syntax. The distinct input types are ordinary Aiv types that the Kit generates.
6. **What does it cost?** See the [measured tokens](#refusals-and-their-cost). Each change of the program costs the approver one review of what changed.
7. **Who verifies the outcome when something fails?** The recordings judge the contract. The environment of the operator judges the approval.
8. **How will it evolve or be retired?** The seal has a mark of the definition: the name of each field, what it accepts, its order and whether it needs an approval. A change of one of these asks for a new approval, and a change of an explanation or an example does not. Retire the seal if approvers sign without reading.

## Reproduce the checks

```sh
cargo test --locked --offline -p aivlang --test contracts
just outbound-check
just delivery-check
sh bench/escapes/replay.sh
```

The first runs without a network. The second opens loopback sockets. The third needs PostgreSQL.
