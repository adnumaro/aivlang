# Savia on Linux ARM64

The terminal is a second renderer for the [Savia screen](../../../examples/savia/src/screen.aivl). It runs the same Edition 4 view, model and event handling as the browser. The [build script](run.sh) copies the original sources and manifest into a temporary directory, changes the entry and grants only [terminal.aivl](terminal.aivl) access to the console and machine. Aiv emits a statically linked Linux AArch64 executable. It runs without a browser, Swift, JavaScript, BEAM or an application server.

## Try it

From the repository root, use stable Rust to build `bin/native/aivk` and run the terminal.

```sh
just native-kit
bash bench/savia/native/run.sh
bash bench/savia/native/run.sh --interactive
```

On Linux ARM64 these run directly. On other hosts both execution modes require Docker and the same cached Linux ARM64 Rust image as [the native check](../../arm64/check.sh). The container runs with networking disabled, a read-only filesystem, a non-root identity and no added Linux capabilities. These are opt-in checks. To cross-build only, use `bash bench/savia/native/run.sh --build`.

The default run writes `target/savia/terminal.elf` and `target/savia/terminal.txt`. Aiv checks a visible task's pressed state before and after the toggle, progress from two to three completed tasks, the selected filter, and the exact three visible task IDs. A hidden task cannot be toggled through its old command. Failure returns exit code 1.

In interactive mode type a command displayed inside brackets and press Enter. The renderer resolves it against the current tree, then passes that control's event through `app.receive` and draws the next `app.view`. For a repeatable keyboard example use the following input.

```sh
printf 'toggle 1\nfilter done\ntoggle 2\nscope today\norder recent\nstar 1\nscope starred\nq\n' |
  bash bench/savia/native/run.sh --interactive
```

The third command targets a hidden row and leaves the view unchanged. The last view contains only the remaining starred task.

## Limits

The terminal uses the synthetic seed and a fixed civil day, 20 December 2026. It displays the task list, progress, scopes, filters, sorting and stars. Enter `order priority` and then `priority 1` three times to watch the first task move between priority groups. The terminal does not implement editing dialogs, artwork or storage. Sessions last at most 64 commands to bound the experiment with the current arena allocator. A blank line, EOF, an 80-byte command or `q` exits. No untrusted task text is loaded. A graphical host would still need text layout, input, accessibility and drawing support.

An early check failed with T001 because the option list had no record type at field access. Adding `List(ui.Option)` to the menu parameter fixed it. An initial keyboard smoke test used a temporary tree. The subsequent replay and keyboard runs used the actual application sources.
