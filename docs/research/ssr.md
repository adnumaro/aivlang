# Serve Aiv UI from Aiv

A checked service can render a page, deliver its stylesheet and accept an edit on the same HTTPS listener as its JSON API. The browser sends ordinary forms. The [example](../../examples/editor/aiv.toml) needs no JavaScript, separate frontend server, framework or optional library. The generated service runs on OTP 29 and uses an [embedded PostgreSQL client](../../packages/postgres/README.md).

For design background, compare [Lustre's server rendering](https://lustre.hexdocs.pm/guide/05-server-side-rendering.html), [Plug's session protection](https://plug.hexdocs.pm/1.18.5/Plug.CSRFProtection.html) and [Askama's HTML escaping](https://docs.rs/askama_escape/latest/askama_escape/). Aiv implements the presenter, request checks and form handling in its own server. These references add no package to the application.

## Try the editor

Run `just editor` from the checkout with stable Rust, OTP 29, Docker, jq, OpenSSL 3 and curl with TLS 1.3. The [launcher](../../packages/postgres/editor.sh) provisions a disposable loopback PostgreSQL 19 primary with separate deployment and service logins, stores a sample page using the API and audits the first revision. It prints an HTTPS URL and paths to the temporary certificate and owner token.

Use an isolated client that trusts only the displayed test certificate for this service. Keep the token file private. Enter the token in the sign-in form. Change the title, submit, reload and sign out. Stop the launcher with Ctrl-C to remove the service, database and test credentials. For an automated run with certificate verification, use `just editor-check`.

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

## Connect a view to a record

Start with a [guarded service](web.md) over one edition 4 PostgreSQL resource. Add these sections once to your own manifest. The [example](../../examples/editor/aiv.toml) already includes them.

```toml
[modules.screen]
exports = ["view", "update"]
imports = ["domain", "aiv/ui"]

[web.ui]
view = "screen.view"
update = "screen.update"
```

The [domain](../../examples/editor/src/domain.aivl) holds a page with a title and private notes. Its Summary exposes only the title. Edit declares the one field that the form may supply. The [screen](../../examples/editor/src/screen.aivl) constructs the same [Aiv UI nodes](../../packages/ui/src/ui.aivl) that the server knows how to render.

```aiv
view page:domain.Summary =
  let title = ui.Field("field", "title", "Page title", page.title, "Enter a title")
  let save = ui.Action("primary", "Save changes", "save", 0, "", False, [])
  ui.Box("panel", [ui.Text("heading", page.title), title, save])

update page:domain.Summary edit:domain.Edit = domain.Summary(edit.title)
```

The [compiler](../../tools/cli/src/web/ui.rs) checks two pure functions with the same nominal projection. Only fields readable by a member may enter the view, even when the owner signs in. It checks 1–16 string fields in the form, reserves host controls and binds the generated functions and their helpers to the grant policy. Use `aivk inspect PROJECT --json` to review `web.ui` and `aivk inspect PROJECT --web` for `x-aiv-ui`. Review and activate the new policy after a change.

The [presenter](../../packages/http/ssr_html.hrl) supports panel boxes, heading, eyebrow and hint text, single-line fields, selects, empty nodes and one primary save action. It consumes each permitted input exactly once. An unsupported node, style, duplicate option or missing control fails rendering. Trees have a depth limit of 16, a shared budget of 256 nodes and options and 128 KiB of input text. The worker has a one-second wait and four million heap words.

## Follow one edit

| Route in the example | Authority and effect |
|---|---|
| GET `/pages/demo/ui` | Sign-in form or an authorized fresh projection. A revoked user can still sign out. |
| POST `/pages/demo/ui/login` | Check the pre-login challenge and authorize a read before issuing a new session. |
| GET `/pages/ui/style.css` | Fixed CSS embedded in the service. No application values enter the stylesheet. |
| POST `/pages/demo/ui` | Check session, origin, CSRF token and revision. Apply the pure edit to the current projection. Submit the merged record to the normal guarded transaction. |
| POST `/pages/demo/ui/logout` | A separate CSRF token authorizes invalidating the session. |
| GET or PUT `/pages/demo` | Existing JSON interface with explicit bearer authentication. A browser cookie grants no API access. |

The server owns the record key, write identifier and original private fields. The [Aiv vote](../../examples/editor/src/page.aivl) checks both browser and JSON edits. An authorized save returns a 303 redirect. A prior revision detected on reread returns 409. The transaction still checks the version and current writer under lock. A lost commit response leaves the outcome uncertain. Read the current revision before retrying.

## Security boundaries

- **Rendering.** Only the host produces markup. It escapes UTF-8 data for text and quoted attributes, fixes tag and attribute names, and admits no raw HTML, script, dynamic URLs or inline CSS. Responses prohibit script, framing and base changes, restrict styles and form targets to the same origin, disable MIME sniffing and request no storage by caches. See [OWASP on output contexts](https://cheatsheetseries.owasp.org/cheatsheets/Cross_Site_Scripting_Prevention_Cheat_Sheet.html).
- **Requests.** TLS is mandatory for this listener. Browser writes require the exact configured HTTPS origin. Present Fetch Metadata must agree. Each form binds its token to the listener authority, page and purpose. An edit also binds the revision. The login challenge expires after five minutes. The [handler](../../packages/http/ssr.hrl) rejects mixed credentials and checks CSRF before changing state. See [OWASP on CSRF](https://cheatsheetseries.owasp.org/cheatsheets/Cross-Site_Request_Forgery_Prevention_Cheat_Sheet.html).
- **Sessions.** Use a dedicated hostname with all TLS ports under one operator. Cookies are shared across ports. The [session store](../../packages/http/ssr_sessions.hrl) holds a digest of the authorized credential and an independent secret. The opaque `__Host-` cookies use Secure, HttpOnly, SameSite=Strict, Path=/ and no Domain. Sessions last at most 15 minutes. A restart loses all sessions. The listener accepts at most 1,024 concurrent sessions. See [cookie scope](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Set-Cookie).
- **Input.** The [form decoder](../../packages/http/ssr_form.hrl) requires a bounded URL-encoded body of at most 16 KiB, literal field names and one value per expected field. It decodes once and rejects invalid UTF-8, ASCII controls and values over 4,096 bytes. The browser can submit arbitrary strings even for selects. The vote must enforce product constraints on all clients.
- **Database.** Only generated statements and restricted identifiers reach the PostgreSQL parser. Values travel separately as typed parameters. Punctuation stays part of the value. The server rechecks current grants and the active policy for every transaction. See [OWASP on parameter binding](https://cheatsheetseries.owasp.org/cheatsheets/SQL_Injection_Prevention_Cheat_Sheet.html).

## Deploy and verify

Choose a new output directory under a trusted parent. The command refuses to overwrite an existing `build/editor`.

```sh
just build
bin/aivk prepare examples/editor --plan
bin/aivk bundle examples/editor --out build/editor
build/editor/app.escript --check
```

The plan selects the server Kit with an empty optional component list. Follow [deployment](bundle.md) and [listener configuration](transport.md) with a dedicated database, service credentials, active grants and a trusted certificate. Supply the restricted `AIV_DATABASE_URL`, `AIV_EDITORIAL_KEY` and the absolute path of the owner-only `AIV_IDENTITY_FILE`. Keep the deployment login out of the service. Start the archive with `--postgres NAME --port PORT --https /absolute/config.json`. The operator must create the initial record via a trusted client. The loopback HTTP development command cannot serve a browser session.

[Live tests](../../tools/cli/tests/access_postgres/ssr.rs) exercise the Kit and a relocated executable with only OTP. [Offline tests](../../tools/cli/tests/ssr_html.rs) check escaping and rendering limits. Separate tests check the [decoder](../../tools/cli/tests/ssr_forms.rs), [session expiry](../../tools/cli/tests/ssr_sessions.rs) and [PostgreSQL transport](../../tools/cli/tests/embedded_postgres.rs).

This development profile supports one existing record at a time and one server-side update. Other profiles cover publication, record collections, collaboration streams and sharding. Rich-text editing, account provisioning, rate limiting, availability under sustained load, multiple listener session sharing and public deployment remain outside these tests.
