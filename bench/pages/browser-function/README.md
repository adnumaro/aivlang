# A local decision for an interest slip

Can a compiled Aiv function give the same feedback as the first [Ebb Press slip](../ebb/reference/README.md)? Chromium checks the name and email with the original HTML constraints. Only two validity flags reach [the function](src/main.aivl). It returns the two field messages and the print instruction, with an empty string for each hidden message.

From the repository root with OTP, jq, Playwright CLI and a compatible Chromium installed, run

```sh
just build javascript-kit
sh bench/pages/browser-function/check.sh
```

The script forwards browser options to `playwright-cli open`, including `--config /absolute/path/to/config.json`. It runs [four cases](cases.aivl) on OTP by replacing the empty entry with a console test. [Playwright](browser-check.js) loads the original design and the unmodified JavaScript modules from disk with the browser offline. For each synthetic pair it requests a check, compares the result with the messages visible in the design, then resets the form. It refuses any other request.

## Result with 0.3.1-dev.3

- All four pairs passed on OTP and Chromium 160 with Playwright CLI 0.1.17. Both empty, a blank name, a malformed email and a complete slip covered every pair. Reset cleared the fields and hid all three messages. No further requests or navigation were observed. Swapping the arguments in a copy of the test failed on the blank name.
- The two loaded modules measured 633 bytes for `main.mjs` and 1,289 for `aiv-value.mjs`, uncompressed. The Kit also emitted the unused 40,787-byte `aiv-runtime.mjs`. Keep the generated `LICENCE` with the modules.
- The JavaScript Kit refused both the [site](../ebb/site) and a [program with a print grant](../../../examples/hello) at planning time with `J001`. It requires a separate [pure client](../../../docs/guide/pages/browser-clients.md).

The test calls Aiv and observes the reference. It adds no behavior to Aiv pages. The original form still owns validation, reset and display. Printing and other browsers remain untested. Before shipping, review the security of the event binding, what the page can load and send, and which modules become public. This experiment provides no general guarantee about data leaving a page.
