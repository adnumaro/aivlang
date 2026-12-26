# Serve Aiv UI from Aiv

> **Frozen at 0.3.0-dev.15.** This chapter describes that version and gets no more changes. For the current version read [Server-rendered pages](../guide/pages/server-rendered-pages.md).

The [frontend lessons](Aiv-tour.html#tour-ui-projection) show complete projects for member projections, controls and edits. The [autosave example](Aiv-tour.html#tour-ui-autosave) runs a decision from the shared UI code.

A checked service can render a page, deliver its stylesheet and accept an edit on the same HTTPS listener as its JSON API. The [example](../../examples/editor/aiv.toml) uses ordinary forms even with browser scripting disabled. Shared pages also receive a live module from the service. The application author writes Aiv. No frontend server, framework or optional library is required. The generated service runs on OTP 29 and uses an [embedded PostgreSQL client](../../packages/postgres/README.md).

For design background, compare [Lustre's server rendering](https://lustre.hexdocs.pm/guide/05-server-side-rendering.html), [Plug's session protection](https://plug.hexdocs.pm/1.18.5/Plug.CSRFProtection.html) and [Askama's HTML escaping](https://docs.rs/askama_escape/latest/askama_escape/). Aiv implements the presenter, request checks and form handling in its own server. These references add no package to the application.

## Try the editor

Run `just editor` from the checkout with stable Rust, OTP 29, Docker, jq, OpenSSL 3 and curl with TLS 1.3. The [launcher](../../packages/postgres/editor.sh) provisions a disposable loopback PostgreSQL 19 primary with separate deployment and service logins, stores a sample page using the API and audits the first revision. It prints an HTTPS URL and paths to the temporary certificate and two token files, one for the owner and one for an editor.

Use an isolated client that trusts only the displayed test certificate for this service. Keep each token file private. Enter the owner's token in the sign-in form. Change the title, submit, reload and sign out. Stop the launcher with Ctrl-C to remove the service, database and test credentials. For an automated run with certificate verification, use `just editor-check`.

## Edit together

1. Open the same URL in a second isolated browser profile. Sign in with the editor token. Two tabs in one profile normally share a session.
2. Wait for **Live**. Select some existing text. Look for its marker in the other profile. Change the title as the owner and the body as the editor. Save both. Each clean page receives the new revision without navigation.
3. On a clean page click **Autosave off** to turn it on for this tab. Type a title and pause for 850 ms. The server still checks every save. The other profile sees the committed title. Draft text stays local until a save.
4. Take the editor offline. Type a title. In the other profile save a different title. Reconnect. A pending draft stays in the form. Reconnecting never submits it. A reload in the same authenticated tab can also recover it once the session and permission have been checked.
5. Save the draft to compare **Original**, **Your edit** and **Saved** on HTTP 409. Edit the proposed combination and save again or choose **Discard draft**. Autosave switches off on disconnect, conflict or failed save. Enable it again on a clean revision.
6. Sign out in each profile. A restart of the service discards sessions. Committed changes survive when the same database and keys are retained. The disposable launcher removes its database when stopped.

Run `just live-check` to repeat the [two-browser trial](../../bench/live/README.md) with a local Chromium executable. Use `AIV_CHROMIUM=/absolute/path/to/chromium` if needed.

## Create a project

Use a fresh destination outside the checkout. Both Kits can create the same source files offline. The server Kit runs the application.

```sh
just build
bin/aivk new ../notebook --ui
bin/aivk prepare ../notebook --plan
bin/aivk inspect ../notebook --web
just editor ../notebook
```

Use `aivk teach --ui` for a short reference. The [starter](../../tools/cli/src/starter.rs) writes the manifest, domain, vote, screen and project guidance. It never writes credentials. Edit `src/screen.aivl` in your project and restart the preview to see the change. The launcher works on a temporary copy and resets its data on every start. It expects the starter's route, role, key setting and initial page shape. Follow [deployment](#deploy-and-verify) for a different contract or persistent data.

### Upgrade an earlier starter

Generating a new project leaves existing sources and stored data alone. For an existing application, review any schema migration separately, recompile the service, inspect the policy and activate the reviewed directory before rollout. Omitting `shared` retains strict owner-only saves.

## Connect a view to a record

Start with a [guarded service](web.md) over one PostgreSQL resource. Add these sections once to your own manifest. The [example](../../examples/editor/aiv.toml) already includes them.

```toml
[modules.screen]
exports = ["view", "update"]
imports = ["domain", "aiv/ui"]

[web.ui]
view = "screen.view"
update = "screen.update"
shared = true
multiline = ["body"]
```

The [domain](../../examples/editor/src/domain.aivl) keeps private notes outside the form. The Summary and Edit records share the title, body and editorial stage. The [screen](../../examples/editor/src/screen.aivl) constructs the same [Aiv UI nodes](../../packages/ui/src/ui.aivl) that the server knows how to render.

```aiv
view page Summary =
  let title = Field(style: "field", name: "title", label: "Page title", value: page.title, hint: "Enter a title")
  let body = Area(style: "area", name: "body", label: "Page text", value: page.body, hint: "Up to 4,096 UTF-8 bytes")
  let stage = Field(style: "field", name: "stage", label: "Editorial stage", value: page.stage, hint: "draft, review or ready")
  let save = Action(style: "primary", label: "Save changes", name: "save", key: 0, value: "", pressed: False, children: [])
  Box(style: "panel", children: [Text(style: "heading", value: page.title), title, body, stage, save])

update page Summary edit Edit = Summary(title: edit.title, body: edit.body, stage: edit.stage)
```

The [compiler](../../tools/cli/src/web/ui.rs) checks two pure functions with the same nominal projection. Only fields readable by a member may enter the view, even when the owner signs in. It checks 1–16 string fields in the form, reserves host controls and binds the generated functions and their helpers to the grant policy. Use `aivk inspect PROJECT --json` to review `web.ui` and `aivk inspect PROJECT --web` for `x-aiv-ui`. Review and activate the new policy after a change.

The [presenter](../../packages/http/ssr_html.hrl) supports panel boxes, heading, eyebrow and hint text, single-line fields, multiline areas, selects, meters, disclosure groups, empty nodes and one primary save action. It consumes each permitted input exactly once. An unsupported node, style, duplicate option or missing control fails rendering. Trees have a depth limit of 16, a shared budget of 256 nodes and options and 128 KiB of input text. The worker has a one-second wait and four million heap words.

## List records across pages

Add `row` to `[web.ui]` to render the records a session may read. The [catalog example](../../examples/catalog/aiv.toml) uses it.

```toml
[modules.screen]
exports = ["row", "view", "update"]
imports = ["domain", "aiv/ui"]

[web.ui]
row = "screen.row"
view = "screen.view"
update = "screen.update"
```

```aiv
row entry Summary = Box(style: "panel", children: [Text(style: "eyebrow", value: entry.stage), Text(style: "heading", value: entry.title)])
```

The application owns the content of one row. `row` is an exported pure function from a member-visible record to `Node`. Its record can differ from the one in `view`. The host owns everything else.

| Decision | Host rule |
|---|---|
| Route | `GET /entries` for the list and `GET /entries?after=KEY` for later pages. Sign-in and sign-out forms post to `/entries/ui/login` and `/entries/ui/logout`. Signing in returns to the same page of the list. |
| Membership | Owners, editors and members of a record in the active directory. The check runs on every request, before any record is queried. |
| Order | Ascending ASCII byte order of the record key. Edits never move a record. |
| Page size | 20 records. The host reads one more key to decide whether **Next page** appears. The URL cannot change the size. |
| Row | One link to the record's existing edit page. A record page links back to the list. |

Pages use plain links and forms. The list sends no script, even when `shared` is on. The [session, form tokens and edit checks](#security-boundaries) are the ones a single record already uses, and one sign-in covers the list and its records.

Paging moves forward from the last key shown. A record inserted between two requests cannot push another record out of a page or repeat it. An insert after the cursor appears on a later page. An insert at or before it appears when the list is opened again. There is no snapshot across requests.

A row admits text, meters, boxes and empty nodes. A heading becomes a second-level heading. Controls, disclosure groups and actions have no place inside a link. Each row has 64 nodes and 4,096 bytes of text. If a row breaks these rules, fails, runs too long or has no visible text, the host shows the record's key in its place and keeps the rest of the page. Spaces, invisible characters and blank fillers such as U+3164 do not count as visible text. Bound the fields you show in the vote.

Rendering a page takes at most about one second. Rows run one after another in separate processes, each with its own memory limit. Each row may use an equal part of the time left, about 50 ms or more on a full page. A slow row therefore cannot take time from the rows after it, and a page where every row is slow still lists 20 keys and its links. A busy machine can also delay an ordinary row past its share. Reload the page to see it.

### What a hidden record can reveal

The host filters the directory first. Counts, page boundaries, order and the **Next page** link therefore depend only on records the session may read. The live test adds hidden records before, between and after the visible ones, edits them and adds more than a page of them. Every reply stays byte-for-byte identical, including pages opened with a hidden key as the cursor. Opening a hidden record gives the same 403 as opening one that does not exist.

Response time is outside this check. The directory scan grows with the size of the whole grant file, including grants for other people. Keys appear in URLs, so choose keys that every reader of that record may see.

### Limits

- `row` requires the same guarded single-resource service as `[web.ui]`. Keep `collection`, `owned` and the other record profiles out of that service. The [JSON key listing](collection.md) stays closed.
- Declaring `row` changes the access policy. Review it with `aivk inspect PROJECT --json`, where `web.ui.rows` lists the route, fields, order and page size. Then activate a matching directory. Services without `row` keep their policy, pages and stylesheet.
- The names `login` and `logout` are unavailable for POST queries in the same service.
- A link followed from another website gets a 400 reply in browsers that send [Fetch Metadata](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Sec-Fetch-Site), signed in or not. This applies to every page of the service. Open the address directly or from a bookmark.
- Opening a record after losing its grant shows a link back to the list and a sign-out form. The sign-in and refusal pages keep the editor's title.
- Row and form rendering runs in a process that is monitored and stopped at its limit. If the page process itself were killed during that time, a rendering loop would keep running until the service restarts. No request is known to cause this.
- The browser can list and edit existing records. Creating one still needs a granted key and the JSON API. Filters, other orders, a previous-page link and a custom page title are not available.

Run `just rows-check` to repeat the live checks on a disposable PostgreSQL 19 primary. To see a list in a browser, create a project with `bin/aivk new ../notebook --ui`, add and export `row`, run `just editor ../notebook` and remove `/demo/ui` from the printed URL.

## Adapt a form to its container

Write controls in reading order. Within each panel or disclosure group, the [presenter](../../packages/http/ssr_html.hrl) groups adjacent `Field` and `Select` controls after evaluating the view. It skips `Empty`. A text area (`Area`) occupies a row of its own and ends the group. The browser fits controls side by side when space permits and stacks them as the form narrows. The Kit supplies the HTML and CSS. No layout tags, breakpoints or user-agent checks are required.

For example, the order `title, body, stage` above keeps the two short controls apart. To let the title and stage share a row, put them next to each other in the view. Keep the same form names and update function.

```aiv
Box(style: "panel", children: [Text(style: "heading", value: page.title), title, stage, body, save])
```

Omitting `compatibility` in `[web.ui]` is equivalent to `compatibility = "baseline"`. To opt in to the additional rules, add this line to the existing table.

```toml
compatibility = "modern"
```

| Target | Layout delivered by the Kit |
|---|---|
| `baseline` (default) | Fluid widths and CSS Grid `auto-fit` for grouped controls and the three conflict columns. |
| `modern` | Adds [CSS container queries](https://developer.mozilla.org/en-US/docs/Web/CSS/Guides/Containment/Container_queries). In a wide panel, a single ungrouped input or select can sit beside its label. Browsers that ignore `@container` retain the base layout. |

Other values fail with `A000`. These targets apply only to server-rendered Aiv forms. Neither certifies [Web Platform Baseline](https://web.dev/baseline) coverage or guarantees identical results in every browser.

Check `web.ui.compatibility` with `aivk inspect PROJECT --json` and `x-aiv-ui.compatibility` with `aivk inspect PROJECT --web`. Changing only the target leaves `access.policy` unchanged. Editing the view can change that policy.

### Review each Kit upgrade

**Reference review · 21 December 2026.** Check markup against the [HTML Living Standard](https://html.spec.whatwg.org/multipage/) and CSS features against [CSS Snapshot 2026](https://www.w3.org/TR/css-2026/). The snapshot lists specifications. Browser support needs a separate check for each feature. An existing bundle keeps its embedded stylesheet until you deliberately rebuild and deploy it.

Maintainers can run two optional checks from the repository root. Builds and deployed services need neither command.

- Run `sh tools/web-standards/test.sh` with `jq` to test the checker offline against local fixtures, including failed downloads and malformed data.
- Run `sh tools/web-standards/check.sh` with network access, `curl` and `jq` to compare the HTML revision, CSS Snapshot publication and selected MDN support data against `tools/web-standards/snapshot.json`. The sample covers Grid `repeat()` and `minmax()` for `baseline`, plus `@container` and inline-size containment for `modern`, in desktop Chrome, Firefox and Safari.

For the online check, exit `0` means the tracked data matched. This result cannot certify standards conformance or browser behavior. Exit `1` calls for manual review before updating the snapshot and fixtures. Exit `2` means the evidence could not be verified. Inspect the sources and extraction rules before retrying.

Before adopting a new rule or changing the default, build the same form with the previous and candidate Kits. Record each Kit version, review date, target, changed rules, browser versions and results. Retain the previous bundle until these checks pass.

1. Compare both reports for each target. Require omission and explicit `baseline` to agree, only `modern` to emit `@container`, and an unknown target to fail. Compare the HTML, CSS and access policy. Review any policy change before activation.
2. Compare narrow and wide panels at the same viewport width. Check long labels, keyboard order, visible focus and a working save. At 320 CSS pixels wide, require the form to retain its content and actions without horizontal page scrolling. Repeat at 400% zoom from 1280 CSS pixels. See [WCAG 2.2 reflow guidance](https://www.w3.org/WAI/WCAG22/Understanding/reflow.html).
3. Test `modern` with container queries disabled. Test both targets with scripts off. Check submitted names and values, read-only access and rejection of invalid CSRF tokens. Record any untested browser or fallback explicitly.

## Follow one edit

| Route in the example | Authority and effect |
|---|---|
| GET `/pages/demo/ui` | Sign-in form or an authorized fresh projection. A revoked user can still sign out. |
| POST `/pages/demo/ui/login` | Check the pre-login challenge and authorize a read before issuing a new session. |
| GET `/pages/ui/style.css` | Fixed CSS embedded in the service. No application values enter the stylesheet. |
| GET `/pages/ui/live.mjs` | Fixed browser module on shared services only. Contains no session values. |
| POST `/pages/demo/ui/live` | Read a stream of authorized revisions, edit capability and cursor positions. A dedicated form token authorizes this stream. |
| POST `/pages/demo/ui/cursor` | Writers submit a field, two UTF-16 offsets and a revision with a separate token. An empty field clears the position. |
| POST `/pages/demo/ui` | Check session, origin, CSRF token and revision. Apply the pure edit to the authenticated base projection. Submit the merged record to the guarded transaction. |
| POST `/pages/demo/ui/logout` | A separate CSRF token authorizes invalidating the session. |
| GET or PUT `/pages/demo` | Existing JSON interface with explicit bearer authentication. A browser cookie grants no API access. |

The server owns the record key, write identifier and original private fields. The [Aiv vote](../../examples/editor/src/page.aivl) checks both browser and JSON edits. An authorized save returns a 303 redirect. The transaction checks the session, current grant, actor and revision under lock. A lost commit response leaves the outcome uncertain. Read the current revision before retrying.

### When edits overlap

Omit `shared` for owner-only edits and a strict revision check. Enabling it authorizes the record's editors for the selected form fields. Members see disabled fields and no save action. The server checks write permission again on every submission. Whole-record PUT stays owner-only. Review the new policy and reactivate the directory. Enabling the option requires the same named string fields in the projection and form. Declare multiline fields separately. An area must match a multiline declaration. Every shared control must display the corresponding projection value.

For shared forms, the server compares the pure update with the authenticated original. Only changed fields move forward onto the latest full record. A stale form that transforms its submitted values requires review. Automatic reconciliation also requires the pure update on the current record to agree with the proposed combination. The review form keeps the author's original inputs so that confirmation cannot apply a transformation twice. It checks up to 16 intervening revisions and refuses to merge an overlapping change automatically, even if a writer subsequently undid it. Older submissions require review. The vote sees the complete resulting record and its actual predecessor. The new sealed revision identifies the author who submitted the form. Conflict pages include only member-visible fields and a token for the current revision. An intervening save can require another review.

### Live updates and recovery

The Kit compiles the [Aiv decisions](../../packages/ui/src/live.aivl) for reconciliation, reconnect delay, status, restoration and autosave to JavaScript. The [browser adapter](../../packages/ui/src/browser.mjs) connects them to DOM, storage and network APIs. A fresh server-rendered form replaces a clean form in place. A dirty form retains its input and original revision for server review. The [live room protocol](collaboration.md) for collection clients is separate.

The [HTTPS stream](../../packages/http/ssr_stream.hrl) uses the [server-sent event format](https://developer.mozilla.org/en-US/docs/Web/API/Server-sent_events/Using_server-sent_events) over a same-origin POST. The listener admits at most 32 streams. Each lasts at most 60 seconds before automatic renewal. The [reader](../../packages/http/ssr_sync.hrl) checks the session and database authority every 500 ms, sends changed snapshots and emits a heartbeat about every two seconds. Reconnection starts with a fresh projection. Losing write permission clears local edits and losing read access removes the form when the browser learns of it.

The [presence process](../../packages/http/ssr_presence.hrl) holds one ephemeral position per session on this listener. It scopes positions to a record, grant epoch and revision. Offsets refer to committed text and must end on a UTF-16 character boundary. A silent position expires after six seconds. Cursor hints carry no draft text or account name. This editor reconciles fields and has no character-level merge.

The [draft adapter](../../packages/ui/src/draft.mjs) stores the fields, original revision and its form token in [session storage](https://developer.mozilla.org/en-US/docs/Web/API/Window/sessionStorage). Web Crypto encrypts them with AES-GCM, a fresh random IV, a session and page key and authenticated origin and path. The key stays out of storage. Restoration requires a valid writer session and a draft less than 15 minutes old. Wait for the local write before reloading. If storage or encryption fails, keep the page open. There is no plaintext fallback. A confirmed save, discard or sign-out clears the local copy. Do not rely on recovery across tabs, session expiry, a service restart or a closed browser. Code executing with the page's own privileges could still read the form.

## Security boundaries

- **Rendering.** Only the host produces markup. It escapes UTF-8 data for text and quoted attributes, fixes tag and attribute names, and admits no raw HTML, script, dynamic URLs or inline CSS. Responses prohibit framing and base changes, restrict styles and form targets to the same origin, disable MIME sniffing and request no storage by caches. Only authenticated shared pages allow the exact [script hash](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Content-Security-Policy/script-src) and same-origin connections. The service supplies matching integrity metadata. See [OWASP on output contexts](https://cheatsheetseries.owasp.org/cheatsheets/Cross_Site_Scripting_Prevention_Cheat_Sheet.html).
- **Requests.** TLS is mandatory for this listener. Browser writes require the exact configured HTTPS origin. Present Fetch Metadata must agree. Each form binds its token to the listener authority, page and purpose. An edit also binds the revision. The login challenge expires after five minutes. The [handler](../../packages/http/ssr.hrl) rejects mixed credentials and checks CSRF before changing state. See [OWASP on CSRF](https://cheatsheetseries.owasp.org/cheatsheets/Cross-Site_Request_Forgery_Prevention_Cheat_Sheet.html).
- **Sessions.** Use a dedicated hostname with all TLS ports under one operator. Cookies are shared across ports. The [session store](../../packages/http/ssr_sessions.hrl) holds a digest of the authorized credential and an independent secret. The opaque `__Host-` cookies use Secure, HttpOnly, SameSite=Strict, Path=/ and no Domain. Sessions last at most 15 minutes. A restart loses all sessions. The listener accepts at most 1,024 concurrent sessions. See [cookie scope](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Set-Cookie).
- **Input.** The [form decoder](../../packages/http/ssr_form.hrl) requires a bounded URL-encoded body of at most 16 KiB, literal field names and one value per expected field. It decodes once and rejects invalid UTF-8, ASCII controls and values over 4,096 bytes. Only explicitly named multiline inputs accept LF or CRLF. The server stores LF. The browser can submit arbitrary strings even for selects. The vote must enforce product constraints on all clients.
- **Database.** Only generated statements and restricted identifiers reach the PostgreSQL parser. Values travel separately as typed parameters. Punctuation stays part of the value. The server rechecks current grants and the active policy for every transaction. See [OWASP on parameter binding](https://cheatsheetseries.owasp.org/cheatsheets/SQL_Injection_Prevention_Cheat_Sheet.html).

## Deploy and verify

Choose a new output directory under a trusted parent. The command refuses to overwrite an existing `build/editor`. `aivk bundle` needs a [declaration of private terms](terms.md#declare-the-terms) on the command.

```sh
just build
bin/aivk prepare examples/editor --plan
bin/aivk bundle examples/editor --out build/editor
build/editor/app.escript --check
```

The plan selects the server Kit with an empty optional component list. Follow [deployment](bundle.md) and [listener configuration](transport.md) with a dedicated database, service credentials, active grants and a trusted certificate. Supply the restricted `AIV_DATABASE_URL`, `AIV_EDITORIAL_KEY` and the absolute path of the owner-only `AIV_IDENTITY_FILE`. Keep the deployment login out of the service. Start the archive with `--postgres NAME --port PORT --https /absolute/config.json`. The operator must create the initial record via a trusted client. The loopback HTTP development command cannot serve a browser session.

[Live tests](../../tools/cli/tests/access_postgres/ssr.rs) exercise the Kit and a relocated executable with only OTP. [List tests](../../tools/cli/tests/access_postgres/ssr/rows.rs) page through 21 records, vary hidden data, refuse forged edits and read a saved edit after a restart. [Offline tests](../../tools/cli/tests/ssr_html.rs) check escaping and rendering limits. Separate tests check the [decoder](../../tools/cli/tests/ssr_forms.rs), [session expiry](../../tools/cli/tests/ssr_sessions.rs) and [PostgreSQL transport](../../tools/cli/tests/embedded_postgres.rs).

This development profile edits one existing record at a time through one server-side update. An optional [list](#list-records-across-pages) links those records. Other profiles cover publication, private and related collections, collaboration streams and sharding. Rich-text editing, account provisioning, rate limiting, availability under sustained load, multiple listener session sharing and public deployment remain outside these tests.
