# Aiv today

**0.3.1-dev.7 · 2 January 2027**

**Unreleased work** · A kind of record that an operator [leaves](../guide/pages/several-kinds.md#when-a-type-changes) keeps whom its records are about, and `aivk audit --deep` names every version that lies under another answer. Every text of a site needs a [contrast of 4.5:1](../guide/pages/aiv-toml.md#the-contrast-of-a-text) with the color behind it, except on a button that is out of use. `aivk check` and `aivk build` refuse less in a declared pair, and `aivk check` also in what Chromium draws. Where the styles do not say what is behind a text, the Kit measures it in pictures of the page. The message names the nearest shade that passes. The table `[design]` in `aiv.toml` can ask for another number or name a pair of a supplied design. The check and the comparison also draw a dark theme when the design supplies one. A look with a single pair keeps its colors in both themes. `Css` takes [any other declaration](../guide/modules/aiv-style.md#any-other-declaration) of a look, `When` its [states and screens](../guide/modules/aiv-style.md#states-and-screens), and `Moves` and `Face` its [animations and fonts](../guide/modules/aiv-style.md#fonts-and-movement). `aivk check` names what Chromium does not understand in them.

**New in this build** · `aivk people erase` checks each batch against the active forms. `aivk grants` recalculates visibility after a migration with `--about` or when a kind of record [comes back](../guide/pages/several-kinds.md#when-the-forms-change) with different rules. Follow the [upgrade checks](../../CHANGELOG.md#upgrading-an-existing-service) for existing records, including kinds the audit skips. During the long part of an [erasure](../guide/pages/erasing-a-person.md#the-end) an operator can close the service or activate other forms.

**Syntax in dev.6** · Write [effects](../guide/pages/effects.md) immediately after the function name, as in `greeting!Print name = print(f"Hello, $name!")`. Keep calls such as `greeting("Ada")` as they are. The Kit accepts the list in any other place of the header, and `aivk build` moves it to the name.

**Also in dev.6** · A site can copy a [theme written in Aiv](../guide/pages/a-base-theme.md) and change its colors and layout without editing the view. The navigation bar marks the open page with a word the application supplies. A table can display named rows or an empty message. `Scroll` lets a wide table move sideways inside its block. A status label gives the result in words. The [ferry](../../bench/pages/ferry) changes brand without changing either view.

**In dev.5** · Each new PostgreSQL transaction namespace declares [Kit storage format 1](../guide/pages/storage-keys-and-audit.md#inspecting-the-storage-format). This number describes the Kit's tables. The application defines the shape of its records separately. Run `aivk audit PROJECT --postgres NAME --format-only --json` with the service login to read the declaration without using the root key or opening any records.

**Before upgrading** · The Kit refuses unnumbered namespaces, including those from 0.3.0 and 0.3.1-dev.4, and other format numbers. It leaves them intact. There is no conversion or plaintext history import. Keep the old database, backups and matching Kit together. Use a fresh namespace for new data and [review the changes to the JSON reports](../../CHANGELOG.md#031-dev5).

**In dev.4** · A page takes [a drawing from a file](../guide/pages/icons-and-states.md#a-drawing-from-a-file) as its design has it, after the Kit has checked the file. A [form can stay in the browser](../guide/pages/what-stays-in-the-browser.md), with the words of each mistake at its field, and the page proves that it has no address. A part of the page can have [the name of its heading](../guide/modules/aiv-html.md#named-by). A [comparison](../guide/pages/comparing-with-a-design.md) counts every picture that the design has, fills in its forms and prints them. [Ebb Press](../../bench/pages/ebb/README.md) matched 132 of 132 pictures in each of four Chromium comparisons without application JavaScript.

**Documentation and filters** · [Docs](../guide/pages/introduction.md) is the sole documentation build. Run `just guide` locally and `just docs-check` to verify it. A [local checkbox](../guide/modules/aiv-html.md#toggle) outside a form can hide a summary or filter a list. A stylesheet responds to the checked state. The server Kit tries both states in Chromium. Use `--browser` to require the visits. A [comparison with a design](../guide/pages/comparing-with-a-design.md) needs a control on both sides.

**Also in this development line** · A site can [describe its looks](../guide/modules/aiv-style.md) in Aiv. The Kit writes a stylesheet and measures every declared pair of colors. A [recipe](../../examples/looks) changes its layout and colors without changing its views. A page chooses the position of [a refusal](../guide/modules/aiv-html.md#form-error) or [a confirmation](../guide/modules/aiv-html.md#page-message). The server Kit can [check pages in Chromium](../guide/pages/judging-a-page.md#text-and-background-colors) for identical text and background colors, horizontal scrolling and keyboard focus. A finding fails the check. Use `--browser` to require a fresh measurement or `--no-browser` to skip it. A class needs a nonempty rule in a sheet the page loads. Install jq, Bash and Chromium or Google Chrome for the round checks.

**In the stable release** · An operator can [erase a person](../guide/pages/erasing-a-person.md), or a record that stands for one: `aivk people erase` destroys the key under which everything about them is encrypted. Whoever is being erased is closed first for some days, and `--undo` takes them back. After a restore of a backup, a list that lies outside the database says who has to be erased again. `aivk walk` names an act that copies a field about somebody into one that an erasure leaves. Nothing here says that this fulfils a law. A namespace with its people in the database that an earlier version deployed does not open any more, and no command brings its records over. `aivk check` [judges the pages](../guide/pages/judging-a-page.md#the-check-judges-too) of a site, and those of a service as each person gets them, so a finding of the judge fails the check. The whole repository is licensed under the [Apache License 2.0](../../LICENSE), with a [notice](../../NOTICE) that names Gleam as the origin of the compiler core.

Aiv is an experimental language for software written by an agent from product requirements. The test is whether the agent can deliver a correct change, including recovery and verification, with less total work. A general advantage is still unproven. The compiler checks module boundaries, types and transitive effects. Programs run on Erlang/OTP.

**Start** · Run `just build`, `bin/aivk run examples/approval` and `bin/aivk advise examples/review --strict`. Read the [documentation](../guide/pages/introduction.md). Before a change, read the [agent handoff](handoff.md). Use `just brief offline docs-check` with cached dependencies or `just test` with disposable PostgreSQL. The stable release is 0.3.0.

**Work on a program**

- [Find permitted calls](reference.md#find-permitted-calls) by type with `aivk discover` and ask for [one lesson or edit](reference.md#ask-for-one-lesson-or-edit) with `aivk teach`.
- [Repair a failing project](reference.md#repair-a-failing-project). `aivk repair` prints each diagnostic with its contract and prechecked repairs, and applies one on request.
- [Generate a finite decision](reference.md#generate-a-finite-decision) or [an exact change](reference.md#generate-an-exact-change) with `aivk decide`. The Kit runs every supported input. [Compare two versions](reference.md#compare-a-boolean-decision) with `aivk witness`.
- [Check a rule](records.md#check-the-rule-with-independent-cases) against cases written by somebody other than the author with `aivk check-rule`. It fails if the cases would miss a removed or inverted actor check.
- [Read a vague request](ideas.md#read-a-request-before-implementing-it) with `aivk reading`, which compares several replies and reports each decision that the request left open.
- [Review a requirement](advice.md) before code exists with `aivk advise`.
- Console programs can use two pinned [Gleam and Elixir packages](external.md).

**Lists, pages and forms** · `map`, `filter`, `all`, `any`, `find` and `fold` [go through a list](../guide/pages/going-through-a-list.md) and take the name of a function. A function is still no value. Two dots put a list [anywhere in another one](../guide/pages/lists-and-tuples.md), as in `[first, ..names, last]`. Both work on Erlang/OTP, in a JavaScript client and on Linux ARM64, and a long list needs no stack. A program can [build a page as a value](../guide/pages/html-pages.md) with the module `aiv/html` and write its HTML. The types refuse an element where the parser of a browser would close or move it, and strings from data are always escaped. The pages of a [site](../guide/pages/a-site.md) are one closed type, and a contract gives each its address. A link takes a page, so one that leads to no page does not compile. `aivk build` writes the pages that need no server as files. [`aivk judge`](../guide/pages/judging-a-page.md) works out what somebody gets from a page who hears it, and refuses what is wrong with the repair. [`aivk walk`](../guide/pages/walking-through-a-site.md) does it for every page that each person reaches, with records that the rule of the service accepts. A script for the browser that puts the next version of a page over the open one [is tested](evidence.md#putting-a-page-over-the-open-one). `aivk dev` [serves a site](../guide/pages/serving-a-site.md) without Docker, and `aivk bundle` makes one file that serves it with a certificate. The host takes the rules for caches from the effects of each view. It also tells the browser which pages it may fetch before somebody opens them. `aivk dev` shows each saved change in the open page. The pages of a service [show each person their records](../guide/pages/pages-of-a-service.md) and only the fields that they may read. A field with the reader `public` is for everybody who opens the page. A [form](../guide/pages/forms-and-acts.md) is built from an act, a value of a closed type that names what a person asks for, and the Kit reads a submission back into one. The type of a field says which controls fit, and a contract says which operation of the service each act is. A service does what a form asks, once, if a page has offered it to this person and nobody has changed the record since. A browser signs in with a token and [stays signed in](../guide/pages/pages-of-a-service.md#signing-in-with-a-browser) for as long as the form of the pages says, 12 hours at the start. The roadmap says [what the base of the UI still lacks](roadmap.md#the-base-of-the-ui). The Kit serves [JSON over HTTPS](web.md) and compiles [pure programs to JavaScript](workspace.md#build-a-browser-client). See [what changed for existing projects](status.md#interface-support).

**How a view is written** · A view of a page [names its parts](../guide/pages/html-pages.md#a-name-for-each-part) and has one chain or one call in each row, as in `[title, tasks] |> html.section`. One part, or one text, stands without a list, as in `html.h2("A new task")`. `aivk build` writes both forms, gives a nested part a row and a name, and says once for each kind what it rewrote, with an example from the source. No row of the examples [ends in more than two closing brackets](evidence.md#the-closers-of-a-view), and before one ended in eight. If a closing bracket is missing or wrong, in any equation, the Kit corrects it when only one place is right. Otherwise the message says what is open and shows the row for each place.

**What a page may load** · A page shows [only the images of its own site](../guide/pages/serving-a-site.md#images-of-another-site), and those of another site only if the contract of the pages lists it. `aivk check` refuses an image of another site in the source and names both repairs, the file in `static` or the site in the contract, and the policy that the host sends stops one whose address comes from data. A stylesheet names only files of `static`. [The record of both leaks](escapes.md#two-leaks-from-a-page) says who learned what and why nothing stopped it.

**Who learns a field** · `aivk walk` says [who learns a field that they may not read](../guide/pages/walking-through-a-site.md#who-learns-a-field-that-they-may-not-read), because a button copies it, a rule decides by it or an address of another site holds it. The program stays accepted. The walk writes a line for each way into [`contracts/learns/`](../guide/pages/walking-through-a-site.md#it-stands-in-the-contracts), and so do the review of `aivk contract seal`, `aivk bundle` and `aivk deploy`. So a program that tells somebody more needs a new signature, and its service waits for `aivk grants`. It also has a line for each copy of a field that [an erasure leaves](../guide/pages/walking-through-a-site.md#what-an-erasure-leaves), because an act writes the field into one that is not about the same person. [The evidence](evidence.md#two-stores-that-differ-in-one-field) has the check of the comparison, what it costs and what it misses.

**What a page has to contain** · A program says what a page has to contain in [cases](../guide/pages/cases-of-a-page.md), in the words that a person hears, and `aivk judge` holds them. The tree of `aivk judge --tree`, the function `html.heard` and the lines of a case have one notation.

**Menus and dialogs** · A page has [menus and dialogs](../guide/pages/menus-and-dialogs.md) that open without a script, an `id` in the source or an act. `aivk judge`, `aivk walk` and a case read what a menu or a dialog holds as if it were open.

**Icons, states and values** · A page has [icons, states and values](../guide/pages/icons-and-states.md): drawings in the page itself, words for a button that shows only a sign, a button that is on or out of use, an amount, and a value that a stylesheet reads. Each button opens the menu or the dialog of its own row, also if two rows do the same and say something different. `H009` counts only the stylesheets that a page loads. When `aivk walk` compares who learns a field, it looks into the button of an act too.

**Signatures and the key exchange** · An approval and a signed recording have [two signatures](../guide/pages/contracts.md#signing), one of Ed25519 and one of SLH-DSA-SHA2-128s, and count only if both are good. A command of the operator [says when PostgreSQL agreed to a classical key exchange](../guide/pages/deployment.md), which a quantum computer could undo later, and with `AIV_PG_KEY_EXCHANGE=hybrid` a service and the Kit accept only the hybrid one.

**The keys of a service** · A service has [random keys of its own](../guide/pages/storage-keys-and-audit.md#the-key). They lie in its database, encrypted with the key of the operator. Each value is encrypted with a key that only this value has, so no number of records is too much for one service. Another key of the operator touches one row, and no service stops. After a leak, `aivk migrate --leaked` gives every record other keys. A list of names no longer tells [who is behind `actor` and `author`](escapes.md#a-name-behind-a-digest).

**A person and their name** · With the people in the database, a person is a random number, and one encrypted row has their name. So [a name can change](../guide/pages/access-and-roles.md#people-in-the-database), and [whoever gets a free one](escapes.md#a-name-that-somebody-else-gets) is somebody else. What is about a person lies under a key of their own, and the forms say [whom each field is about](../guide/pages/access-and-roles.md#whom-a-record-is-about). An operator [erases somebody](../guide/pages/erasing-a-person.md) by destroying that key, and can take it back for some days before that.

**The number of a version** · The number of a version [counts what its reader could see](../guide/pages/access-and-roles.md#the-number-of-a-version). So nobody [learns from it](escapes.md#what-a-number-and-a-refusal-tell) that something hidden has changed, and a hidden change is in nobody's way. Somebody whose token was removed gets the pages of a visitor, also if the browser still has the cookie.

**Several kinds of record** · One service can keep [several kinds of record](../guide/pages/several-kinds.md), such as the products, the carts and the orders of a shop. A record names another one by a key with a type of its own. A role counts for a record and for everything in it. A record can have a name for its address, which no other one in the same record has. A page and the address in JSON show a record to the same people. The functions of the program build and change records from what the service has read. The [evidence](evidence.md#several-kinds-of-record) has the tests, the costs and which forms of an application fit.

**Run a service on PostgreSQL**

- Start [a guarded web service](starter.md) with `aivk new workshop --web` and `aivk dev workshop`. The host owns the exact write, encryption, revision checks and retry receipt.
- Start [records under a project](records.md) with `aivk new app --records`. The host derives allocation, actor binding, time, atomic batches and replay. A quota can [count records or units](records.md#count-records-or-units).
- Choose what changes together: [related lists](related.md) in one revision or [independent documents](documents.md). Add [live rooms](collaboration.md) or [private records](owned.md) for each owner.
- [Group approved reads by role](access.md#group-approved-reads-by-role). Mark a field of an [entity projection](storage.md#entity-projections) with `PII` to keep it out of SQL.
- [Package the service](bundle.md) in one OTP archive with the [PostgreSQL client](../../packages/postgres/README.md) and [deploy it across hosts](transport.md) with verified TLS. Place the projects of a document service on [several primaries](shards.md) and [move them online](rebalance.md).

**Call an external service** · A program can [call an approved destination](outbound.md) and must give `Unknown` its own row. Keep recorded replies in `samples/DESTINATION.toml` and `aivk check` [compares them with the declaration](outbound.md#compare-the-declaration-with-recorded-replies). A provider that changes after the recording stays invisible. The comparison has [limits of memory and time](outbound.md#limits-of-the-comparison), but reading the files has only one, 64 MiB for each. Several large files, or one that is hard to parse, can still take gigabytes of memory.

**Send a committed decision** · `aivk dispatch` [sends each decision once](outbound.md#what-the-queue-promises) and gives every answer of the provider a place.

- One queue holds [several calls](outbound.md#several-calls-in-one-queue), and an answer can [lead to the next call](outbound.md#follow-an-answer-to-its-end) up to an approved number.
- A guarded web service can [send what its people decide](outbound.md#serve-people-and-send-from-one-project).
- The program runs in [a process without the credentials](outbound.md#keep-the-program-away-from-the-credentials) and loads only modules that cannot act.
- A new queue [names the open deliveries](outbound.md#replace-a-queue) that it would forget. An operator starts each pass and closes what needs a person.

**Publish and deliver** · An optional [online issuer](issuer.md) controls current approvals. [Publication](publication.md) survives races and lost replies, and [follower inboxes](followers.md) recover notices. Run `just publication-check` on PostgreSQL 19.

**Build a client or a standalone program** · These targets are experimental, and `just kit-for` [selects a Kit](workspace.md#select-a-kit) for each one.

- A [JavaScript Kit](workspace.md#build-a-browser-client) compiles pure programs to JavaScript modules.
- The [native backend](arm64.md) builds static Linux ARM64 programs from a subset of the language and refuses every pattern outside [its list](arm64.md#supported-patterns). `aivk check-targets` in the native Kit [compares a pure rule on both targets](arm64.md#compare-a-rule-on-both-targets).

**What the evidence supports** · Read [which objectives have evidence](evidence.md#which-objectives-have-evidence) and [what review found](escapes.md) after the authors' tests passed. `aivk repair`, `aivk check-rule`, `aivk reading`, and outbound calls were not tried with a fresh author. Total delivery cost and general throughput remain open.

```diagram
Product owner | Defines outcomes, authority, permitted visibility and independent acceptance cases
Product advisor | Finds contradictions in explicit choices and shows a concrete case
Aiv agent | Implements an operation or asks the Kit to derive a supported contract
Compiler | Checks syntax, imports, nominal types, transitive effects and selected lifetime rules
Decision generator | Fills only determined rows, checks separate invariants and preserves the selected body boundary
Decision witness | Runs each supported Boolean and domain enum combination on the compiled function
BEAM host | Authenticates guarded requests, checks current state and runs the pure Aiv vote
PostgreSQL | Stores an encrypted proposal with its revision and any approved plaintext fields
Dispatcher | Reconstructs local obligations after interruption
Operator | Retains a redacted point check and a separate receipt for later verification
Independent observer | Compares actual replies, writes, receipts and delivery with the original expectation
```

## What the product owner decides

A requirement can be in any language. The owner chooses the policy and the acceptance criteria. The agent turns them into a narrow contract, checks the consequences and implements what the contract leaves open. Aiv still needs an independent source of truth for intent. It cannot infer whether a reviewer should retain access after a transfer.

In the [worked example](advice.md), the owner requests three approvals for future publications. A preview identifies the change in behavior with exactly two independent reviewers. Earlier receipts must remain recoverable. A new publication must fail until the third approval arrives. That distinction is observable after a restart.

## Choose a path

| Goal | Start with | What it establishes |
|---|---|---|
| Run your first program | [Setup](../../README.md), [syntax](reference.md) | Build, check and execute an Aiv operation |
| Run a typed HTTP service | [Task tracker](web.md), [second author trial](../../bench/web/README.md) | Exercise permissions, retries, projections and typed calculations with PostgreSQL |
| Review one requirement | [Product decisions](advice.md), [change impact](impact.md) | Find explicit risks and affected callers |
| Understand the design | [Principles](principles.md), [architecture](diagrams.md), [decisions](choices.md) | Boundaries, [context on demand](principles.md#5-generate-information-on-demand), evidence owners and alternatives |
| Evaluate a promise | [Use cases](use-cases.md), [requirements](specification.md), [observability](observability.md) | Supported behavior, counterexamples and evidence still needed |
| Write a function | [Typed operations](operations.md), [single-use handles](protocol.md) | Types, calls, errors and a local lifetime check |
| Operate a service | [Identity](access.md), [storage](storage.md), [delivery](dispatch.md) | Trust assumptions, key changes, audit and local recovery |
| Decide what to build next | [Roadmap](roadmap.md), [research](innovation.md) | Open tests, tradeoffs and criteria for removing a feature |
| Judge the results | [Applications](evidence.md), [authors](../../bench/cold/README.md), [baselines](measurements.md) | Replays, observed failures, sample sizes and missing comparisons |

## Limits that matter

The guarded service requires an activated local directory. SQL orders local changes. External identity changes can lag. Ordinary transaction services trust their clients. The owner-only email profile prevents a narrow class of leaks. There is no general confidentiality guarantee for arbitrary strings. The default inbox records a local marker. The optional follower channel stores individually retrievable notices. An operator starts each delivery pass. Inbound events, general online schema evolution and automatic failover remain open. Aiv has had no security audit. Use disposable data.

This development build follows the stable release 0.3.0. The [version history](../../CHANGELOG.md) tracks delivered changes. The [roadmap](roadmap.md) says what comes next and what ends each step.
