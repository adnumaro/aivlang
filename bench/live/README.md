# Live editor comparison v1

The [browser driver](../../tools/cli/tests/live_browser.rs) uses two isolated Chromium contexts and a temporary HTTPS origin. It changes connectivity for one context through the browser's DevTools pipe. It does not import an application library. Run `just live-check` on Aiv with the [local editor prerequisites](../../docs/research/ssr.md#try-the-editor) and Chromium on Unix. Set `AIV_CHROMIUM` to the absolute path of the executable if needed. The default launcher provisions a new PostgreSQL primary, deployment and service logins, trust material and one page. All data is synthetic.

## Compare a second implementation

Use `just live-compare /absolute/path/to/launcher` with a trusted executable maintained outside this repository. The test starts the executable in its own directory, waits up to 90 seconds for readiness and sends TERM on exit. Clean up the database, private files and service on TERM and startup failure. Emit one line for each of the following prefixes followed by the corresponding value. Print the readiness marker last.

| Prefix | Value |
|---|---|
| `Editor URL ` | `https://localhost:PORT/pages/demo/ui`, with a fresh port |
| `Owner token file ` | Private file holding the owner credential |
| `Editor token file ` | Separate private file holding the second writer's credential |
| `TLS certificate ` | Public PEM certificate of this disposable listener |
| `Press Ctrl-C` | Readiness marker |

The browser pins the supplied leaf public key. Keep all test input under the operator's control. Never run this scenario with real credentials. Use the same HTTPS trust model, server-rendered initial view, database isolation and shared permissions in each arm. Supply the same accessible controls and stable test hooks as the [starter](../../examples/editor/src/screen.aivl) and the [SSR presenter](../../packages/http/ssr_html.hrl). Keep framework-specific selectors in a presentation adapter. Do not change the decisions, input sequence or deadlines between runs.

## Observable outcome

1. Sign in as owner and editor. Save a new title. Both browsers must see it without navigation.
2. Place the owner's caret in the body. The second browser must show a remote cursor.
3. Disconnect the editor. Type a title and confirm that the tab has a saved draft without literal text in session storage. The owner saves a different title.
4. Restore the network. The original draft must survive and indicate a pending review. Force one reload to test restoration in the same authenticated tab.
5. Submit the old edit. Require HTTP 409 on the original page and the three values in the comparison. The owner must still see the committed title.
6. Change the proposal, reload while still in review and submit again. Require the second HTTP 409 and no change to the committed title. Confirm a third title. Both sessions must agree without further navigation. Check cleanup on confirmation.
7. Enable autosave in one clean tab. Check that the other tab still uses manual saves. Type a title and wait for both tabs to agree without a submit action.
8. Disconnect the first tab. Check that autosave turns off, write a draft and reconnect. Wait two seconds. The second tab must still show the last committed title. Discard the draft, verify cleanup and sign out in both tabs.

Each wait is bounded to 20 seconds. The driver reports a JSON result only after all checks pass. Preserve failed attempts separately, including the failing step and elapsed time. The observation interval is about 50 ms. The reported `save_ms`, `cursor_ms`, `reconnect_ms` and `auto_ms` are end-to-end delays on this machine. Autosave includes the idle interval. Both intentional reloads are outside the reconnect interval.

## Aiv source baseline

The [unchanged application](../../examples/editor/aiv.toml) uses Edition 4. In development build 0.3.0-dev.2, the server Kit reported `required: []` and `installed: []` for `aivk prepare examples/editor --plan`. This expresses optional package selection. Runtime prerequisites and the compiler are separate.

| File | UTF-8 bytes | Source tokens |
|---|---:|---:|
| [Projection and form](../../examples/editor/src/domain.aivl) | 222 | 58 |
| [Transaction vote](../../examples/editor/src/page.aivl) | 651 | 203 |
| [View and update](../../examples/editor/src/screen.aivl) | 993 | 277 |
| **Application source** | **1,866** | **538** |
| [Manifest](../../examples/editor/aiv.toml) | 534 | 166 |

Count each UTF-8 file separately including the trailing newline with `o200k_base` in tiktoken 0.14.0. The starter already existed in the previous build. The new shared behavior takes no added application source for this example. The Kit also ships [Aiv decision source](../../packages/ui/src/live.aivl) (272 tokens) and three browser adapter sources (7,040 tokens before adding compiled decisions). These are shared implementation costs. Keep them separate from application source in every arm. This replay supplies neither fresh authoring costs nor a measurement of total model usage.

## Before an independent trial

Freeze the requirement, corpus, new hidden change, independent acceptance cases, failure controls, comparison versions, tool access, author budget, hardware and repetitions before starting. Include an implementation that incorrectly overwrites a concurrent change and one that silently drops a draft. Reject both. Compare first-pass success, application and manifest tokens, repairs, tool and model totals, elapsed time, runtime footprint and latency distributions separately. Include the deployment work required by each arm. Record whether each run used an existing answer or a fresh author.

This published scenario tests integration. Its public answers do not qualify as the unseen change for the [0.3 exit test](../../docs/research/roadmap.md#0-3-autonomous-changes). Use [editor-check](../../packages/postgres/test.sh) separately for Aiv-specific authority, transport and audit checks.
