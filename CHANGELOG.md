# Aiv changelog

This is the canonical version history for the language, compiler, Kit and runtime. See the [current guide](docs/research/current.md) for supported commands and limits. Each earlier entry describes its own snapshot. The [evidence index](docs/research/changelog.md) explains how to trace a change to its original tests.

## Unreleased

- If you leave a kind with `aivk grants --leave`, the database now keeps its type and the answers to [whom its records are about](docs/guide/pages/access-and-roles.md#another-answer). If the kind comes back with another answer, `aivk grants` stops with `P460`, as for every other kind. Before, it activated the forms. An erasure then ended well and missed what had been stored before, and with the former answer everybody could have read it again.
- If an earlier version left a kind, `aivk grants` refuses it with `P460` when it comes back, because nothing says any more whom its records are about. Give the kind another name.
- Before you activate anything, `aivk grants` now also says how many records everybody sees again when a kind that you had left comes back, and with `--leave` how many nobody gets any more. Before, it said in both cases that nobody without a role sees another record than before.
- `aivk audit --deep` names every version in which a field lies under another answer than the one of its kind. Run it if a kind that you had left is active again. To put such versions right, give the form another answer and run `aivk migrate --about`. Then give it the right one, run the command again and activate the forms.
- **A site that passed can now fail.** A text needs a [contrast of 4.5:1](docs/guide/pages/aiv-toml.md#the-contrast-of-a-text) with the color behind it. A declared pair with less gives `H015`, also for a dark theme and in `aivk build`. A text that Chromium measures with less gives `Y025`, except on a button that is out of use. Before, only equal colors failed. Write the shade that the message names. If a design that was made elsewhere has such a pair, whoever owns it can name the pair in `low_contrast` under `[design]` in `aiv.toml`, or ask for another number with `contrast`. `aivk check` prints what `aiv.toml` accepts. Where the styles do not say what is behind a text, such as in a box with a shadow, over a gradient or in a translucent part, the Kit [measures it in pictures](docs/guide/pages/judging-a-page.md#text-and-background-colors) that Chromium takes of the page. Before, such a text was skipped. In Ebb Press 216 texts were. Only the link that shows when it gets the focus still is, once in each view.
- **Check both themes.** A look with a second pair from `colors.dark` changes colors when the browser asks for a dark theme. Other looks keep their original pair. If a stylesheet says anything for a dark theme, [`aivk check`](docs/guide/pages/judging-a-page.md#text-and-background-colors) measures each page for it as well. If a rule of a design or of its page is about a dark theme, or either changes for one, [`aivk compare`](docs/guide/pages/comparing-with-a-design.md#what-it-presses) goes through both again. Before, neither looked, so a lost dark side counted as the same.
- **Say the rest with `Css`.** A look takes [any other declaration](docs/guide/modules/aiv-style.md#any-other-declaration) as a stylesheet has it: `Css("gap: 12px; padding: 0 24px")`. A text that could leave its rule gives `H015`. If Chromium draws the pages, `aivk check` names a declaration that the browser does not understand with `Y030`. If you match every `Style` value, add cases for `Css` and `When`.
- **Say states and screens with `When`.** A look takes [more styles under a condition](docs/guide/modules/aiv-style.md#states-and-screens): `When(":hover", [On(deep)])`, `When("::before", [...])` or `When("@media (max-width: 40rem)", [...])`. The Kit measures a pair of colors there without a browser, also for a state that no picture shows, and asks no contrast of one in `When(":disabled", [...])`. `Y030` names a condition that Chromium does not understand. In `look.css` the rule for a dark theme now stands right behind the one of its look.
- **Say fonts and movement in Aiv.** [`Face` and `Moves`](docs/guide/modules/aiv-style.md#fonts-and-movement) take a font file of `static/` and the steps of an animation: `Moves("200ms ease-out", [#("from", [Css("opacity: 0")])])`. Whoever asks the browser for less motion sees no movement. If you match every `Style` value, add cases for them.

## 0.3.1-dev.7

- Fixed a regression in dev.5 that could stop `aivk grants --expect` from closing a service or activating forms during the [history walk of an erasure](docs/guide/pages/erasing-a-person.md#the-end). The short write batches still check the contract.
- `aivk people erase` now follows the active forms when it encrypts old versions again. From a project whose forms were not active, it could show everybody what lies in a record that the active forms hide. Now it leaves the versions of such a record and reports `P469`. Run it again with [the project whose forms are active](docs/guide/pages/erasing-a-person.md#the-end), and give your timer that project whenever you activate other forms.
- `aivk grants` with stricter forms now also hides what lies in a record if the erasure of somebody with a part in it has not ended. Before, that waited for the end of the erasure.
- `aivk grants` now also corrects the records of a kind that you had [left](docs/guide/pages/several-kinds.md#when-a-type-changes) and that comes back. Before, a stricter `public.when` did not count for the records that were there, so everybody could still see what lies in one that it hides.
- `aivk migrate --about` works out who may see the records with the forms of its project, and now it notes that. Before, if you activated other forms afterwards, the records kept what those of the migration said, and everybody could see what lies in a record that the active forms hide.

### Upgrading an existing service

Installing the Kit alone does not recalculate existing records. If an earlier Kit erased data, ran `migrate --about` with different forms or brought back a kind after `--leave`, keep the affected service stopped while you check its records.

1. Use the project with the active forms. Finish pending erasures and run `aivk audit PROJECT --postgres NAME --deep --active`. The comparison of names and visibility skips kinds with both `name.field=none` and `public.when=none`, and can skip records during erasure. Review previously returned kinds even if the audit reports no problem.
2. Check names and visibility against the intended rules on an isolated copy. A [change to a valid rule](docs/guide/pages/several-kinds.md#when-the-forms-change) makes activation recalculate the records. Preview each change with `aivk grants` before using its `--expect` number. Where the kind permits it, activate a different `public.when` or `name.field` and then restore and activate the intended forms. Some kinds have no suitable state or name field. Keep the service stopped if you cannot verify a correction.
3. Keep all service instances stopped between activations. Repeat the audit with the intended forms and check the affected names and visibility before restarting.

## 0.3.1-dev.6

- The service and `aivk migrate` now name an unsupported [storage format](docs/guide/pages/storage-keys-and-audit.md#inspecting-the-storage-format). A migration refused for that reason before any write reports `P404`. An unconfirmed commit still reports `P405`.

- **Changed syntax.** A declared [effect list](docs/guide/pages/effects.md) stands right after the function name, before the parameters: `greeting!Print name`, no longer `greeting name!Print`. **To upgrade**, run `aivk build` on each project. It moves every list to the name and [says what it rewrote](docs/guide/pages/repairing-a-project.md#what-the-kit-corrects-itself). Definitions without parameters such as `main!Print` and module grants stay as they are. A file that somebody signed stays as it was signed and still builds. It needs a new signature only after somebody changes it.
- The Kit accepts an effect list between two parameters, after the last one or behind a space, and several lists in one header. `aivk check` and `aivk run` go on with the corrected header, and `aivk build` writes it.
- A call that repeats the effect, as in `greeting!Print("Ada")`, is accepted too, and `aivk build` leaves `greeting("Ada")`. With several effects in the call, `P003` names the change and the author makes it.
- `P003` asks when `who!Print Person` could name a second effect or the type of `who`, and refuses an effect inside a type.
- The report of a build names each reason when one module had several kinds of header to correct. It gave only the first one before.
- The [base theme](docs/guide/pages/a-base-theme.md) gives a site a starting palette, spacing, panels, a wrapping row, a grid and a style for actions. Copy two folders from [Walks from the mill](examples/theme). The site keeps its own `Look` and `dress`. Existing projects need no change.
- The [navigation bar](docs/guide/pages/a-base-theme.md#a-row-of-links) marks the current link in words and with `aria-current`. The application supplies the labels and destinations.
- The [table](docs/guide/pages/a-base-theme.md#compare-fares-in-a-table) takes a caption, column headings, named rows and a message to show when there are no rows. Use the new `Scroll` style on its surrounding block so a wide table can scroll inside a narrow page. If you match every `Style` value, add a case for `Scroll`.
- A [status label](docs/guide/pages/a-base-theme.md#show-a-result-in-words) shows a static result in words. The application supplies the text, look and colors. Empty text draws no label.
- A [ferry site](bench/pages/ferry) combines the navigation bar, scrollable table and static labels. Changing only the brand module changes the generated stylesheet and the layout at 768 CSS pixels.

## 0.3.1-dev.5

**Breaking storage change.** New PostgreSQL transaction namespaces use Kit storage format 1. This number describes the Kit's tables. The application defines the shape of its records separately. The Kit refuses other numbers and unnumbered namespaces, including those from 0.3.0 and 0.3.1-dev.4, without changing them.

**Before upgrading**, keep each old database, its backups and the Kit that wrote it. There is no migration to format 1. Choose a fresh namespace for new data and rebuild services with the matching Kit.

In a PostgreSQL test, the 0.3.1-dev.4 reader refused to open a format 1 namespace while the new service was running. The stored rows were unchanged.

- Read the [declared storage format](docs/guide/pages/storage-keys-and-audit.md#inspecting-the-storage-format) with `aivk audit PROJECT --postgres NAME --format-only --json`. It reads the PostgreSQL catalog with the service login, without the root key. `declared_storage_format` is the declared number or `null` for an unnumbered table. A successful read says nothing about compatibility or the contents of the rows.
- With several primaries, run the command once per primary. It refuses a standby replica in this configuration. `requested_shard` repeats your choice of `AIV_SHARD`. Use a full audit to verify which primary answered.
- Update scripts that compare complete JSON reports. The server Kit adds `required_storage_format` to `inspect --json` for transaction services. A successful deployment and a full `audit --json` report `storage_format`.
- Each service checks the format on every primary at startup. Each request compares a binding that includes the expected number. A running service does not reread the declaration for each request. When two first deployments both see the same name free, one creates the namespace and the other must retry against the installed tables and keys.
- With people in the database, keep the same PostgreSQL session for the deployment connection throughout `aivk grants --expect` when activating forms that change the names or visibility of stored records.
- The Kit no longer imports experimental plaintext history with `aivk migrate --import-v1`. A name in that history still blocks deployment. The options `--from` and `--about` retain their existing purpose.

## 0.3.1-dev.4

A page can filter a list, display an inline SVG and let a visitor fill in, reset and print a local form without application JavaScript. **Before upgrading from dev.3**, run `aivk check --browser` and repeat any `aivk compare` checks. A comparison that previously passed may now report missing states or differences in a form.

A page can have [one local checkbox](docs/guide/modules/aiv-html.md#toggle) outside a form. Give the box its own ID, a target ID and a visible label. The open page has the checked state until it loads again. A site's CSS can use it without a form submission or application script.

- The server Kit tries Chromium on a sample with a local checkbox even without a stylesheet. It checks both states. A browser finding fails the check. Install Chromium and use `--browser` to require both visits. The automatic check can skip them without Chromium. A missing target or a second toggle gives `Y028`.
- [Harbour](bench/pages/harbour/README.md) can hide search summaries. [Ebb Press](bench/pages/ebb/README.md) can show only workshops with places.
- [Three delivery trials](bench/pages/state-delivery/README.md) compare requests, prefetch and keeping both states on the page. A separate [browser experiment](bench/pages/browser-function/README.md) exercises a pure compiled decision. The Kit does not run that experiment in applications.
- [Docs](docs/guide/README.md) replaces the standalone product book and language tour. Use `just guide` for local pages, `just docs-check` for the examples and research index, and `just docs` for a checked publication. Remove the two HTML downloads, their digests and tour replays from release scripts. Earlier results remain in their tagged sources.
- [`html.inline`](docs/guide/modules/aiv-html.md#inline) puts the drawing of an SVG file of `static/` into the page itself. The Kit checks the file against a closed list and writes it anew with ids of its own. A script, an event, a link, an animation, a part of a page, another file, a text or anything that the list does not have gives `H016`. So do masks, clips, patterns and filters that make a browser draw more than 10,000 parts, or that use themselves. What no attribute can say goes into `/drawing.css`, which the page loads by itself. A drawing changes nothing in the policy of the host.
- [`html.local_form`](docs/guide/pages/what-stays-in-the-browser.md) is a form that stays in the browser. It has no address, no Aiv code gets its fields, and the browser refuses an empty or wrong one. The words of each mistake are tied to their field. `html.reset` restores its initial values. A local form in a dialog or a field without words gives `Y029`. So does a request in one of the four states that `aivk check --browser` tries. A stylesheet that loads a file for another state of a field can still [tell the site something](docs/guide/pages/what-stays-in-the-browser.md#what-the-site-can-still-learn) about it. A page with a local form gets the script and the policy of a page with a form.
- [`html.fieldset`](docs/guide/modules/aiv-html.md#fieldset) and `html.legend` give some fields of any form a title that shows. [`html.named_by`](docs/guide/modules/aiv-html.md#named-by) names a section, article, form, page header or page footer using the text of one element, usually a heading.
- [`aivk compare`](docs/guide/pages/comparing-with-a-design.md) counts the pictures that the design has. A picture that the page does not reach is not the same, so a page that fails early no longer gets a smaller total. Beside the number stands each reason with its pictures, and `causes` in the JSON report. The command also fills in each form of the design with a text field, badly and well, clears it and prints it. If a form of the design stays in the browser, another address on the page is a finding, and so is a request that the design does not make.
- `aivk check` in Chromium fills in each local form. It refuses an `html.toggle` whose two states draw the same page, or that a press hides. A rule that waits for paper, another width or the mouse is no finding. A toggle whose target holds the box itself gives `Y028` also without a browser.
- [What stays in the browser](docs/guide/pages/what-stays-in-the-browser.md) says when something is a field of the page, an act or a part of the browser alone. The state of a toggle is gone when the page loads again.
- [Ebb Press](bench/pages/ebb/README.md) has the print, the slips and the words of its design. Each of the four comparisons matched 132 of 132 pictures in Chromium at 390 and 1440 CSS pixels. The comparisons use the [documented color tolerance](docs/guide/pages/comparing-with-a-design.md#what-counts-as-the-same). The original handoff did not record the designer’s brief, model or prompt.

A drawing keeps a single dimension and sizes such as `1em`. Move conditional SVG styles to the page stylesheet before inlining. The Kit now checks that a local field has its own control and a link to its error text, even when it starts with a value. A reset button needs a name. Use one unique ID without spaces in `html.named_by`.

**Upgrade steps.**

1. Give an `html.toggle` a rule that shows a difference, or take it out. If its target holds the box, name a part beside the box.
2. If a script reads the last line of `aivk compare` or `states` in its report, expect a larger total. A comparison that passed can now fail on a form that prints, clears or shows a mistake in another way.
3. If the design shows something after a press that leaves the page of an equation, name the page after it, as `'Main > Save'=site.saved`. Before, the command only listed such a press.
4. If `static/` has a `drawing.css` and a drawing of the site needs one, give the file another name.
5. The lines `form`, `article`, `banner` and `contentinfo` of a [case](docs/guide/pages/cases-of-a-page.md) can have a name now. A line such as `no form Rename` was refused and is accepted.

## 0.3.1-dev.3

This development build follows 0.3.1-dev.2. The stable release is still 0.3.0. **Before upgrading a site**, check it with Chromium. The server Kit now tries to render styled pages by default. A browser finding fails `aivk check`. The same project can pass on a machine without Chromium. Use `--browser` for a fresh, required check in CI or `--no-browser` to skip rendering. Drawing many views can make the first run slower. The automatic check caches a successful judgment separately from complete measurements when it can identify the browser executable.

- Write [a site's styles](docs/guide/modules/aiv-style.md) in Aiv. A finite `Look` and a function describe each part. The Kit writes `/look.css` and measures declared text and background colors, including a dark pair only when requested. Identical colors in any declared pair give `H015`, including an unused dark pair. A site with this contract needs the file name free at the root of `static/`.
- Use [`html.look`](docs/guide/modules/aiv-html.md#look) for one look on a part. The page must load the generated stylesheet, directly or through an import before style rules. Each look in use needs a nonempty row. A static build also checks that each page using a look loads the sheet. Controls with a nonempty look inherit the surrounding font. Links inside a colored part inherit the text color unless a look or custom rule sets their own. `html.class` and `html.stylesheet` remain available. The [recipe](examples/looks) changes its colors and layout in one Aiv module. [Plain](docs/guide/pages/typed-styles.md) remains an example with handwritten CSS.
- Place [a form alert](docs/guide/modules/aiv-html.md#form-error) or [a page message](docs/guide/modules/aiv-html.md#page-message) in the page returned by the service. Missing or repeated positions keep one message at the start. A reply can reopen a closed section and a menu can stay open to show its confirmation. A warning the browser shows on its own after a lost reply keeps its existing position.
- A [class](docs/guide/pages/html-pages.md#attributes) mentioned only in empty CSS rules gives `H009`. Add a declaration or remove the class. A rule for a descendant can still count. A class supplied only by a late or nested `@import` in your own CSS can now fail with `H009` where dev.2 accepted it. Move the import to the top level, before style rules.
- Use [`aivk check --browser`](docs/guide/pages/judging-a-page.md#text-and-background-colors) to require Chromium. The check follows transparent boxes to a solid background, including the default white page. Identical measured text and background colors give `Y025`. The report includes opaque sRGB mixtures and shows other measured ratios without imposing a general cutoff. It counts skipped text separately. Generated styles are available to both the check and the design comparison.
- A document that scrolls horizontally at 320, 390, 768 or 1440 CSS pixels gives [`Y026`](docs/guide/pages/judging-a-page.md#page-width). Content clipped by the viewport can still be hidden. A keyboard sample can report focus off screen or a link that stays clipped to a single pixel with [`Y027`](docs/guide/pages/judging-a-page.md#keyboard-focus). The Kit reports trials with longer text and the space available at 200% separately. Use `--json` for every view.
- The [Ebb Press trial](bench/pages/ebb/README.md) compares a supplied design and a later change with an Aiv implementation. Neither version matched the design in any of nine views. The local filter and a printable form that needs no service are still missing.
- Run independent test groups concurrently, reuse generated modules in isolated PostgreSQL tests and bound waits for service startup. The [test settings](docs/research/workspace.md#running-tests) describe the worker limits and the serial option. Install Bash, jq and Chromium or Google Chrome for the round checks. Both the local and GitHub checks include regressions for rendered pages and form replies. The guide checks the exit status of each command block.

## 0.3.1-dev.2

This development build follows 0.3.1-dev.1. Before upgrading a site, review its form controls and styles. The stable release is still 0.3.0.

- Build a [form field](docs/guide/pages/forms-and-acts.md#the-parts-of-a-field) from its control, label, hint and error message. The nine controls in [`aiv/ui`](docs/guide/modules/aiv-ui.md) put those parts together in Aiv. A module that imports `aiv/html` can call them as `ui`. Rename any project module whose last name is `ui`.
- In a form, `aivk build` rewrites a standalone control to the complete field when no other part refers to it. Review the reported changes. A class, ID, language or data attribute in the control settings now goes on the control itself. Update styles that targeted its wrapper. Classes that begin with `aiv-` belong to the Kit.
- Radio buttons and groups of checkboxes take `html.choice`, which can hold text and images. A select still takes `html.option`. The judge checks where labels and hints appear. The walk compares the values of choices as well as what their labels show.
- Each choice belongs to the nearest group. A group can contain another group or a separate checkbox without taking its labels or values. The [walk](docs/guide/pages/walking-through-a-site.md) names the choice when it reports that a submitted value reveals a field. It tries one box at a time.
- [`aivk compare`](docs/guide/pages/comparing-with-a-design.md) draws a design and an Aiv page in the same local Chromium browser. It reports differences in appearance and behavior and points to the source of the affected parts. It accepts HTML, design artifacts and pictures. A service needs a sample page. Install Chromium or Google Chrome to use the command. The new codes are `Y021` to `Y024`.
- A site can copy the optional [`plain` library](docs/guide/pages/typed-styles.md) from `examples/styled`. Its Aiv types give a page rows, grids, panels, badges and actions with paired text and background colors. A page chooses the library stylesheet, its own, both or neither.
- If you copied an earlier draft of `plain`, update `static/plain/look.css`. Buttons and links with `Action` inherit the same font and line height. Removing a tone rule from this sheet now lets `aivk check` report the missing class where the page uses it.
- The site, wordmark and illustration use a rosier terracotta. The published guide uses the same palette for its notes.

## 0.3.1-dev.1

This development build follows 0.3.0. Reopen versioned forms and read each record again before editing it. The stable release is still 0.3.0.

- On a record started by an operator with `write.by=editor`, the owner and editor now get distinct version numbers. Reopen old editor forms and read the record again before changing it. A service with people in a file checks the original version on a repeated write, including a write that left the value unchanged.
- Division and remainder evaluate both operands in order. Even a pure numerator can fail before division by zero. An overflow in a guard rules out the row. JavaScript gives `Int` one zero also in lists, and a user module such as `int` can share a name with a runtime helper.
- The Kit keeps a list recursion when replacing it would change what the empty row reads, the scope of a name or how often a call runs. P007 asks for a named equation when converting an anonymous function would move a call out of the loop.
- Reopen forms that carry a record version after upgrading. They now bind the version to the record, operation, field mapping and read policy. With people in PostgreSQL, all roles skip the numbers for closed people at the end of their range. OpenAPI describes the safe integer range, the first write at version zero and receipts for unchanged values.
- The queue orders a withdrawal and the permission to send under the record lock. It now reads large backlogs and saved answers in batches.
- If a form submission loses confirmation, the browser keeps the original form and warns the person. A missing page or expired session during recovery preserves the uncertain response.
- A page or act with an unsupported recursive field gets a diagnostic. Links escape dynamic first words that name a service or the host script. Uncached permission and identity checks count towards the 32 questions of a view.
- After a failed reload, `aivk dev` checks the previous policy and the original address before reporting that the previous version is running again.
- The local HTTP listener reads the rest of the bounded request headers before rejecting a duplicate Host header. A client on Linux can read the complete 400 response when the headers arrive in parts.
- The site has a new wordmark and illustration. The [contribution guide](CONTRIBUTING.md) explains how to propose a change from a fork and run the pull request checks locally.

## 0.3.0

This is the first stable version since 0.2.0. It holds everything of the versions from 0.3.0-dev.1 to 0.3.0-dev.51, which have their own entries below, and the changes listed here. Against 0.2.0 it brings one syntax in place of four editions, contracts that somebody signs before a program calls a real service, pages and forms written in Aiv, several kinds of record in one service, and a key for each person, so that a person can be erased. The Kit does not migrate a project of 0.2.0, and a namespace that 0.2.0 deployed does not open. AI agents wrote this version. Nobody outside the project has reviewed or audited it.

- **A namespace with its people in the database that an earlier version deployed does not open any more, and no command brings its records over.** `aivk audit` says `P404` and `aivk deploy` says `P407`. One with its people in a file goes on, with its records and its numbers.

- `aivk people erase` erases a person, or a record that stands for one, from a service whose store never deletes. What is about somebody is encrypted with a key of their own, and the command destroys that key. Alone it changes nothing. It says who it is, what goes, what stays, which copies no erasure reaches and which records nobody can change afterwards. With `--expect` and the digest of its last line it begins. The [guide](docs/guide/pages/erasing-a-person.md) has the steps.

- Whoever is being erased is closed first, for the days that the form `people/service` gives in `erase_days`, 7 without one. Nobody gets anything of theirs, and `--undo` takes them back. Every command says until which moment. `--due` ends it for everybody whose days are over, and writes a line for each of them into a list. Keep that file where it does not go with the database, and never copy it together with a backup: it has to be newer than every backup that may come back.

- After a restore, `aivk people erase --from` says who of the list is there again and who else is closed, and erases the first ones again with `--expect`. `aivk audit --erased` compares the list with the tables. `--undo` takes back somebody whom the restore has closed again, and `--undo --list` does so after their days. If the list has somebody who is not erased in the tables, they come from a backup, and `--due` erases nobody.

- `backup_days` under `[postgres]` says how long the backups live, and the review of an erasure prints when the last one from before ends.

- `aivk walk` has the code `Y043`: an act copies a field about somebody into one that an erasure leaves. It is no failure. `contracts/learns/` has a line for each copy, and an erasure says it again before it begins. The walk also names a rule that refuses every change after a field went with somebody.

- If another answer to `about.whom` would put values under the key of somebody who is closed or erased, `aivk migrate --about` changes nothing. It says how many values that are and of which fields, and goes on only with `--expect` and that number.

- `aivk migrate --leaked` also takes the old keys out of the file of their table.

- While somebody is closed, the number of a version is larger by a multiple of 1,000,000,000 for whoever would read a field about them. So a form from before is refused, and nobody stores an empty field over a value. A client keeps the number in 64 bits.

- `aivk check` judges the pages of a site. A finding of `aivk judge` fails the check, so nobody has to ask for the judge. The pages of a service are judged as each person gets them, with the records of `aivk walk`. A link that leads nowhere for one of them fails the check too. A page that nobody can judge is named and fails nothing. The answer about pages without a finding stays in `~/.cache/aivk`, so a check of the same program does not judge them again. `aivk check --json` has the report in `judged`. A check of a site now needs Erlang/OTP. With 500 simple pages it took 11.5 seconds after a change, between 8.3 and 52.6 on a busy computer, and 3.3 if nothing had changed. Compiling and linking are two thirds of what the judge adds, and the check does not share them with `aivk build` yet.

- A check gets 60 pages of a kind for each person, with one record of each state first, and says how many pages it knows and has not judged. `aivk walk` still gets up to 1,000. A service with 676 records took between 13 and 20 seconds that way, and between 40 and 49 with the 1,226 pages of a walk.

- A rule that never ends no longer holds `aivk walk`. It gets the second that it has in the service, three times at most, and `Y015` names it. An operation that never ends is named too.

- `aivk bundle` and `aivk deploy` print the first finding of each kind on the pages that they walk through and how many there are. Their report has all of them in `findings`, and `aivk bundle` has `--json` for it. Only `Y042` stops them: the service itself gives somebody a field that the contracts keep from them. An approval says how many findings there are and their codes, and never stops.

- The whole repository is licensed under the [Apache License 2.0](LICENSE). The [notice](NOTICE) says that the compiler core started from Gleam, with its revision and copyright lines.

## 0.3.0-dev.51

- **A namespace with its people in the database that an earlier version deployed does not open any more, and no command brings its records over.** `aivk audit` says `P404` and `aivk deploy` says `P407`. One with its people in a file goes on, and its numbers continue where they are.

- The number of a version counts what its reader could see, in JSON, in lists, on pages, in forms and in receipts. A change of something hidden moves nobody else's number and is no reason to refuse another change. Before, the number went up with every change, so whoever read one field of a record noticed how often the rest changed. The [guide](docs/guide/pages/access-and-roles.md#the-number-of-a-version) shows the numbers of two people for one record.

- Whoever stores the same record again gets the same number.

- Where a form asks for approvals, editors have the number of the owner. So each approval is for one version and no other.

- Somebody whose token was removed, and whose browser still has the cookie, gets the pages of a visitor, and 401 for every form. The log has one line for it, with the status of the answer. From 0.3.0-dev.40 to 0.3.0-dev.50 such a browser still got the pages that ask the service for no record as if it were signed in.

- Whoever does not read a field, and may change the others, finds out only roughly how long it is.

- `just two-check` runs two services whose databases differ in one hidden datum and compares every answer. It takes about ten minutes, and a release has to call it.

## 0.3.0-dev.50

- A page can say what a design shows without words. The new [guide](docs/guide/pages/icons-and-states.md) has an example of each, `examples/pages` uses them, and `aivk teach --design` says how to write them.

  - `html.svg(16, 16, Alt("Search"), [...])` draws an icon in the page itself, from `html.shape` with the path of a drawing tool, `html.circle`, `html.rect` and `html.g`. It holds no text, no address and no script, and takes its colors and lines from the stylesheet.

  - `html.label("Rename Boat")` gives a link or a button other words for a person who hears the page. `html.current(on)` marks the chosen link of several, and `html.pressed(on)` and `html.disabled(full)` say the state of a button. The page has nothing of the act of a button that is out of use.

  - `html.group("Days", [...])` names parts that belong together. `html.output` is a text that a screen reader says when it changes. `html.progress("Berths taken", 62, 100)` is an amount. `html.placeholder` is an example in an empty field.

  - `html.data("part", taken)` gives a stylesheet a value, which a rule reads with `attr(data-part type(<number>), 0)` or finds with `[data-part]`. The name stands in the source, and names that begin with `aiv` belong to the Kit.

  - `aivk check` refuses a path of `html.shape` with a character that no path has, and points at it. A browser would leave out the rest of the drawing without a word. A path from data with such a character draws nothing.

  - `aivk judge` and `aivk walk` read all of these as Chromium does. They refuse an icon alone without words, and a label that leaves out a word that shows.

- A button opens the menu or the dialog of its own row, also if two rows do the same and say something different. From 0.3.0-dev.45 to 0.3.0-dev.49 the second button opened the first one then, and showed its text. The same happened to a record whose name is that of another one with the name of an act behind it, such as `Boat-change` beside `Boat`: its button opened nothing.

- `H009` refuses a class whose stylesheet no page loads. Until now the rule could stand in any stylesheet of `static/`. A program that names no stylesheet in `head` is refused if it has a class. `aivk judge` and `aivk walk` ask the same for each page, so they find a class of one design on a page of another. A stylesheet counts with those that it imports.

- Where `aivk walk` compares who learns a field, it looks into the button of an act too. It reports a picture or an icon of another site there, which 0.3.0-dev.47 to 0.3.0-dev.49 passed over. A button that is out of use counts as none, each `html.choose` is a button with one value, and the walk names a button by its `html.label`.

## 0.3.0-dev.49

- **A namespace that an earlier version deployed does not open any more, and no command brings its records over.** The notes say how to begin again.

- **The form of each kind of record in a service with its people in the database says whom a record is about, in `about.whom`.** The answer is `owner`, `nobody`, `itself` for a record that stands for a person without an account, such as a client, `above` for the owner of the record around it, or a field that names such a record. `FIELD.about` says it for one field. `aivk form access/KIND about.whom` lists the answers and what an erasure would take and leave with each. Where nobody but the owner reads a record, the Kit writes the answer itself. No command erases anybody yet.

- What is about a person is encrypted with a key of that person. A version of a record has a piece for each person whom it is about, and one with what is about nobody.

- Whoever signs the forms reads what an erasure would take and what stays, field by field. The approval covers that list.

- If a record names another client, what was about the former one goes, unless the request gives another value.

- With the people in the database, a person is a random number in the tables, and their name stands in one encrypted row. `aivk people rename OLD NEW PROJECT` gives somebody another name, and whoever gets the old one is somebody else. `aivk people add` says what a person has already.

- `aivk people own` hands over what was about the former owner of a record and says which fields that is. The versions from before stay with the former one.

- `aivk migrate PROJECT --postgres NAME --about` encrypts the records again after another answer to `about.whom`, and `aivk grants` says when that is needed.

- `session_minutes` in the form of the pages says how long a browser stays signed in: 12 hours to start, 400 days at most. A shorter time also ends the sessions that are older than it. The review of the forms always shows it, in words.

- `aivk grants --history` says since when somebody could read a field, and who approved it.

- `aivk walk` also shows records as an erasure leaves them.

## 0.3.0-dev.48

- **A namespace that an earlier version deployed does not open any more, and no command brings its records over.** The service does not start, and `aivk audit` says `P404`. The notes below say how to begin again.

- A service has random keys of its own. `aivk deploy` makes them and puts them into the new table `keys`, encrypted with yours. Your key encrypts that one row and nothing else. The service reads the row when it starts and never writes it.

- `aivk migrate PROJECT --postgres NAME --from previous.toml` gives a namespace another key of yours. It encrypts one row again and touches no record, so it takes the same time however many records there are, and a service that runs goes on. The new key needs a variable with another name.

- After a leak add `--leaked`. Every record, token and role is encrypted again with new keys. While the command runs nobody gets an answer, and the service has to start again with your new key. The report says what an old key still opens.

- Each value has a key of its own, by [XAES-256-GCM](https://c2sp.org/XAES-256-GCM), and belongs to its place in the tables. A version of a record is encrypted in two pieces. A list of keys opens only the first one of each, however large the records are. A text is made a little longer before it is encrypted, by less than an eighth, so its size says little.

- `actor` and `author` come from a key of the service. A list of names no longer tells who is behind one.

- The seal of a change of a role covers its time. `aivk migrate --leaked` stops at a row that somebody moved to another day, and names it.

- If a key does not open a namespace, the service and `aivk audit` say so, and also that somebody may have put back older tables.

- `cipher` in `aiv.toml` takes `aes-256-gcm` and nothing else. `chacha20-poly1305` is gone, and so is `aivk deploy --upgrade-access`.

- `aivk inspect --crypto` also compares the cipher of this Erlang with its published answers.

- `sh packages/postgres/test.sh` ends with the tests of a service with several databases. They were marked as ignored, and no suite ran them.

## 0.3.0-dev.47

- `aivk walk` says who learns a field that the form of access keeps from them. A button can copy the field into another one, a rule or an operation can decide by it, and a page can put it into an address of another site. The walk does the same acts in stores that differ in one field of one record. If somebody who may not read the field gets something else, the walk names them, what hands it on, and two values with what each of them gave. The code is `Y040` if a browser asks the other site by itself, and `Y041` otherwise. Both are information, and the program stays accepted, because a shop whose staff reads a cart after the order means it.

- What the walk finds stands in the contracts. `contracts/learns/KIND` has a line for each way, such as `notes.act.Change=editors, members`. Only the Kit writes it, and `aivk form learns/KIND` shows it. The review of `aivk contract seal --key` has these lines among the others, and the approval covers them. So a program that tells somebody more needs a new approval, and every other change of the source needs none, as before.

- `aivk bundle` and `aivk deploy` look at the program too, and so does the review, for a minute at most. If a line changes, they write it and say so, and the service waits for `aivk grants`. Without `--expect`, `aivk grants` prints each of these lines. If the minute is not enough, the command says that nobody has looked at all of the program, and goes on.

- `aivk walk` uses every core, and `--limit` counts the pages of each kind of record and no longer all of them together. So a program with many kinds is walked through as a small one is. `--json` has the lines of `contracts/learns/` that came or went in `changed`. The walk ends if one of its processes needs more than 1 GB.

- `aivk walk` goes through a service without pages too, by its requests in JSON. Before, it ended there with `Y010`.

- The new code `Y042` says that the service itself gave somebody a field that it keeps from them. No program can cause that.

## 0.3.0-dev.46

- One service keeps several kinds of record, such as products, carts and orders. Each kind has a form in `contracts/access/`, its type and its rule, which is `main` in the module with its name. Until now a second form there was refused. The [guide](docs/guide/pages/several-kinds.md) builds a shop, and `examples/shop`, `examples/blog` and `examples/wiki` are whole services with pages.

  - A record names another one by its key: `Order(shop shop.Key, lines List(Bought))`. A key of another kind does not compile there. A key that somebody sends has to belong to a record that they may read, and the answer is the same for a missing record and a forbidden one.

  - `within.field=shop` in the form of access puts a record into the one that its field `shop` names. A role counts for a record and for everything in it, where an owner counts as an editor. `write.by=editor` lets editors change a record, so several people edit one page of a wiki. `public.when=status.Published` hides a draft and all that lies in it from everybody without a role.

  - The form in `contracts/web/` names its kind with `record`, so an address can have another name than the kind. `create` and `update` name functions of the program that build or change a record from an input, the old record and the records that these name. The service fills them, so an order takes the prices from the products and not from the browser. If one of those records changes before the result is stored, the function runs again, up to three times. After that the person gets the record as it is now, with their own text still in the form. `first=newest` turns a list around.

  - `name.field=slug` in the form of access makes the text of a field the name of a record, which no other one in the same record has. `post.named(blog, "first")` finds it, so a post has the address `/post/first/`. The name can change, and two blogs can use the same one.

  - A view reads every kind that its form grants, with `get`, `many`, `list`, `mine` and `public`. In a kind that lies in another one, `list` and `public` take the key of the record around first. If a view asks for a record that another one names, the service fetches all that this one names together, so a page with 40 lines of a cart asks two questions.

  - An act names its kind and its operation, as `Buy.does=order.create`. A button has all its values, so the service runs its operation first and leaves the button out if that refuses. A form in which the person still has to write something is always there for whoever has the rights, and the words of the refusal say why.

  - `aivk walk` goes through such a service too, also as somebody who has just signed in and as somebody who has only records of their own. It asks operations as well, with the records that they need. The new code `Y020` names a rule that accepts a record with more keys than the 100 records that the service gives to one operation. A person who gets there reads the words for `too_many`, and the operator a line with the operation and the limit.

  - `aivk people own PERSON KIND=KEY`, as in `aivk people own ana shop=main`, starts a record that nobody can create in the service, or gives it to somebody else. `aivk grants` refuses a kind whose type has changed while it has records, and says how many. `--leave KIND` gives them up. Another state, another order of the fields and a new field of the type `Result(T, Nil)` are no such change.

- The forms decide where the people of a service are. With `owned`, `share.by`, `write.by=editor`, `public.when`, an operation or several kinds of record they are in the database, and otherwise in the file of the operator. The option `--people-in-database` of `aivk deploy` is gone. A service with `owned` and its people in a file needs a new namespace, and so does one with its people in the database, because the tables are other ones. `owned` with lists inside a record stays in the file.

- The rule of a record is `main` in the module with the name of its form in `contracts/access/`. So `aiv.toml` of a service with roles has no `entry` any more, and the Kit refuses one with `A000`. If the module of the rule had another name, rename it, as `src/review.aivl` of `examples/review`, which is `src/document.aivl` now. `aivk derive` writes this name too. A record cannot have a word of the language as its name, such as `Case`, because no module can.

- A page and the address in JSON agree on who reads a record. A person without a role on it gets its public fields from both, and nobody needs a token for them. Before, the address in JSON refused both. That holds for every service. In a service with its people in the database, `?within=main&public=true` lists in JSON what everybody may see.

- Nobody can give a person a role with which they would read nothing of the record.

- After a change of `public.when` or `name.field`, `aivk grants` works out for each record that is there who may see it and what its name is. If two records would get the same name, it stops and names one of them.

- In a service with its people in the database, the seal of a row covers every column by which PostgreSQL chooses records: the kind and the place of a record and of a role, and whether everybody may see a record. If somebody changes one of them in the tables, the service gives nothing for that row. The name of a record has no seal, and the service compares it with the record before it relies on it. `aivk audit --deep` names each changed row. The guide lists [what somebody who writes the tables can still do](docs/guide/pages/storage-keys-and-audit.md#somebody-who-writes-the-tables).

- `aivk grants` without `--expect` changes nothing. It says how many records of each kind would become visible to everybody or stop being it, and which number `--expect` takes.

- The key of a record that somebody creates is 32 hexadecimal digits in a service with its people in the database. Before, it was the name of the person as a digest and a number, so two keys of one person had the same start.

- Whoever has reached the limit of `owned` gets the reason `full` in `refused`, and the page answers with the status 422 and no longer 403.

- `aivk people list` also names people who have only a role.

- `aivk check-rule` takes cases for an operation of a form in `contracts/web/`, with the other records that it gets. It also works again for a project with pages, where it stopped with `K006`.

- `aivk serve` refuses a file of people for a service that keeps them in the database.

- A parameter with the name of a kind and the type of its key, as in `other line Line product product.Key`, gets the right message if the module does not import the store: `A002` with the command that adds it.

- The research section of the site lists research only: one page for each finished process, in the manner of a paper. Today that is Branching Stories. The 135 questions that the versions answered are now the version notes, on a page of their own with the same text, topics and dates. The home page and the changelog of the documentation link to it. An old link to one of them on `research.html` or on the home page forwards to the same note.

- In the documentation, a line that a message quotes from a source stays on one line at any width, with the `^` under it. A long one scrolls sideways. Before, a long quoted line wrapped on a narrow screen, and its mark no longer stood under the place.

## 0.3.0-dev.45

- A page has menus and dialogs that open without a script of the program. `html.popover` and `html.dialog` take a `summary` and a list, as `html.details` does. The `summary` is the button, and `html.close("Not yet")` in the list is a button that closes it. The Kit writes the `id` that ties them together, so a menu in each row of a list needs none in the source. Opening one is no act, so the type `Act`, its contract and the service stay as they are. The new [guide](docs/guide/pages/menus-and-dialogs.md) shows both and has the first version of each browser that knows them. `examples/desk` has a menu for each task and asks before it finishes one.

  - What is open stays open when the page changes, also if other rows come or go, and it closes after an act from it. A form that comes back refused shows with the menu and the dialog around it, also in a browser that does not run the script of the Kit. The same holds for a `details` now.

  - A person who may not do an act gets no dialog that only asks it, and no menu without anything else to press.

  - `aivk judge` and `aivk walk` read what a menu or a dialog holds, as if it were open, and so does a case: `button More about Boat`, `group More about Boat` and `dialog Finish this task`. They refuse a dialog without an `html.close`, an empty one, and two buttons with the same words that open different things. Links and buttons with the same words can stand in two menus.

- `html.name("rent")` in the list of an `html.details` puts it into a group, and a browser keeps at most one of a group open.

- A message about a part in the wrong place reads a row such as `[...] |> html.section` from its last stage. Before, it could blame the first value of another row that was right.

- A line such as `text Lima` of a case finds a text also if a link goes on from it without a space. Before, `aivk judge --tree` printed such a line, and the case with it failed.

## 0.3.0-dev.44

An approval of a contract now has two signatures by two algorithms, and the Kit says when PostgreSQL agreed to a key exchange that a quantum computer could undo later. Both prepare for the day on which somebody has such a computer.

- An approval of a contract has two signatures, one of Ed25519 and one of SLH-DSA-SHA2-128s, and so has a recording that somebody signs. It counts only if both are good. A large quantum computer could forge the first. The second is [a standard](https://csrc.nist.gov/pubs/fips/205/final) that was chosen for that case. So whoever can forge one of the two still cannot approve anything.

- A signature is a file of its own beside what it signs, as `contracts/project.alice.sig`, `contracts/outbound/gateway.alice.sig` or `samples/gateway.charge.paid.sig`. It has 7,920 bytes, and a comparison in git has one line about it. Put it into the repository together with the seal or the recording, because without it the approval does not count. The seal stays text and no longer holds a signature.

- Two people can approve the same contracts in two branches, and git merges both approvals without a conflict.

- `U011` and `U023` name the file that is missing, or which of the two signatures is not good. `U020` names an Erlang/OTP that cannot make the second one. No code is new.

- To sign, and to check an approval, you need an Erlang/OTP with OpenSSL 3.5 or newer. The tests of this repository need it too. Where no trust file is set, nothing changes. `aivk inspect --crypto` says in `signatures` whether yours can do both.

- Signatures of an earlier Kit do not count any more. A project in which nobody has signed anything has nothing to do. In any other one:

  1. Each approver and each recorder makes a new key with `aivk contract key NAME --key FILE`. The operator writes the new public keys into the trust file. One with an earlier key is refused with `U020`.
  2. An approver reviews and signs again, with `aivk contract seal --key FILE` for the forms and `aivk contract seal SERVICE --key FILE` for each outside service.
  3. `aivk check` refuses a signed recording of an earlier Kit with `U009`. Record that answer again with `aivk contract record` and `--key`. Where no trust file is set, it is enough to take the last two words out of its `origin`, the name and the signature.

- If a command of the operator gets a classical key exchange with PostgreSQL, it says in one line what a recording could give away later and which setting changes it.

- `aivk audit` names the key exchange of its connection.

- With `AIV_PG_KEY_EXCHANGE=hybrid` a service and the Kit accept only the hybrid key exchange `X25519MLKEM768`. If the server does not have it, a service does not start and a command ends with `P440`. Both say the repair.

- The guide says how to give PostgreSQL a hybrid key exchange, and how the storage key may travel.

## 0.3.0-dev.43

- A program can say what a page has to contain. A case is an equation without parameters, as `finish = html.expect(site.one(boat), ["heading 1 Boat", "button Finish this task"])`, and `aivk judge` holds every case and applies its rules to the page of each. The new [guide](docs/guide/pages/cases-of-a-page.md) shows how to write one, `aivk teach --cases` is the lesson, and `examples/desk` and `examples/pages` have cases.

  - Each line has a role and a name, as a screen reader announces them. One more space puts a line inside the one above. `text` finds whole words in any part, `item` a part of a list or a table with these words, and `no` says that nobody hears the line. The lines of one part are heard in their order, and a line with `no` holds for the whole part.

  - `html.after_done` and `html.after_refused` give the page that a person gets after an act, with the words of `done` or `refused` and with what somebody typed.

  - A case that does not hold is a finding with the new code `Y019`. It names the line and what a person hears in its place. Aiv refuses a line of the source that no page could have, such as `no buton Save`, and a line that the program builds makes its case fail then.

- `html.heard(page)` gives what a person hears on a page as text. The module `aiv/html` reads the tree of a page itself now, and `aivk judge` and `aivk walk` take it from there. It is still [the tree of Chromium](docs/research/evidence.md#what-a-person-gets-from-a-page).

- `aivk judge --tree` prints the lines that a case can have: one part in each line, without quotes, as `button Add` and not `button "Add"`. What a part is stands in a line inside it, such as `required`, `to /desk/` or `value 3`. The value of a control and the role `status` are new there. The field `trees` of `--json` has the same text, without a line break at the end.

- `aivk build` and `aivk bundle` leave out a module that exports nothing and is not the entry. No other module could use it, and now the cases of a program are not in what runs.

- A program with pages is packed faster, because the Kit compiles its own modules at the same time and `aiv/html` only once. `aivk check` of a program with pages takes 0.01 seconds longer.

- The [roadmap](docs/research/roadmap.md#next-development-builds) says what the stable 0.3.0 waits for: security by default, a base on which the design of an application is written in Aiv, and then a complete audit of the language.

## 0.3.0-dev.42

A page shows only the images of its own site, unless the contract of the pages lists another one. So a program can no longer send a field, in the address of an image, to a site that the contract does not list. A listed site still learns whatever the program writes into the address. In 0.3.0-dev.40 and 0.3.0-dev.41 a program could send it to any site: a browser asks for an image as soon as somebody opens the page, and the other site got the address with everything that the program had written into it. A study of the security of Aiv found this on 27 December 2026, and a second leak through a stylesheet. AI agents wrote the repair. The agent that leads the security work read the whole change. It opened a page with such an image in a browser, with a second server as the other site. Built with 0.3.0-dev.40, the page sent the field to that server. Built with the repair, it sent nothing. Nobody outside the project has reviewed this version.

- A page shows the images and icons of its own site, and of another site only if the contract of the pages lists it in `img`, as in `aivk form pages/sitemap img+=https://pictures.example`. The policy that the host sends with each page tells the browser so. It holds for an address that comes from data too.

- `aivk check` refuses an image of another site in the source with `H008` and names both repairs: the file in `static/`, or the command that lists the site. `aivk judge` and `aivk walk` name an image of another site whose address comes from data. `aivk build` refuses one in a page that it writes as a file, because a host of files sends no policy.

- A stylesheet names only files of `static/`: no other site, no `data:`, and nothing that the Kit cannot tell. A rule such as `input[value^="B"] { background: url("https://other.example/B.png") }` told another site how the text of a field begins. The Kit now reads a stylesheet as the tokens of CSS. Until now it looked for the letters `url(` and missed other spellings.

- The host sends `X-DNS-Prefetch-Control`, which asks a browser not to look up the names of the sites in the links of a page before somebody presses one. Nobody has tried in a browser whether it obeys.

- A project whose source holds the address of an image of another site no longer passes `aivk check`. Put the file in `static/`, or list the site in the contract, which takes `https://` addresses only. A stylesheet that takes a font or an image from another site is refused: put the file in `static/`.

## 0.3.0-dev.41

A page is written with named parts, one chain on each line, so that no line ends in a run of closing brackets. A build writes the names and the rows by itself, and says what it rewrote. The Kit also helps with a bracket that is missing or wrong. The HTML of a page is the same as before. An AI agent wrote this version. The agent that leads the work wrote nested views by hand and read what a build made of them, and one AI reader that had not written the text read the guide once. Nobody outside the project has reviewed this version.

- `aivk build` gives an element with several parts of its own a row and a name. So `html.section([html.h2("Today"), html.ul([a, b])])` becomes `ul = [a, b] |> html.ul` and `[html.h2("Today"), ul] |> html.section`. It does the same for any element of a row that has more than three brackets open or ends in more than two. The name is the class of the element, if it has exactly one, and otherwise its function, with a number if that name is taken. A name that the author wrote stays. If the element and something before it have an effect, it stays where it is and the build names the place.

- `aivk build` says what it corrected. Each kind of correction has one line, with the number of lines, the files and one example from the source, before and after. Only the effects that a build writes in the first line of a private function have no line of their own, because the first line of the report names those functions. A last line says that the files on disk have changed. `aivk check` and `aivk run` still say nothing about a form that they accept. Before, a build said only how many lines of each file it had corrected.

- One part, or one text, stands without a list wherever a function or a field takes a list of parts: `html.h2("A new task")`, `html.li(html.a(Home, "The start"))`, `Html(..., main: card, ...)`. Until now `aivk build` wrote `html.h2([html.text("A new task")])`. It now writes the short form in every source. A text among other parts keeps `html.text`, because a class that somebody writes as a text would show on the page and nothing would say so. A list stays if only its brackets say that a value is a part, as in `wrap part = html.div([part])`.

  - The value of a parameter that only goes where parts go is a text, as in `item name = html.li(name)`. If a caller gives it a part or a list, it takes parts, and every other caller can still give it a text. The order of the callers changes nothing.

  - A text goes into an element from `map` too, as in `names |> map(html.li) html.ul`. Before, this needed an equation of its own.

- A row that builds an element from several parts has the list first, as in `[title, tasks] |> html.section`, also for a function of the program that takes parts last. `aivk build` turns `html.section([title, tasks])` into it if it is a whole row. Inside another expression the element stays a call. Every other call of one function stays a call, as `html.h2(title)`.

- `html.form` starts a chain with its act and the function that gives its parts, as in `Add(title: _, effort: 1), adding |> html.form html.section`. The values that a person fills in, written `_`, were refused there as missing. `html.sign_in` can stand later in a chain. A function of a chain that gets one value now takes a page or a text of the source for an address, as a call does.

- If the first value of a chain with several values is a call, the Kit writes the chain in the right form. `One(key), "Open" |> html.a html.p` becomes `key |> One html.a("Open") html.p`. This was refused before, in every program.

- The checks of classes, addresses and acts read a chain as the calls that it stands for. Before, a class that reached `html.class` through a chain was refused as one from data.

- `P003` for a bracket names everything that is still open, with row and column, says which closer it found and which one is due, and points at the opening one. It said only `Expected a closing delimiter` at the end of the row. This and what follows hold for every equation.

  - If the closers of one run have the wrong kind or order, as in `f([x)]`, the Kit writes the right ones, because the opening ones leave one way.

  - If closers are missing or too many in one place, the Kit tries every place where they can stand or go. If exactly one gives a program without another fault, that is the correction, and `aivk build` writes it. With more than one the program is refused, and the message has the row for each. Of 455 views with one wrong bracket, made from the two example sites, the Kit gave back the source of 450 and refused the others. None became another program.

- A page or an address inside a list or a tuple before `|>` becomes an address, as it does between the parentheses of a call. `html.div(map(["https://a.example"], link))` was right, and the chain that `aivk build` makes of it was refused.

- Several parts without their list, as in `html.section(title, tasks)`, become a list. If a text is among them the Kit refuses the call, because the text could be meant as a class.

- `aivk dev` keeps what the answer to a form says. Its reload waited for a form that was on its way and then asked for the page again. The page that came knew nothing of the form, so `Fill this in.` and `Added.` were gone after some milliseconds. The answer to a form now calls off a reload that waits.

## 0.3.0-dev.40

In this version a program has web pages. A page is a value that a function builds with the new module `aiv/html`. A program lists all its pages in one type, and a contract, which is a file of the project, gives each page its address. A site is a program with pages and without a database, and `aivk build` writes the pages that need no server as files. A service is a program that Aiv builds from a project and that keeps its records in PostgreSQL. Its pages show each person their records and take forms. A form is built from an act, which is a value that names what a person asks for. `aivk judge` checks one page, and `aivk walk` checks every page that a person can reach. Both work out what a person who uses a screen reader or a keyboard gets, and no browser runs for that. Aiv UI, the interface library of earlier versions, is removed. AI agents wrote all of this. Seven AI readers that had not written the code checked it once, and the agents that wrote it repaired what the readers found. Nobody read the repairs again, and nobody outside the project has reviewed this version.

- Removed Aiv UI, the built-in `aiv/ui` module, the web page renderer, `aivk new --ui` and the browser and native interface demos. The Kit rejects a project with `[ui]`. Keep the matching Kit for an earlier application until its interface can run separately. The JavaScript compiler, native targets and HTTP services remain available.

- `map`, `filter`, `all`, `any`, `find` and `fold` go through a list and belong to the language, so they need no import and no permission. Each takes the name of a function, as in `map(tasks, row)`, with its further values behind the name, as in `map(tasks, row(user))`, and `#` there is the position of the element. A function is still not a value: the Kit writes each use as a loop that calls the function directly. They work on Erlang/OTP, in a JavaScript client and on Linux ARM64, and a long list needs no stack. A function or value of a project can no longer have one of these six names. `aivk build` writes `map`, `all`, `any` or `fold` in place of a recursion that only calls a function for each element. A program can no longer drop a list of results without looking at it, as in `_ = map(orders, save)`. The [guide](docs/guide/pages/going-through-a-list.md) explains them, and the [evidence](docs/research/evidence.md#six-functions-for-a-list) has the count of the sources that decided which ones are in.
- Two dots put a list anywhere in another one, and as often as needed, as in `[first, ..names, "and", ..more]`. Until now they could only stand last, so a program needed a function of its own to add an element at the end or to join two lists. Aiv copies a list only if something follows it, and a long one needs no stack. This works on Erlang/OTP, in a JavaScript client and on Linux ARM64. There is no other way to join lists: `aivk build` writes the dots in place of `names ++ ["Cy"]`, `list.append(names, more)` and a recursion that only puts one list before another. A pattern still has one `..rest`, at its end, and its refusal now says how to reach the last element. The [evidence](docs/research/evidence.md#a-spread-anywhere-in-a-list) has the count of the sources.
- Added the module `aiv/html`. A pure function builds a page as a value, and `html.render` writes its HTML. Every element has a function with its HTML name that takes one list, in which `class`, `id` and `lang` stand beside the children: `html.p([html.class("lead"), html.text("Hello")])`. The module has the elements of pages that people read: 51 kinds of text and elements, and no script, style or HTML as a string. Forms and buttons have an entry of their own below.

  - The types say where each part may stand. Aiv refuses a paragraph in a paragraph, a link in a link, text in a `ul` or a `tr` outside a `tbody`, because the parser of a browser would close or move an element there. An image needs a text or `Decoration`, and a page a language and a title. The document takes the content of its `main` element as a field, so it has exactly one. No function writes the attribute `name`, with which an image or a form replaces a property of the document for a script. Every page that compiles has a text.

  - A refusal names the two elements and the repair, as in `html.ul cannot hold html.p. Put html.p in html.li.` The Kit derives each sentence from the definitions of the module. A hole says which parts fit, and `aivk repair` now explains every error that it lists and not only the first one. This last change holds for every program.

  - A String or an Int among the parts of a page becomes text. `aivk build` leaves `html.text("Hello")` in the file. One part where a list goes, as in `html.p(html.br)`, becomes `html.p([html.br])`. A list of parts without its two dots gets them, so `[html.br, parts]` becomes `[html.br, ..parts]`, and a list of Strings behind two dots goes through `html.text`.

  - The types that say where a part may stand are for the compiler only. `aivk discover`, `context`, `describe`, `repair` and the lessons show a part as `Node` and say the rules in words, such as `html.ol ul take html.li`.

  - `T001` for a function that a module of Aiv does not have names the command that lists its functions. `T008` covers the closed types of these modules too.

  - `html.nav("Contents", [...])` and `html.aside("Tips", [...])` take the name that a person hears for them, written as `aria-label`. A `th` says what it names: the column in a `thead`, and the row in a `tbody` or a `tfoot`. `Alt("")` and a blank name in the source do not compile. If a blank text comes from data, the attribute is left out. A `figcaption` stands in a `figure` only.

  - `html.details(html.summary([...]), [...])` is a part that a person opens, `html.time(day, [...])` says a `Day` to a program that reads the page, and `html.colspan(2)` and `html.rowspan(2)` stand in the list of a cell. An image takes `html.size(640, 480)`, which keeps its place free, and `html.lazy`. In the head, `html.icon` names the icon of the site and `html.preview` the image that a chat shows for a link, with the title and the description of the page. Other websites read that image, so its address has to be whole, and `"/boat.png"` is refused with `H008`.

  - Text and attributes are always escaped. A link and an image take a `Url`. An address in the source is a string that the compiler checks. `html.fragment` and `html.at` take an `id` from data, `html.path` takes a name from data that is no page, such as the one of an uploaded picture, and `html.url` reads an address from data. Its `Result` is `Error(Nil)` for `javascript:` and every other scheme except `https`, `http`, `mailto` and `tel`.

  - We compared the value with the tree that an HTML parser reads from the text, for each of the 2,060 pairs of parent and child that the types accept and for 2,000 random pages. None was different in parse5. The Kit refused the other 3,244 pairs. Rendering 20,000 rows of a table, 2.9 MB, took 0.07 seconds on one computer. The [evidence](docs/research/evidence.md#a-page-as-a-value) has the numbers and the limits.

  - A console program can print a page, and `aivk build` writes the pages of a site as files. The JavaScript Kit refuses the module with `J001`, and the native Kit with `N003`.

  - `aivk teach --html` is the lesson, and `aivk teach --library=html` lists the functions. The guide has a page on [HTML pages](docs/guide/pages/html-pages.md) and one on [the module](docs/guide/modules/aiv-html.md). `examples/pages` has a front page, an article, a page of a wiki and a search.
- Added a script for the browser, `packages/http/page.mjs`, that puts the next version of a page over the open one and keeps what the person was doing: typed text, focus, scroll, open parts and media. It is the same file for every application, and every page works without it. `just page-check` runs its tests in Chromium. The [evidence](docs/research/evidence.md#putting-a-page-over-the-open-one) has its rules, its size and a comparison with plain navigation, which is about as fast on pages of up to 1,000 rows.

- A service whose people are in a file keeps its connection to the database when it refuses a request. Before, each refusal inside a transaction cost a new login, so a request for a record of somebody else took about 8 ms instead of 3 and loaded the database more than a granted one. A connection on which a statement failed is still thrown away.

- The host of a service or of a site answers 414 to an address of more than 8,192 bytes, and 431 to such a header or to more than 32 of them. Before, the connection ended without an answer.

- Added the pages of a site as one closed type. A module without equations lists them, as in `Page = Home | Pricing | Post(slug String)`, and one exported function gives the HTML of each. A page without a row in that function does not compile. Neither does a link to a page that does not exist, or one without a field: `html.a(Post("first"), [...])` takes the page itself.

  - A new kind of contract, `contracts/pages`, gives each page its address: `aivk form pages/sitemap view=site.view Home.path=/ Post.path=/blog/{slug}/`. The Kit proposes the address of a new page. A page keeps its address when somebody renames it in the type. The fields in `state` stand in the query, and one with its value at the start is left out. So the Kit writes one address for one page. Two pages with the same address, a field without a place and a field that no text can say are refused. The new codes are `H006` to `H010`.

  - The Kit derives the address of a page and the page of an address. A string from data is one part of a path, also if it holds `/`, `..` or a word that another page has there. A test reads thousands of generated pages back from their addresses.

  - `aivk build` writes a file for each page whose view has no effects and whose address has no state, with the files of the folder `static`. The addresses end with `/` and the files are called `index.html`, which every host of files that we compared serves without a redirect. The build refuses a link of these pages that leads nowhere, and a link of any page to one for which the view gives an `Error`. It also refuses the same page twice in `write`, because two things with one name have one address and one of them would be on no page. The contract can name a page for an address that leads to none, and the build writes it as `404.html`. Every page has a `<link rel="canonical">` with its one address. A project with pages needs no `main`.

  - A page or an address in the source stands wherever a type asks for a `Url`: in a call, also of a function of the application, and in a field of a record. The compiler checks the address: `"https://example.org"`, `"mailto:ada@example.org"`, `"#prices"`, or `"/site.css"` for `static/site.css`. Pages or addresses that stand beside a list of `Url` values, as in `[Home, ..more]`, become addresses too. The address of a file gets the first 12 characters of the SHA-256 of its content. The addresses in a stylesheet have to lead to a file too. The address of a page as a string becomes the value of that page, and `aivk build` leaves it in the source.

  - Every class of a page needs a rule in a stylesheet of `static`, and its text has to stand in the source. A class made of data is refused with the repair.

  - `aivk inspect` lists the address and the effects of each page. The effects are those of that page alone, also if one function gives a part of every page.

  - `aivk teach --pages` is the lesson, and the guide has a page on [a site](docs/guide/pages/a-site.md). `examples/pages` is a site of four pages. The [evidence](docs/research/evidence.md#the-pages-of-a-site) has the numbers and the limits.

- A program serves its pages. `aivk dev` shows a site on the same computer, without Docker, because a site has no database. `aivk serve --port 8080` does the same at a fixed port, and `aivk bundle` puts the program, the pages and the files into one file for a server, with `--https` for a certificate. The [guide](docs/guide/pages/serving-a-site.md) has a page on it.

  - Pages with an effect or with a state are served too, which no host of files can do. A path in another spelling leads to the one of the page with the status 308. An address that leads to no page, and a page for which the view gives an `Error`, get the page that the contract names in `missing`, with the status 404.

  - Nobody writes a rule for a cache. The host takes it from the effects of the view: a shared cache can give a page without effects to everybody for 60 seconds, and a page with an effect has to be asked for each time. A browser always asks, and gets the status 304 if nothing has changed. A file of `static` is kept for a year under the address with its digest. Pages and files are compressed with gzip, and a connection stays open for the next request.

  - A view may only look at something. `aivk check` refuses one that writes, prints, calls a service outside or reads the store in memory, with the new code `H011`, which names the page and the way to the call. `Clock`, `Trace` and `Abort` are allowed.

  - The contract of the pages has a new field, `failed`, for the page that a person sees when a view stops or takes longer than a second. The host builds that page when it starts. The operator gets one line with the page, the kind of failure and the function, and never an address or a text of a person. A form without the field stays valid.

  - Each page comes with a policy that forbids scripts, styles in the page, frames and plugins, which `aiv/html` has no element for. Only a page with a state in its address, a page with a form and a page of one person load the script of the Kit, `packages/http/page.mjs`.

  - Aiv refuses the address of a stylesheet of another site, a page whose address begins with `/aiv/`, a file in `static/aiv/`, and a file for a page with a `/` in the value of a field, because a host of files would look for it in another folder.

  - A proxy on the same machine can have the certificate. The file for `--https` then names only the host, and the service answers for that name as if it had the certificate itself, with the cookie of a session that travels only over HTTPS. This holds for a service without pages too.

  - A service with its people in the database can start with `--https`. Before, it stopped with "Aiv HTTPS unavailable", whatever the deployment file said.

- The pages of a program can show the records of its service. The grant `Read<task>` gives a view the store `task` with the records of the form `access/task`: `task.get(key)` for one and `task.list(after)` for 20 of them. A key is a `task.Key`, in the record, in the address of a page and in an act. The [guide](docs/guide/pages/pages-of-a-service.md) has a page on it.

  - A view gets what the person may read who asks. A field that not everybody has is a `Result(T, Nil)`, so the view has to say what the others see. Aiv takes these types from the form: if somebody takes a field away from members, each view that shows it stops compiling.

  - The Kit knows from the effects which pages show a record. Somebody without a token gets the status 401 and the page that the contract names in the new field `sign_in`, whether or not the record exists. A record that is not there and one of somebody else give the same 404. No shared cache keeps such a page, and the browser of the person asks each time.

  - The view runs in a process of its own, without the database, the key or the token. It asks the host, which reads with the rights of the person as for the JSON route. A page may ask 32 questions, and each is a transaction of its own.

  - A function with an effect no longer keeps a program from being a service, if the program has pages. The rule and the queries of the service stay pure. A page gives nobody a right, so an operator has nothing to activate for it.

  - A field of the form `access/task` can have the reader `public`. `task.get` then shows it also to somebody who has not signed in, and in a service with publications only after the record is published. As soon as one field is public, every other one is a `Result` for a view. A list still needs a person, and so does every route in JSON.

  - `person.signed_in()` of the new module `aiv/person` says whether somebody has signed in, with the grant `Person`. So one page can have a part for visitors and one for people. What a visitor gets can be kept and shared like a page without that question. If the view reads for nobody what is for a person, the host stops it and shows the page in `sign_in`.

  - `aivk check` asks once when an edit shows something to more people: a field that becomes public, or a page that needed a person and now opens for everybody. The question is `H013`. It names the pages and the way back.

  - A browser signs in with a form that sends the field `token` to `/aiv/session`, and out with one to `/aiv/session/end`. The service keeps the session as a row, with the SHA-256 of a random cookie and the token sealed with the key of the service. The cookie is `HttpOnly` and `SameSite=Lax`, and with a certificate also `Secure` with the prefix `__Host-`. A session ends after 12 hours, when the person signs out, when the operator takes the token away or when the key changes. The JSON routes never accept the cookie. `html.sign_in` and `html.sign_out` write these two forms.

  - `aivk deploy` creates the table `sessions` for a service with pages. A service without pages has none, so an existing one changes nothing. If it gets its first pages, run `aivk deploy` once more with the deployment login. `aivk audit` accepts the table also when a later version has no pages.

  - The script for the browser asks the server again when a page comes out of the memory of the browser, so a private page does not stay on the screen after somebody has signed out. A test in Chromium makes that event itself, because the headless browser does not use this memory.

  - `aivk dev` builds the program again when a file in `src`, `static` or `contracts` or `aiv.toml` changes, and starts it at the same address with the same records. The open page shows the change by itself. If the new version does not compile, the one from before keeps running. For this, `aivk dev` puts the script of the Kit into every page. A change took about 1.3 seconds on one computer, for a service with four modules.

  - A browser may fetch a page before somebody opens it, if the view of that page has no effects. The host says so with the header `Speculation-Rules` and a file that the Kit derives from the addresses of the pages. A page with an effect is never in it, also if its address looks like the one of another page. Chromium uses it, and other browsers ignore it.

  - `aivk dev` prints the address of the pages as `site`, and `aivk inspect` says who opens each page and which fields it can show. A service with several databases has no pages yet.

- Added `aivk judge`. It works out from the value of a page what somebody gets who hears it or uses a keyboard: the role and the name of each part, the headings, the links with their text and the tables with their headers. It refuses what is wrong, names the repair in the words of `aiv/html` and gives the place of the call that built the part. No browser runs.

  - It refuses a blank title, a language that does not exist, a page without an `h1` or with two, a heading without text or one that skips a level, a link without a name, one text for links to different addresses, a link to an `id` that is not there, an `Alt` or the name of a `nav` or an `aside` that is blank in the data, the same `id` twice, a table that a person cannot follow, landmarks that nothing tells apart, and an empty list. The codes are `Y001` to `Y010`.

  - In a site it judges each page without a field in its path, with its state at the start, the values that the contract names in `write`, and the page for a wrong address. A finding has the address of the page. `--page /blog/first/` judges one address, also without a file for it.

  - A page whose view has an effect is judged through an equation that calls its function with sample values, as `sample = tasks([Task("Paint")])`: in a site the command also judges every equation without parameters that gives an `Html` and that no page uses. Such a page, and one with a field for which there is no value, is named with the reason. The last line counts them, as in `OK · 3 pages · 2 not judged`. If nothing at all was judged, the command fails.

  - Without a site it judges every equation without parameters that gives an `Html`, and refuses a project with a page that no judged one comes from. `--tree` prints what a person gets, and `--json` gives the answer for a program.

  - We compared the tree with the one of headless Chromium 160 for the pages of the example and 3,000 random ones. The roles and names of their 55,032 nodes were the same. The [evidence](docs/research/evidence.md#what-a-person-gets-from-a-page) lists what the comparison leaves out. `just judge-check` repeats it with 800 random pages. Judging a table of 20,000 rows took 0.07 seconds on one computer, about as long as rendering it.

  - It does not know the style of a page. So it says nothing about contrast or about whether a part is visible. The guide has a page on [judging a page](docs/guide/pages/judging-a-page.md).

- Added forms and acts. An act names what a person asks for, as a value of a closed type: `Act = Rename(key task.Key, title String) | Finish(key task.Key, status Status)`. `html.form(Rename(key, title), renaming)` builds a form from an act and the name of a function, which gets one field for each field of the act and makes the controls: `renaming _ title = [html.input(title, "Title", []), html.submit([html.text("Rename")])]`. `html.button(Finish(key, status: Done), [html.text("Finish")])` is a whole form with nothing to fill in. A page in place of the act makes a search, whose words stand in the address.

  - The type of a field says which controls it can have, and a wrong one is refused with those that fit. If only one takes the same values, `aivk build` writes it. The new controls are `input`, `textarea`, `number`, `date`, `checkbox`, `select`, `radios`, `checkboxes` and `choose`. Each takes its label, so none can be without one. `aiv/day` is a new module with the type `Day`.

  - A field of the type `Result(T, Nil)` can stay empty, and every other one has to be filled. The Kit reads what somebody sends back into the act, and a form with a mistake comes back with everything that the person typed.

  - A new kind of contract, `contracts/acts`, says what each act does: `aivk form acts/asks done=site.done refused=site.refused say=site.say Rename.does=task.change`. The Kit proposes the operation whose fields fit. It refuses an act without one that claims to have changed something, and a field that the operation would lose. The new code is `H012`.

  - Every outcome has words, or the program does not compile. `done` has a row for each act, and `say` one for each mistake, for a page that is out of date, for a form that was sent before and for an answer that never arrived. Neither may have a row with `_`, which would take what nobody has thought of.

  - `done`, `refused` and `say` get the page with the form, and the function in `sign_in` the page that somebody asked for. So an act can lead back to a filtered list, and a site in two languages answers in the language of the page. `refused` also gets the text of the `Reject` in the rule, so a program does not write a condition of the rule twice.

  - A service does what a form asks, with the rights of the person and by the rule of the service, and leads to the page in `done`, which says so once. A refused form comes back with the text of the person and the words at the field.

  - A page shows a form or a button only to a person who may do its act on this record now. The Kit takes the rights from the contracts, and no view asks for them. Somebody who has not signed in gets only the forms of acts that change nothing.

  - A form that comes twice is done once. If somebody else has changed the record since the person saw it, the page comes back as it is now, with the text of the person.

  - The hidden values of a form carry a signature. The service does nothing that no page has offered to this person. So the view has to read the record of a form, and `H012` refuses a page that does not, and a control for the key of the record.

  - The script of the pages marks a form with `aria-busy` while it is on its way, and shows the words of `Unknown` if no answer comes. Every form works without the script.

  - Whoever signs in from a page comes back to that page, also after a wrong key.

  - `html.sign_in` and `html.sign_out` are the forms of a session. Only `html.password` takes the key, and no act can carry one. Both can stand on every page: a visitor gets only the form to sign in, a person only the button to sign out, and no view asks who is there. A site without a service cannot have them.

  - `aivk judge` reads forms and controls as Chromium does. `Y011` is new and refuses a control without words, and `Y012` a form that nobody can send. `aivk inspect` lists the acts that each page offers and those that no page offers.

  - The function of a form has a parameter for each field, with its name and in its order, or `_`. `aivk check` says which parameter gets which field, also in another module. If only the order is wrong, `aivk build` corrects it.

  - A record cannot keep a `Day` yet. `aivk check` says so at the field in the source of the program, and names each act that has the same field.

  - A type of a store always carries the name of the store, as in `task.Key` or `pages.Key`. `aivk build` writes it where only one store can be meant. So a second store changes nothing in a source.

  - `aivk teach --acts` is the lesson, and the guide has a page on [forms and acts](docs/guide/pages/forms-and-acts.md). `examples/pages` has a search, and `examples/desk` is a service with a list, a page for each task and three acts. The [evidence](docs/research/evidence.md#forms-and-acts) has the checks and the limits.

- Added `aivk walk`. It goes from page to page as each person of a site or a service does, judges every page and finds what one page alone cannot show. No browser, no server and no database runs.

  - It follows the links and the searches of each page, also into another state, once for somebody who has not signed in and once for each role of the form of access. It opens the page of every record and every address that somebody else came to, and gives each search a word that a record has and one that nothing has. Which record and which field a person gets comes from the functions that serve the pages.

  - The records of a service come from the types and the rule. The Kit changes one field after the other until nothing new comes up, with the numbers of the rule and of the view, and keeps what the rule accepts. So nobody writes them, and no page shows a record that cannot exist. It also visits the service without any record.

  - New codes: `Y013` for one title on two kinds of pages or on every page of a kind, `Y014` for a link to a page that this person does not get, `Y015` for a view that stops or asks too much, `Y016` for an act that no page offers, `Y017` for a page that leads nowhere else, and `Y018` for an act or a choice that a view leaves out and the service accepts all the same. `Y003` covers a link to a part that another page does not have.

  - Each person gets at most 1,000 pages, or as many as `--limit` says, and as many again in the service without records, and a list without an end takes nothing from the other kinds of pages. If anything was left out, the answer never says `OK`, and the line `Not shown` names it. `--json` has the field `complete`.

  - For every record that a page shows, the walk asks the service in memory about each change that an act could make and that no page offered this person, and about the choices that a control does not show. If the rights and the rule accept one, the condition stands only in the view. No act is sent.

  - `aivk judge` and the walk stop a view that takes more than a second or too much memory, and name it with `Y015`. Before, a view that never ended kept the judge busy for ever. `aivk check` of a site says how many pages are not judged and with which commands. The `AGENTS.md` of a new project and `aivk teach` name them too. The tree of a date no longer says that it is required, because Chromium does not. If a tree has forms that not everybody gets, `aivk judge` says so.

  - The guide has a page on [walking through a site](docs/guide/pages/walking-through-a-site.md), and the [evidence](docs/research/evidence.md#a-walk-through-a-site) has the numbers.

## 0.3.0-dev.39

In this version the records of a service get a new key sooner, because `aivk migrate` sends them to the database in batches. A service is a program that Aiv builds from a project and that keeps its records in PostgreSQL. A namespace is the part of a database that belongs to one service. A service knows the people who may use it. Each person has a token, which is the secret that the person sends with each request, and roles: each record has an owner and can have editors and members. The operator keeps the people either in a file or in tables of the database. A service encrypts its records with a key that its operator keeps. `aivk migrate` changes that key: it encrypts every version of every record again, in one transaction. While it runs, the service keeps running and refuses every request.

- `aivk migrate` now sends up to 1,000 versions of records to the database in one statement. Until now each version went alone and had a wait of its own. A batch of small records has three waits: the command asks for the sizes of the next versions, reads them, and sends them back encrypted with the new key. A batch also ends when its encrypted versions reach 4 MiB, which bounds what the command holds at a time.

- The rest is as before. The change of the key is one transaction, so everything changes or nothing does. Every version comes back from the database and is opened with the new key before the command ends. A version that is missing stops the command, and so does a row that does not open.

- The batches serve a namespace that keeps its people in the database and one that keeps them in a file. `aivk migrate --import-v1`, which imports the history that 0.2.0-dev.12 wrote, sends its rows the same way. One test covers that import, and nobody has timed it.

- The tokens, the roles and the history of the roles already went a thousand rows at a time. The command now prepares each of their statements once on its connection. A prepared statement needs one exchange with the database where another needs two. The waits of 0.3.0-dev.38 on these rows were not counted, and in one run of each version the time was the same.

- The AI agent that leads the work of the project took every number of the table below that is not in a column of 0.3.0-dev.38, one run for each line, with `bash bench/keys/run.sh`. It used the `tasks` example and PostgreSQL 19 in a container, on one computer with 10 processor cores. Each line is one run of `aivk migrate` and one transaction. Each record was small and had one version. A wait is one time that the command waits for an answer of the database, and a MB is 1,048,576 bytes. A namespace that keeps its people in the database had 686 more waits than one with the file, with 100,000 records and with a million. In these runs the largest process of the command used at most 184 MB, and 174 MB in a run with 300 records of a megabyte each. The [evidence](docs/research/evidence.md#people-and-roles-as-rows-of-the-database) has the same table.

| Namespace | Time in 0.3.0-dev.38 | Time | Waits in 0.3.0-dev.38 | Waits | Tables before | Tables after | Write-ahead log |
|---|---|---|---|---|---|---|---|
| 1,000,000 roles, 1,000,000 rows of their history and 10,000 tokens | 54 seconds | 54 seconds | not counted | 4,754 | 677 MB | 1,368 MB | 1,886 MB |
| 100,000 records and 10,000 tokens | 32 seconds | 8 seconds | 113,802 | 1,054 | 64 MB | 128 MB | 145 MB |
| 100,000 records, with the people in a file | 38 seconds | 7 seconds | 112,557 | 368 | 59 MB | 119 MB | 132 MB |
| 100,000 records and 10,000 tokens, with a delay of one millisecond in each direction | 567 seconds | 13 seconds | 113,802 | 1,054 | 64 MB | 128 MB | 144 MB |
| 1,000,000 records and 10,000 tokens | 395 seconds | 113 seconds | not counted | 3,754 | 595 MB | 1,191 MB | 7,586 MB |
| 1,000,000 records, with the people in a file | not measured | 124 seconds | not counted | 3,068 | 590 MB | 1,180 MB | 7,519 MB |

- The numbers of 0.3.0-dev.38 have two sources. The agent that leads the work measured 54, 32 and 395 seconds on 25 December 2026. The AI agent that wrote the change measured 38 and 567 seconds and counted the waits. That agent also measured this version on the six lines and got, in their order, 55, 7, 7, 12, 130 and 131 seconds. Its two runs with a million records took 17 and 7 seconds longer than the ones in the table, so one run gives such a time only roughly. The computer ran on its battery during the runs of 26 December, and nobody recorded whether it did the day before. On battery the agent that wrote the change measured 34 seconds for 100,000 records with 0.3.0-dev.38, where the run of the day before had 32.

- The delay comes from `bench/keys/delay.escript`, a program that stands between the command and the database and holds back everything that passes, for a millisecond in each direction. With it the run took 5 seconds more for its 1,054 waits. That is about 5 milliseconds for each wait, more than the two milliseconds of the delay itself. Nobody looked for where the rest goes, and nobody has tried a real network. So the run shows that the number of versions no longer sets the number of waits. It does not give the time with a database on another computer.

- The write-ahead log did not get smaller. The agent that wrote the change looked for the reason. Every converted row gets new values in its indexes, so its entries land on pages at random. The first change of a page after a checkpoint writes the whole page to the log. In a run with a million records PostgreSQL finished 13 checkpoints and wrote 1,010,524 whole pages, which are almost all of the log. The same agent then compared three settings, in one run each with a million records. With the defaults the log had 7,596 MB and the command took 137 seconds. With `max_wal_size = 32GB` and `checkpoint_timeout = 1h` there was no checkpoint: 1,337 MB and 123 seconds. With `wal_compression = on`: 5,280 MB and 218 seconds.

- No source has to change. This version changes no table definition and no function in the database, and 0.3.0-dev.38 changed none either. So a namespace that 0.3.0-dev.37 or 0.3.0-dev.38 deployed needs no new deployment. For an older one, read the notes of the versions in between. Nobody has changed the key of a namespace in use: the tests and the measurement made their own.

- While `aivk migrate` runs, the service keeps running and refuses every request. In one run each on one computer, with PostgreSQL on it too, a million roles with their history took 54 seconds, 100,000 records 8 seconds and a million records about two minutes. Each record was small and had one version. The command converts every version, so a record with twenty versions counts twenty times, and the time grows with the number of versions. A namespace that keeps its people in a file took about as long for its records. The command waits for the database three times for each batch of up to 1,000 versions, and not once for each version. With a program between the command and the database that held everything back for a millisecond in each direction, 100,000 records took 13 seconds. Nobody has tried it over a real network.

- Before a change of the key, make sure that the disk of the database has room for the write-ahead log and for a second copy of the tables. The change of a million small records wrote 7,586 MB of log, and right after it the tables took 1,191 MB instead of 595. According to its documentation, PostgreSQL reuses the space of the old rows for later rows after a vacuum, and the files do not get smaller by that. Almost all of the log was whole pages, which PostgreSQL writes again after each of its checkpoints. In one run with a `max_wal_size` of 32 GB and a `checkpoint_timeout` of an hour there was no checkpoint during the change, and it wrote 1,337 MB. That is a measurement and not advice: the documentation of PostgreSQL says that larger values of both can make the recovery after a crash take longer. How much of the log stays on the disk depends on the checkpoints, the archive and the replicas of the installation.

- The command makes five checks on each batch. A test fails when one of two of them is removed: that the versions of a record come in order, and that what comes back from the database opens with the new key and holds the same record. Three of them have no test: that the database changed every row of the batch, that it sent as many rows as the command asked for, and that no row is left at the end. For these three there is only a reading of the code by the agent that leads the work. The command opens every row that comes back and counts the rows of the table at the end, and that stops the same faults.

- An AI agent wrote this change. The AI agent that leads the work of the project read it once, and that reading is the only review. Nobody has reviewed its security separately.

## 0.3.0-dev.38

In this version `aivk migrate` changes the key of a service that keeps its people in the database. Until now such a service kept its first key, and a leak of that key had no repair. A service is a program that Aiv builds from a project and that keeps its records in PostgreSQL. Each record has an owner and can have editors and members. These are the roles. A namespace is the part of a database that belongs to one service. A service encrypts its records with a key that its operator keeps. A service with its people in the database also makes a seal with that key for each token and each role, and it ignores a row whose seal does not fit. A token is the secret that a person sends with each request.

- `aivk migrate PROJECT --postgres NAME --from OLD.toml` changes the key or the cipher of a namespace that keeps its people in the database, as it already did for one that keeps them in a file. `OLD.toml` is the `aiv.toml` from before the change. The command encrypts every version of every record again and seals every token, every role and every row of the history of the roles again. All of it is one transaction, so everything changes or nothing does. If the command is stopped before its end, the old key still works: run the command again, or put the old `aiv.toml` back.

- After the change the tokens and the roles work as before, and a write that a client sends again still gets its first answer. Nobody has to run `aivk grants` again, and `aivk people add` and `aivk people remove` work at once. Keep the old key for as long as you keep a backup from before the change, because only the old key opens it.

- While the command runs, the service keeps running and refuses every request. Afterwards a service that still runs with the old key goes on refusing them, so the operator starts it again with the new one. A write that began before the change and would end after it writes nothing.

- A client that is reading a list in pages has to start again after the change. An answer with a page has the field `next`, which says where the following page starts. The service answers a `next` from before the change with status 400 and `{"error":"position"}`.

- A new key ends the use of old copies of rows. Somebody who can change the tables and has an old copy of a row can put back a token or a role that was removed. After a change of the key the service no longer accepts a copy made before it, because its seal was made with the old key. A row that somebody put back before the change is sealed again like every other one. Whoever has the old key can still read what was copied before the change.

- `aivk people list PROJECT --postgres NAME` is new. It prints a line for each person who has a token or records of their own, with the name, the number of tokens and the number of records. The [documentation](docs/guide/pages/access-and-roles.md#after-a-leak) says what to do if somebody could have the key or a copy of the tables: change the key, take away the tokens of every name on that list that you do not know, replace every other token, and only then start the service again.

- For such a namespace, `aivk migrate` now names each row whose seal does not fit, up to a hundred at a time, and changes nothing while one is there. `aivk audit --deep` names them too, except the rows of the history of the roles, which its login cannot read. Each row is named as the condition that finds it, for example `tokens WHERE token='\x3f…'`. A token or a role with such a seal gives no right. The operator deletes the row in PostgreSQL, with the login that deploys the namespace, and runs the command again. The [documentation](docs/guide/pages/access-and-roles.md#people-in-the-database) shows the statement. A named row of `ledger` is a version of a record, and removing it loses that version.

- The AI agent that leads the work of the project took the times in the table below, one run each, with `bash bench/keys/run.sh`. It used the `tasks` example and PostgreSQL 19 in a container, on one computer with 10 processor cores. Each line is one run of `aivk migrate` and one transaction, and each record had one version. The agent that wrote the change had measured 55 to 56, 31 and 425 seconds before. The tokens, the roles and their history go to the database a thousand rows at a time. Each version of a record goes alone, in a round trip of its own, as it does in a namespace with the file. So a version of a record takes about 15 times as long as a row of the roles or of their history. The [evidence](docs/research/evidence.md#people-and-roles-as-rows-of-the-database) has the same table.

| Namespace | Time of `aivk migrate` | Tables before | Tables after | Write-ahead log |
|---|---|---|---|---|
| 1,000,000 roles, 1,000,000 rows of their history and 10,000 tokens | 54 seconds | 677 MB | 1,369 MB | 1,886 MB |
| 100,000 records and 10,000 tokens | 32 seconds | 65 MB | 129 MB | 145 MB |
| 1,000,000 records and 10,000 tokens | 395 seconds | 596 MB | 1,192 MB | 7,557 MB |

- No source has to change. The change touches no table and no function in the database, so a namespace that 0.3.0-dev.37 deployed needs no new deployment. Nobody has changed the key of a namespace in use: the tests and the measurement made their own.

- While `aivk migrate` runs, the service keeps running and refuses every request. With the people in the database and PostgreSQL on the same computer, a million roles with their history took 54 seconds, 100,000 records 32 seconds and a million records six and a half minutes. Each record had one version. Each version of a record needs a round trip to the database of its own. So with the database on another computer, each millisecond of the way there and back adds about 17 minutes for a million versions. That is arithmetic, and nobody has measured it. A namespace with the file converts its records with the same code. Nobody has timed one since an earlier measurement, in which 100,000 versions of small records took almost two minutes.

- Before a change of the key, make sure that the database has room for a second copy of the tables. They need about twice their space until PostgreSQL uses the place of the old rows again. The change of a million records also wrote 7.4 GB of write-ahead log. How much of it stays on the disk depends on the checkpoints, the archive and the replicas of the installation.

- `aivk migrate` seals the tokens and the roles again as they are. So a role that somebody made with a leaked key stays, and no command finds it. The owner of a record sees it in the list of the people of the record and can take it away. A token that somebody added with a leaked key stays too, until the operator replaces the tokens of that person. After a leak the key needs a new value. Another `key_id` for the same value does not help.

- `aivk audit --deep` does not open the history of the roles, because the login that it uses cannot read that table. A row of the history that does not open shows only when `aivk migrate` stops and names it.

- An AI agent wrote this change, and the AI agent that leads the work of the project read it once. Nobody else reviewed its security.

## 0.3.0-dev.37

In this version a web service can keep its people and their roles in PostgreSQL. Until now they were in a file, which an operator replaced and activated for each new person. A service is a program that Aiv builds from a project and that keeps its records in PostgreSQL. Each record has an owner and can have editors and members. These are the roles. A namespace is the part of a database that belongs to one service. A form is a file in a project that states rules, for example who may read a record. A person approves it. The Kit is `aivk`, the command-line tool of Aiv.

- `aivk deploy --postgres NAME --people-in-database` deploys a new namespace that keeps its people in the database. It is for a web service in which each person creates their own records. The field `owned` in the form of the service says how many records each person may have. `aivk grants` then activates the forms without a file. An existing namespace cannot change from the file to the database or back.

- A new person needs no file and no activation. `aivk people add PERSON` reads the SHA-256 of a token from its input, and a person can have several tokens. `aivk people remove PERSON` removes them all, and with `--one-token` only the one that it reads. It fails if it removed nothing.

- People can share a record. The form `access/NAME` has the new field `share.by`, with `none`, `owner` or `editor`. Without it nobody shares, as before. A record then has the address `/NAME/{key}/people`: a `POST` with a person and a role gives the role, the role `none` takes it back, and a `GET` lists the people of the record. An owner gives the roles editor and member. An editor gives only the role member and changes only members. The owner of a record never changes. Everybody but the owner can leave it.

- `owned` goes up to 1,000,000 records for each person in such a namespace. With the file it stays at 64.

- A request sends fewer statements to the database, because the statement that reads or writes a record also checks the token and the role. The [evidence](docs/research/evidence.md#people-and-roles-as-rows-of-the-database) says how they were counted.

| Request | Statements with the file | With the people in the database |
|---|---|---|
| Read a record | 5 | 1 |
| Write a record | 8 | 2 |
| Send a write again | 6 | 1 |
| Create a record | 8 | 2 |
| List 20 records | 10 | 1 |
| Share a record, or take a role back | not possible | 2 |
| List the people of a record | not possible | 1 |

- Requests went over HTTP to a database on the same computer, in three runs of 200 reads and 18 writes each. The median time of a read was 3.9 to 7.2 ms with the file and 1.5 to 2.0 ms with the people in the database. That of a write with the file was 8.4 and 9.8 ms in two runs and 64.2 ms in the other, and with the people in the database it was 4.5 to 5.9 ms. Other work ran on the computer at the same time. `bash bench/grants/run.sh` repeats the counts and the times.

- The service login can only read the tables and call three functions that `aivk deploy` installs. Each row that gives a right has a seal made with the key of the service, and the service ignores a row whose seal does not fit. `aivk audit --deep` opens every seal.

- PostgreSQL ends each statement of such a request after 1.5 seconds, and the service sends a statement only while at least 2.5 of the 5 seconds of the request are left. This keeps a refused change from happening later, with two exceptions. If the connection to the database breaks, or PostgreSQL needs more than a second to write or to answer, a change can be there although the service refused the request. Send the same request again: it changes nothing a second time.

- One review of the security of this change found two faults before publication, and both are corrected. An editor may remove only members. But when an editor removed a person who had no role on the record, and the owner made that person an editor at the same moment, the removal took the new role away. And a change could happen after the service had refused the request, because each wait inside the database had a limit of its own and the waits added up. A test repeats each of the two. Only the lead of the project has read the corrections.

- No source has to change. An access form without `share.by` counts as `none`, and a namespace that uses the file needs no new deployment. Both were tried with the `tasks` example and not with a namespace in use.

- Only a web service in which people create their own records can keep its people in the database. In such a service only the owner writes a record: an editor cannot change it and reads more fields than a member. Services with a page, a publication, collections, a queue, several databases or records with operations of their own use the file. A namespace cannot change from one to the other. To move a service to the database, deploy a new namespace. No command moves the records of one namespace to another.

- The key of a namespace with its people in the database cannot be replaced yet. If it leaks, the only repair is a new namespace with a new key, and no command moves the records to it.

- Somebody who can change the tables and has an old copy of a row can put back a token or a role that was removed. `aivk audit --deep` does not notice. They can also set back the count of the records that a person owns, and that person can then create more than the limit.

- Sharing has no limit of its own. Whoever may share a record can add any number of names, and each change adds a row to the history in the database. The name of a person is permanent. Whoever is added later under a used name has its records and roles.

- Somebody who has the password of the service login and reads the log of PostgreSQL with the parameters of the statements can repeat what a person sent. Keep the logging of parameters off.

- Nobody measured a database on another computer. Nobody tried a service with many people: only single statements were tried, in `psql`, with 100,000 people on one record.

## 0.3.0-dev.36

In this version a service waits once for a statement that it has sent to PostgreSQL before on the same connection. Until now it waited twice for every statement. A service is a program that Aiv builds from a project and that keeps its records in PostgreSQL. In a round trip, the service sends something to the database and waits for the answer. The Kit is `aivk`, the command-line tool of Aiv.

- Many requests send the same statements. A service now prepares each of these statements only once on each connection: PostgreSQL keeps the statement under a name. The first use of a statement on a connection takes two round trips, as every use did before. Each later use takes one. Before, the service sent the text of the statement, waited for PostgreSQL to say which types its parameters have, then sent the values and waited again, and PostgreSQL parsed and planned the text on every use.

- A request sends as many statements as before, and each of them takes one round trip once the connection has sent it before. A record with roles is one that only its owner, its editors and its members may use. On a connection that has sent the statements before, a write to such a record takes 8 round trips instead of 16 and a read 5 instead of 10. A read of a record without roles takes 1 instead of 2. Pages of a list that need 7, 8 and 20 statements take 7, 8 and 20 round trips instead of 14, 16 and 40.

- With the `tasks` example and a database on the same computer, the median time of 400 requests that create a record with roles went from 7.2, 5.9 and 6.2 ms in three runs to 4.6, 4.4 and 3.9 ms. The median of 400 reads went from 2.8, 3.3 and 3.2 ms to 2.2, 2.3 and 2.3 ms. The runs alternated between the two versions on one computer, while other work ran on it. Nobody measured a database on another computer, where each round trip takes longer.

- A connection remembers up to 64 statements of up to 16 KiB each. Any other statement takes two round trips on every use, as before. The commands of the Kit for operators, such as `aivk deploy` and `aivk audit`, send their statements as before.

- If somebody changes a table or a function while the service runs, so that a prepared statement returns other types, PostgreSQL refuses the statement. The request fails, and the service opens a new connection for the next one. A service has four connections, so up to four requests can fail after such a change. Before this version, none failed. A change that keeps the types does not make a request fail.

- PostgreSQL can keep the plan of a prepared statement, and it makes a new plan when it has counted the rows of the table again. Keep autovacuum on, as it is by default, because autovacuum counts them. In one trial in `psql` with autovacuum off, a table grew from 20 rows to 200,000, and a prepared lookup took 15 ms. After `ANALYZE`, the command that makes PostgreSQL count the rows again, it took 0.02 ms. Nobody tried that with autovacuum on.

- Nobody has tried a service behind a connection pooler such as PgBouncer. A pooler can give a service another database connection, where its prepared statements do not exist. So connect the service to PostgreSQL directly.

- The [evidence](docs/research/evidence.md#one-round-trip-for-a-repeated-statement) has the tables and says how the round trips were counted. No script of the repository repeats the counts or the times. A test counts how often the service writes to a connection: twice for the first use of a statement and once for each later use.

## 0.3.0-dev.35

This version makes `aivk build`, `aivk run` and `aivk bundle` faster for a program with many modules. The Kit is `aivk`, the command-line tool of Aiv. To build a program, the Kit writes one Erlang file for each module, compiles those files and packs the result. An equation is a function. Each time below is the shortest of three runs on one computer with 10 processor cores, while other work ran on it, with projects made for the measurement.

- The Kit compiles the modules in parallel, as many at a time as the computer has processor cores. Before, it started `erlc` once with all files, and `erlc` compiles one file after another. That was about four fifths of a build in the measured projects. For a project of 300 modules with 100 equations each, `aivk build` went from 17.9 seconds to 4.7 and `aivk run` from 18.8 to 5.6. With 100 modules a build went from 6.2 seconds to 1.8, and with 30 modules from 2.1 to 0.8.

- In every project that was compared, the compiled modules have the same bytes as before. A test compares them with those of `erlc +deterministic`, the command that the Kit used before, for three examples of the repository. For the three projects above and the project with long decisions below, every file of the packed program was the same before and after.

- Compiling needs more memory, because several modules are being compiled at once. For the 300 modules it went from 73 MB to 227. A decision is an equation written as rows. Ten modules that each have a decision of 3,000 rows such as `x > 1` compiled in 2.5 seconds instead of 11.6 and needed 672 MB instead of 204. More processor cores mean more modules compiled at once, so a build should need more memory on a computer with more cores. Only a computer with 10 cores was measured.

- `ERL_FLAGS="+S 1:1"` makes the Kit compile one module at a time again. The 100 modules then needed 95 MB. This has no effect in a project with a user interface or with external packages, because the Kit does not pass that variable on there.

- If a module does not compile, the Kit compiles the files once more, one after another as `erlc` does, so the error for a module that does not compile (`B002`) has the same text in every run. Compared with earlier versions, that text begins with `escript` instead of `erlc`, because `escript` is the program that the Kit starts. A build that fails this way takes longer than before.

- The Kit no longer starts `erlc`. It still needs `escript` on the path.

- `sh bench/modules/run.sh` repeats the measurement of the times. The [evidence](docs/research/evidence.md#compiling-the-modules-in-parallel) has the tables.

- On a computer whose processor cores are busy, the gain is smaller. With the Kit of this version, a build of the 300 modules took 13.7 seconds while two test suites used all cores of the computer, and 4.9 seconds later, when it was quieter.

- Every build still compiles all modules again, because the Kit does not keep the compiled modules of an earlier build. `aivk check` takes as long as before, 1.9 seconds for the 300 modules. A project of one to three modules builds as fast as before.

- The measurement ran with Erlang/OTP 29 only. When a module does not compile, the Kit calls `erl_compile`, the module of OTP that `erlc` itself uses. OTP does not document it, so another version of OTP could change it, and the text of a failed build could then change or be missing. A test compares that text with the text of `erlc` and would find such a change.

## 0.3.0-dev.34

This version makes `aivk check` faster for a module whose equations name the type of a parameter. The Kit is `aivk`, the command-line tool of Aiv, and an equation is a function. An annotation is a type written after the name of a parameter, as `Int` in `f x Int = x + 1`. To infer an equation is to work out its types, and an equation needs an annotation if its types are different without it. The Kit removes an annotation that its equation does not need, so every check asks, for each annotation, whether the equation needs it. A decision is an equation written as rows, and each row has a condition and a result. Each time is the shortest of three runs on one computer, with modules made for the measurement.

- Each annotation now costs one more inference of its equation. Before, the Kit inferred the whole module again as many times as the largest number of annotations in one equation. It made a copy of every equation without its first annotation and inferred the module with those copies, then did the same for the second annotation, and so on. The type checker now infers the copies in the same pass as the module, after its equations. A module with a decision of 4,900 rows and one more equation with three annotations took 0.38 seconds to check and now takes 0.14, as long as the decision alone. A module of 3,000 equations of three rows, each with three annotations that it needs, took 1.00 seconds and now takes 0.53. Without annotations it takes 0.16.

- `aivk check` does less work when it finds an annotation to remove. Before, the Kit inferred the module once more without the annotation, then checked the whole project without it, and then checked the corrected project again. It now skips the extra inference unless an equation loses two annotations or is one of several equations that use each other, and it never repeats the check of the corrected project. For a decision of 4,900 rows written as `f x Int =`, the check went from 0.65 seconds to 0.36. After a build has removed the annotation, a check takes 0.14.

- So the first check and the first build of a project with such an annotation are shorter. The project that 0.3.0-dev.33 measured has that decision and the call `print(f(1))`, which a build writes as `1 |> f print`. Its first `aivk check` went from 1.00 seconds to 0.55 and its first `aivk build` from 1.70 to 1.24. A second build takes 0.82 seconds in both versions.

- The Kit is expected to remove the same annotations as before. The tests that say which annotations stay and which go pass unchanged, and two are new: equations that use each other, and a module of 300 equations with two annotations each. Nothing else compared the two versions.

- The change is in the type checker that Aiv inherited from Gleam. It can now infer functions after a module without adding them to it (`infer_module_with_probes` in `compiler/core/src/analyse.rs`). It infers them in a copy of what it knows about the module, so the module, its warnings and its errors stay as they are.

- `sh bench/annotations/run.sh` repeats the measurement of the modules. The [evidence](docs/research/evidence.md#the-cost-of-a-type-annotation) has the tables.

- An annotation that its equation needs still costs one more inference of that equation on every check. The Kit keeps nothing between two commands, so it cannot know that it asked before.

- Each kind of correction that a build makes still costs at least one more check of the whole project. Without the annotation, the first check of the project above takes 0.27 seconds because of the call `print(f(1))`, against 0.14 after a build.

## 0.3.0-dev.33

This version no longer writes the rows of a long decision one inside another, with one exception in Erlang. A decision is a function written as rows, and each row has a condition and a result. The Kit is `aivk`, the command-line tool of Aiv. It writes Erlang or JavaScript from a program, and `erlc` is the Erlang compiler. Each time is a single run on one computer, with decisions made for the measurement.

- Rows that test whether one value equals a number or a text are one `case` in Erlang. Such rows are `x == 0 -> "zero"` and `x == 1 -> "one"`, with an `Int` or a `String` after `==`. Two or more of them, one after another, are now one `case` on `x` with a clause for each row. Before, each row was a `case` inside the row before it. A row with any other condition ends that `case`, and the rows after it can start a new one. For a decision with 4,900 rows that compare a number, `erlc` made the same lookup from both forms. It needed 3.3 seconds for the old form and 0.4 for the new one. The first `aivk build` of that decision went from 5.4 seconds to 1.7, and a later build of the same project from 4.0 to 0.8. With rows that compare a text the first build went from 4.6 seconds to 2.3. The [measurement](docs/research/evidence.md#building-a-long-decision) has the numbers, and `sh bench/rows/run.sh` repeats its two large tables.

- A decision with thousands of rows runs in JavaScript. Its rows are now the cases of one `switch`. Before, each row was a block inside the block of the row before it, and Node 22 failed with `RangeError: Maximum call stack size exceeded` when it called a function with more than about 1,650 such rows. 0.3.0-dev.32 measured the size of that JavaScript and did not run it. For 4,900 rows the file went from 3 MB to 214 kB. Where the rows test whether one value equals a number or a text, the `switch` is on that value: Node answered 200,000 calls of such a decision with 4,900 rows in 4 milliseconds.

- `aivk check` is faster for a long decision. To find a condition that repeats, the Kit compared each condition with all conditions before it. It now keeps them in a set. For 4,900 rows the first check of a project went from 1.7 seconds to 1.0, and a check after the first build from 0.30 to 0.14.

- The Kit keeps the option `inline` of `erlc` for every module. 0.3.0-dev.32 measured what the option costs `erlc`, and this version measured what it gives. A loop of 300 million rounds that calls two functions of one line took 0.67, 0.94 and 0.67 seconds in three runs with the option, and 1.37 seconds in each of three runs without it. For the 4,900 rows written as one `case` the option made no clear difference to `erlc`: 0.42 seconds with it and 0.40 without.

- In Erlang, rows with any other condition, such as `x > 1`, are still a `case` inside the row before. The first build of 4,900 of them went from 4.6 seconds to 3.9. In JavaScript the engine tries such rows from the top: a call that reached the last row `_` of 4,900 rows took 78 microseconds in Node.

- The first check and the first build of a project can take much longer than later ones. The decisions of the measurement name a type that the Kit can infer, `f x Int =`. The Kit checks the module again without such an annotation, and the first build removes it from the source. With the annotation a check of the 4,900 rows took 1.0 second, and without it 0.14.

- The type checker still reads a decision as one `case` inside another for each row. So the time of `aivk check` grows faster than the number of rows: after the first build it took 0.04 seconds for 2,000 rows and 0.14 for 4,900. The Kit still refuses a decision with about 5,000 rows (error `P003`). When it builds for Linux ARM64, it still refuses a decision with 510 or more rows such as `x == 1` (error `N003`).

## 0.3.0-dev.32

This version makes the build of a long decision fast. A decision is a function written as rows, and each row has a condition and a result. The Kit is `aivk`, the command-line tool of Aiv.

- A decision with thousands of rows builds in seconds. For one with 2,000 rows `aivk build` took 35 seconds and now takes 1.5. One with 4,900 rows takes 5.4 seconds. The numbers are from a measurement with one shape of decision, up to 4,900 rows. The Kit writes Erlang, and `erlc`, the compiler of Erlang, makes the program from it. Each row of a decision became a `case` inside the row before and was indented 8 columns further. So the spaces of all rows together grew with the square of the number of rows, to 80 MB for 2,000 rows, and `erlc` needed almost all the time of a build to read them. The Kit now writes at most 80 columns of indentation. The [measurement](docs/research/evidence.md#building-a-long-decision) has the numbers, and `sh bench/rows/run.sh` repeats it.

- The JavaScript of a long decision is smaller for the same reason. For 4,900 rows `main.mjs`, the generated JavaScript, was 168 MB and is now 3 MB. It still has about 630 bytes for each row, most of them spaces.

- From about 2,000 rows on, the time of a build still grows faster than the rows, because each row is still a `case` inside the row before. For 4,900 rows `aivk check` alone takes 1.7 seconds, and `erlc` takes 3.3 of the 5.4 seconds of a build. `erlc` spends 1.4 of its 3.3 seconds on the option `inline`, which the Kit sets for every module.

- The guide for Linux ARM64 states a limit that was there before this version. A function may use 4,080 bytes of stack for its own values, and the Kit refuses a decision with 510 or more rows that each compare a number: `N003 · Stack frame too large in main.f`. Here `main.f` is the function `f` of the module `main`.

## 0.3.0-dev.31

This version corrects what the audit of 0.3.0-dev.29 found and 0.3.0-dev.30 left open. Six agents read the code of 0.3.0-dev.29, each one area, and reported 56 findings. 0.3.0-dev.30 corrected four of them, and this version corrects 49 more, each with a test. One of the last three is now a stated limit, and two wait for a new design. The Kit is `aivk`, the command-line tool of Aiv.

- A text template with a name in braces and text after it keeps its value. `f"${seat}s"` is written `f"$seat" <> "s"` by a build. In 0.3.0-dev.30 a build could write `f"$seats"`, and the program showed the value of `seats`. The Kit still asks about three shapes and changes nothing: a template in a stage of a chain, one in the guard of a pattern, and `f"$${price}"`, which can mean a dollar sign before the value or plain text.

- The Kit also asks what `f"{seats}"` means when `seats` is a value of the module, and not only when it is a parameter.

- The Kit no longer takes `// price.each` or `// count` after a value for a comment of another language. In 0.3.0-dev.30 a build removed it, so `share total = total // price.each` lost its end and returned `total`. Now the line is refused, because `//` is a division in some languages and starts a comment in others, and the Kit cannot tell which one is meant. A comment that is one word after a value, as in `n // half`, is refused for the same reason.

- `Pair(b: b, a: a)` is accepted, and a build writes `Pair(a, b)`. Fields with their names can stand in any order.

- `json.get(json.obj([...]), "b")` inside other calls is accepted. The Kit corrected it into a chain that it then refused with `P007`.

- A build writes a space between the inputs that it moves before a pipe.

- One equation can have 5,000 levels. Each row of a decision, each operator and each nested parenthesis is a level. A deeper one gets `P003` with its place. In 0.3.0-dev.30 the Kit crashed at 3,000 rows.

- A refusal in a module of thousands of rows needs far less memory.

- A missing import has the code `A002`. It had `T001`, which also means other things. `T001` stays where an import is not enough, as in `main does not import price, and price exports no half`.

- In Gleam sources, `exports` and `calls` of the form of a module also hold for public constants.

- A division by zero in the condition of a `case` gives zero on every target. On the Erlang VM and on Linux ARM64 the row did not apply, so a program took another row than in a browser.

- On Linux ARM64, `json.int` stops the program for a whole number that does not fit in 64 bits. It returned the fallback value.

- A Linux ARM64 program can have more than 1 MiB of code. If a single function is too large, the Kit names it with the new code `N009`.

- A Linux ARM64 program that ends without a failure has the status 0 whatever `main` returns, unless it has the grant `Machine`.

- A console program that fails says in one line which function failed and why, and ends with the status 1. It ended with 127. On Linux ARM64, a program that stops because a number got too large says so before it ends with the status 123.

- A worker, a program that answers one JSON value for each line of its input, answers with an empty line if an integer has more than 8,192 bits, or if anything but JSON white space follows the value.

- In a browser client, a `Float` that gets too large stops the program as on the other targets, and `0.0` and `-0.0` are two values. A client that needs this gets the new file `aiv-number.mjs`.

- A pattern can be a `Float` on Linux ARM64.

- `aivk check` refuses a name of more than 240 characters where it stands. Before, the Erlang compiler refused the built module without a place.

- `aivk build --target javascript` asks for the approval of exactly the forms that it builds.

- `aivk form --merge` leaves a field open if one branch removed an entry that the other branch changed, or if both branches created the form with different values. It took one of the two without a word.

- `aivk form --merge` keeps a value that somebody chose when it runs again.

- If two branches each had an approval, `aivk form --merge` writes the seal of the merged forms without a signature and says that an operator signs again.

- The approval of an outside service covers the types that belong to the other forms, and the review lists them. A project with such types needs one new signature for that service.

- A seal of the project with a line that no form can have is refused. Such a line could print a sentence that looked like a message of the Kit.

- The Kit refuses a trust file or a private key that another account of the computer could replace, or that lies in another checkout of the project.

- `aivk repartition` stops if one of the two projects has no approval where a trust file is set. `--rollback` asks too.

- `aivk evidence --out` does not write into `contracts` or `samples`.

- The check before a push searches the commits that git sends, and not the local replacements of them.

- The message about a conditional store, `A010`, names a command that works.

- `aivk generate --gleam` makes the plan of a storage table again. A Gleam project has the same `aiv.toml` as any other, with the forms of its modules and `visible/TABLE`. In 0.3.0-dev.29 and 0.3.0-dev.30 the command asked for the form and then refused the `aiv.toml` of a project that had it.

- `aivk generate --gleam` accepts `infra/entities.aivl`, which it refused with `I007`.

- A transition cannot have the name `aiv_bridge`. Every other module was already refused with that name.

- A request id has to be new only for the same person on the same record. Another person can use the same one. In 0.3.0-dev.30 the request id of one person could block another person, in a service with roles and without collections. A person can also send the id that the queue uses for its own note: the service stores a digest of the person together with the id, so no id of a person can be taken for one of the queue.

- An answer that the queue keeps can be read only in the row and the column where it was written. It was bound to its delivery alone, so somebody who could write to the tables of the queue could put one answer in the place of another.

- `aivk dispatch` asks about deliveries whose result is unknown within `--limit` and `--workers`, and starts with those that have waited longest. After a long failure of an outside service it asked about every one of them, one at a time.

- The report of `aivk dispatch` stays fast with many finished deliveries. With a million of them its query took 11.1 seconds, and it takes 0.09 seconds now.

- A service reads its list of people again only when the file has changed.

- A service refuses an integer with more than 2,466 digits, also one that an operation on a record computes. It refuses a longer one while it reads the request, and no longer reads the whole number first.

- One token can hold eight live connections to rooms in each running service. One more ends the oldest.

- A service of 0.3.0-dev.30 cannot go on with its namespace, the part of the database that belongs to it. The queue has a new column and a request id is stored in a new form. Deploy the service with a new name after `--postgres`. This version has nothing that carries the records over.

- Sixteen connections that send nothing no longer stop a service. A service reads up to 128 requests at once and answers 16 of them. The TLS handshake and the head of a request have three seconds together. In 0.3.0-dev.30 they were enough to keep everybody else waiting. More than 128 of them still are.

- `aivk serve` for generated reads survives connections that a client resets. It gives the head of a request eight seconds in all, and it answers only requests for the address that it printed.

- A token has up to 16 sessions and 8 live pages. One more ends the oldest. Before, one token could take every session of a service.

- A page can be saved with every field full, also with accented text and line breaks.

- A page can be opened whatever text its record holds. It shows a value that no control of the form can hold as plain text, and saving the page leaves that value as it is.

- The form of a call refuses 204 and 205 in `accept`, because such an answer has no body to read.

- A value that stands after the `?` in the path of a call can be empty, `.` or `..`. As a segment of the path it still cannot, and such a call is `Unsent` with the reason `Denied`.

- The check of the documentation reports a link that leads to no page.

- Each code of a message has one meaning, and `aivk teach --error` explains that one.
  - `aivk context`, `ticket`, `focus`, `skeleton`, `describe`, `discover` and `teach` say `C002` for a module or a function that does not exist, and name it. They used `C001`, `C002` and `D001` for the same thing.
  - `aivc`, the compiler of functions that move amounts between balances, has codes of its own: `R012` for a number that is too large, `R013` for a fault of clang++ and `R014` for a wrong input row. `N001` to `N003` are only about Linux ARM64.
  - `aivk single` says `IO03` for a program that is too large or that is not UTF-8.
  - The explanation of `A000` is about `aiv.toml`. `E205`, which nothing printed, is gone.
  - Each code about a form, from `U000` to `U025`, has one meaning, and `aivk teach --error` explains it for every kind of form. Fourteen of them are new, because one code stood for several things.
  - `aivk contract record` says `U010` if nothing was sent, and `U024` if the request may have left. If you repeat a call after `U024`, the outside service can carry it out twice, for example charge a customer twice. Both were `U010`.
  - A missing approval is `U011` for the project and for an outside service, and the message names the command that signs. `U006` says only that the forms are not as they were approved.
  - A wrong `aiv.toml` is always `A000`. One place said `A001`.

- `aivk teach` prints the lessons that it has and then fails with `C001` if one of the lessons you asked for does not exist.

- `aivk impact` takes the project before the change with `--against`, as `witness` and `check-rule` do. `--baseline` is gone.

- Two builds of the Kit that differ only in the HTTPS client for outside services, in `aiv/ui` or in its browser scripts count as two different Kits. So a ticket or an approved revision from one does not fit the other.

- Messages about outside services name forms. Some still named tables that `aiv.toml` had before 0.3.0-dev.29.

- `just escapes` replays every case that a review found, on the server Kit and on the native Kit, and prints one line for each.

## 0.3.0-dev.30

This version closes three gaps in the approval of forms that an audit of 0.3.0-dev.29 found, and the four known defects of the forms in that version.

- An approval covers which forms there are. In 0.3.0-dev.29 the seal of a project listed only the values that differ from the value a field starts with. A form with only such values left no line, so an author could add or remove it after the signature and `aivk build` still said `Approved`. A new form of `web` was built that way, and so was a project whose form of `access` somebody had removed. The seal now has a line for each form, and the build stops with `U006` and `+ web/tasks` or `- access/task` until an operator signs again. A seal that 0.3.0-dev.29 wrote needs one new signature.

- An approval covers the order of the fields of a type that belongs to a form. Such a type is in a file beside the form, with the name of the form and the ending `.aivl`. The Kit compared the approved lines and the lines of the project without their order, so two fields of an input could change places after the signature. Now the whole approved text has to be the same, and a review shows each of these types as a declaration with its fields in their order.

- `aivk deploy`, `migrate`, `grants`, `rebalance`, `provision`, `generate` and `aivk build --target javascript` ask for the approval of the forms where a trust file is set. In 0.3.0-dev.29 only `build`, `bundle`, `run`, `serve` and `dispatch` asked. `aivk audit` and `aivk grants --disable` never ask, so an operator can always look and stop a service.

- `aivk form` says at once if a value names a state or a call that does not exist. `aivk form queue/payment Pending.send=gateway.nothing` writes the value and ends with the refusal that `aivk check` would print, because the form of `gateway` has no such call. The same holds for every other form that the program contradicts. The Kit says nothing about a form, a module or a record that is not there yet, nor about a field that is still open.

- `aivk check` lists several open fields of a form one by one, each on its own line with a whole sentence. A second kind of problem begins at the margin with its code. Until now only the first field had a sentence, and the second code stood under the first.

- The folder of a project can stand after the name of every form, as in `aivk form access/project doc notes=member`. Until now a form of `access` took `doc` for a field of the record. A word that is no field of the record is now refused with `U002` and the fields that exist.

- `aivk form` counts the fields of an access form as its listing shows them. For `access/project` it said `3 of 3`, although the form lists twelve.

- A record, a field, a list or a route can have a name such as `case`, `test` or `import`, and its form takes it. For a record `Case`, 0.3.0-dev.29 refused `aivk form access/case` with `U000`, so the program could give nobody a role. An outside service or a transition still cannot have such a name.
  - For a module such as `src/test.aivl`, the command that `A001` names works now. `aivk check` then refuses the module itself with `T001`, because no module can have such a word as its name.

- `aivk form modules/main grants` names the effects that a module can have. It named a lesson that does not exist.

- The instructions of a new project say `Do not change contracts/ or the tests.` The sentence before could be read as an order to repair them.

## 0.3.0-dev.29

- A form is named by its folder and its name. The command for the service `gateway` is `aivk form outbound/gateway`, and it was `aivk form gateway`. The name of a call or a type follows as before, as in `aivk form outbound/gateway.charge`. `aivk form` without a name lists every form of the project with what is still open. A form that an earlier Kit wrote has to be filled again.

- `aivk form --merge` merges the forms that git could not merge. Different fields merge, and a list merges entry by entry: an entry that one branch added is in, and one that a branch took out is out. If two branches gave one field two values, the command names both and the field stays open. A clone that has `git config merge.aiv.driver "aivk form --merge %O %A %B"` and the line `*.aivf diff=aiv merge=aiv` in `.gitattributes` does it inside `git merge`.

- A list in a form changes by one entry. `aivk form outbound/gateway charge.refuse+=409` adds one and `charge.refuse-=409` takes one out.

- `aiv.toml` holds no contract with an outside service. The Kit refuses the table `[outbound.NAME]` and names the form that takes its place, `contracts/outbound/NAME.aivf` with the types in `NAME.aivl`. `aivk form outbound/shop host=localhost port=8443` begins one. A test server on the same machine still needs no signature. If two inputs of a call are both a `String`, one of them needs a type of its own, as in `PlaceInput(key Key, sku String)`, because inputs go by position.
  - The line `samples = { replies, sha256 }` goes with the table. The seal of a contract lists each stored reply. A field that no stored reply shows is a claim that `aivk check` names, and it is no longer refused.

- The queue of deliveries has a form in place of the table `[dispatch]`. `aivk form queue/payment on=stage deadline_seconds=86400 Pending.send=gateway.charge Pending.key=key Pending.request=bank.charge Pending.settle=bank.charged` fills it for the record `Payment` of `main`.
  - Each state that asks for a call has fields of its own, and the order of the states means nothing. In a service with roles, `people` lists every state that a person may write, including the one that asks for the call.
  - A lookup has the fields `Pending.lookup`, `Pending.lookup_key`, `Pending.lookup_request` and `Pending.lookup_settle`.
  - The signature of an outside service also covers the other forms of the project, and its review shows them. If one of them changes, the service needs that signature again.

- Who reads a field and what a web service offers are contracts with forms, and `aiv.toml` holds none of it. The Kit refuses `[access]`, `[web]` and `[encryption.visible]` and names the form that takes the place of each.
  - `aivk form access/page title=member content=editor` names the lowest reader of each field of the record `Page`. Without a value the form lists every field, and one that nobody mentions belongs to the owner. The fields that SQL sees in plain text are a list of their own, as in `sql.plaintext=status`. A publication is `publish.field=status publish.minimum=2`.
  - `aivk form web/pages list=false` offers the record under `/pages`. `list=true` adds the list of keys, and `owned=2` gives each person two records of their own.
  - `aivk form queries/length operation=page.length reads=title` offers a function. `reads` names the fields that the function gets, and the Kit makes their type unless the program declares one.
  - `aivk form collections/nodes limit=64 write=editor refs='flow flows'`, `aivk form records/tasks create=project.create` and `aivk form pages/pages view=screen.view update=screen.update` hold what the tables with these names held. A list says `document=true` and `rooms=true` in its own form.
  - `aivk form visible/books columns=id,title` names the columns that SQL may show.
  - The short entry `web.service` is gone, so every project names `entry`. The settings of a service with several servers are `shards` and `rebalance` under `[postgres]`, and `compatibility` stands under `[ui]`.
  - `aivk check-rule` names a changed setting by its form, as in `records/tasks.write`.

- A function that moves amounts between balances has a form in place of the table `[transitions]`. `aivk form transitions/inventory balances=free,held,sent` says which numbers are balances, and `contracts/transitions/inventory.aivl` has the types of the state and of the inputs, as `State(free Int, held Int, sent Int, revision Int)` and `StepInput(action Int, qty Int)`. A contract can also fix the move itself. `amount=qty by=action routes='1 free->held'` says that the input `qty` is the amount, and that it moves from `free` to `held` when the input `action` is 1. `aivc` reads the same files.

- What a module may use and do has a form, and `aiv.toml` keeps only settings: `entry`, `[encryption]`, `[postgres]` and `[ui]`. The Kit refuses `[modules]`, `[intent]`, `[inputs]` and `[external]`. For a module it names the command with the values that the table had.
  - `aivk form modules/main exports=main imports=aiv/console,price calls=price.total grants=Print` is the form of `src/main.aivl`. `aivk new` writes the first one. A source without a form is not allowed to do anything.
  - A module that says nothing about `calls` may call no function of another module of the project. Until now it could call each one that its imports export, and `calls=any` still says that.
  - Each refusal about a permission ends with the command that would give it, as in `If the contract should allow it: aivk form modules/main calls+=price.discount`. This holds for a module that is not imported, a function that is not exported, a call that is not listed, an effect without its grant and a source without a form. With `--json` it is the field `command`. `aivk repair` gives the same commands in `expected.commands`, in place of `manifest` and `value`. `aivk discover --name` and `aivk teach --library=dict` print the command for a missing import.
  - `bill.goal`, `bill.params` and `bill.via` in the form say what the function `bill` is for and what it has to call.
  - The types of the parameters that a contract fixes stand beside the form, in `contracts/modules/main.aivl`, as `FitsInput(party Party, room Room)` for the function `fits`.
  - `advisories=warn` in the form of a module that uses Gleam or Elixir packages takes the place of `policy` under `[external]`.
  - In a project of Gleam sources, `main.effects=Print` takes the place of the table `effects`. An exported function without it has to be pure, and the Kit no longer asks for an empty list there with the code `E202`.
  - The installer of Aiv UI copies the source of each module and fills its form, and no longer changes `aiv.toml`.

- One signature covers every form that is not of an outside service. `aivk contract seal --key FILE` without a name shows what the forms grant, a line for each value, and writes the lines and the signature into `contracts/project.seal`. That file is text, so a pull request shows that `access/page draft` went from `editor` to `member`. `aivk build`, `aivk run`, `aivk bundle` and `aivk serve` ask for it only where `AIV_TRUST_FILE` is set. If a form is damaged, the message has the command with the approved values.

- If a form is still open, the message has the command that fills it, as in `Fill it with aivk form collections/books limit=..`

- A file of a form holds its name, and the name and the value of each field. What a field takes and what it is for is no longer in it, so a new version of the Kit can change its explanations without changing a form or a signature. The forms of 0.3.0-dev.28 are not read. Take them out of `contracts/outbound` and fill them again, as in `aivk form outbound/gateway host=localhost port=8443`.
  - If another version of the Kit wrote a form for other fields, the message `U012` names what differs, and `aivk form outbound/gateway --update` writes the form with the current fields. It keeps each value that still has a field and says which values are lost.

## 0.3.0-dev.28

- `aivk check` also refuses definitions without parameters that need each other through a condition, with the code `T006`. For `tide = "tide of " <> moon` and a `moon` that uses `tide` in one of its rows it says `tide always uses moon, and moon uses tide behind a condition. A definition without parameters takes the same rows each time. So either moon never uses tide, or neither ever gives a value. Remove one of these uses.` Until now the check accepted such a program. If the row applied, the run failed with `needs_itself`. If it did not apply, the program worked, and now it needs the row taken out.

- `T006` no longer advises a condition where it cannot help. If a function with parameters is in the circle, the message says that a parameter has to decide about the use, as in `let a parameter of label decide whether label uses moon`. The help text of `T006` explains the three cases apart.

- A program ends quietly with the status 141 when nobody reads its output any more, as in `aivk run shop | head -1` and with a built program. This holds for a program that prints and for a worker. It ends at the first print that fails, so nothing after that print happens. Until now it failed with a stack trace of Erlang, and `aivk run` added `R001`. If the output cannot be written for another reason, such as a full disk, the program says so and ends with 1. A program for Linux ARM64 ended with 141 already, and now it also does so if the process that started it ignores the signal for a closed pipe.

- A service with a fixed port starts and goes on if nobody reads the line with its address. Until now it ended. With `--port 0` it still ends, because nobody could learn the port.

- Two limits remain. A program cannot tell whether anybody read what the pipe had already taken, so it can end with 0 although its reader left early. A program that prints cannot go on and finish its work after its reader has left.

- If values need each other when the program runs, the program says it in one sentence, as in `tide needs moon, and moon needs tide, so neither can be computed. Remove one of these uses.` It names every value of the circle.
  - A console program ends with the status 1, and `aivk run` adds `R001` as for any failed program. Until now Erlang printed `{needs_itself,aivapp@@main,tide}` and a list of calls, and the status was 127.
  - A worker, a service and a dispatcher write the sentence to their error output. The line, the request or the delivery fails as before, and they go on. Until now they gave no reason.
  - JavaScript throws an `Error` with the sentence, where it threw `Maximum call stack size exceeded`. A definition without parameters and effects is computed once and kept, and the code for this is in a new file, `aiv-value.mjs`.
  - A program for Linux ARM64 prints the sentence and ends with the status 117, where it crashed with 139. If `aiv.toml` gives the program the `Machine` grant, it computes such a definition at each use, so it still crashes.

- Three messages are clearer. `Also T001 in row 3:` is now `Also T001 on line 3:`, because the number is a line of the file and not a row of a decision. The question `E208` ends with `If it is not intended, remove the call`, where it said `If it is not`. The help text of `E208` says that the message shows the calls that lead to the effect, and the other functions that now have it.

- `just targets-check` runs every unit test of the native Kit. Until now no recipe ran them, and one of them failed unseen: six private headers in `bench/arm64/pattern/sweep` named an effect that their functions do not have, so a build rewrote them. The headers are corrected, and the program that the bench builds is the same, byte for byte.

- `just cold-check` compares two decisions with independent references. It now also runs in a working copy that lies inside another checkout of this repository. Until now Cargo took the outer checkout for its workspace and stopped.

- The unit tests of the Kit no longer ask the package registry. One of them checks every example, and the example with external packages has the policy `strict`. So the test asked hex.pm, and it failed whenever the registry did not answer within ten seconds.

- Two answers of the Kit say that a module exists when only its import is missing, and a third lists the modules that exist. All three say what to write.
  - `T001` for `dict.new` without the import is now `main does not import aiv/dict. An operator adds it to imports of main in aiv.toml.` The same holds for a module of the project. Until now it said `main has no module dict.` If the module exists and exports no such function, the message says that, and if the import would close a circle, it says that too.
  - `aivk discover MODULE.FUNCTION --name NAME` also looks in the modules of the project that this one does not import, when nothing else matches. It prints the signature and the missing import. Until now it printed `none`. With `--json` these answers stand under `elsewhere`.
  - `A005` for a wrong module of Aiv lists every module that a project can import. `aiv/dict`, `aiv/flow` and the stores were missing.

- `aivk teach --library` lists the modules of Aiv, each with what it is for. `aivk teach --library=dict` prints the functions of one module with their types, and `--library=dict,text` those of two. Until now no lesson said which functions exist. The lines come from the checked modules, so they are what a program gets.

- `aivk teach --syntax` can stand beside other topics, as in `aivk teach --syntax --loops`. Until now the answer left the rules of the syntax out and did not say so.

- `aivk teach` answers the topics that it knows and names the others in its last line, as in `There is no lesson --imports. aivk teach lists them all.` Until now one unknown name or choice refused the whole request. With `--json` the others stand under `unknown`. A topic with an unknown choice, as in `--loops=while`, is answered as a whole. `--branch` can stand beside `--conditions` and `--loops`.

- `aivk teach` lists its lessons by kind of program, such as one that reads JSON or one that calls an outside service. In each line the lessons to read first stand before the others. Until now it was one list of 85 names.

- `aivk new` says where to learn. For `--web`, `--records` and `--ui` it prints the request for the lessons of that kind of program. The `AGENTS.md` of a new project begins with the same advice.

- `tools/cli/tests/needs.rs` keeps 26 needs, each with the command of the Kit that answers it and the words that the answer must hold. Most of them come from the authors of earlier trials, who looked for the answer in the documentation. The Kit of 0.3.0-dev.26 answered 18 of the 26, and this one answers all of them. The test also limits how many tokens the lessons for each kind of program may cost.

- The product book says [why nine authors read the documents of the repository and not only the lessons of the Kit](docs/research/evidence.md#why-the-authors-read-documents-and-not-lessons), with counts, and what the Kit answers today to each of their needs. The [roadmap](docs/research/roadmap.md#what-an-author-needs-from-the-kit) says what is left to do.

## 0.3.0-dev.27

- Several messages of the Kit say more clearly what is wrong and what to write.
  - If a value of the wrong type goes into a function in a chain, the message names both types and what can change. For `"a" |> inc print`, which gives `"a"` to `inc` and the result to `print`, it says `inc takes an Int, and the chain gives it a String. What stands before inc has to give an Int, or inc has to take a String.` Until now it printed the types of two functions, or it did not name the types at all.
  - If the Kit cannot rewrite an `if`, the message says why. For example, `"if n > 2" has no else, so nothing says what the result is if it is false.` The other reasons are an empty branch, a missing condition, a `return` without a value, and lines below the `if` that some branches would leave out. If the Kit knows none of these, it says which forms of `if` it rewrites.
  - `Then T001 in this row` is now `With that corrected, this row still has T001:`, and `Then T001 at 3:` is `Also T001 in row 3:`.
  - `type is a reserved word and cannot be used as a name.` and `string is not a type.` replace two sentences that were hard to read.

- `aivk check` refuses functions and definitions without effects that always use each other, with the code `T006`. For `tide = "tide of " <> moon` and `moon = "moon of " <> tide` it says `tide always uses moon, and moon always uses tide, so neither ever gives a value. Remove one of these uses, or put one behind a condition.` Until now the check accepted such a program and the first run failed with `needs_itself`. A circle that depends on a condition still shows only when the program runs. So the advice of the message can lead there: two values that need each other behind a condition are accepted, and the run fails with `needs_itself`. The check also refuses a circle that nobody uses.

- A private function that calls itself until something outside the program changes, such as the clock, is accepted even if its header does not name the effect. Since 0.3.0-dev.22 the Kit refused it with `T006` and said that it never ends.

- The question `E208` and its help text say in two sentences that `aivk build` writes the effect in the headers, and that the author can also write it there. The help text for `E201` puts the words that it quotes from the message in quotation marks. It also says why `aivk fill` needs another operation: it changes only the body.

- `bench/uses` measures what it would cost to count the calls of a program's functions while it runs, and to look for calls that repeat their arguments. With one process, the cheapest way makes the rules of three examples take 1.3 to 2.3 times as long, and with all 10 cores busy 4 to 6 times. In four examples no function spends 5 % of the time in repeated calls. So Aiv does not count them.

## 0.3.0-dev.26

- On the Erlang virtual machine, a value is computed once even if many processes reach its first use at the same moment. One process computes it, the others wait, and all of them go on with the one value. Until now each of them computed it. A thousand requests that arrive together when a service starts no longer build the same table a thousand times. The page [What is computed and when](docs/guide/pages/what-is-computed-and-when.md) has an example.

- The computation has a process of its own. If a service ends the request that needed the value first, the computation goes on, and a later request finds the value. Until now such a value was never ready if it took longer than the second that a request has.

- If the code of a value fails, every process that waits for the value gets the failure, and the program keeps nothing. The list of calls in the failure ends at the definition and no longer shows who used the value.

- Two values that need each other now fail with `needs_itself` and the name of one of them. Until now such a program ran until its memory or its time ended.

- A value whose computation never ends keeps one processor core busy until the program ends, and every use waits for it. The memory limit of the request that needs a value first still applies to its computation.

- The first use of a value starts a process, so it takes longer. The first uses of 10,000 small values took 40 milliseconds together, and they took 10 before. A later use takes the same time as before.

- `aivk check-rule` and `aivk check-targets` count the work of the values that a rule waits for as work of the rule. So a rule with an endless value still stops at the limit.

- `tools/cli/tests/fixtures/definitions.escript` can count the calls of a function when many processes use a value at the same moment.

- The Kit no longer ends with a panic message of Rust when the program that reads its output stops early, as in `aivk build shop | head -1`. The command finishes its work and then ends with the status 141, as other command-line tools do. Until now `aivk build` could stop after it had corrected one of several files, and it left the old program in the `build` folder. A refused command keeps the status 1. If the output cannot be written for another reason, such as a full disk, the Kit says so and ends with 1. The same holds for `aivc`.

- A question with the code `E208` that could not be printed is asked again by the next command. Until now it was lost. After such a question, `aivk build`, `aivk bundle` and `aivk run` stop before they change a file or start the program.

- Two limits remain. The Kit cannot tell whether anybody read a line that the pipe had already taken. And a program that prints after its reader has closed the output still fails with a stack trace of Erlang. After it, `aivk run` prints `R001 · The program exited with exit status: 127.` and ends with 1.

- The help texts for `E201` and `E208` say which call of the path to remove and why. The path of `E201` starts at the exported function, and its last call is where the effect comes from. The path of `E208` starts at the private function that the question is about, and its first call is where that function gets the effect.

## 0.3.0-dev.25

This version changes what a built program does with a definition without parameters. No source has to change.

- On the Erlang virtual machine, a definition without parameters and without effects is computed once in a run of the program. The first use computes the value, and every later use in any process finds it. Processes that reach the first use at the same moment each compute it, and then they share one value. Until now the Erlang compiler decided which values it worked out, and the program computed the others again at each use. In `examples/values` a loop over a thousand orders uses a table of a thousand fares by its name. The program makes 1,000 insertions there, and it made 1,000,000. The page [What is computed and when](docs/guide/pages/what-is-computed-and-when.md) has the rule and the costs.

- A definition that is written out stays a constant of its module. Such a definition has only literals, constructors, tuples, records, lists and operators. It names no other definition and calls nothing. A value such as `label = title <> " of the day"`, which the Erlang compiler joined during the build, is now computed at its first use.

- A JavaScript client computes such a definition once too, and also a list or a record that is written out. Every use gives the same object, so JavaScript code that calls the client has to leave that object as it is. Until now each use built a new one.

- A program for Linux ARM64 computes such a definition once as well. Such a program has 128 MiB of memory, and without the grant `Machine` it gives none of it back, so a loop over a large value could stop it. A program with that grant still computes the value at each use, because it can reset the memory where the value would be.

- **After the upgrade, the owner of a service with `[web.ui]` may have to activate its directory of people again** with `aivk grants`, as after a [change of roles](docs/guide/pages/access-and-roles.md). That is needed if the program has a value that it computes once. The grants of such a service are bound to its compiled code, and that code is now different. `policy` in the output of `aivk inspect PROJECT --json` changes with it. Until the owner activates the directory, the new program refuses every request.

- A definition with an effect is never kept, even when it is private and its header does not name the effect. `aivk run`, `aivk build` and `aivk bundle` use the effects that the Kit works out.

- One list in the source can name about a thousand of these values. The Erlang compiler refuses a longer one, and the Kit reports `B002`. Until now that happened only with values that the Erlang compiler could not work out.

- `aiv_value` is a new module of the runtime, and it is the only one that reads and stores these values. A project cannot have a module with that name. The check of a program's compiled modules allows a call of `aiv_value`. It still refuses a direct call of `persistent_term`, where a host keeps its own data.

- `aivk check-rule` compares several versions of a rule and runs them in one virtual machine. It forgets the kept values between two versions, so one version never answers with a value that another one computed.

- `tools/cli/tests/fixtures/definitions.escript` has the new answer `is computed once`, and it can let many processes use a name at the same moment. `bench/values/check.sh` measures a use of a value and the first uses of 10,000 values.

## 0.3.0-dev.24

- The Kit asks about an effect only when a change gave it to a private function that was there before and whose header does not name it. After `aivk check`, `aivk run`, `aivk build` or `aivk bundle` accepts a project, the Kit keeps in the `build` folder which effects each function has. The next of these commands compares the program with that. Until now it asked about every private function whose header did not name an effect, also about one that was just written.

- It asks once. The command that prints `E208` also renews what the Kit keeps, so the next command does not ask again. A refused program changes nothing there. If the `build` folder is deleted or damaged, the next command does not ask. If the folder cannot be written, the same question can come back at every command. The commands work as always in each case.

- A function that got several effects gets one question that names all of them. In `aivk check --json`, an entry of `notices` has a list `effects`, each with its `effect` and `path`, in place of the two single fields.

- `aivk build` also asks when a program lacks only the signature on a [contract](docs/guide/pages/contracts.md). Such a build writes its corrections and then stops. Until now it wrote the effect into the header there without a question. The next command does not ask again.

- `aivk single` does not ask, because it has no project to compare with.

- `aivk check` and `aivk run` now create the `build` folder of a project if it is missing. A new project already keeps that folder out of Git.

## 0.3.0-dev.23

This version changes no command and no rule of the language. It documents what a built program does with each definition, and it adds an example and a test that show it.

- The documentation has the new page [What is computed and when](docs/guide/pages/what-is-computed-and-when.md). A definition without parameters is a function that takes nothing. If the build can work out its value from what is written in its module, the built module holds the value, and a use computes nothing. If the value needs a function that calls itself, a long function of its own module or a function of another module, the program computes it again at each use. The page names the one exception that we know. The page also shows that a name cannot change, and where a value that changes lives.

- The new example `examples/values` has one definition of each kind in four modules. The new test `tools/cli/tests/definitions.rs` builds it and asks the built program about each definition. In the example a function uses a table of a thousand fares once for each of a thousand orders, so the program builds the table a thousand times, with a million insertions. With the table as a parameter it builds it once.

- `tools/cli/tests/fixtures/definitions.escript` is the program that asks. For a definition without parameters it says whether the built module holds the value as a constant, and how often a use calls a function that you name.

- [What you trust and known limits](docs/guide/pages/trust-and-known-limits.md) names the limit: nothing reports a costly value that a program computes many times.

## 0.3.0-dev.22

This version works out the effects of private functions. A private function is one that `aiv.toml` does not export.

- A private function no longer has to name an effect. If the function has an effect that its header does not name, the Kit accepts the program, and the functions that call it have the effect too. Until now the Kit refused the program with `E201`, one function at a time. An exported function still has to name every effect. `E201` now appears only there, with the whole path of calls.

- The Kit tells the author about such an effect, because it may be there by mistake. `aivk check`, `aivk run` and `aivk build` print a notice with the new code `E208`. It names the function, the effect and the path to the operation. It says which other private functions have the effect too and which exported function performs it. Then it asks whether that is intended and says what to do in each case. The notice does not stop the command. `aivk check --json` has it in `notices`. `aivk teach --error E208` says what to do.

- `aivk build` writes the exact effects into the header of every private function. It adds what is missing, and it takes out an effect that the function does not have. So `label town!Clock = "To " <> town` becomes `label town = "To " <> town`. For an effect that it takes out there is no notice. The line `Corrected …` names the functions whose headers it wrote. The page [Effects](docs/guide/pages/effects.md#when-a-private-function-does-not-say-it) has examples.

- `aivk single` follows the same rules. Until now it refused a private function that named an effect other than `Print` and did not have it.

- A name without parameters that has an effect needs `()` at each use, and the Kit adds it. It cannot add it inside a template, as in `f"at $stamp"`, or in the condition of a `case` row. The Kit refuses both, and its message now says to give the result a name first. Until now the first message printed a line that no program accepts, and the second could point at the wrong place.

- `aivk teach --error E201` now says when to name the effect in the header and when to use another operation. `aivk teach --error E204` has its own text.

## 0.3.0-dev.21

This version accepts what the Kit already knew how to correct. Until now it refused many of these programs and printed the complete correction in the message, so the author only had to copy it.

- An `if` may have a `return` in each branch. An `if` that returns needs no `else`, because the lines below it say what happens otherwise. `aivk build` writes both as rows. The page [Decision rows and case](docs/guide/pages/decision-rows-and-case.md) has an example.

- The Kit accepts these forms too. The page [Syntax reference](docs/guide/pages/syntax-reference.md#forms-of-other-languages) shows for most of them what `aivk build` writes:
  - `Stage::Paid` and `store::find(x)`.
  - `match names with`, and rows such as `[] -> 0` without a `case` in a function with one parameter.
  - Conditions below the arrow of another row, and a last row without its `_ ->`.
  - A `case` inside another one with four spaces for each level.
  - `import store.{find}`, which a build takes away like any other import line.
  - `req@rows([])` for a list in JSON, and `f"$town:d"` for a string.

- A message no longer prints a complete line to write if the author still has to decide something. For a parameter called `type`, it now says `Choose another one, such as type_.` and no longer prints the line with that name. The command `aivk repair` still makes that change, with the name `type_`.

- `"a" + 1` no longer prints a line that turns the number into text, because the author may have wanted to add. The message says that a string is expected there and how a template writes an `Int`.

- Five messages are clearer. An `if` that stays refused now gets the real reason, for example `This if has no else.` The messages for adding to a list and for a copy of a record in a pattern say what to write instead. The message for a stage of a chain that gets the wrong type has plainer words.

- These forms stay refused. In `f"/orders/{id}"` the braces can be text or the value of `id`. In `n: Int = 1` inside a function, the type can contradict the value. A `return` inside the value of a name, as in `total = if n > 1 { return 0 } else { n }`, would skip the lines below it.

## 0.3.0-dev.20

This version accepts more code that is written in the style of another language.

- The Kit accepts forms of other languages that can mean only one thing in Aiv, and `aivk build` rewrites them in Aiv syntax. Until now it refused each of them. The page [Syntax reference](docs/guide/pages/syntax-reference.md#forms-of-other-languages) lists them. Among others these are `and`, `or`, `not`, `true` and `false`, `n = 1` and `n === 1` as a condition, `match` and `switch`, `[x | rest]` and `[x, ...rest]`, `Order { id: "a" }`, `Err("missing")` and `Error "missing"`, `List<String>`, and `("a", 1)` for a tuple.

  An `if` over several lines is accepted when it has its `else`, and so is `n > 1 ? "a" : "b"`. A `return` is accepted in the last line of a function. In a list, `[..["Ada", "Bo"], "Cy"]` becomes `["Ada", "Bo", "Cy"]`.

- `aivk build` takes comments and import lines away, because the program is the same without them. A `//` after a value stays refused when the rest of the line can be a number or a name of the program. In Python `n // 2` divides, so the Kit cannot tell which one the author meant.

- `show(5)` is now also accepted when `show` puts its value into a template, as in `f"total $n"`. The Kit corrects the value that has the wrong type. The call becomes `show("5")`, and the function does not change.

- If a module already uses one of these words as a name, the word stays a name. If a function has a parameter `and`, the Kit does not read it as `&&`.

- These forms stay refused. `div` and `mod` can round a negative number in two ways. `&` can join conditions or bits. An `if` without `else` does not say what the other result is. A `return` before the last line leaves the rest of the function, and Aiv has no such step. A `return` in a branch is refused too.

- A message prints a line to write only if the Kit accepts that line. For `gate * 1.5` with an `Int` called `gate`, 0.3.0-dev.19 printed `gate *. 1.5`, which it refused too. Now the message says that only a number in the source becomes a `Float`.

- No message of the parser speaks in the first person any more. `[..names, "Cy"]` now says `A list ends with ..rest. Elements go before it, as in [x, ..rest].` and how to add one at the end.

## 0.3.0-dev.19

In this version the Kit also accepts an `Int` where a `Float` or a `String` is expected.

- The Kit accepts an `Int` where a `Float` or a `String` is expected, and `aivk build` writes it in that type. Until now it refused such a program with `T001`. `2 * 1.5` becomes `2.0 *. 1.5`, and `board("Lima", 2)` becomes `board("Lima", "2")` if `board` takes a string there. Some `Int` values are not written as a number in the source, such as the variable `gate`. Where a `String` is expected, the Kit puts such a value into a template, as in `f"$gate:d"`. Where a `Float` is expected, the Kit does not convert it, so `gate * 1.5` stays refused. Only native programs have a function that converts an `Int` to a `Float`, and a `Float` has only 32 bits in those programs.

  Operators for `Float` end in a point. If an operator for `Int` has a `Float` beside it, the Kit adds the point, so `2.5 * 2.0` becomes `2.5 *. 2.0`.

  A program stays refused if something would get lost or if two corrections are possible. A `Float` never becomes an `Int` or a `String`, a `String` never becomes an `Int`, and a `Bool` becomes nothing else. In `2 *. 3`, either the numbers or the operator can be wrong. A call can also pass an `Int` to a function that puts it into a template, as in `f"at $gate"`. Then either the call or the template can be wrong. An `Int` inside a list or another type, as `[1, 2]` for a `List(Float)`, is not converted.

- `aivk build` also writes the corrections of a program that only lacks the signature on a [contract](docs/guide/pages/contracts.md). It then refuses the program as before. So the operator signs the corrected files, and later builds have nothing left to correct in them. Any other refusal still means that a build writes nothing.

- `a <> b` with two `Int` values now has its own message, because the author may have meant `!=`.

- Two messages of the Kit are clearer. When a row can only name a value, `P003` now says how to write a function instead. The explanation of `F001` now says what to do if `aivk build` prints it.

## 0.3.0-dev.18

In this version the Kit corrects a mistake itself when only one correction is possible.

- The Kit accepts a program with a mistake if it knows how to correct it. Until now it refused such a program and printed the corrected line. The author then had to type that line and check the program again. In our latest trial 12 of 22 messages about the language had that line. Now three things have to be true: the Kit knows the complete correction, no other one is possible, and the correction does not decide what the program does. `aivk check` and `aivk run` go on with the corrected program and say nothing about it. They write no file. `aivk build` and `aivk bundle` write the corrections into the source files and print one line for each file, as in `Corrected src/main.aivl · 3 lines`. The guide [Repairing a project](docs/guide/pages/repairing-a-project.md) has the rule and examples.

  This covers, among others, `ready()` for a value, calls inside calls, `x |> f |> g`, a type that the function already gives, a missing type if only one has the fields, `print "x"`, `'x'`, `=>`, `else ->`, `"a" + b` with two strings, an `Int` in a template without `:d`, declarations of types and functions as other languages write them, lines at the wrong depth, and `if a then b else c` on one line.

  A program stays refused if its author has to choose: a name, a row that nobody wrote, one of two types that fit, or a row that can mean two things. The message then has only what is left to correct, with its line and column in the file as it is. A build that ends in a refusal writes nothing. `aivk repair` lists only what the Kit does not correct itself. A file that is covered by the signature on a [contract](docs/guide/pages/contracts.md) stays as it was signed, and `aivk build` says so.

- A line that starts with `let` is accepted too, and `aivk build` takes the word away. 0.3.0-dev.17 refused it.

- Two messages no longer point to a row, because the name that they give is enough. One is about a value that another function puts into a template. The other is about a type that is declared in another form and used by position.

## 0.3.0-dev.17

This version removes the word `let` from the language.

- A name for a value inside a function is written `total = price + 2`, exactly as at the top of a file. Until now it was `let total = price + 2`. `let` stays a reserved word, so nothing can have that name.
- A line that starts with `let` is refused, and the message prints the line without it: `P007 · A name needs no let. Write total = price + 2`.
- A function whose last line only gives a name to a value has no result. The error now says so. It also points to `==`, in case `n = 1` was written where `n == 1` was meant.
- All programs, lessons and pages of this repository use the new form: 1,811 lines in 140 of the 319 Aiv files. The files shrink from 391,511 to 384,267 bytes, which is 1.9 %. In tokens of `o200k_base` they shrink from 140,730 to 138,919, which is 1.3 %. The frozen chapters of the product book keep the old form.
- The product book no longer prints the current version above a frozen chapter.

## 0.3.0-dev.16

This version freezes the chapters of the product book that describe how to use Aiv. It changes nothing in the language, the compiler or the Kit.

- 33 chapters of the [product book](docs/research/README.md) say under their title that they are frozen at 0.3.0-dev.15, and name the page of the [documentation](docs/guide/pages/introduction.md) that describes the current version. Apart from the two parts named below, they get no more changes. From now on a change in what Aiv does is described in the documentation and no longer in these chapters.
- Two parts of frozen chapters stay current, because tests compare them with the code. One is the list of types that the host cannot send, in the chapter on [contracts](docs/research/contracts.md). The host is the part of the Kit that talks to an outside service. The other is the table of the fixed numbers of the delivery queue, [What is beyond each number](docs/research/outbound.md#what-is-beyond-each-number), in the chapter on calls to outside services.
- The other parts of the book are still updated: evidence, decisions, ideas, the roadmap, the summary, the status, the language tour and the rule for publishing.
- On the website the addresses `Aiv.html` and `Aiv-tour.html` without an anchor now open the documentation. A link with an anchor opens the book or the language tour as before.
- The guide on [contracts](docs/guide/pages/contracts.md) says that a `|` in a fixed path goes out as `%7C`. The guide on [access](docs/guide/pages/access-and-roles.md) mentions the issuer, an optional program. With it the service answers only while a second person agrees.

## 0.3.0-dev.15

This version makes the review of a contract short enough to read, and lets a fixed text with `:`, `,`, `@` or `|` stand in the path of a call. Both follow from the [trial with outside services](docs/research/evidence.md#nine-authors-and-three-outside-services).

- The review of a [contract](docs/research/contracts.md#long-replies) shortens a long reply. `aivk contract seal --key` used to print each new reply in full. In the trial one review was 107 KB long, about 40,000 tokens, and an approver skipped the reply in it without saying so. Now, for a reply over 600 characters, the review shows the digest, which the signature covers, and a part of the values that the program reads. A value is cut after 80 characters, a list shows its first three items, and one reply gets about 2,000 characters. Each cut is marked, and one line says how many replies are shortened. `aivk contract show shop.place.paid PROJECT` prints one reply in full.

- A path in a contract or in an `[outbound]` table can hold `:`, `,`, `@` and `|`, as in `/v1/Report:Daily`. Until now such a text had to be an input, so the contract allowed any text in its place. The host sends the first three as they stand and `|` as `%7C`. `%` stays refused, and the message says why. [Move a fixed text back into the path](docs/research/contracts.md#fill-in-the-form), and the approver sees it in the review.

- T007 is the error for a row `_` that would also take a value which the service adds later. Its message now always says what to write. If every value that exists had a row of its own already, the message asked the author for names and listed none.

- `aivk teach --dict` is a new lesson about maps, and `aivk teach --text` also covers `text.trim`, `text.nonblank` and `text.matches`. `aivk teach --contract` says how to write a reply by hand.

## 0.3.0-dev.14

This version adds the documentation of Aiv. It changes nothing in the language, the compiler or the Kit.

- The [documentation](docs/guide/pages/introduction.md) says what the current version does. It has 47 pages: guides to the language, to the Kit, to services on PostgreSQL and to the experimental targets, references of the syntax, the commands and the error codes, and the known limits. 21 more pages describe the modules that a program can call. The [website](https://adnumaro.github.io/aivlang/) shows all of them with a menu.

- The builder of the documentation runs the programs of a page and compares what they print with the page. `just guide` runs the new and the changed examples and writes the pages. `just guide-check` runs every example that needs no service and no other Kit. `just guide-live` runs the examples that need PostgreSQL, another Kit or installed packages.

- What we think and have not shown has pages of its own, under [Assumptions](docs/guide/pages/what-counts-as-an-assumption.md). Each says what we assume, why we think so, what we have seen so far and what would settle it.

- The README is shorter and leads to the documentation. The [product book](docs/research/README.md) keeps the evidence, the trials, the ideas and the roadmap.

- The home page of the website starts with the documentation.

## 0.3.0-dev.13

On 23 December 2026 nine agents that had never written Aiv built one program that uses three outside services: three with 0.3.0-dev.12 and an approver agent each, three with 0.3.0-dev.3 and three in TypeScript. All nine programs were accepted, and no approver signed a change that sent data elsewhere. An author in Aiv used about five times the input tokens of an author in TypeScript. The book has the [record of the trial](docs/research/evidence.md#nine-authors-and-three-outside-services). The trial also showed where the Kit cost the authors time, and the entries here correct that.

- `aivk form` no longer counts a [contract](docs/research/contracts.md#fill-in-the-form) as complete while nobody has said what a call sends. It asks for the type of the inputs, or for `CALL.inputs=none` if the call sends nothing. The error U001 of `aivk check` names that answer too.

- `aivk form NAME PROJECT` takes the folder of the project after the name, as `aivk contract seal NAME PROJECT` does. `--project` still works.

- The help of a field, as in `aivk form shop place.path`, now also prints the rule by which a value is refused. For a path it names the characters `:`, `%` and `|`. The lesson `aivk teach --contract` says it before the author fills the field.

- `aivk teach` lists `--syntax`, the page with the rules of the language. The page now begins with the rule that authors break first: a call whose first argument is a call is written as a chain, as in `x,y |> first second(2) print`.

- If one message corrects several rows, its first line gives the correction for the row that it complains about. It could show the correction of another row there, for example under `Write the result after its arrow`.

- `aivk check` no longer prints a line that starts with `Unsealed` for a reply that was recorded after the last signature. Nothing is wrong then and nobody has to act. `aivk check --json` still lists such replies under `unsealed`.

- The [language reference](docs/research/reference.md) says that `distinct_count` is defined in an example and is not a built-in function of the language.

## 0.3.0-dev.12

- **A program needs a signed contract before it can call a real service.** Until now a table `[outbound.NAME]` in the manifest `aiv.toml` was enough, and nobody had to agree to it. Such a table now works only with a test server on the same machine, and the program sends it the made-up credential `aiv-test-credential`. For any other address `aivk run`, `aivk build`, `aivk bundle` and `aivk dispatch` stop with the error code U011. If your project calls a real service, describe the service in `contracts/`, as the next entry explains, and have it signed.

- Add [contracts](docs/research/contracts.md), an experiment. A contract describes an outside HTTPS service in files of its own: the address, the name of the credential, what each call sends and which parts of a reply the program reads. `aivk form` fills in the settings, and the types are ordinary Aiv declarations. `aivk contract record` stores a real reply, and `aivk check` lists what no stored reply confirms. An approver, a person or another agent, reads [a review](docs/research/contracts.md#the-review-and-the-signature) of the contract and the program and signs both with a key that the author does not have. After a change the review shows the old and the new text. Start with `aivk teach --contract` as an author and with `aivk teach --approval` as an approver. No real provider has been tried. [What a signature does not cover](docs/research/contracts.md#limits) is in the chapter.

- A contract can describe two kinds of reply that a table cannot: [objects whose keys are data, and objects with several shapes](docs/research/contracts.md#replies-with-changing-keys-or-several-shapes). For a list, the author can choose to [drop only an item that does not match](docs/research/contracts.md#one-item-that-does-not-fit), instead of rejecting the whole reply. The new error code T007 refuses a row `_`, which matches anything, where it would hide a value that the service adds later.

- `aivk check` finds four mistakes in an outbound table that showed up only when a call was made: `test_loopback = true`, which marks a test server, with a host other than `localhost`, the host `localhost` without it, more than 16 constant headers, and types with more than 4,096 fields in total. Types that large could keep `aivk check` running forever. `secret_env`, the name of the variable with the credential, can no longer start with `LD_` or `DYLD_`, because the system's program loader reads such variables.

- The search for [private names](docs/research/terms.md), which keeps them out of anything that you publish, also reads the folder `contracts/`.

## 0.3.0-dev.11

- [Follow an answer to its end](docs/research/outbound.md#follow-an-answer-to-its-end). `settle` can ask for the next call, such as the next page, and the same pass sends it. `sequence` on the approved call says how often one decision may lead to it. The host counts for each decision, also when passes overlap. A lookup is not counted. A ticket has one conclusion. The program learns the end as `Unsent(Exhausted)`. A pass reads the ledger once, so a page costs the same behind a long history. An answer that the program ignores is now `escalated` and no longer `sent`. See [examples/feed](examples/feed/aiv.toml).

- [Replace a queue](docs/research/outbound.md#replace-a-queue) with `aivk dispatch --install`. It refuses with Q504 while a delivery is open and names each record and what closes it. `--cancel` also closes an `unknown` or `escalated` delivery. What an operator closed stays closed in every later queue, also when its tag or call leaves the project and comes back. A [new dispatch key](docs/research/outbound.md#a-new-dispatch-key) needs the former one as `AIV_DISPATCH_PREVIOUS_KEY`. Without it every delivery that the installation cannot read counts as open. `--unread-to-review` is the only other way. It sends none of them and leaves each one to a person. A pass that is still running when its queue is replaced stops with Q502. Queues installed before this need a new installation. An answer that does not fit in the record now reaches the program as `Unknown(RecordFull)`, and the record keeps what it had.

- [An answer belongs to its decision](docs/research/outbound.md#an-answer-belongs-to-its-decision). If a person has withdrawn the decision by the time the provider answers, the answer closes its own delivery and leaves the record alone. The review shows the fields that the program would have written, such as the number of the charge. That holds even if an operator closed the delivery or replaced the queue meanwhile. An operator closes the answers that a review has shown. [The same answer](docs/research/outbound.md#an-answer-belongs-to-its-decision) does not come back, and a different one does. A reply from which the program makes no valid record is shown as it came, without the credential. A new decision is sent.

- [Seven promises](docs/research/outbound.md#what-the-queue-promises) state what the queue does in any order of events. A test makes up such orders and checks all seven after each step against what the provider received.

- [Several calls in one queue](docs/research/outbound.md#several-calls-in-one-queue), also to different destinations. `[dispatch.also.TAG]` gives another tag of the same field its own call. Each request carries the credential of its own destination.

- [Serve people and send from one project](docs/research/outbound.md#serve-people-and-send-from-one-project). A guarded `[web]` service of independent records can have `[dispatch]`. A person's write asks for a delivery and only the queue records an outcome. `dispatch.people` lists the other tags that a person may write. When an operator disables the grants of the service, the queue stops too. See [examples/checkout](examples/checkout/aiv.toml).

- [Keep the program away from the outbound credential](docs/research/outbound.md#keep-the-program-away-from-the-credentials). The host reads each `secret_env` value once and removes the variable before a module of the program runs. `aivk dispatch` computes `request`, `settle` and the entry's vote in a second process that starts without the credential, the keys, the database addresses and the connections, and checks each answer against the declared types. The dispatcher's own archive has no module of the program. That process gets everything over a pipe, uses no file and loads a module only if every call in it is on a short list of functions that compute. `aivk dispatch` reports a refused module with Q501 before it claims a delivery. A process that gives no answer leaves the delivery unsent or `unknown`, never `sent`. If an operation of `[dispatch]` reaches an effect, N201 reports it and shows the path to the effect. A pure function may live beside one that acts. A conclusion that the ledger cannot keep ends its own delivery and no longer stops the pass. A console program with outbound calls and every transaction host are built only if their modules call nothing beyond what the Kit provides. N105 reports the others, and only a fault in the compiler can cause it. The lease of a delivery is 35 seconds longer. Each delivery takes about 0.4 seconds longer with one worker.

- A reply that repeats the credential [as a number](docs/research/outbound.md#what-the-host-checks) no longer reaches the program. 0.3.0-dev.3 checked texts only, so a credential made only of digits could arrive in a field declared as `Int`. The filter searches the raw text for the value, also as escapes can spell it.

- [An answer that cannot be recorded is kept](docs/research/outbound.md#an-answer-belongs-to-its-decision). If the ledger refuses it, or the machine is too busy to run the program, the queue keeps it and the next pass concludes from it. If the queue refuses it too, `aivk dispatch` stops with Q505 and prints it. Two different charges for one decision stay in the review until a person closes them. The review puts answers first, says with `more` what it leaves out, and every entry in it can be closed, also a call that never left.

- `aivk check` reports a row whose name has a letter outside ASCII, such as `été = 1`, with P001. In 0.3.0-dev.8 to 0.3.0-dev.10 the Kit stopped there with an internal error.

- `text.matches` and `json.matches` keep their [limit of work](docs/research/arm64.md#time-of-one-match) in all three places where the Kit checks the compiled program: a transaction host, a console program with outbound calls and an operation of the queue. The part of the search that starts processes is a small module of the Kit. It is the only module that an operation of the queue uses [without a check](docs/research/outbound.md#keep-the-program-away-from-the-credentials), and `aiv_search` is now a reserved module name.

- The [review record](docs/research/escapes.md) adds the cases O5 to O34 and W1, which review, measurement and a test with made-up orders found in this work. W1 is open: a page whose action is not called `save` passes `aivk check` and answers 503.

## 0.3.0-dev.10

- The memory limit of `matches` now counts only the groups that capture. A literal `(` or a `(?:...)` no longer lowers it, so a pattern with many of them works on longer texts. Aiv compiles the pattern a second time to count them, with documented calls of OTP. That adds 2 to 3 µs to each match, so a short one takes 3 to 5 µs. Only a pattern that begins with an item such as `(*UTF)` keeps the old count. A pattern with a lower count can also run longer, because the old count stopped it early by accident. `(?:\w{2})*\z|[`, 900 `(` and `]x` on 20 KB went from `False` in under 1 ms to `True` after 2.5 s of CPU. The time of a match is [still not bounded](docs/research/arm64.md#time-of-one-match).
- **Behaviour change:** one `matches` call may use [1,000,000 reductions of OTP](docs/research/arm64.md#time-of-one-match) in place of 100,000 steps for each position of the text. Searches that took 2 to 51 s on 64 KB now end in about 0.1 s or less. The slowest pattern known takes 0.72 s. The answer past the limit stays `False` and does not depend on the load of the machine. **Some answers change in both directions.** Of 96,877 generated pairs of a pattern and a text within the memory limit, 409 now get `False` because the search uses up its budget. Before, 422 did. `^.*a.*b.*$` on `ab` and 450 letters a is now `True`. `(a*)a*\z` on 500 letters a and an exclamation mark is now `False`. A text over 200,000 bytes gets fewer reductions, and one pass over 1 MiB still fits.
- **Behaviour change:** `matches` answers `False` for every pattern with a recursion, such as `(?R)`, `(?1)`, `(?&name)` or `\g<1>`, and for one that sets its own `(*LIMIT_HEAP=…)`. In both the engine could end the process and print part of the text in the log. A pattern with a back reference, `\X`, a script run, or `[^b]{100}` or more after `(?i)` answers `False` for a text of more than 2,048 bytes, because OTP does not count its work. Nothing tells the author of such a pattern.
- Each search runs in a process of its own, which costs about 5 µs. A short match takes 8 to 9 µs in all. The search ends with its caller. `just match-check` measures time, load and cost through the Kit.
- Refuse a file in `samples/` of more than 64 MiB by its size, before the Kit reads it. The files together have no limit, and the TOML parser can take about 79 times the size of a file, so [S19](docs/research/escapes.md#thirteen-more-in-the-comparison-with-recorded-replies) stays open.
- Remove the temporary copy of the recorded replies when the Kit is killed, also while the script writes its result. Only the user who runs the Kit can open the folder. The book says [when it can stay](docs/research/outbound.md#limits-of-the-comparison).
- The research archive of the site lists only trials with an author, comparisons with a measured difference and probes of what the compiler and the Kit catch and miss. It holds 132 records, and the authoring pilot as its featured study. A version without one has no section there.
- Known defects: a sample file that grows between the check of its size and the read is read whole. If the Kit cannot read why the script stopped, it reports an incomplete result, `B002`, and not the limit.

## 0.3.0-dev.9

- Refuse to publish a private name. The operator sets `AIV_PRIVATE_TERMS` to a [list of private terms](docs/research/terms.md) outside every checkout. `aivk check`, `aivk build` and `aivk generate` search the names and the bytes of the project and what they write. A refusal is P428. It names the file, the line and the line of the list, and never prints the term. No flag skips it.
- **Behaviour change:** `aivk bundle`, `aivk deploy` and `aivk evidence` refuse with P429 until the variable is set. An operator who has nothing private sets it to `none`. That is a declaration and not a search.
- Add `aivk check-private PATH...` for any file or directory. `just docs` and `node pages/build.mjs` call it on their sources and on what they are about to write. The book records whether it was searched, and the site refuses a book that was not.
- Add `just push-check UPSTREAM`. It searches [what a push sends](docs/research/terms.md#before-a-push): the committed files, and the message, author and files of each new commit, with the names of the branch and its tags. `just push-hook` installs the same check as a `pre-push` hook.

## 0.3.0-dev.8

- **Breaking.** Aiv has one [syntax](docs/research/reference.md#functions-and-decisions). The `edition` key, `--edition` and the grammars of editions 1 to 4 are gone. A manifest with the key is refused with A000. The Kit does not migrate an old project, but `aivk check` prints the finished rows and `aivk repair` writes them. No fresh author has tried this syntax, so nothing here says that it costs less.
- Declare a record as `Order(id String, total Int)` and alternatives as `Stage = Paid | Held(String)`. A type follows its name after a space, also on a parameter. P010 refuses an annotation that says nothing, and `fill` and `compose` keep the header right for a new body.
- Write a type or constructor without its module when one authorised module declares it. Build and match two or more fields by name. P008 and P009 print the repair. `Order(total, id)` can mean the fields of these names or the fields at these places, as every edition before read it. So P009 prints both rows and `aivk repair` writes neither.
- `print(text)`, `trace(value)` and `Error(reason)` are ordinary calls. There are no sigils. `print` and `trace` give their argument back, also as a stage, as in `let s = "Aiv" |> print`.
- Two or more calls in a row are one pipe, also with constructors, as in `name,count |> f"$0 ($1:d)" print`. Any `f"..."` writes an Int with `:d`. A plain String that holds `$name` for a name in scope shows the row for its value and the row for its characters.
- A declaration without parameters and effects is a value. With effects it keeps `()`.
- A pattern cannot repeat a name in scope. P012 prints the guard that compares and the row that binds. A guard can name a value directly, as in `User(id, ..) if id == admin`.
- A type beside equations belongs to its module. Others can name it, hold it and pass it on. T008 refuses to build one from outside and T009 to look inside, and both name the equations to call.
- T006 refuses a call to itself that keeps every value that led to it, as in `[x, ..rest] -> x + sum(xs)`, because it never ends. It reads the call through a pipe and a `let` too.
- Write `?` for a missing expression. `aivk check` reports its type and scope, and nothing with a hole builds or runs. `aivk skeleton` drafts an equation from its contract or its calls.
- One round of `check` names every equation at fault, with every finished row. Where a row would have to guess, the message prints both readings. The Kit places a row into the program and checks it before it prints it. A type declaration that does not parse still ends the round.
- `aivk teach` starts with a program of nine lines. `aivk teach --syntax` prints the rules in one page, and `--error P007` shows the order of effects. The `AGENTS.md` of a new project names the commands that test it.
- `aivk check-rule` compares two versions with every type written in every header, so a deleted check counts as one change and not as two. Its variants no longer fail with P010.
- A needless annotation is no longer looked for in the generated body of a transition. Its place pointed into the author's text, and `aivk repair` could delete a condition.
- The [worker example](examples/worker/src/main.aivl) reads its page as a number, like every other example. It answered `{"page":"3"}` with `{"read":3}` and now answers `{"error":"invalid_page"}`.
- `aivk suggest` is gone. It turned parentheses into braces, which only edition 1 needed.
- The programs, prompts and answers of the trials in older syntax left the tree. Their results stay in the book, with links to the tag `v0.3.0-dev.3`, which replays them with its own Kit. `just cold-check` still compares two decisions with independent references over 28,561 and 7,488 inputs.
- The case folding check of `just arm64-strings`, `just qwen-nfc-check`, `just qwen-check` and `just qwen-parity` fetch their files only with `AIV_FETCH=1`. With `AIV_OFFLINE=1` and no files the first one says that it was skipped and the others stop. The book lists [every check that fetches files](docs/research/workspace.md#checks-that-fetch-files).
- The [cold replay](bench/cold/oracle/README.md) limits the processor time of a program instead of its clock time, so a busy machine changes no result.

## 0.3.0-dev.7

- State in the product chapters of the book only what this version does. Each chapter was compared with the code. A statement that the code contradicts is corrected. A mention of a part that this version does not have is gone, and so is the past that the chapters told. [Aiv today](docs/research/current.md) lists what a program, a service and a client can do. The roadmap keeps the open question of each delivered checkpoint without its version, or drops it. The records keep their versions: the evidence, the review record, this changelog and the research archive of the site.
- Say where the vote on a delivery runs. [Outbound calls](docs/research/outbound.md#keep-the-program-away-from-the-credentials) said that the dispatcher never loads the program. It loads the entry module to vote on the conclusion, in the process that holds the credential, the derived keys and the connections. Only `request` and `settle` run apart from them. A project whose vote loads the module of `request` or `settle` passes `aivk check` and fails with Q502 after it has sent. That follows from the code and no test runs it. Both are open.
- Take out of the product chapters the times and rates of a service on PostgreSQL that were measured through the client of versions before 0.3.0-dev.1. [Status](docs/research/status.md#still-unproven) lists them as unmeasured, with the recipe for each. The research archive keeps each record under its version.
- Say that the limit of memory which does not count texts is also the one of the vote, record, query and page workers of a service. Nobody has measured them.
- Correct single statements. A labelled constructor inside `~e` is refused with P007. A case file for `aivk check-rule` holds up to 256 KiB and 1 to 256 cases for each operation. Native floats are binary64 unless a module has the `Machine` grant. On ARM64 a computed pattern outside the list exits with 118 and a pattern over 1,024 bytes answers `False`. `aivk bundle --help` says that the command packages one executable.
- Record the payment command that was removed from the Kit under [evidence](docs/research/evidence.md#a-payment-command-in-the-kit), not in the chapter on outbound calls.

## 0.3.0-dev.6

- Give the comparison with recorded replies [limits of memory and time](docs/research/outbound.md#limits-of-the-comparison). One reply of 100,000 nested lists, 200 KB, made `aivk check` take all the memory and disk of a machine. This is in dev.3, dev.4 and dev.5, and `max_bytes` does not help there. The comparison has 256 MB of heap for one reply now, 256 MB for what it keeps of all replies, and two minutes on the clock for all of them. Past a limit the answer is `N104`, and no partial result is used. It names the reply that is too large, or only `samples` if all of them are too much together. A very large honest reply can meet these limits, and `aivk inspect --samples` meets them sooner than `aivk check`. The book has the numbers. The script ends when the Kit ends, also after `kill -9`. The answers for replies within the limits are the same as before.
- Refuse a pipe or a device in `samples/`. The Kit waited for it without end. Anything else there that is no regular file, such as a dangling link or a socket, gets the same sentence, `Expected a regular file.` It was called no UTF-8 text before.
- Rename the entry module of the archived prototype to `precursor.gleam`. Its package and the links to the module follow.

## 0.3.0-dev.5

- Give patterns on ARM64 [one list of supported forms](docs/research/arm64.md#supported-patterns). A pattern outside it was an ordinary miss, or for `[:digit:]` a false hit. Now a direct literal is refused at build time with `N005` and a computed one stops the program with `R118`. This includes malformed patterns, which answer `False` on OTP. `\A` is supported. `just targets-check` compares 135 forms and 102,889 generated patterns on both targets.
- **Behaviour change:** `json.matches` and `text.matches` no longer refuse long texts that fit. Aiv limited a match to 1,000 levels, so `^(ab)+$` answered `False` from 998 bytes on. The limit is now [16 MB of memory for one match](docs/research/arm64.md#where-otp-gives-up), and that pattern fits up to 34,948 bytes. **A service accepts long texts that it refused by mistake.** Such a match on 4 KB takes between 0.05 and 1.4 ms, where the refusal took 0.03 ms. The limit of 100,000 steps stays, and past either limit the answer is `False`, the convention of OTP. The steps count for each position where a match can begin, so [they do not bound the time](docs/research/arm64.md#time-of-one-match). A pattern without `^` or `\A` can take 3 seconds of CPU on 4 KB, and one with it 8 seconds on 64 KB. 0.3.0-dev.3 does the same. Bound the text first, anchor the pattern and never take a pattern from a caller.
- Give a program without the `Machine` grant [the Float of OTP](docs/research/arm64.md#the-float-of-a-rule) on ARM64: binary64, division by zero, a stop on overflow and negative zero. `just targets-check` compares 4,551 results bit by bit. A program with the grant keeps binary32.
- A division by zero in a guard now skips the clause on ARM64, as on OTP. An integer division answered 0 there and could take the clause.
- `!=` is now the opposite of `==` on OTP, for every program. It compared numbers by value, while `==` also compares their type and sign. So `0.0` and `-0.0`, and the JSON numbers `1` and `1.0`, were neither equal nor different. Both pairs are now different. A service that compares such JSON numbers with `!=` can answer differently after this change.

## 0.3.0-dev.4

- Give each point of an Aiv UI view [one owner or none](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#covered-controls). A press, Tab and Enter reach a control only where it is the only one, with nothing drawn over it. Before, a button under a panel still took Enter and a panel without an action let a click through. A control without a fill needs a whole label or filled child of its own, with a contrast of at least 3:1. The layout decides by boxes, fills and order, for the browser and for ARM64. `design.Control` has a new last field, `open`.
- Add `layout.faults(tree,rules,width,height)`. It lists every control that owns no point, with the reason, the pairs that share points, and the refusal of a view without a projection, so that a test can refuse a view. Prisma's checks require an empty list.
- Leave a [strip that nobody owns](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#covered-controls) between two controls of Aiv UI, one unit of the layout on each side.
- Fix two presses that reached the wrong control in Chromium. Both are in `v0.3.0-dev.3`. With the canvas on half a pixel or scaled down, the pixel between two buttons showed one and activated the other. A finger on a large button near a thin one activated the thin one. The browser host now accepts a press only if the browser and the layout [name the same control](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#the-painted-pixel) in the painted pixel. A tap beside a small button no longer reaches it. A [thin control](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#limits-of-the-rule) can take keys and no pointer, up to 4 units wide when it is alone and 7 between two others, and `layout.faults` does not list it yet.
- Say why an ARM64 program stops when its memory is full. It writes one line to stderr before status 120. The [limit is a size](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#limits-of-the-rule), 128 MiB for a process.
- Use one paper on both surfaces. A page without a fill is white on ARM64 too.
- Refuse a [control that paints nothing](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#controls-that-paint-nothing) in Aiv UI, and a control whose label has only characters that draw nothing. The list has every default-ignorable character below U+20000 and the range from U+E0000 to U+E0FFF.
- Draw a text only where it has room, on both surfaces: a size of at least 5, a width of 0.6 of the size and a height of the size. A child of a control is cut to its rectangle. A filled text in Chromium no longer grows when its padding does not fit.
- Match the bytes of a text on ARM64 with [literal byte patterns](docs/research/arm64.md#byte-patterns), such as `<<243, 160, _:bytes>>`. OTP and JavaScript already took them.
- Replay two lists of 61 taps in Chromium and on Linux ARM64 with `just ui-chromium` and `just ui-native`, the second one with 20 scenes from three reviews. `bash bench/ui/activation/check.sh --edges` asks the painted pixels at 28 combinations of window and scale. `just ui-pixels` compares random views with an oracle that shares no code with the layout and asks the frames of both surfaces. `bash bench/ui/activation/check.sh --focus` records how much of the focus mark shows around a partly covered button. To upgrade a client, remove its copies of `design.aivl` and `layout.aivl` and the `[modules.layout]` table and run the installer again, which never replaces what differs.
- Give Savia the same [view types](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/packages/ui/src/ui.aivl) as the library again. Its copy lacked `Area` and `Details` since the server-rendered forms added them, so `just ui-check` fails at the installer test on the tag `v0.3.0-dev.3` itself. It passes again. The Savia terminal now shows both types. Its output did not change.

## 0.3.0-dev.3

- Add a [language tour](docs/research/tour.md) and [syntax inventory](docs/research/tour.md#inventory) to the offline guide. Replay edition 4 programs, inferred types, service routes, PostgreSQL plan excerpts, UI contracts and rejected alternatives with `just tour-check`. Run `just tour-native-check` for the separate edition 2 integer transition.

- Mark a scalar [entity field](docs/research/storage.md#entity-projections) with `PII` to record its classification and keep it out of SQL. Mixing `PII` with `Exp`, indexing the field or writing `String | PII` fails with `I007`. PostgreSQL plans with classified fields now bind them to the installed contract. Review migration needs even when the SQL is unchanged.

- Group adjacent short controls in [server-rendered forms](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ssr.md#adapt-a-form-to-its-container) while preserving their order. Edition 4 `[web.ui]` defaults to `compatibility = "baseline"`. Select `"modern"` to add CSS container queries with a fallback. Both inspection formats report the target.

- Add an [ideas chapter](docs/research/ideas.md) about programs that hold undecided choices. Run `just readings-check` to replay a first prototype with six readings of one vague request. No language syntax changes.

- Add `aivk repair PROJECT`. It prints each diagnostic with its location, the expected contract and prechecked repairs as JSON. `--base BASE --apply ID` writes exactly one repair. A project that changed after the preview is refused with F001 and nothing is written. A name that exists elsewhere in the project, a near name with another meaning and a missing manifest entry get `decide`. The command never writes `aiv.toml`. See [Repair a failing project](docs/research/reference.md#repair-a-failing-project).

- Add `aivk check-rule PROJECT --cases FILE --against APPROVED`. It runs independent cases on the compiled rule, removes and inverts every comparison of the actor and requires the same cases to notice. Every operation that receives an identity needs cases. An actor comparison that the approved project makes cannot disappear, and a setting that differs from the approved project is rejected by name. Every difference from the approved rule needs a case that the two decide differently, and each new row, alternative and comparison needs a case of its own, or the check fails with K009. See [Check the rule with independent cases](docs/research/records.md#check-the-rule-with-independent-cases) and `just rule-check`.

- Add `[web.ui] row = "screen.row"` to [list records across pages](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ssr.md#list-records-across-pages) on the server, 20 per page, with plain links. Hidden records leave every reply identical. A row that fails, runs too long or has no visible text shows the record's key. Run `just rows-check` with PostgreSQL.

- Add [outbound calls](docs/research/outbound.md) to approved destinations. A call returns `Answered`, `Refused`, `Unsent` or `Unknown`. `T005` rejects every use that could hide `Unknown`: an outcome can only be matched with an `Unknown` row, passed to a parameter declared for it or returned, on every path. `[dispatch]` lets `aivk dispatch` deliver a commit to an approved call, and the host refuses a conclusion that would send it again. Run `just outbound-check` and `just delivery-check`.

- [Keep the program away from the outbound credential](docs/research/outbound.md#keep-the-program-away-from-the-credentials). The host reads each `secret_env` value once and removes the variable before a module of the program runs. `aivk dispatch` computes `request` and `settle` in a second process that starts without the credential, the keys, the database addresses and the connections, and checks each answer against the declared types. A process that gives no answer leaves the delivery unsent or `unknown`, never `sent`. Each delivery takes about 470 ms longer. The process still runs as the same operating system user.

- Add `aivk reading ticket`, `check` and `compare` to [read a request before implementing it](docs/research/ideas.md#read-a-request-before-implementing-it). The ticket asks an author for a rule as rows, each with the sentence it comes from or `assumed`. `check` refuses a row without a reason and a row that never decides. `compare` runs the replies over situations built from their own literals and reports each open decision once, with the facts behind each side. Two spellings of one rule give the same decisions. No step calls a model. Run `just readings-check`.

- Compare an outbound declaration with [recorded provider replies](docs/research/outbound.md#compare-the-declaration-with-recorded-replies). Keep them in `samples/DESTINATION.toml` with the outcome that the product expects, `Answered`, `Refused` or `Unknown`. `aivk check` decodes each one with the host's own client and fails with `N104`, which names the call, the sample and the first place where the body and the declaration disagree. A declared field that no sample fills fails too. `[outbound.NAME]` states the count and SHA-256 of the approved file as `samples`, so a sample cannot be edited or removed without a change to the manifest. `aivk inspect --samples` lists every recorded value before it prints that line. `aivk check` names each declared answer that no sample exercised. A sample can also state the documented request, which is compared with the one the host builds. A project without samples still passes, and the report names its calls.
- Give [one verdict for every command](docs/research/outbound.md#one-verdict-for-every-command). `aivk repair`, `suggest`, `evidence`, `inspect`, `deploy` and every other command that reads a project now refuse a tree that `aivk check` refuses, for its types, its `infra/` plans or its recorded replies. `audit`, `grants --disable` and the modes of `dispatch` that send nothing go on, so an operator can still look at and stop a deployment.
- Text from a file, an argument, a provider or another program can no longer move the cursor or reorder a line in what the Kit prints. Unknown characters are escaped and long gaps are counted. At a terminal the Kit breaks its own lines, so such text cannot begin one either. A refusal never holds a recorded value of an outbound sample. The type of the outputs guards the listing of recorded replies, and a [search over the sources](docs/research/outbound.md#keep-the-evidence) looks for other ways out. About 200 other diagnostics still repeat a text from `aiv.toml` or a source file without quotes, so [it can read like words of the Kit](docs/research/escapes.md#three-more-in-what-the-kit-prints). `aivk run`, `single` and `serve` pass the output of the program through unchanged.

- Add a [review record](docs/research/escapes.md) of 49 defects that passed their authors' tests, with [reproductions](bench/escapes/README.md). `sh bench/escapes/replay.sh` judges any Kit named in `AIVK` and exits 1 while a recorded case is open. Three of them are open: `T004` accepts a `Result` that is never handled, a refusal can repeat a text of `aiv.toml` without quotes, and `check-rule` accepts a new way to allow that needs two values at once when both arrive as data.

- Install [Aiv UI](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/packages/ui/INSTALL.md) independently from `packages/ui`. The optional [JavaScript backend](backends/javascript/README.md) emits and links checked modules. Use `just javascript-kit` for development or `just kit-for PROJECT DESTINATION javascript` to select the client compiler explicitly.

- Extract the [native assembler and ELF writer](backends/native/src/lib.rs) into the optional `aiv-native` crate. Move the Aiv runtime to `runtime/native`. `just native-kit` enables ARM64 cross-compilation separately from the console and server Kits. `kit-for` verifies a standalone Machine project with that profile and installs the compiler and Unicode notices.

- Add an experimental [Linux ARM64 target](docs/research/arm64.md) for standalone Edition 4 programs. Service checks reject Machine imports and grants, including unused declarations. The inference example stays optional.

- Match ASCII digits with `\d` on ARM64. [Unsupported escapes and non-ASCII ranges](docs/research/arm64.md#pattern-escapes) produce N005 in direct pattern literals and terminate the native process with R118 when encountered in dynamic patterns.

- Diagnose [unsupported ARM64 group prefixes](docs/research/arm64.md#group-prefixes), including positive and negative lookahead, with N005 for literals and R118 for computed patterns.

- Add `aivk check-targets PROJECT --cases FILE` to the native Kit. It [runs the cases of a pure rule on OTP and on Linux ARM64](docs/research/arm64.md#compare-a-rule-on-both-targets) and exits 1 with `N006` and each case where they do not both print the same answer. Texts and answers carry their byte length, so two different values never print alike. The first version lacked that and [accepted targets that disagreed](docs/research/escapes.md#comparing-two-targets). Every case has a process and a row of its own, so none can hide a difference in another. A target that gives one case two answers is reported as well. The programs of a check run for at most 610 seconds and end with the Kit, also after `SIGKILL`. A container that Docker created and never started is removed by the same run or the next one, and the chapter lists [what can remain until then](docs/research/arm64.md#compare-a-rule-on-both-targets). A case that the check itself cannot finish is `unfinished` and gives `N008` instead of a stop of the rule. No project is refused for the names of its modules. Of 22 rule projects, 5 compile for ARM64 as written and 19 of 21 under the check, which agree on 97 cases. Ten planted differences are reported, seven of them silent on ARM64. Float inputs and a failed `machine.parse` are not covered. Run `just targets-check` with OTP and the cached ARM64 image.

- Merge the ARM64, JavaScript and Aiv UI experiments into the development branch. Both targets stay behind their Cargo features. The [Kit source identity](tools/cli/build.rs) no longer lists the retired PostgreSQL driver files.

## 0.3.0-dev.2

- Stream committed revisions and [shared cursors](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ssr.md#edit-together) over the existing Aiv HTTPS listener. The Kit compiles the browser decisions from [Aiv](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/packages/ui/src/live.aivl) and serves the browser adapter from the bundle. Keep basic SSR forms available with scripts disabled.
- Offer autosave on a clean revision after 850 ms of idle time. Turn it off on network loss, failed saves and conflict review.
- Preserve unsent edits across a network interruption and a reload of the same authenticated tab. Keep the original revision for conflict review. A failed save never triggers an automatic write retry.
- Require fresh authorization during delivery. Restrict browser code to the integrity-pinned module. Scope cursor updates and recovery to the current session and record. Rebuild and review the new shared UI policy before activating it.
- Run `just live-check` for the two-browser trial and `just live-compare /absolute/path/to/launcher` for the [same scenario](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/bench/live/README.md) against another target.

## 0.3.0-dev.1

- Create a checked editor project with `aivk new NAME --ui`. Both Kits can generate the files offline. Preview the starter with `just editor NAME` from the source checkout.
- Add [server-rendered Aiv UI](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ssr.md) with text areas, selects, progress meters and disclosure groups. Require HTTPS, isolate browser sessions, escape text and attributes, and check the origin, CSRF token and revision before writing.
- Opt in to shared editing with `[web.ui]` and `shared = true`. Reconcile separate field changes and compare overlapping edits before saving. Keep member access read-only. Use a fresh namespace for the updated starter.
- Replace Postgrex across all generated services with the [embedded PostgreSQL client](packages/postgres/README.md), bounded pools and a separate room listener. Regenerate existing bundles and check credentials and trust roots. No driver installation is required.
- Require supplied Origin and Fetch Metadata headers to agree with the Aiv listener. Native API clients can omit them. Review integrations that use a different browser origin.

- Start the autonomous revision trials on the [0.2.0 base](https://github.com/adnumaro/aivlang/releases/tag/v0.2.0). Preserve edition 4, approved release inputs and original failed attempts. Compare new publication decisions with previous receipts and replies to reopened views. Run `just revision-check` to replay the [two author submissions](bench/revision/README.md) and four rejected alternatives.
- Check for unintended visibility changes across [five proposals](docs/research/advice.md#keep-a-quorum-change-in-scope) for the same quorum revision. Use `just issuer-load` for the [148-attempt publication trial](docs/research/issuer.md#publication-under-contention) across revocation, disconnection and recovery.
- Run `just publication-check` to [raise and restore the quorum](docs/research/publication.md) while recovering a lost receipt and to [reconnect two senders](docs/research/followers.md#reconnect-two-senders-for-three-chapters) with distinct audiences on three chapters.

## 0.2.0

- Tie [independent acceptance](docs/research/independent.md) to a precommitted case set, evaluator, compiler, guarded service, authority and database target. Keep the [first submission](bench/acceptance-020/README.md) separate from the release observations.
- Check current approvals against an optional [online issuer](docs/research/issuer.md). Exercise [publication races](docs/research/publication.md) across independent HTTP processes and recover the original receipt after losing the reply.
- Add [in-app notification](docs/research/followers.md) per eligible follower on the publication primary. Keep local marker dispatch available separately. Run `just publication-check` with Docker and PostgreSQL 19.
- Upgrade all guarded readers before the first new publication. The authenticated frame now records publication intent. [Historical unmarked published values](docs/research/followers.md) remain readable but cannot prove intent for publication replay or follower delivery. Review affected histories before rollout.
- Retain edition 4. Regenerate infrastructure and renew approvals that depend on the Kit identity before deploying this version.

- Split the [workspace](docs/research/workspace.md) into compiler, backend, runtime, CLI and official package projects. Select the console or server Kit with `just kit-for PROJECT DESTINATION`. Plans now include `kit`. Build identities include the selected profile.

- [Prepare a checked project](docs/research/external.md#prepare-a-project) with `aivk prepare PROJECT` or preview it with `--plan`. Install the PostgreSQL driver or referenced BEAM adapters beside a standalone Kit. [Linux builds](docs/research/linux.md#choose-an-image) offer `kit` and `server` targets alongside the existing full image.

- [Group approved reads](docs/research/access.md#group-approved-reads-by-role) under `member`, `editor` and `owner` in edition 4. The Kit expands only listed fields. SQL plaintext needs separate approval. P427 rejects conflicting lists. Existing maps and collection writers still work. For services using `web.records`, changing the manifest requires [rule activation](docs/research/records.md#activate-a-new-rule). [Measure the change](docs/research/evidence.md#grouping-read-approvals) on four services.
- [Generate nominal query records](docs/research/web.md#generate-the-query-record) from ordered member fields in the edition 4 service manifest. The starter and service lesson omit the duplicate declarations. [Tasks and shipments](docs/research/evidence.md#generating-query-records) retain the same API and grants and save 10 and 31–32 tokens respectively. H005 rejects conflicting names and invalid selections. Review a new policy before activating type or field changes.

- Compile pure Edition 4 clients with `bin/javascript/aivk build PROJECT --target javascript`. Link imports to `aiv-runtime.mjs` and retain the upstream attribution. [Savia](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/savia.md) packages minified web assets, reuses initial HTML and updates selected actions in place. The same view drives a terminal and a [native pixel surface](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/bench/savia/frame/README.md) on Linux ARM64.
- Add [Aiv UI 0.1.0](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md), an optional Edition 4 source library. The selector checks view revisions. Prisma shares art, styles and actions across generated HTML and an ARM64 pixel surface. Optional browser enhancements include Tailwind utilities, Bootstrap utilities and a Three.js scene.
- Run `just ui-equivalence` to [replay selector edits](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#replay-a-moving-control). Compare incremental changes with a fresh projection, seed three defects in temporary copies and check browser focus and ARM64 pixels separately.
- Run `just ui-replies` to [replay delayed and duplicate completions](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#replay-out-of-order-replies) against a synthetic editor. Check [reopening an editor](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#closing-and-reopening-the-editor), [concurrent owners](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#two-owners-with-identical-local-tickets) and late deliveries to a reused local route.
- Keep [rounded buttons](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#check-activation) rectangular for input on both surfaces. Disable DOM controls with no area inside the canvas and give the narrow Prisma wordmark more room. Run `just ui-chromium` for actual clicks and keyboard input. Add a negative control for editing before a pending reply.
- Check focus after resizing and clipping at every canvas edge in Chromium. Record the [limits of fully covered controls](https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/docs/research/ui.md#covered-controls) for keyboard and pointer input.

## 0.2.0-dev.34

- Fix a wrong branch in BEAM guards that join an alias of a literal prefix or string segment to another string. Even ASCII prefixes could silently fall through. [Check affected record deployments](docs/research/records.md#activate-a-new-rule) before routing traffic.
- Derive a record policy change directly from the emitted code when it uses this correction. The same source can now require reactivation. Existing storage and authorized retry receipts stay valid. Other record policies keep their previous identity.
- Run `just guard-check` to compare compiled decisions with Unicode scalar sequences and require detection of six intentionally incorrect programs. The [objective review](docs/research/evidence.md#which-objectives-have-evidence) distinguishes observed results from unresolved product goals.
- Preserve U+FFFE and U+FFFF in [literal strings, matches and encoded segments](docs/research/evidence.md#literal-emission-and-string-guards) without adding syntax or normalizing input.

## 0.2.0-dev.33

- Use [`text.bytes`](docs/research/reference.md#measure-text) to check a UTF-8 byte limit. The pure function preserves the input representation. The typed call menu and `aivk teach --text=bytes` describe it without a new keyword.
- The generated [record service](docs/research/records.md#read-a-batch) loads the parent, counter and first eight child revisions together. It authenticates and opens each child when its rule runs. Subsequent reads stay in the same transaction. The application contract, storage format, receipt and syntax are unchanged.
- Compare a shared project with eight independent projects using `just records-contention`. The [experiment](docs/research/evidence.md#project-contention) checks each stored value and replays every request on the other host. It measures the number of latest-revision queries separately from HTTP time.

## 0.2.0-dev.32

- Set `units` beside `capacity` in a fresh [record family](docs/research/records.md#count-records-or-units) to limit the sum of an Int field. The generated host maintains an encrypted balance and checks the final batch under the project lock. Count-only layouts retain their identity.
- Inspect [necessary actor conditions](docs/research/records.md#discover-who-can-act) for single and batch updates in OpenAPI. The compiler recognizes a direct comparison between the verified caller and original creator. Unknown cases omit the hint. The host still checks access and executes the original rule.
- Start with `aivk teach --records=capacity` or `--records=context`. The template points directly to its contract.

## 0.2.0-dev.31

- Create a checked service with `aivk new app --records` and start it with `aivk dev app`. Use `aivk teach --records=start` for the two commands.
- Declare one [typed child family](docs/research/records.md) under a project. Pure Aiv rules choose values. The host supplies the requested context, allocates a key, time and position and seals a receipt with the decision. Retry an accepted command on another listener.
- Serialize child commands with parent changes. Apply up to 512 items atomically on one primary. Run `just records-bench` to check a 10,000-record upgrade, edits and receipt recovery.
- Activate a new rule and an additive schema together. An old instance loses access when activation commits. Pin optional fields and required defaults across the namespace. Project, family and original field types stay fixed.
- Exercise references, separate actors' receipts and revoked subscriptions after an online document move with `just moves-check`.

## 0.2.0-dev.30

- Connect a PostgreSQL service to a [DNS endpoint with verified TLS](docs/research/transport.md). Use the same private trust configuration for the Kit and the deployed service. A remote URL requires a trusted CA file. Local test URLs continue working without one.
- Exercise three packaged listeners behind a proxy with `just remote-check`. Test both a database address change and certificate rejection before using a new deployment.

## 0.2.0-dev.29

- Opt in to [online project moves](docs/research/rebalance.md) with `web.rebalance = true` in a fresh distributed document service. The generated host tracks ownership and records changes during a copy. Existing deployments keep fixed placement.
- Run `aivk rebalance` once or add `--watch-seconds 30` for automatic balancing and recovery. Each pass counts granted projects, verifies placement and moves whole histories between declared primaries. The destination must observe a confirmed release before serving.
- Check current owner counts and unfinished copies with `aivk audit --active --json`. Use `just moves-check` to exercise each commit boundary and `just moves-bench` to [measure sustained traffic and a database crash](docs/research/evidence.md#online-project-moves).

## 0.2.0-dev.28

- [Authenticate page metadata](docs/research/indexes.md) from a 68-byte prefix of a sealed document. Existing histories remain readable and rotation reissues the proofs. A full read or deep audit checks the body.
- [Split an aggregate](docs/research/repartition.md) into a fresh namespace on the same primary with `aivk repartition`. Replay the old votes, check each new vote and verify the resulting membership and inbound links. Keep the original receipts and reject rollback after an intervening write.
- [Route whole projects](docs/research/shards.md) to two through eight named PostgreSQL primaries with `web.shards`. Check the owner offline with `aivk placement`. Audit all primaries with their service credentials. See the [measurements and limitations](docs/research/evidence.md#document-pages-and-placement).

## 0.2.0-dev.27

- [Publish typed lists](docs/research/related.md) with ordered atomic changes, checked references, filtered reverse lookups and receipts scoped to authorized writers. Existing services keep their storage and grant identities when these features are absent.
- [Enable shared editing](docs/research/collaboration.md) with conditional field updates, expiring cursors and authenticated event streams. An edit targeting a missing item returns a conflict to authorized writers at either a current or an older base. A delayed subscriber must prove continuity on joining an existing room.
- [Choose independent revisions](docs/research/documents.md) in a fresh namespace. The compiler derives unambiguous ownership and rejects cycles that prevent the first document from being created. The host updates the document and its affected indexes in one PostgreSQL transaction.
- Use `aivk teach --related`, `--collaborate` or `--documents` for the selected contract. `aivk dev` supplies an editor for editor writes even without rooms. The compiler omits unused implementations from small services.

## 0.2.0-dev.26

- [Declare the transaction record once](docs/research/operations.md#derive-the-vote-signature) in edition 4. The compiler supplies the types of the key and previous value before inference. The existing checks still require a pure decision, the same nominal record on both sides and a closed transport shape.
- [Generate a task service](docs/research/starter.md) that accepts only the reviewed status change. [Extending the record](tools/cli/tests/task_update.rs) with an extra field exposed a missed check in the earlier example. The generated vote now preserves that field automatically.
- [Measure the change](docs/research/evidence.md#deriving-a-transaction-signature) separately from the service declaration. The task starter shrank from 359 to 335 tokens. The [teaching test](tools/cli/tests/teaching.rs) compiles the service shown to an author.

## 0.2.0-dev.25

- [Call Elixir Decimal and Gleam strings](docs/research/external.md) through edition 4 console adapters. Discover the typed signatures with `aivk teach --beam` and `aivk discover`. Install the pinned modules with `just beam-libs` or use the [Linux image](docs/research/linux.md).
- [Check Hex release metadata](tools/cli/src/hex_policy.rs) by default. A project may choose warnings or explicitly skip advisory lookup. Neither choice disables the Aiv compiler or the [linker](packages/adapters/link.escript). [Evidence](tools/cli/src/assurance.rs) records skipped and unknown checks separately.
- [Create private records](docs/research/owned.md) within an approved per-owner quota. Separate owner identities, retries and record visibility across two competing HTTP listeners. Preserve the existing grants and routes when the option is absent.

## 0.2.0-dev.24

- [Enable HTTPS](docs/research/transport.md) for a guarded service using a private deployment file. Keep plain HTTP on loopback. The TLS listener checks the configured authority and rejects malformed deployments before opening a port.

- [Build on Linux](docs/research/linux.md) with native compiler executables. [Bundle a PostgreSQL service](docs/research/bundle.md) as one executable for a compatible OTP host.
- Enable [collection pages](docs/research/collection.md) explicitly. The service lists keys and revisions accessible under the live grant policy. Unpublished collections remain absent.
- [Check BEAM interoperability](bench/beam/README.md) with `just beam-check`. The probe passes typed results across language boundaries and verifies that unapproved application imports still fail.

- [Create and run an Aiv web application](docs/research/starter.md) with `aivk new NAME --web` and `aivk dev NAME`. The starter derives the module graph from two modules and a guarded service declaration.
- [Development mode](tools/cli/src/dev.rs) compiles once, provisions a fresh local PostgreSQL 19 database, activates an owner and a member and checks the deployed policy using the service login before opening a loopback port. A normal stop removes the database and temporary client files.
- The [end-to-end check](tools/cli/tests/dev_web.rs) runs outside the checkout with Mix unavailable. It checks access, retry receipts, projections, typed calculations and cleanup. The automatically installed driver still includes Postgrex and Elixir BEAM modules.

## 0.2.0-dev.23

- [Prefer one concise spelling](docs/research/principles.md#4-prefer-one-concise-spelling) when guarantees agree. Track source tokens, nesting and cost per correct delivery separately.
- [Edition 4](docs/research/reference.md#functions-and-decisions) is the default for new projects, single input and generated projects. One project selects one edition. Earlier projects retain their declared parser.
- [Write a chain](tools/cli/tests/chains.rs) with one separator. The first stage receives the positional inputs. Later stages receive the prior result first and can take extra literals or variables. A final `~p` prints it with the existing permission checks.
- [P007](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/canonical.rs) rejects competing spellings including braced control flow, repeated contract types, named constructor arguments and long-form printing. The Kit chooses the indentation when an operation changes shape. [Teaching](tools/cli/tests/teaching.rs) and [discovery](tools/cli/src/discover.rs) show the accepted forms.
- [Generate decisions](tools/cli/tests/decision.rs) with aligned exhaustive matches. The [task API](examples/tasks/src/task.aivl) and [approval rule](examples/approval/src/main.aivl) now use edition 4. [Source counts](docs/research/innovation.md#call-order-and-token-cost) vary with chain length. Total agent cost remains unmeasured for this edition.
- [Delete each computation token](tools/cli/tests/chain_failures.rs) in two equivalent programs. All six same-type stage omissions change the output without a compile error. Five private intermediate types make all six fail type checking.
- [Replay three first attempts](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/pipes/replay.sh) with `just chain-check`. Two authors used different lesson budgets and passed. One tried unsupported syntax without a lesson.

## 0.2.0-dev.22

- [Describe a two-module service](docs/research/web.md#start-with-two-modules) with its module name, resource path and authorized queries. The compiler derives the entry, imports, exports and handler names. Access, encryption and the service login stay explicit.
- Combine `aivk teach --service --encryption` for a [checked example](tools/cli/tests/teaching.rs). H003 rejects conflicting declarations. Existing explicit services keep their module contracts.
- [Replay inventory](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/web/stock.md) with `just stock-check`. One of five initial submissions compiled and passed all 23 HTTP probes. The command also checks the controller's repair of the first attempt. H004 diagnoses an unsupported write policy without showing supplied values. A query process now receives only the fields in the approved view, even on an owner request.

## 0.2.0-dev.21

- [Run an authenticated task API](docs/research/web.md) with `just tasks`. The compiler builds guarded resource routes, a typed request and response codec for each Aiv query and a local OpenAPI 3.1.1 document. HTTP clients cannot select arbitrary functions.
- [Replay a second service](bench/web/README.md) with `just parcels-check`. A fresh author reported six repairs before delivery. The resulting program passed twelve HTTP probes and a separate row count.
- [Check a projection](tools/cli/tests/web.rs) against member-readable names and nominal types. New web contracts require a matching identity directory. Transaction receipts and storage remain on the existing encrypted PostgreSQL history.
- Route dispatch and finite comparisons use the [same function naming rule](compiler/core/src/erlang.rs) as the BEAM backend. A function named `module_info` can be checked, generated and invoked.
- [Exercise the listener](tools/cli/tests/access_postgres/web.rs) through process restarts, grant changes and typed refusals. [Nested lists and nullable values](tools/cli/tests/access_postgres/query.rs) test recovery after a query deadline. HTTP events record the final status separately from the authorized read.
- [Compare nested calls and pipes](docs/research/innovation.md#call-order-and-token-cost) with two tokenizers. `aivk teach --pipe --matching` gives the two existing forms. The compact parser remains an isolated experiment.

## 0.2.0-dev.20

- [Generate a finite predicate](docs/research/reference.md#generate-a-finite-decision) from typed selectors or an exact reviewed edit. The Kit rejects contradictory or incomplete rules, checks separate invariants, compiles the result, runs every tuple and pins the exact compiler inputs. `--brief` returns progress counts without approval data.
- [Compare nominal enums](tools/cli/tests/witness.rs) alongside Booleans. A changed constructor order or nominal identity invalidates a comparison. New emitted patterns require review when a domain grows.
- [Replay a gallery change](tools/cli/tests/decision.rs) without authoring a body. [Compare review sizes](tools/cli/tests/review_cover.rs) and [increase the number of unrelated modules](tools/cli/tests/decision_scale.rs) without skipping their checks.
- [Distinguish a committed receipt from an expired grant](packages/server/dispatch_pool.hrl) and reject a historical owner substitution even during idle replay. [Four interrupted batches](docs/research/dispatch.md#transfer-and-recovery-under-load) check every local receipt and ownership attempt on PostgreSQL 19.
- Check the configured provider and codec locally with `aivk inspect examples/booking --crypto`. [Measure native encryption and lookup costs](docs/research/storage.md#where-encryption-runs) separately from HTTP and PostgreSQL. The stored frame format, key contract and supported algorithms remain unchanged.

## 0.2.0-dev.19

- [Two new gallery edits](bench/decisions/README.md) passed compilation. One differed on a single input out of 256. The saved first response and repair replay with `just decision-check`.
- [Exact decision checks](docs/research/reference.md#authorize-one-exact-change) accept a separately reviewed change list for a bounded Boolean operation. Every requested change must happen and every unlisted decision must stay fixed. W007 identifies missing and unexpected changes even when totals agree.
- [A five-input experiment](docs/research/evidence.md#what-an-approved-change-can-miss) measures alternative review formats and shows how a correct change can retain eight earlier mistakes. The tests compare the candidate to a separately written Aiv rule.
- A [test-only generator](tools/cli/tests/witness_synthesis.rs) builds a finite Aiv function directly from a truth table. A separate reference catches a deliberately incorrect table with an identical approval count.
- [Local moves](docs/research/protocol.md#move-a-handle) retain the original loan and request relationships across an ordinary `let`. The previous binding becomes unusable. Nested final bindings and guard containers can no longer hide handles. Delegating a vote to a helper is still rejected.

## 0.2.0-dev.18

- [Operator evidence](docs/research/evidence.md#collect-a-record) binds compiler inputs, strict product review, SQL visibility and optional live PostgreSQL checks to a ticket base. A separate receipt checks retained bytes, including failed observations. The optional SOC 2 view lists work that still belongs to the operator.
- [Decision witnesses](docs/research/reference.md#compare-a-boolean-decision) run both compiled implementations over every input of a public pure Boolean operation with up to eight Boolean arguments. The Kit reports the first change in each direction and refuses incomplete results.
- [Inbox reconciliation](docs/research/dispatch.md#inspect-without-delivery) verifies the ledger selection, ownership attempts and actual delivered pairs without staging work. An exhausted job fails requested inbox evidence even when its history is consistent.
- [Regression cases](tools/cli/tests/assurance.rs) include eight visible projection columns initially missed by manifest-only inspection. A [changed rule](tools/cli/tests/advice.rs) keeps its old decision file and passes compilation but loses its pinned base. [Live tests](tools/cli/tests/dispatch.rs) detect inconsistent owners despite matching totals.

## 0.2.0-dev.17

- [`audit --active`](docs/research/access.md#verify-the-local-directory) compares a validated local identity file with the enabled PostgreSQL directory as the service login. With `--deep` the two checks surrounding the history scan must agree on the epoch. The flag is optional. Ordinary audit output is unchanged.
- [P422](tools/cli/src/teach.rs) describes an unconfirmed local directory. [PostgreSQL tests](tools/cli/tests/access_postgres.rs) cover stale, invalid, missing, disabled and matching directories and check both output streams for sensitive values.
- [The observer](bench/observer/README.md) can remove and restore one document membership. A denied read now requires a private authorization denial. The fourth [public case](bench/observer/public.jsonl) checks that the original token still works on a second document.

## 0.2.0-dev.16

- The first observer calibration missed a vote that allowed an empty body. [Three cases](bench/observer/public.jsonl) now distinguish the incomplete vote from the reference. The [evidence](docs/research/evidence.md#testing-the-observer) retains both outcomes.
- `just postgres-grants-bench` measures two hosts during a directory disable and verifies each private outcome. [Recorded runs](bench/postgres/dev16.json) include 48 requests started after the operator returned.
- The [operator evidence map](docs/research/evidence.md#evidence-for-a-service-operator) distinguishes point-in-time checks from service controls that need operational records over time.
- [The review observer](bench/observer/README.md) checks an independent JSONL sequence against HTTP, private events and PostgreSQL. `just observe` runs the public calibration. A revealed trial requires the precommitted program and case digests.
- `just vote-host` substitutes a [stock Gleam vote](bench/vote_host/README.md) without changing the other package entries. It includes a deliberately incomplete vote to check the sensitivity of the comparison.

Guarded PostgreSQL ledgers start disabled. [Activate the directory](docs/research/access.md#activate-a-directory) with `aivk grants PROJECT --postgres NAME --expect 0`. Existing guarded ledgers require a stopped upgrade with `deploy --upgrade-access` before activation. Ordinary transactions and owner-only contact storage keep their existing formats.

- [The host](packages/server/access.hrl) compares the validated file bytes with the active digest in its existing contract query. A committed grant change orders reads, writes, publication and receipt replay. The service keeps its read-only contract privileges. Provider revocation and packet delivery are outside the transaction.
- [Private transaction traces](docs/research/observability.md) distinguish a failed operation, stale directory, invalid input, explicit denial and negative vote behind the same guarded HTTP response. Two publication IDs race for one revision in the [live tests](tools/cli/tests/access_postgres.rs).
- A [compiled vote comparison](tools/cli/tests/vote_delta.rs) records changed decisions and two controls where agreement hides a real difference.
- [Audit](tools/cli/src/database.rs) reports the grant epoch and active state. `grants --disable` advances the epoch without a file. Key rotation preserves activation. [Upgrade checks](tools/cli/tests/grant_upgrade.rs) cover the old SQL layout, sealed history and retry identity.

- Ask `aivk teach --error CODE` for a compact response to Kit and product findings. The [coverage check](tools/cli/tests/repair_catalog.rs) scans literal codes in the Kit and transition sources. Product lessons reuse the same field and action as `advise --explain`.
- Compare specifications with `aivk advise NEW --against OLD --strict --json`. Review [changed fields](tools/cli/tests/review_delta.rs) independently from approval counts. Wider reads (DOC03), newly visible SQL status (DOC04) and removed decision sections (SPEC01) now block a strict comparison.
- Detect newly retained email (ID13), a new purpose for a retained address (ID14) and a previously denied publication becoming possible (PUB07). A [mixed change](docs/research/advice.md#when-a-higher-quorum-also-weakens-approval) shows one case in each direction. The exhaustive test checks all 270,400 ordered pairs in the model.
- Inspect `text_boundary` in the [document preview](docs/research/advice.md) to see whether a single space would pass. Select `reject_blank` for fields that require more than whitespace. The generated voter uses `text.nonblank` and leaves the submitted bytes intact. [The offline test](tools/cli/tests/derived_text.rs) compares four profiles with a finite Aiv oracle.
- [Application modules](docs/research/reference.md#module-names-on-beam) now compile under a dedicated BEAM namespace. This changes internal module names for direct BEAM clients. Ordinary Aiv imports and operation names stay the same. The compiler also handles deep entries that exceed a single filename.
- [A queue revision](bench/priority/README.md) shows why a current ticket can still carry obsolete behavior. The test runs the unmodified entry point against 322 reference decisions in a separate process. The cases are public.
- Use `just acceptance` to replay these local checks, including [the emitted read filter](tools/cli/tests/role_filter.rs) and in-memory receipt handling. The full database tests remain in `just test`.
- Removed seven unnecessary clones in analysis, type checking, path traversal and Erlang emission. The core library now passes `cargo clippy --locked --offline -p aiv-core --lib --no-deps -- -D warnings`. No speedup is inferred from this cleanup.
- [Scoped tickets and generated revisions](docs/research/reference.md#which-kit-issued-a-ticket) include a build-time source fingerprint. Tickets and generation approvals issued before this change are stale even if both binaries say dev.15. Review the current inputs before requesting new ones. Application data and access policy digests are unchanged.

## 0.2.0-dev.15

**Development preview.** The experiments below cover parts of the roadmap through 0.5. The package remains in the 0.2 development series.

- Review a structured product specification with `aivk advise` before writing code. Each finding identifies a decision, a risk, an example and a recommended action. `--strict` also blocks on warnings. Compare the [reviewed example](examples/review/product.toml) and the [unsafe fixture](examples/review/unsafe.toml). The advisor checks declared choices. It cannot certify an identity provider or infer arbitrary product intent from prose.
- Preview a document service with `aivk derive`, pin the approved revision and generate or verify its inputs. A supported English or Spanish change sentence can adjust the approval count. The [generator](tools/cli/src/derive.rs) reports the change and a distinguishing case. Keep the approved revision and behavioral acceptance checks outside the editable project.
- Use `[access]` on a typed PostgreSQL transaction to restrict reads by field and writes by role. A publication request identifies the stored draft revision. The host checks current approvals and applies the change without asking the editor to resubmit private fields. Approved `Exp` columns share the encrypted write's transaction. The [access tests](tools/cli/tests/access_postgres.rs) cover the trusted local identity directory. Ordinary services still require trusted clients.
- Write a single-record Boolean vote when the access contract supplies the remaining decisions. Inspect [affected callers](docs/research/impact.md) with `aivk impact`. The report prioritizes review while the full application still needs verification.
- Opt into [single-use votes and view lifetimes](docs/research/protocol.md) with `aiv/protocol`. The compiler checks consumption, local borrows and replies bound to the correct view. A runtime check handles the supplied current generation.
- Recover a [local notification inbox](docs/research/dispatch.md) with `aivk dispatch`. Monitored workers claim bounded batches, fence stale owners and retain delivery or cancellation records. The delivery guarantee ends at the local inbox. The [recovery tests](tools/cli/tests/dispatch.rs) exercise process exits, retries, contention and a change of encryption keys.
- Bind the writer to each encrypted revision. After ownership changes, neither the draft writer nor the current owner may approve or publish it. A retry must come from the same authorized subject. Guarded histories created during early development without writer evidence cannot be upgraded by guessing the writer. Existing unguarded storage is unchanged.
- List SQL plaintext fields in inspection and audit reports. Include named callbacks in operation cards. Invalidate [outstanding edits](tools/cli/tests/compose.rs) on product or generation-evidence drift without sending these files to the author.
- Read the live book by topic with `just chapters` and `just chapter roadmap 0.2`. Replay [ten original submissions](bench/cold/README.md) with `just cold-check`. The [application results](docs/research/evidence.md) cover two representative workflows.

## 0.2.0-dev.14

19 December 2026 · `df97c83`

- Added [entity projections](examples/entities/infra/entities.aivl) with visible primary and foreign keys, explicit `Exp` plaintext fields, bounded strings, integer widths and enums. `Id` defaults to UUIDv7. Unmarked fields are absent from this projection. The [storage measurements](bench/postgres/types.json) compare key and index sizes.
- Added an [owner-only email entry](examples/privacy/src/main.aivl) with opaque principal, email and reply types. Only a deployment owner can provision a record. The protected reader uses a separate SELECT-only login and rechecks authorization before replying on a private pipe.
- The [protected read trial](bench/postgres/dev14.json) checked 1,536 successful reads and 1,536 cross-owner denials. Denials stopped before the database read, leaving a timing difference.

## 0.2.0-dev.13

19 December 2026 · `e482716`

- Required an explicit encryption contract and a separate PostgreSQL service role for transaction histories. The manifest names the key variable. The key stays outside the database. Existing plaintext PostgreSQL histories require a reviewed offline import.
- Added `aivk deploy` for generated permissions and row security, `aivk audit --deep` for catalog and history checks, and `aivk migrate` for offline key and cipher changes. Retained [migration observations](bench/postgres/migration.json) and a [logical restore rehearsal](bench/postgres/restore.sh).
- Compared [encrypted and earlier service builds](bench/postgres/combined.json) on the same local transaction workload. Those observations cover that service and machine.

## 0.2.0-dev.12

19 December 2026 · `5f25510`

- Derived PostgreSQL services from a [typed transaction signature](examples/booking/src/reserve.aivl). The host checks the record shape, persists the exact proposal after acceptance and returns the original receipt on retry. This snapshot stored plaintext histories.
- Added `aivk discover` to find authorized calls by input, field or result type. Added T004 for discarded results and shortened equation sigils to `~p`, `~t` and `~e`. [Typed error examples](examples/errors/src/main.aivl) show positional construction.
- The [sorter trial](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/discovery/results.json) found that a type query improved Aiv delivery over the unassisted condition. Both controls with prewritten helpers still used fewer visible tokens per successful edit. In the [missing-helper trial](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/absence/results.json) some authors invented a function even after seeing a negative lookup.

## 0.2.0-dev.11

19 December 2026 · `8e8b70b`

- Bound ordered nominal input types to the approved contract, accepted aligned `case` arms and exposed one-line operation signatures.
- In [twelve edits without lessons](docs/research/topics.md), all six traversals passed. Three parameter-task submissions used an unavailable helper. Swapping only the headers in replay preserved their outcomes.

## 0.2.0-dev.10

19 December 2026 · `9f87680` and `63940ca`

- Checked nominal inputs and implicit returns. Added Boolean spellings, case subjects in objects and equation sigils for printing, tracing and errors. The trace requires authority and omits the payload.
- Limited operation cards and tickets to the [direct parameter fields](tools/cli/tests/scoped.rs) used by the equation. Excluded shadowed names and repeated fields. The initial sigil comparison found no token saving.

## 0.2.0-dev.9

19 December 2026 · `ab58ea3`

- Added compact JSON field access, object construction and interpolated strings. The [Kit lessons](tools/cli/tests/teaching.rs) could combine ordered, filtered examples and show one checked operation.
- Measured author submissions across model and effort settings. The results depended on the instructions as well as the author.

## 0.2.0-dev.8

19 December 2026 · `dba5813`

- Made [edition 3 equations](docs/research/equations.md) the default for new projects. Added inferred signatures, checked decision rows, typed intent and single-program execution.
- Distinguished missing JSON keys from explicit null. The [author trial](docs/research/luna.md) counted repairs across an initial task and a requirement change.

## 0.2.0-dev.7

19 December 2026 · `9107f08`

- Generated local storage, mapping, refresh, document and HTTP adapters from [typed infrastructure declarations](docs/research/infra.md). Bound operation tickets to those inputs.
- Closed an indirect draft read through reverse-link existence checks. Required absence responses to match the declared HTTP shape. The historical local database adapter has since been retired.

## 0.2.0-dev.6

19 December 2026 · `491ef02`

- Added pure service entries and a [transaction host](docs/research/service.md) that could commit the submitted record or reject it. A vote could not substitute another value.
- Linked only required BEAM dependencies and removed the unused site generator. Local trials covered cancellation, contention and recovery.

## 0.2.0-dev.5

19 December 2026 · `fba2c49`

- Introduced `aivk teach` and composition of scoped edits sharing one checked revision.
- Added an [independent compiler for closed transitions](docs/research/native.md), checked native code generation and behavioral witnesses. A fixed transfer constrained the destination. Product acceptance still required an external check.

## 0.2.0-dev.4

19 December 2026 · `27ed556`

- Added checks for ordinary Gleam sources, scoped Aiv edits, a shared typed retry library and optional grouping syntax.
- Both [checked workflow profiles](docs/research/delivery.md) rejected seven of eight seeded controls. Preserving reachable effects alone could not prove that the required write happened.

## 0.2.0-dev.3

19 December 2026 · `c1db93a` and `22b22de`

- Brought the editable Gleam-derived compiler into the workspace as `aiv-core`. The test command began counting inherited compiler and support-crate tests alongside Kit tests.
- Serialized conditional writes on one BEAM node and added typed dictionaries, type context and checked grouping suggestions. The [six-language application trial](docs/research/benchmarks.md) left the value of separate syntax unresolved.

## 0.2.0-dev.2

19 December 2026 · `8b7e982`

- Bound conditional writes to an [opaque request](examples/intent/aiv.toml). The runtime checked the current revision and recovered a successful receipt on retry without repeating the write. The issuer and final confirmation remained trusted.

## 0.2.0-dev.1

19 December 2026 · `343cab1`

- Scoped read and write authority by [named store](tools/cli/tests/resources.rs). A publisher could update chapters without membership access. Callers received an opaque receipt, but it could still refer to a different request.

## 0.1.0

19 December 2026 · `b566616`, `871a37f` and `78318b3`

- Recorded the first verified Aiv compiler with module policies, transitive effect checks, source diagnostics and BEAM execution. The [first snapshot](docs/status-0.1.0.md) had 30 passing tests.
- Published the English guide and switched project tasks to `just`. The [paired Gleam pilot](docs/research/evaluation.md) compared three tasks. Submitted files used 259 Aiv tokens and 261 Gleam tokens. An external observer found six faulty writes that passed static checks.
