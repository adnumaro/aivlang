# Savia on two hosts

Can the same Aiv program decide which tasks to show and what happens when someone completes one, even when the host has no DOM? Savia is a local task manager built to answer that question. The [pilot contract](../../bench/savia/contract.md) fixes the application, the data each host may see and the behavior to check.

## Try the browser

From the repository root, use stable Rust and Node to generate a standalone page.

```sh
just savia
```

Open `examples/savia/build/index.html` in a browser that supports import maps. The file embeds the initial HTML, modules, artwork, CSS and license. No application server or package installation is needed to use it.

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

The [HTML renderer](../../runtime/surface/render.mjs) runs both when packaging the page and in the browser. The [DOM adapter](../../runtime/surface/browser.mjs) renders the current view into a template, compares it with existing elements and reuses rows and actions by key. Each event still computes a full Aiv tree. CSS and SVG supply the theme and artwork.

Names of actions, fields and styles cross the host boundary as strings. A spelling mistake can compile and leave a control inert. Exercise the rendered controls as well as the typed functions. This is a feasibility test of the existing language. It adds no template syntax.

## What a graphical host would need

The shared unit is an Aiv function from a model to a tree. A host can walk the tree directly. It needs no HTML parser, web view or second copy of the task rules. A native adapter should keep stable keys, map controls to accessible roles and forward each rendered action to `app.receive`. For example, the flag for task 1 sends `("priority", 1, "", [])`. The updated tree contains the new label, row order and group counts. When a host cannot implement a control, suppress it explicitly as the terminal does for the editor.

The current host contract leaves layout, event names and presentation coupled through string values. Before a graphical trial, separate semantics and stable keys from the CSS classes. Test text measurement, keyboard focus after a row moves, composition of accented input, screen reader labels and restoration. Repeated updates would also need a way to reclaim allocations in the freestanding runtime. These are prerequisites for replacing a platform UI layer.

## Build boundary

After `just build`, these two commands separate compilation from packaging.

```sh
bin/aivk build examples/savia --target javascript
node runtime/surface/pack.mjs examples/savia
```

The [Kit](../../src/javascript.rs) checks the standalone project for edition 4 syntax, imports, types and effects with the JavaScript analysis target. It uses the inherited Gleam backend to emit ECMAScript modules, a local `gleam.mjs` prelude and attribution under `build/js`. The packaging step generates the HTML. The default `aivk build` still targets OTP.

Review **every module** before distributing a client. Generated code can include private helpers and constants. Keep service code, secrets and private records in a separate project. J001 rejects service declarations, infrastructure plans, transitions, external adapters, grants, effects and `aiv/` imports. Give the client a pure, zero-argument `main`. B003 protects edited or unmanaged output. Preserve those edits elsewhere before regenerating the directory.

The JavaScript backend uses `Number`. J002 rejects integer literals the core identifies outside the safe range of −9,007,199,254,740,991 through 9,007,199,254,740,991. Inputs and intermediate results still need bounds. [Native arithmetic](arm64.md#native-arithmetic) uses signed 64-bit integers and binary32 floats. A successful build alone cannot establish equal results for arbitrary inputs.

## Try the terminal

```sh
just savia-native
bash bench/savia/native/run.sh --interactive
```

The [native build](../../bench/savia/native/run.sh) stages the same five modules and adds a [terminal entry](../../bench/savia/native/terminal.aivl). Only that entry receives `Machine` and `Print` grants. The resulting `target/savia/terminal.elf` runs on Linux ARM64. Other hosts need Docker and the pinned image already present locally. The container runs with networking disabled. Use `bash bench/savia/native/run.sh --build` for cross-compilation alone.

Enter `toggle 1`, then `filter done`, then `q`. This bounded session starts at a fixed day and supports completion, priorities, stars, scopes, filters and sorting. The terminal omits artwork, editing and persistence. A native graphical toolkit, text input, accessibility integration and a replacement for SwiftUI remain open work.

## Verification

`just savia-check` builds the page and replays the [Aiv oracle](../../bench/savia/oracle/checks.aivl) on JavaScript and OTP. `just savia-native` adds a terminal replay and the ARM64 oracle. The [runner](../../bench/savia/oracle/check.sh) expects `savia-ok`. The [compiler tests](../../tests/javascript.rs) check rejected projects, generated imports and safe rebuilds without a network or database. Keep Docker execution separate from offline tests.

The first ten groups cover the seed data, selection, creation, edits, deletion and undo, ordering, snapshot recovery, capacity, date bounds and the rendered tree. A follow-up check covers cycling the priority. The ARM64 terminal replay also checks completion and filtering using actions extracted from the view.

In the browser trial on a loopback origin, the first check moved progress from 2/8 to 3/8 and filtering showed the three checked rows. An empty title after trimming showed an error and retained the date, project, priority and notes. A title containing angle brackets, an ampersand and an emoji survived editing and reload with its star. Deleting and undoing recovered the row. The three flag presses moved the first task between groups and retained focus. At 320 and 390 CSS pixels the document width matched the viewport. This was an interactive inspection, with no claim of cross-browser or physical device coverage.

## Costs and failed attempts

The five client files total 5,380 source tokens. The screen accounts for 2,466, logic 2,270, the entry 306, UI types 207 and domain types 131. The manifest adds 130. The terminal adapter adds 1,912. Counts use `o200k_base` in tiktoken 0.14.0, summing UTF-8 files independently with final newlines. Compiler work, the web host, artwork, test programs, prompts and repairs are outside the client count. Total authoring cost was not measured.

An early dialog exceeded the edition's limit on leading bindings and needed a helper. An untyped terminal option list failed with T001. A deliberately broken checked state produced `screen-failed` on a temporary copy. The first language run caught missing repair cards for the new J001 and J002 diagnostics. The cards now describe the client boundary and number limits. This prototype provides no fresh author trial, token savings, performance comparison or WebAssembly implementation.
