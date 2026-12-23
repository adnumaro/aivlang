# Savia on the web and Linux ARM64

Can the same Aiv program decide which tasks to show and what happens when someone completes one, even when the host has no DOM? Savia is a local task manager built to answer that question. The [pilot contract](../../bench/savia/contract.md) fixes the application, the data each host may see and the behavior to check.

## Try the browser

The [Aiv UI library](ui.md) preserves this pilot's view types and offers a smaller portable layout profile. Savia still uses its specialized adapters for rich fields and task editing. Run `bash packages/ui/install.sh examples/savia --core --check` to verify its frozen copy.

From the repository root, use stable Rust, Node and npm. The first run installs the locked esbuild package in `runtime/surface` if missing. For a cached, offline installation run `npm_config_offline=true just savia-tools`. The image and font in the native build need none of these web tools.

```sh
just savia
```

Open `examples/savia/build/index.html` in a modern browser for a standalone copy. For HTTP hosting, serve only `examples/savia/build/site/`. Keep its `LICENSES.txt` with the hashed JS, CSS and index. No package installation is needed on the viewing device.

1. Start with the eight synthetic Spanish tasks. Complete the first task and select **Completadas**. The meter should move from two completed tasks to three and the list should show three rows.
2. Switch back to **Todas** and change the order from **Fecha** to **Prioridad**. Press a flag to cycle through high, medium and low priority. Watch the row move and the section counts change. Use the star to add the task to **Destacadas**.
3. Use **Nueva tarea** to create a task. Select its title to edit it, save and reload. Delete the task and choose **Deshacer** before dismissing the notice.

The browser saves the rows and next ID in `localStorage` when available. Scope, filters, open editor and undo history are transient. Storage can be unavailable or isolated by browser and file location. If restoration fails, the host displays a warning and leaves the saved data untouched. Use synthetic data only. There is no account, sync service or recovery from another device.

Use one editing tab. If another tab changes the snapshot, the older copy warns and stops saving. The host compares the last observed value before writing. Simultaneous writes can still race because the comparison and write are separate operations. In a two-tab check, adding a ninth task in the first tab and then completing a task in the stale tab left the first tab's nine tasks intact. Both tabs showed 2/9 on reload.

## What the author writes

The [client manifest](../../examples/savia/aiv.toml) declares five Aiv modules. They use ordinary edition 4 types and functions. The [entry module](../../examples/savia/src/app.aivl) exposes the application to each host.

```aiv
update model:domain.Model event:domain.Event = logic.update(model,event)

view model:domain.Model = screen.render(model)

snapshot model:domain.Model = domain.Snapshot(model.tasks,model.next)
```

1. The host supplies a civil day as a count of days since 1970-01-01. Aiv initializes a [model](../../examples/savia/src/domain.aivl) or restores a snapshot. The application rejects duplicate IDs and invalid dates, bounds the list at 300 tasks and falls back to the initial data on an invalid typed snapshot.
2. The [view](../../examples/savia/src/screen.aivl) returns a tree of [typed nodes](../../examples/savia/src/ui.aivl). For example, an action carries a label, name, key, value and pressed state. A meter carries completed and total counts. Each host chooses how to render those values.
3. The host forwards an action with its key, value and input fields. Aiv maps these fields to an event. The [update function](../../examples/savia/src/logic.aivl) returns a new model. The host asks for the view again. Completing a task, updating the meter and filtering rows all happen locally.

The [HTML renderer](../../runtime/surface/render.mjs) runs during packaging and on the client. The [DOM adapter](../../runtime/surface/browser.mjs) attaches listeners and indexes the existing buttons when the initial civil day matches and storage is empty. Restoring a saved model or starting on a different day computes the view again. CSS and SVG supply the web theme and artwork.

After an event, `app.plan(next,name,key)` selects one of two paths.

- `Patches(steps)` supplies replacement actions identified by name, key and value. A priority change outside priority ordering replaces the flag. A star change outside the starred scope replaces the star and the navigation counter. Neither route builds a complete Aiv view. The host checks that it can match each target uniquely before applying the changes. Storage still serializes the entire snapshot.
- `Redraw` regenerates the tree when the action can change order, membership, a dialog or other content. The host also falls back to this path for unresolved targets. It compares generated markup with real elements and reuses keyed rows and buttons. A new presenter can always use this path.

Inspect `#surface[data-update]` in the browser. The initial mode is `attach` for fresh data, then `patch:1` for a flag, `patch:2` for a star and `redraw` after removing a task from the starred list. These modes describe the projection, not total work or layout cost. The plan is handwritten in Aiv. The compiler does not yet infer dependencies.

Names of actions, fields and styles cross the host boundary as strings. A spelling mistake can compile and leave a control inert. Exercise the rendered controls as well as the typed functions. This is a feasibility test of the existing language. It adds no template syntax.

## Native pixels

The shared unit is an Aiv function from a model to a tree. A host can walk the tree directly. It needs no HTML parser, web view or second copy of the task rules. A native adapter should keep stable keys, map controls to accessible roles and forward each rendered action to `app.receive`. For example, the flag for task 1 sends `("priority", 1, "", [])`. The updated tree contains the new label, row order and group counts. When a host cannot implement a control, suppress it explicitly as the terminal does for the editor.

Run `just savia-frame` to build and check the [Aiv pixel adapter](../../bench/savia/frame/README.md). It uses the client's original modules with a separate machine grant. The ELF draws a complete 412 × 915 BGRA8 image with a proportional bitmap font. A presenter reads 1,507,920 bytes, sends one line with the x and y coordinates of a tap, then consumes the next image. Only the guest handles hit testing, action resolution, list ordering and drawing. The [replay](../../bench/savia/frame/check.sh) compares all five frames from the Aiv test sequence against a second run driven by stdin. The native adapter always redraws.

The fixed layout accepts 64 taps and supports three filters, sort order, completion, priority and stars. A local desktop viewer also showed the transition from two to three completed tasks and the three filtered rows. There is no physical display driver, editor, scrolling, storage or accessible control bridge. Presentation still relies on style names. A reusable library needs semantic roles, text measurement, focus, composition, restoration and allocation recovery.

## Build boundary

Run `just javascript-kit` to install the optional [JavaScript backend](../../backends/javascript/README.md) in a dedicated Kit. To check compilation and packaging separately, run both steps from the workspace root.

```sh
bin/javascript/aivk build examples/savia --target javascript
node runtime/surface/pack.mjs examples/savia
```

The [Kit](../../tools/cli/src/javascript.rs) checks the standalone project for Edition 4 syntax, imports, types and effects. The [Rust backend](../../backends/javascript/src/lib.rs) emits readable modules and redirects only the leading static imports of the root prelude to `aiv-runtime.mjs`. The Kit writes the modules to `build/js`. The runtime bytes match the [upstream prelude](../../compiler/README.md) and its license travels in `build/js/LICENCE`. The default `aivk build` still targets OTP.

The [packager](../../runtime/surface/pack.mjs) uses pinned esbuild 0.28.2 for bundling, unused code elimination and JS and CSS minification. The web distribution has a single script, a stylesheet and pre-rendered HTML with integrity checks. The upstream notice and [Apache 2.0 license](../../compiler/LICENCE) reside in `LICENSES.txt`. The standalone file embeds the same license as a script comment and authorizes the inline assets by digest. Neither format needs a hidden attribution template, import map or base64 module graph.

### Distribution sizes

The local build on 20 December 2026 used the same date and eight seed rows for both versions. These are file sizes. The last column sums per-file gzip at level 9 without HTTP headers.

| Output | Raw bytes | Gzip bytes |
|---|---:|---:|
| Original standalone at `b9409e0` | 183,444 | 48,391 |
| Minified standalone, including license | 72,492 | 21,743 |
| Site index | 23,851 | 5,349 |
| Site JavaScript | 24,483 | 8,504 |
| Site CSS | 12,529 | 4,062 |
| Site initial requests combined | 60,863 | 17,915 |
| Separate site license, distributed with the site | 11,778 | 4,158 |

Review **every module** before distributing a client. Generated code can include private helpers and constants. Keep service code, secrets and private records in a separate project. J001 rejects service declarations, infrastructure plans, transitions, external adapters, grants, effects and `aiv/` imports. Give the client a pure, zero-argument `main`. B003 protects edited or unmanaged output. Preserve those edits elsewhere before regenerating the directory.

The JavaScript backend uses `Number`. J002 rejects integer literals the core identifies outside the safe range of −9,007,199,254,740,991 through 9,007,199,254,740,991. Inputs and intermediate results still need bounds. [Native arithmetic](arm64.md#native-arithmetic) uses signed 64-bit integers and binary32 floats. A successful build alone cannot establish equal results for arbitrary inputs.

## Try the terminal

The terminal and pixel adapter use the [native Kit](arm64.md#build-a-program) at `bin/native/aivk`.

```sh
just savia-native
bash bench/savia/native/run.sh --interactive
```

The [native build](../../bench/savia/native/run.sh) stages the same five modules and adds a [terminal entry](../../bench/savia/native/terminal.aivl). Only that entry receives `Machine` and `Print` grants. The resulting `target/savia/terminal.elf` runs on Linux ARM64. Other hosts need Docker and the pinned image already present locally. The container runs with networking disabled. Use `bash bench/savia/native/run.sh --build` for cross-compilation alone.

Enter `toggle 1`, then `filter done`, then `q`. This bounded session starts at a fixed day and supports completion, priorities, stars, scopes, filters and sorting. The terminal omits artwork, editing and persistence. A native graphical toolkit, text input, accessibility integration and a replacement for SwiftUI remain open work.

## Verification

`just savia-check` builds the page, checks the [distribution](../../bench/savia/web/check.sh) and replays the [Aiv oracle](../../bench/savia/oracle/checks.aivl) on JavaScript and OTP. `just savia-native` adds a terminal replay, the ARM64 oracle and the frame replay. The [runner](../../bench/savia/oracle/check.sh) expects `savia-ok`. The [compiler tests](../../tools/cli/tests/javascript.rs) check rejected projects, generated imports and safe rebuilds without a network or database. Keep Docker execution separate from offline tests.

All thirteen groups passed on JavaScript, OTP and ARM64. They cover the seed data, selection, creation, edits, deletion and undo, ordering, snapshot recovery, capacity, date bounds, the rendered tree, priority cycling, action replacements and fallback. Six patch replays compare the entire patched tree with a fresh projection. Temporary negative controls produced `patch-failed` for a stale priority and `redraw-failed` for a changed membership. The ARM64 terminal replay also checks completion and filtering using actions extracted from the view.

In the browser trial on a loopback origin, the first check moved progress from 2/8 to 3/8 and filtering showed the three checked rows. An empty title after trimming showed an error and retained the date, project, priority and notes. A title containing angle brackets, an ampersand and an emoji survived editing and reload with its star. Deleting and undoing recovered the row. The three flag presses moved the first task between groups and retained focus. At 320 and 390 CSS pixels the document width matched the viewport. This was an interactive inspection, with no claim of cross-browser or physical device coverage.

## Costs and failed attempts

The counts in this paragraph predate `Area` and `Details`, two view types that Savia carries because its copy must equal the library and that its screens do not use. The five client files total 5,622 source tokens. The screen accounts for 2,674, logic 2,270, the entry 322, UI types 225 and domain types 131. The manifest adds 136. The terminal adapter adds 1,912. The four graphics modules add 8,701 including the font and artwork. Counts use `o200k_base` in tiktoken 0.14.0, summing UTF-8 files independently with final newlines. Compiler work, web assets, test programs, prompts and repairs are outside the client count. Total authoring cost was not measured.

The first offline run during the linker edit detected a mismatch between the running Kit and its changed sources. Rebuilding with the final inputs passed both identity checks and the offline suite.

An early dialog exceeded the edition's limit on leading bindings and needed a helper. An untyped terminal option list failed with T001. A deliberately broken checked state produced `screen-failed` on a temporary copy. The first language run caught missing repair cards for the new J001 and J002 diagnostics. The cards now describe the client boundary and number limits. This prototype provides no fresh author trial, token savings, performance comparison or WebAssembly implementation.
