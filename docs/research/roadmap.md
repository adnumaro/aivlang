# Aiv roadmap

**Current development build · 0.3.1-dev.7.** The [workspace version](../../Cargo.toml) identifies the compiler. Each exit test below applies to a declared profile. Evidence for one profile cannot establish a general guarantee.

**The product test** is whether an agent can turn a requirement into an accepted change, explain the result and recover from failure without a person editing code. Product engineering decides what should happen and who may authorize it. The [design principles](principles.md) require the compiler to derive mechanical decisions and keep the agent's reading bounded whenever the contracts permit. Test whether [generating information on demand](principles.md#5-generate-information-on-demand) reduces total work without hiding a changed obligation.

The Kit reports [classes with only empty rules](../guide/pages/html-pages.md#attributes). A [browser check](../guide/pages/judging-a-page.md#text-and-background-colors) measures text against its background in the available themes. The default minimum is 4.5:1. The project can set a different minimum or name an exception for a supplied pair.

Track the wall time of [local and database checks](workspace.md#running-tests) separately from compiler build time. Keep real concurrent writers, interrupted connections and recovery in the acceptance criteria when tuning those checks.

Test whether [putting effects next to the function name](evidence.md#where-effects-go) changes how often authors miss an effect or misplace a parameter. Include long lists of named stores. Keep grants and acceptance cases fixed and count repairs separately from source tokens.

The roadmap says what comes next. It does not limit a design. The [principles](principles.md) do that.

| Step | What it brings | What ends it |
|---|---|---|
| [0.3.0](#0-3-0-security-by-default-and-the-base-of-the-ui) | Security by default and the base of the UI | Released on 29 December 2026 |
| [0.3.1](#0-3-1-interface-and-local-interaction) | Fidelity to a supplied design, an Aiv style library and local interaction | Two applications, the storage format, a root key file and independent acceptance |
| [The study again](#the-branching-stories-study-again) | Branching Stories on 0.3.1, with a functional test | Its result, and an announcement that follows it |
| [0.4.0](#0-4-0-concurrency-and-recovery) | Concurrency and recovery | Every job explained after failures and under continuous load |
| [Without a version](#later-0-x-work) | Types and lifetimes, adapters and deployment, a versioned specification | The exit test of each |

The [targets, the Kit and the storage](#regular-work-of-the-development-line) get regular work beside these steps, and the [research](#research-beside-the-releases) runs next to them. [Independent acceptance](#0-2-authority-and-acceptance) is a condition of every release candidate.

## 0.3.0 Security by default and the base of the UI

This version is released, on 29 December 2026. It has security by default, and a base on which the design of an application is written in Aiv. The whole repository is licensed under the [Apache License 2.0](../../LICENSE).

It went out before the [complete audit](#the-complete-audit) of the language, and nobody repeated the [independent acceptance](#0-2-authority-and-acceptance) of 0.2.0 for it. Both belong to 0.3.1.

### Security by default

These parts work: [images and stylesheets only from the own site](../guide/pages/serving-a-site.md#images-of-another-site) unless the contract lists another one for images, [two signatures](../guide/pages/contracts.md#signing) under an approval, a [key exchange](../guide/pages/deployment.md#the-connection-to-the-database) that the Kit names and can insist on, [who learns a field that they may not read](../guide/pages/walking-through-a-site.md#who-learns-a-field-that-they-may-not-read), [random keys of the service](../guide/pages/storage-keys-and-audit.md#the-key), a key for each person, [whom a record is about](../guide/pages/access-and-roles.md#whom-a-record-is-about), the [length of a session](../guide/pages/pages-of-a-service.md#signing-in-with-a-browser), a [number of a version that counts what its reader could see](../guide/pages/access-and-roles.md#the-number-of-a-version) and the [erasure of a person](../guide/pages/erasing-a-person.md), with a notice when an act copies what is about somebody.

Two changes remained for 0.3.1. [Dev.5](#available-in-031-dev5) gives the storage format a number. The root key file still awaits security review.

### The base of the UI

The base is [pages](../guide/pages/html-pages.md), [forms](../guide/pages/forms-and-acts.md), [menus and dialogs](../guide/pages/menus-and-dialogs.md), [icons, states and values](../guide/pages/icons-and-states.md), and the [judge](../guide/pages/judging-a-page.md) of what somebody gets who hears a page. `aivk check` [judges the pages](../guide/pages/judging-a-page.md#the-check-judges-too), so an author gets the findings without asking for them. [0.3.1-dev.2](#available-in-0-3-1-dev-2) adds design comparison and the parts of a form field.

The style of a page is a stylesheet of the application. The compiler understands only Aiv.

## 0.3.1 Interface and local interaction

The [plain example](../guide/pages/typed-styles.md) uses handwritten CSS. The Kit can [write a stylesheet](../guide/modules/aiv-style.md) from sets of colors and styles in Aiv and report contrast for every pair. A text needs a contrast of 4.5:1, and [aiv.toml](../guide/pages/aiv-toml.md#the-contrast-of-a-text) can ask for another one or name a pair of a supplied design. The Kit writes a dark rule only for a look that supplies a second pair. The check and the comparison also draw this theme. `Css` takes [any other declaration](../guide/modules/aiv-style.md#any-other-declaration) of a look, `When` its [states and screens](../guide/modules/aiv-style.md#states-and-screens), and `Moves` and `Face` its [animations and fonts](../guide/modules/aiv-style.md#fonts-and-movement). So a design of one's own needs no stylesheet. An application can still bring its own CSS with `html.class` and `html.stylesheet`. By default it will take only the unchanged stylesheet of a supplied design, and aiv.toml will be able to allow more.

**Exit test.** Independently verify that the implementation preserves the supplied design and its later change, including the interactions, without handwritten application JavaScript. Keep the references, the designer's brief, model and prompt, and the measurements. Both applications must pass `aivk check`. The second must change its appearance through generated styles alone, with its page structure unchanged.

**Still open.** [Ebb Press](../../bench/pages/ebb/README.md) documents the gaps. Recording a difference does not satisfy the exit test. The handoff cannot establish the designer's independence. The availability filter, the printable slips and the illustrations match the design and its later change in one Chromium at two widths. Nobody outside the project has verified it.

### Next development builds

Each development build carries one checked piece and the small corrections that belong to the same code. Review the release separately, record an independent audit and ask the owner before publishing it.

1. **The root key.** Finish the independent review of the file that replaces the [environment variable](../guide/pages/trust-and-known-limits.md#data-and-keys). Run the full database suite without competing builds for each change to what deployment accepts.
2. **The style library.** The [base theme](../guide/pages/a-base-theme.md) is available as Aiv source. The theme supplies navigation, tables and [status labels](../guide/pages/a-base-theme.md#show-a-result-in-words). The [ferry](../../bench/pages/ferry) uses all three. Independent acceptance of both brands remains open. An author without a supplied design must be able to build a second application and change its brand without editing the view or writing CSS. The Kit generates the stylesheet. The limit on custom CSS remains to be built.
3. **0.3.1-rc.1, independent acceptance.** Run the [complete audit](#the-complete-audit) and independently check both applications against their requirements before the stable release.

### Available in 0.3.1-dev.7

A long [erasure](../guide/pages/erasing-a-person.md#the-end) allows the operator to close the service or activate forms between writes. Activation also checks visibility when a kind of record returns or a migration with `--about` used different forms. The [upgrade notes](../../CHANGELOG.md#031-dev7) cover existing records.

### Available in 0.3.1-dev.6

A declared [effect list](../guide/pages/effects.md) stands right after the function name, as in `greeting!Print name`. The Kit accepts the list anywhere else in the header, and `aivk build` writes it at the name and reports the change. Every Aiv source in the repository has this form.

The [base theme](../guide/pages/a-base-theme.md) is Aiv source that a site copies. It supplies a navigation bar, a table and [status labels](../guide/pages/a-base-theme.md#show-a-result-in-words), and the [ferry](../../bench/pages/ferry) uses all three. What remains of the style library is in the list above.

### Available in 0.3.1-dev.5

New PostgreSQL transaction namespaces declare [Kit storage format 1](../guide/pages/storage-keys-and-audit.md#inspecting-the-storage-format) separately from the application's record definitions. You can inspect the declaration without opening the data. A service checks every primary at startup. Deployment refuses other numbers and unnumbered namespaces without changing them.

The [concurrency checks](../../tools/cli/tests/native_host.rs) cover two first deployments and two services sharing a namespace. In a [separate check](status.md#new-in-031-dev5) the dev.4 reader refused to open a format 1 namespace. The Kit offers no conversion of old data. Adding fields to stored records remains [later work](#after-031).

### Available in 0.3.1-dev.4

A [local choice](../guide/modules/aiv-html.md#toggle) outside a form can select what a page shows. [Harbour search](../../bench/pages/harbour/README.md) hides summaries and [Ebb Press](../../bench/pages/ebb/README.md) filters out full workshops. A [comparison of three deliveries](../../bench/pages/state-delivery/README.md) favors a local checkbox for three public rows at one address. With 80 ms added latency the first change took 90.5 ms on demand, 8.6 ms after a successful hover and 0.5 ms locally. The local page cost 58 extra bytes on entry. In an [offline browser prototype](../../bench/pages/browser-function/README.md), a pure Aiv function received two validity flags and chose the three messages of a printable slip. Page integration remains a prototype outside the release plan. Review the event binding, public code and data flows with the security team before enabling it by default.

A page takes [a drawing from a file](../guide/modules/aiv-html.md#inline) and has [a form that stays in the browser](../guide/pages/what-stays-in-the-browser.md). The [comparison](../guide/pages/comparing-with-a-design.md) takes its total from the design. It fills in, sends, prints and clears a form of the design. [Ebb Press](../../bench/pages/ebb/README.md) matched 132 of 132 pictures in each of four Chromium comparisons. The [earlier filter-only candidate](../../bench/pages/ebb/README.md#the-way-there) missed the original nine pictures and the extra desktop filter state in each delivery. None of it runs Aiv in the browser, so it needs no compiled function.

### Available in 0.3.1-dev.3

- [Style values](../guide/modules/aiv-style.md) and a generated stylesheet.
- [Positioning a message](../guide/modules/aiv-html.md#page-message) on the page or inside the form that submitted it.
- [Browser checks](../guide/pages/judging-a-page.md#text-and-background-colors) for color, overflow, longer text, zoom and keyboard focus.

### Available in 0.3.1-dev.2

- [`aivk compare`](../guide/pages/comparing-with-a-design.md) compares a design with an Aiv page in a local Chromium browser. It reports differences in appearance and behavior. A service needs a sample page.
- [The parts of a form field](../guide/pages/forms-and-acts.md#the-parts-of-a-field) let a program place the control, label, hint and error message separately with `aiv/html`. The nine controls in `aiv/ui` put those parts together in Aiv.

### The complete audit

A complete audit of the language covers security by default and the base of the UI.

**Exit test.** This test is a part of the audit. Give an agent a new requirement followed by an unannounced change, including the quorum revision and a response to a reopened view. Require a plan, checked implementation, tests, formatted artifact and a report connecting each requirement to an observation. A business clarification is allowed. A manual code repair disqualifies the run. A confidently generated service that contradicts the prose must fail independent acceptance.

### Planned interface work

A visitor of the [external design](../../bench/pages/ebb/README.md) filters the programme and completes, clears and prints a slip without a service. It has no act, no search and nothing that computes while somebody types, so it says nothing about those. The [looks example](../../examples/looks) changes layout and color in its dress with the same view equations. The [ferry](../../bench/pages/ferry) repeats that test with the reusable theme. Independent acceptance remains open.

## After 0.3.1

Record evolution, removal, paginated searches and atomic operations belong to the following version. Removal and search need a data safety review with the owner before design starts.

- **New fields in stored records.** A new field that every record has needs a value for the old ones. Without one an operator has to give the old records up.
- **Large lists and finding records by a field.** A list has the order of creation, so a shop cannot show one category. The owner decides how, after a measurement, because it settles what the database can read.
- **Removing a record.** The owner decides this too, after a measurement, because it settles which data stays. One question is what happens while another record names it.
- **One change of several records.** Taking a piece from the stock and storing the order together. All of them go to the rule of their kind, and all or none is stored.
- **A queue** for one of the kinds of a service that has several.
- **Lists that people edit item by item, documents, rooms, approvals and several databases** in a service with several kinds. They work with one kind and its people in a file.

## The Branching Stories study again

A smaller form of the [Branching Stories study](https://adnumaro.github.io/aivlang/branching-stories/index.html) runs on stable 0.3.1 after the owner completes the study design, so that what it builds stands beside the other stacks. The published one used 0.3.0-dev.2 and compared what authoring costs. This one adds a functional test, so it also says whether each application does what the brief asks. An announcement of Aiv follows its result.

**Exit test.** Fix the brief, the functional test and the budget before the first author starts. Report every build, also those that do not finish or fail the test.

## 0.4.0 Concurrency and recovery

**Incremental scan.** Scanning prior history is a cost of [dispatch](dispatch.md#transfer-and-recovery-under-load). Compare an incremental scan with the full authenticated replay after late commits, cancellation, restoration and concurrent key changes. A simple maximum identifier could skip a late commit.

**Contention.** Measure the [inbox](dispatch.md#inspect-without-delivery) under sustained contention.

**Decision.** Use monitored BEAM workers with bounded admission, expiring leases and a retry limit. The [dispatcher tests](../../tools/cli/tests/dispatch.rs) interrupt workers before and after the local inbox commit, force reassignment and reject late acknowledgements. Two dispatchers produced 128 distinct inbox rows for 128 eligible commits in one run. The ownership trail survives process loss.

The [dispatcher](dispatch.md) runs in batches and scans the entire source history. Persistent history grows. A recipient outside the database needs its own duplicate handling. The current scheduler exercises selected interleavings. General typed actor messaging and supervision remain open.

**Exit test.** Reproduce failures on both sides of publication and delivery. Explain every pending, completed and exhausted job from durable evidence. Under continuous load, measure backlog, age of the oldest job, retries, memory and recovery time. Any lost obligation, second publication or unauthorized completion blocks expansion. Replace the full scan if it cannot keep up while preserving recovery after a crash.

## Regular work of the development line

This work goes on in every development version. No stable version waits for it, and a piece goes out when it is checked.

### Targets

Linux ARM64, JavaScript and console programs are targets of the language like Erlang/OTP with services. A change of the language counts for each of them, or the target refuses the program.

**Linux ARM64.** The [native target](arm64.md) has its own acceptance tests. Check the console and server profiles without native sources. Verify [native Kit selection](../../tests/native-kit.sh) and compare the emitted ELF before and after backend changes. Require bounded memory tests and negative capability checks. Extend the differential test corpus before increasing language coverage. Recheck the [string corpus](arm64.md#string-parity) on each OTP or regex engine upgrade. Close [the matches that OTP gives up](arm64.md#what-still-differs) only in a way that keeps the patterns on which both targets agree. Investigate a recoverable result for dynamic patterns before using the [bounded matcher](arm64.md#pattern-limits) in long-lived processes. Extend the [recoverable input check](arm64.md#recoverable-input-check) to long-running input with per-request reclamation. Recheck the [literal and JSON cases](arm64.md#erlang-string-literals) and [prefix guards](arm64.md#regression-cases) on each supported OTP version. Measure arena growth for repeated suffix extraction. Keep normalization explicit. For Qwen, keep the [Candle comparisons](../../bench/qwen/parity/README.md) and [NFC tests](../../bench/qwen/nfc/README.md) passing as the implementation changes. Extend coverage of Unicode category boundaries and long generations. Measure energy, memory, response times and accuracy on physical mobile devices. Raw machine access is for trusted system modules only.

**JavaScript.** The optional [JavaScript backend](../../backends/javascript/README.md) has a distinct [compiler identity](../../tools/cli/tests/kit_sources.rs). Keep the answers of a [client](../guide/pages/browser-clients.md) equal to those on Erlang/OTP.

**Console.** The [console Kit](workspace.md#select-a-kit) builds without the parts for services. Keep running a [valid program](../../examples/hello/src/main.aivl) and checking that the [forbidden operation](../../examples/rejected/src/main.aivl) fails before execution.

### Language and Kit

**Syntax.** Use the [syntax inventory](https://github.com/aiv-lang/aiv/blob/v0.3.1-dev.3/docs/research/tour.md#inventory) as a baseline for syntax changes. Before removing a spelling, test it, its expansion and a case where an apparently similar expression changes a binding or result. Extend the sample as new operations appear. The measured counts apply to the sampled contexts only.

Track [Aiv source, manifests and infrastructure](https://github.com/aiv-lang/aiv/blob/v0.3.1-dev.3/docs/research/tour.md#inventory) separately. Keep the parenthesis probes and annotation cases reproducible when testing a change of the grammar.

**Distribution.** [Component selection](external.md#prepare-a-project) avoids installing the full library set. Compare cold download bytes, advisory traffic, warm verification and final executable size separately.

**Guard behavior across Kits.** Extend the [guard comparison](evidence.md#literal-emission-and-string-guards) when another compiler correction can change a decision. A general proof that two releases have equivalent behavior remains open.

**Forms for the files in `infra`.** They still hold contracts as text: the tables, the queries and who may run them. Give each a form that only the Kit writes, as [every other contract](../guide/pages/aiv-toml.md) has.

**Lessons that are enough.** An author should work from [the answers of the Kit](#what-an-author-needs-from-the-kit) and leave the documents closed. The lesson on contracts waits until every contract has its form, or it would be written twice. Then run a trial with two groups. The rules of one name the Kit alone, and those of the other also name the documents.

**A trial of what the build does for an author.** The build corrects a mistake that has only one possible fix, the Kit asks about an effect that an edit gave to a function, and it keeps a record of the last check. No trial has measured whether the three together save an author work. Run one with fresh authors, with and without them, and count the tokens and the rounds that a mistake costs.

### Storage and records

**Limits under load.** Require equivalence of [byte length](reference.md#measure-text) on multi-byte inputs and recovery after repeated refusals before accepting a new runtime target. Measure time waiting for a project lock separately from time waiting for a database connection. Include a cold project while another project retries. Require recovery and a bounded memory measurement before widening the [read window](records.md#read-a-batch).

**Weighted limits.** Test the next proposed invariant beside the [weighted limit](records.md#count-records-or-units) against concurrent requests, partial failure and exact retries. Independent limits for several pools, overlapping time ranges and converting a populated count-only namespace remain open.

**Independent child edits.** Evaluate support for them in [record operations](records.md) only if a design preserves the archive, quota, replay and activation tests. Preserve the separate document placement contract.

**Next storage experiment.** Bound the bytes read per move without exposing project membership to SQL. Compare the full scan with a sealed per-project inventory. Include deleted records, a very large project, unequal write rates, multiple network delays and a primary restart during catch-up. Require evidence before adding automatic load-based weights, a change to the primary set or a replica promotion protocol. A separate open question is which edits can safely be reassembled after a split.

**Read approvals.** Reassess [role lists](access.md#group-approved-reads-by-role) on independent author trials. A single exposed field [costs more with lists](evidence.md#grouping-read-approvals). Preserve the `access.read` map for existing contracts.

**Next generation experiment.** Both collection examples repeat eight capacities and seven editor write declarations. First measure a Kit expansion of explicitly enumerated collections that share a capacity and a writer. Keep the existing manifest and host as controls.

1. Freeze every list name, capacity, writer, read role, reference, document root, room and placement. Keep an owner-only list and a second capacity in the controls. Never infer membership or edit rights from a read list, a room or a domain type.
2. Compare the full input, diagnostics and repairs on both encoders. Require identical storage, grant identities, OpenAPI and worker output. Add a new list, duplicate a name and separate a child from its root. Refuse ambiguous membership and require new approval for any new editor write.
3. Replay authorized edits, hidden references, denied retries and revocation on both revision models. Retain the current form if the complete input fails to shrink or an approval becomes harder to audit.

**Next acceptance tests.** Verify changes spanning two independent resources when a shared aggregate would exceed the size budget. Keep rollback and old receipts valid through a schema change. Before widening the adapter catalog, require an independently maintained test of each boundary, authenticated dependency metadata for the full selected graph and a policy for deployed artifacts after a new advisory.

## Independent web applications

An application owns its content, routes, forms, actions and data model, and a new one requires no change to the Kit. Test the same primitives on a public landing page, forms with different kinds of input, a dashboard, a blog and a wiki. Include a static site without a database or sign-in. These questions about [pages](../guide/pages/html-pages.md) and their [services](../guide/pages/pages-of-a-service.md) are open:

- **Views.** Whether a model that reads what the build rewrote writes the next view in this way.
- **Addresses.** A list of old addresses that lead to the new ones.
- **Forms.** A form for somebody who has not signed in, sharing from a page, and files. [Of 25 forms that applications have](evidence.md#which-forms-fit-now) 16 fit, and two more as text.
- **The judge and the walk.** The acts on a record inside another one, a case that gives records and a person and asks for the page, and cases from an author who has not seen the view.
- **The script of the Kit.** A part that moves to its new place when the page changes.

Require server-rendered HTML with safe defaults, accessible controls and an adaptive layout derived from the compatibility target. Check reading and submitting with scripts disabled, keyboard navigation, small screens and data that contains markup. Test authorization, request origin and replay at the server. Keep each experiment outside the language until independent applications can use it without inheriting a particular workflow.

## Research beside the releases

No release waits for these trials.

### Next author trials

Use one application for these trials. Freeze the manifest, projections, trusted identity source, types, independent Aiv tests and author budget before each change. The [exit test](#the-complete-audit) of the audit is separate.

**Two writers and a picture.** Test whether one writer can replace a picture while another edits text offline. Require both changes to survive, a choice on conflicting edits and recovery after a disconnect.

**State.** `aivk repair`, `aivk check-rule` and `aivk reading` were checked by replay and by reviewers in separate sessions. None was tried with a fresh author, so their cost per accepted delivery is not measured. Outbound calls and contracts were tried: [nine authors](evidence.md#nine-authors-and-three-outside-services) delivered one program with three outside services, and an accepted delivery in Aiv cost about five times the input tokens of one in TypeScript. A quarter to a third of an Aiv author's input went into learning, most of it into documents of the repository and not into the lessons of the Kit. The book gives [five causes that we see](evidence.md#why-the-authors-read-documents-and-not-lessons), with counts. Next: [what an author needs from the Kit](#what-an-author-needs-from-the-kit), so that it does not read the chapters. `aivk check-rule` still needs a trial where one author writes the rule and another writes the cases. A project without an approved copy gets variants for the actor comparison only. The [review record](escapes.md) keeps the cases found on the way and proposes what could prevent each pattern.

**Later.** Share control definitions with a native client only after the same inputs produce equivalent actions, validation and accessible labels on both targets.

**Measure each step.** Divide total trial cost, including failed attempts, by independently accepted deliveries. Report zero acceptances explicitly. Separate source tokens, guidance, repairs, verification and elapsed time. Keep fresh author trials separate from replays.

#### Experimental imports across web frameworks

Study components from any web framework or standard JavaScript against one framework-independent typed contract. Aiv should render the HTML on the server and ship only the behavior and assets the page needs. Keep npm optional. Reject an import explicitly if the contract cannot be preserved. The goal is to test whether a bounded profile transfers across ecosystems. General compatibility is neither promised nor required for release.

Freeze the profile and acceptance cases before revealing a pinned component from a third ecosystem, Svelte. Derive behavior without package-specific rules. Compare keyboard actions, focus, accessible names, roles and states, ordered event traces and the submitted form field name and value with the original. Reaching the same state with an extra click must fail. Reject undeclared effects and require a fresh review after a version change.

Measure build time, dependencies and build downloads separately from bytes transferred to the browser. Report the incremental cost when the page already shares some of the code.

### Parallel service research

Use synthetic data and freeze the expected outcomes in independent Aiv tests.

#### Find projects and move a resource

Extend [key listing](collection.md) with typed filters to find aggregate roots such as projects. Restrict candidates and filter fields to what the caller may read. Vary hidden data and require identical results, ordering, counts and page boundaries.

A [batch of children](records.md#atomic-batches) belongs to one project. Try moving a resource between two projects and reserving the last destination slot atomically on one PostgreSQL primary. Lock both roots in key order and recheck each permission and expected revision. Race two moves, revoke one grant and inject failure after the first write in separate runs. Readers using one snapshot must see either the entire move or none of it. [Retry the whole transaction](https://www.postgresql.org/docs/current/mvcc-serialization-failure-handling.html) on serialization failure. If the reply is lost, replay the same request and require the original receipt without reserving twice.

#### Search encrypted text

Study full-text search separately from typed filters. Keep content encrypted at rest. On the trusted Aiv server, restrict candidates by access before decrypting only the fields the caller may read. Compare a scan with an ephemeral in-memory positional index partitioned by access scope and projection. Keep plaintext terms out of SQL and persistent storage. Use [GIN](https://www.postgresql.org/docs/current/textsearch-indexes.html) only as a separate plaintext reference. Never enable [`Exp`](access.md) implicitly.

Compare an optional [PostgreSQL extension](https://www.postgresql.org/docs/current/extend-extensions.html) with equivalent parameterized SQL for batch reads of opaque, versioned index pages. The extension would fetch encrypted pages. Only Aiv would decrypt and search them. Have Aiv verify coverage and freshness against authorized revisions and fall back to a scan on gaps or stale pages. Preserve the extension-free path for managed databases. Compare exact terms, phrases, prefixes, relevance, pagination and counts against the scan. After revocation or deletion, repeat with an old cursor and check for leaks. Measure accuracy, end-to-end p50, p95 and p99 latency, memory, update and rebuild costs before accepting a dependency.

#### Protect confidential fields and audit access

The [entity projection](storage.md#entity-projections) records `PII` and omits the value from SQL. The separate [protected email profile](storage.md#owner-only-email-replies) returns the address to its verified owner over a private pipe. Elsewhere, code can copy an [actor reference](records.md#actor-and-time) into a visible string.

Test a service that requires encryption, verified consent and a durable access record for each protected operation. Deny use, search and disclosure by default. Bind each authorization to the authenticated principal, operation, purpose, record and destination. An agent may propose the contract. Only an independent operator may activate it. Reject changes that weaken the classification without review, even when the SQL stays identical.

Log approvals and denials with the time, policy revision, purpose, field and opaque record reference. Identify the executing service and any principal it represents. Record the authenticated reader or mark the identity unknown if authentication fails. Omit values and search terms. Require a durable entry before the host decrypts and another before it releases data to a named channel. Record each attempt and its outcome separately. Delivery cannot establish that a person read the data. Give the history separate custody and revocable read permissions. Audit reads of the history itself.

Send a verification message to a synthetic owner through a fake mailer. Expect one delivery and a generic acknowledgement. Drop the mailer's reply and require an unknown outcome. In separate runs, revoke access after the host read or interrupt the audit write. Require zero deliveries in both.

Measure the ordinary path before and after the change on the same workload. Require unchanged database round trips and no reproducible regression in throughput or tail latency. On the protected path, measure the cost of each safeguard separately. Accept only unavoidable overhead tied to a required guarantee.

#### Limit exposure after a compromise

Deny access by default for people, agents and services. Run isolated trials with synthetic records. Give each actor only the permissions needed for one operation.

- **Account or session.** A stolen session may still exercise valid grants. Require independent confirmation for sensitive releases. Check that another account's records stay private and that revocation blocks the next request.
- **Database.** Test direct SQL, a restored backup and a [superuser exempt from row policies](https://www.postgresql.org/docs/current/ddl-rowsecurity.html). Keep keys outside PostgreSQL and exclude plaintext copies from tables and indexes. Record visible metadata, including sizes and revisions.
- **Independent evidence.** Aiv alone cannot observe direct SQL or reads of a stolen copy. Correlate independent database access, export and key use records by opaque IDs. Exclude values and query text. Restore an older backup and require [external checkpoints](storage.md#generated-postgresql-policies-and-audit) to reveal the rollback before reopening access.
- **Application server.** [Today a host holding the key can read the record](access.md#limits-of-trust). Test a separate service that holds the keys, independently verifies a short-lived, revocable grant for the exact operation, record and destination, and delivers directly to the approved channel. Require a compromised application to receive only an acknowledgement and have no authority over audit history. Compromise of the key service or recipient remains a risk.

#### Resolve an uncertain payment

**Capability.** A service outside our control can fail to answer. The program must keep that outcome apart from a confirmed failure and decide what it means. The payment below is one example of it. [Outbound calls](outbound.md) build the general part: a call returns `Answered`, `Refused`, `Unsent` or `Unknown`, the compiler keeps `Unknown` visible, and a delivery is sent once. During a delivery the program's operations and its entry's vote run in [a process without the credentials](outbound.md#keep-the-program-away-from-the-credentials). That process checks its modules against a short list of permitted calls before it loads them. A console program with outbound calls and every transaction host pass a similar check before they are built. One project can [serve people and have a queue](outbound.md#serve-people-and-send-from-one-project). The queue can hold [several calls](outbound.md#several-calls-in-one-queue). An answer can [lead to the next call](outbound.md#follow-an-answer-to-its-end) up to an approved number. A new queue [refuses to forget](outbound.md#replace-a-queue) an open delivery. The operator starts each pass. Next, a provider that asks to wait. Inbound events, duplicates out of order and key expiry are still open.

Drop the reply after a successful charge and reconcile through verified webhooks. Deliver duplicate events out of order. Require the host to deduplicate them and preserve confirmed outcomes. Verify a single charge. Escalate unresolved payments for review if the key expires or the [provider’s retry guarantees](https://docs.stripe.com/error-low-level) are insufficient.

#### Restrict outbound HTTPS

`aivk check` compares the declaration with [recorded provider replies](outbound.md#compare-the-declaration-with-recorded-replies) before anything is deployed. [Every command that judges, builds or sends from the project](outbound.md#one-verdict-for-every-command) refuses a tree whose samples fail, and a declared field needs a sample that fills it. The manifest states each approved sample file, and the report names the calls without a sample. Still open: require a sample for every declared call and status, and try N104 with a fresh author.

[Contracts](contracts.md) test a stricter form of the same item. The Kit records the replies, and a signature from outside the repository covers the declaration and the program. Exit test: a fresh author reaches a first accepted destination in at most two checks, an approver finds a planted change from the review alone, and no tree without an approval sends. In the [trial with outside services](evidence.md#nine-authors-and-three-outside-services) three approvers refused nine planted changes and the Kit built no project without an approval. The first part is not shown: the three authors ran five to seven checks, and one or two of them failed. The changes were blunt, so the next trial hides one inside a recorded reply and lets an author argue for it. Next: remember the newest approval in the queue's database and let a contract state a bound on an `Int` input. A contract can describe [replies with changing keys or several shapes](contracts.md#replies-with-changing-keys-or-several-shapes) and what happens to [one item that does not match](contracts.md#one-item-that-does-not-fit). Next there: request bodies with several shapes, optional inputs, and waiting and repeating as a policy of the contract.

**Combined trial.** Find a project by text, commit the move and payment intent together, then lose the payment reply. Restart and reconcile through the test double. Check one reservation, one receipt and one charge in the [recovery](#0-4-0-concurrency-and-recovery) and [adapter](#adapters-and-deployment) trials.

### Existing evidence and open experiments

**Patterns that OTP refuses in silence.** `matches` answers `False` for every text if a pattern is malformed, recursive or sets its own memory limit, and for a text over 2,048 bytes with [some other forms](arm64.md#time-of-one-match). The author does not learn it. A literal can be refused at build time, as ARM64 does with `N005`. Open and not built. The exit test is a project with one literal of each kind that fails `aivk check` with the place and the reason, and no refusal of a pattern that works.

**Open grammar trial.** Three authors who had never seen Aiv wrote a program in the [syntax of Aiv](reference.md#functions-and-decisions), and three wrote it in that of dev.3. [All six were accepted](evidence.md#nine-authors-and-three-outside-services). That trial changed more than the spellings between its arms, so it does not compare the two syntaxes. Six authors of the present syntax wrote 219 function headers and no colon after a name, [three of them](evidence.md#three-more-authors-outside-the-repository) without a note that named that mistake. Give the same hidden edits to authors who use this Kit and to authors who use [dev.3](https://github.com/adnumaro/aivlang/releases/tag/v0.3.0-dev.3). Keep the project, author model, reviewer and behavioral oracle fixed apart from the required spellings. Track the first attempt, repair count, input and output tokens and authority violations separately. If authors do worse, change the syntax that failed.

Evaluate [pipe templates](reference.md#pipe-templates) separately. Include typed integer suffixes, reordered inputs with visible effects, tuple paths and literal data from worker requests. Compare the first submission, time to repair and semantic errors against an executable baseline. A shorter source example alone cannot establish a reduction in model cost.

**Two-stage trial.** The [trial](../../bench/revision/README.md) checked 810 initial decisions and 2,430 revised decisions against an independent Aiv oracle. An explicit handoff gave a second author context the first submission. The next trial should carry one unseen change from the request through the running service and independent acceptance. The [0.2.0 evidence](release.md) remains pinned to the original build.

The [permission checks](advice.md#keep-a-quorum-change-in-scope) distinguish five proposals with identical voting behavior. Separately, `just publication-check` changes the [approval threshold](publication.md) from two to three and back, revokes and restores publishing rights and checks [each inbox after reconnect](followers.md#reconnect-two-senders-for-three-chapters). These are service regressions with known fixtures.

**Finite results.** A Boolean summary can miss a change between two different outcomes on the same side of a decision. For an operation returning a closed enum, try generating a test-only equality check against each constructor, then compare the two revisions with `witness`. Keep this check outside the shipped application. Compare the number of cases, changed inputs and author cost with a direct result comparison. The existing limit of 256 combinations applies to the complete test signature. Require an independent specification to decide which changes are correct.

**Scoped edits.** [The compiler and the generator](reference.md#functions-and-decisions) share one spelling. Compare unseen tasks with fixed models, contracts and semantics. Record first-pass failures, P007 repairs and all input and output tokens. A source-token improvement alone cannot justify a new spelling.

**Open experiment.** [Six missing transformations](evidence.md#can-a-shorter-chain-hide-a-missing-step) survived ordinary String typing. Try generating ordered type obligations from an independently approved sequence. Test omissions, reordering, duplicated steps and an implementation that returns its input unchanged. A compiler cannot infer the need for a transformation from a candidate that omitted it.

The [parcel author](../../bench/web/README.md) needed six repairs to deliver a second small application. The [two-module form](web.md#start-with-two-modules) derives the entry, exports, imports and route targets. Types determine the codecs. Test generalization across independently specified domains and measure total cost. Keep the credential source, permitted fields and permitted writes explicit. Never infer a permission from the implementation that requests it.

**Decision generation.** Test the [generator](reference.md#generate-an-exact-change) on new product requests where the cost of obtaining the decisions is observable. The [cost comparison](evidence.md#decisions-without-an-author-body) must charge for the input specification.

**Inherited errors.** An [exact change list](reference.md#authorize-one-exact-change) preserves a mistake that both versions share. Test an [independently authored invariant](evidence.md#what-an-approved-change-can-miss) and a new requested change on the same operation.

**First measurement tools.** Compare [compiled decisions](evidence.md#comparing-actual-votes) in both directions. Use [the review observer](../../bench/observer/README.md) to freeze an executable before revealing case bytes. Four public cases calibrate the runner. Before scoring a change, require a witness that distinguishes the old implementation or a deliberate omission from the intended behavior. The next trial needs a new requirement, an independent observer and a separate disclosure process. Score the first submission before repairs. Classify disagreements about the requirement separately.

**Current experiment.** Distinguish an empty title from a whitespace-only title before writing a rule. The [independent cases](evidence.md#what-counts-as-text) found 16 disagreements in 36 combinations with the default rule. Explicitly rejecting blank values in both fields closed those cases. The [field comparison](advice.md#distinguish-two-policies) also separates the quorum from newly disclosed information. The exit test still needs external cases and a running deployment. An earlier writer can retain the old vote during a rollout.

**Decision.** Generate only what a reviewed requirement determines. The [review example](../../examples/review/product.toml) separates prose from explicit product choices. Before application code exists, `aivk advise` can report questionable account linking, password handling, email exposure or voting rules with a concrete case and a suggested action. These [checks](../../tools/cli/tests/advice.rs) examine declarations. They cannot certify an identity provider, password service or live deployment.

[Derivation](../../tools/cli/src/derive.rs) supports one document profile and a narrow English or Spanish quorum change. It previews the changed decision, binds the approved revision and checks the resulting files for drift. The executable change from two to three approvals preserves the earlier receipt. A digest alone cannot establish that an independent reviewer approved the interpretation.

Try the preview after `just build`. These commands require no database and write no service files. With two independent current approvals, a fresh publication changes from allowed to denied.

```sh
bin/aivk advise examples/review --strict --json
bin/aivk derive examples/review --change "Require 3 approvals."
```

For an existing operation, use `discover` to find authorized calls, `teach` for missing syntax and `ticket` for a scoped edit. The [impact experiment](impact.md) selected every function with an observed change among 32 candidate signatures in four finite comparisons. It also selected an unreachable case. Keep full verification even when the reading list shrinks. A changed policy requires broader review. Work on a partly broken tree and reliable explanations of missing context remain open.

### Ideas beyond the roadmap

The [ideas chapter](ideas.md) collects experiments that move away from objects and functions as the unit of a program. The first one [keeps every reading of a request alive](ideas.md#keep-every-reading-alive) and acts where they agree. It adds no release requirement. Run `just readings-check` at [its tag](../../bench/README.md#replay-an-old-trial) to replay its prototype. `aivk reading` [issues the task, checks each reply and compares them](ideas.md#read-a-request-before-implementing-it) without a model. Its value for an author is not measured.

### The Kit directs the agent

**Direction.** Aiv is a programming language that works directly with an agent through its Kit and compiler. Starting from an operator's requirements, they tell the agent what to implement and check what it delivers. The aim is to keep data secure and traceable and to verify the agreed contracts.

Today the steps that make a change safe live in each agent's own instructions. An agent can skip a step and nobody sees it. This line moves those steps into the Kit. The Kit issues each instruction when it applies and checks the reply. It applies principles 2 and 3 of the [design principles](principles.md). It adds no release requirement. No part of it has been measured.

The Kit already issues [one ticket per operation and checks the replies together](../../README.md#try-one-scoped-change). Study three kinds of ticket.

1. **Implement.** Name the operation, its contract and what the author may change. After a failed check or attack, issue the next ticket with the failing case, the outstanding obligation and the permitted change.
2. **Attack.** Derive attacks from the approved contract and run them against a disposable service. Act as another person. Read a field without a grant. Retry a request with different content. Refer to another project. Write from two clients at once. Use an instance that kept the previous rule. For a risk that the Kit cannot check deterministically, issue a ticket to an agent in a separate session that did not write the code. Name the points to probe. Supply credentials that work only on the disposable service.
3. **Explain.** List the facts of a change from the checked program: who can now do what, which fields each role can read and which protected values become visible. Let an agent write the report in the operator's language. Reject a report that omits a required fact or adds a claim that no fact supports.

Keep every deterministic check in the Kit. Use an agent only for the remainder. Turn each finding of an agent into a fixed Kit case. Accept a finding only as a request that the Kit can replay, with the expected and the observed result. Record an attack without findings as the attempts made, never as proof of safety. Keep record values out of every ticket, so that text found in data cannot reach an agent as an instruction. Only the Kit marks a change complete. Record the tickets, the accepted replies and the attacks in a form that the author cannot write. Build the operator's report from that record.

**Evidence so far.** On 22 December 2026 reviewers in separate sessions found 16 defects in five branches whose own tests passed. The [review record](escapes.md) sorts them into five patterns. Each one is a fixed input under [`bench/escapes`](../../bench/escapes/README.md) that any Kit can replay. Three moves that need no model found most of them by hand: say it another way, give it nothing, take away what it guards. They are a candidate for the deterministic half of the attack ticket.

**Limit.** An attack compares the service with its contract. It cannot show that the contract is the right one. The report exists so that the operator can see a wrong grant. A person still decides what the product should do. An attacker that shares code with the generator can share its blind spots. Let the attacker read only the published contract and use the public interface.

**Test.** Use one small application. Before the run, plant known defects in the host and in the contract: a skipped permission check, a disclosed field, an accepted client key and a grant to the wrong role. Count the planted defects that the Kit finds and the ones that the agent finds, separately. Give the report to a reader who is not an engineer and count the wrong grants that the reader identifies. Run a control in which the same agent follows only its own instructions on the same host. Include the attack and report sessions in the cost per accepted delivery. If the control finds as many planted defects for less, keep these steps outside the Kit.

#### What an author needs from the Kit

An author should get what it needs from the Kit and leave the documents closed. [Nine authors](evidence.md#why-the-authors-read-documents-and-not-lessons) did not: documents were 23.1 % of their input. `aivk teach` names the lessons for each kind of program, lists the functions of Aiv by module and answers the topics that it knows beside an unknown one, and `T001` and `aivk discover --name` name a module that is not imported. `A005` lists every module that a project can import. No author has worked with any of this yet.

Two changes remain for which we could count the possible gain. The column "At most" says how much of the reading of documents each one could remove. The two shares overlap.

| Change | Belongs to | At most | Counted reason |
|---|---|---|---|
| The rules of an author name the Kit alone, and no document lies in its folder | Conditions of a trial | 100 % | All nine opened the README that their rules named, and most other documents are linked from it |
| The lesson on contracts goes from the permission of a module to the finished call, and it comes before the one for a local test server | Lessons | 48.1 % | The two chapters on services. All authors had read the lessons first, so expect much less than this |

One [need without an answer](evidence.md#what-the-kit-answers-today) has no share. `aivk discover` finds a function by its types only in modules that are imported. That need grows with the number of modules of an application.

`aivk teach` does not print the rules of the syntax itself, because it would grow from 321 to about 680 tokens and save no step: an author asks for more lessons right after it. Longer diagnostics would remove little, because 94.9 % of the tokens of documents were read before an author's first attempt.

**Measure.** Give two groups the same task and Kit, one with the documents and one without. Compare accepted deliveries, failed attempts and all input, and count again what each author reads. Record each question that the Kit refused or answered with `none`. If authors without the documents deliver less often, the lessons lack something, and that record says what.

### A destination is a reader

[Private terms](terms.md#values-at-run-time) are searched in text. A private value that a program sends is not. This is the smallest version that would refuse it.

1. `print`, a trace and each outside service get a role, as a member or an editor has one in the form of a record.
2. A field without an approval for that role has a type of its own and not `String`. The type checker refuses it at the call and names the field and the missing approval. The type has to survive tuples, lists, interpolation and helpers. Three passes that [followed a value by hand](escapes.md#a-value-that-must-be-decided-cannot-be-put-inside-anything) lost it.
3. The only way out is an approval in the manifest, which is the operator's.

**What it would remove.** No [recorded case](escapes.md) for certain. None is an application that sent a private field to the wrong reader. S11 and S12 are the nearest, and there the Kit printed the value, in Rust.

**Test.** Plant a disclosed field and count how often a fresh author sends one to a log or a provider. If no author does, do not build it.

## 0.2 Authority and acceptance

Every release candidate needs the trusted pins and the live results of this section again.

**0.2.0.** The [operator](independent.md) freezes the service, evaluator and approved policy before the custodian opens the cases. A separate [blind change](../../bench/acceptance-020/README.md) tests the new refusal and its exception. Compare the signed observation and two controls in the [release record](release.md).

**Observer.** Repeat the [observer experiment](evidence.md#testing-the-observer) on an unseen change. Retain the [independent acceptance](independent.md) gate, which a public regression test cannot replace.

The [approval comparison](evidence.md#checking-both-directions-of-an-approval-change) looks in both directions. Its finite reference covers 520 voting policies. An email comparison also identifies new collection and changes of purpose. Future work must check the actual identity provider, storage and release path against those declarations.

The [source fingerprint](reference.md#which-kit-issued-a-ticket) detects a change of Kit inputs under the same package version. An independent release path must still identify the exact compiler, deployed program and approving authority. The compiler cannot attest to its own trustworthiness.

**Decision.** Keep the application vote pure. A trusted host owns the proposed record, the live authorization check and the write. [Nominal resources](../../tools/cli/tests/resources.rs) distinguish stores. A [protected access contract](../../tools/cli/src/access.rs) binds the publication field and read roles to a typed record. SQL visibility requires its own approval. The separate [protected email entry](../../tools/cli/tests/privacy.rs) restricts how a stored address can be released. General information flow after arbitrary decryption remains open.

The original [publication requirements](specification.md) still govern the test.

| Requirement | Evidence in the current design | Scope and limitations |
|---|---|---|
| PUB-01 · Current approvals | The [host](../../packages/server/access.hrl) checks the revision, intersects distinct reviewers with active editors and excludes both the stored author and the current owner. The [HTTP tests](../../tools/cli/tests/access_postgres.rs) cover transfer, staged file changes and both orders of [local activation](access.md#activate-a-directory) against a transaction. | [Online issuance](issuer.md) orders revocation against transactions on one primary. Identity proofing is the operator’s responsibility. |
| PUB-02 · One publication | The host derives the published value from the stored draft. Only the same currently authorized subject can replay a receipt, including after a quorum change. [Independent observations](../../tools/cli/tests/intent.rs) distinguish replay from another write. | [Race two editors](publication.md) on independent listeners sharing a primary, including both policy orders and a lost reply. Recovery still requires a valid identity. |
| PUB-03 · Recoverable work | The authenticated commit is itself the source of [pending work](dispatch.md). A later scan can recover it. | [Per-follower delivery](followers.md) covers durable in-app notices, opt-out and replay. Reading the notice and external channels are separate. |

**Exit test.** Put the issuer, approved policy and acceptance cases outside the author's write access. Reject omitted writes, a substituted target, widened authority and false success after denial. Accept equivalent policy representations within the declared comparison. If a valid receipt and the observed history disagree, stop delivery and preserve the discrepancy for review.

## Types and lifetimes

**Obligations from a contract.** Before extending the local checker, test whether an operation contract can generate the obligations of the [dispatcher](dispatch.md#transfer-and-recovery-under-load) for a second resource with different cancellation rules.

**Delegation.** Passing a [handle](protocol.md#move-a-handle) to another function needs proof that every path in the callee consumes exactly the transferred authority.

**Decision.** Keep [single-use votes and view requests](protocol.md) optional. The local checker rejects a second vote, a borrowed handle escaping through a closure and an old request applied to a reopened view. Correct cancellations and matched replies run on BEAM. A named callback appears on the operation card without satisfying a requirement to call it directly.

The original [controls](../../tools/cli/tests/protocol.rs) expose a safe pattern that the checker rejects, delegating a final vote. The direct vote costs 54 source tokens against 42 without the protocol. In one debug run the median check took 13.83 ms against 10.16. A supplied current generation still needs a trustworthy owner.

**Exit test.** Repeat valid and invalid transfers on unseen code. Apply a delayed reply already waiting when the view closed. Require the current owner to check freshness at application time. Expand the type system only when a measured reduction in escaped errors warrants the added rejections, compilation time and author effort.

## Adapters and deployment

**Narrow updates.** In the single-record web profile, the [inventory change](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/web/stock.md) requires the owner to supply every protected field on an update. A smaller request should name the operation, include the expected version and carry only the fields it can change. Bind the operation and its exact input to the authenticated receipt. Keep the existing host in charge of all unchanged values. Exercise collisions between an old replacement and a new command, including identical final states, and close alternate update paths before granting a narrower role.

**Web baselines.** Compare the next two changes to the [task service](web.md) against [Phoenix routing](https://hexdocs.pm/phoenix/routing.html) and [Wisp on Mist](https://hexdocs.pm/wisp/wisp/wisp_mist.html) using the same product cases. Count the code and operational setup outside the language too.

1. In the single-record web profile, let an authorized editor finish a task without reading or resending its private fields. Start with a declared transition, a pure predicate, a host-owned copy and a receipt bound to the exact operation, actor, inputs and revision. Reject changes outside the one authorized field and verify replay through an upgrade. This needs a reviewed change to the stored intent.
2. The [collection route](collection.md) lists keys within one family. [HTTPS](transport.md) accepts a private deployment file. Add related resource families and test how joins, counts and cursors behave under revocation. Stress restart, concurrent writes and permission changes across instances. Deletion, secret provisioning, certificate renewal, monitoring and deployment failover remain separate work.

**Decision.** Continue pre-1.0 work on the existing BEAM and PostgreSQL boundary. Local authenticated HTTP, [mandatory encryption settings](../../tools/cli/tests/storage_policy.rs), [changes of the key](../../tools/cli/tests/native_host.rs) and [transport measurements](../../bench/postgres/combined.json) cover parts of this milestone. A [logical restore](../../bench/postgres/restore.sh) recovered a receipt in a second database on the same cluster. The [native experiment](native.md) covers a pure integer transfer. It does not establish an application speedup.

**Exit test.** Change a provider or storage format while old and new clients overlap. Preserve each guarantee or block rollout with a specific incompatibility. Rehearse independent restoration of keys, identities, source and inbox together. Exercise interrupted migration, rollback and cluster failover. Test non-local clients with authenticated transport and bounded revocation. Measure latency percentiles, memory, copying, blocking, cancellation and tracing against a matched reference. Keep native calls isolated until equivalent checks hold across their boundary.

## Later 0.x work

[Types and lifetimes](#types-and-lifetimes) and [adapters and deployment](#adapters-and-deployment) have no version yet.

Version the language specification, format compatibility rules, dependency resolution, diagnostics and reproducible packages. A new request and an update to an existing application must each survive independent review, authorized deployment, observation and recovery. An incompatible request should surface the product decision it requires before any write.

**No deprecation after 1.0.0.** This is an intention, and nothing of it is built. A model that learned one version of Aiv keeps writing that version after the language has changed. So a version after 1.0.0 does not deprecate a form of an earlier one. The compiler accepts the older form when it is clear what it means, and `aivk build` rewrites it in the syntax of the newest version, as it [corrects a mistake](../guide/pages/repairing-a-project.md#what-the-kit-corrects-itself) today. For a form that the Kit cannot rewrite, its message teaches the new one. A source file keeps one syntax, the newest. Each correction is a separate rule outside the core of the compiler, and the compiler does not keep every old form for ever. Before 1.0.0 a project of an earlier version is refused until somebody rewrites it. From 1.0.0 the Kit also brings a form in `contracts/` of an earlier stable version up to date by itself.

## What would change the investment

Two local trials used synthetic data for a small bilingual publication service and a larger graph editor. Both exercised versioned publication and authorization. The graph trial also highlighted the cost of translating nested variants into the narrower [storage types](../../tools/cli/tests/typed_records.rs). The trial applications are outside this repository. Treat these observations as design feedback until independently reproducible application tests cover the same workflows.

The [earlier author data](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/discovery/results.json) show why a smaller prompt is insufficient. On one sorter, a type query led to two correct Aiv edits in three attempts. A complete inventory led to three. Go with equivalent helpers also delivered three at lower visible token cost. These were small samples without complete provider billing.

1. Freeze a small service and a larger application with interacting rules. Protect independent cases and capture the agent's prediction before revealing the change. Compare Aiv with an established language using equivalent helpers and the same host. Include a control that isolates what the compiler adds.
2. Hold model, effort, authority, repair budget and workload constant within each comparison. Count failures, setup, lessons, tool traffic, billed usage and elapsed time per accepted delivery. Report zero deliveries explicitly. Record clarifications, unintended behavior, false rejections, operational incidents and time to recovery.
3. Set acceptance and cost limits before authoring. A critical escaped violation rules out the corresponding guarantee. Keep a language feature when it removes a required failure or lowers total delivery cost at matched quality. If a library and the same host do as well for less, move the mechanism there. Use the [research controls](innovation.md) to challenge that decision on new cases.
