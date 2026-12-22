# Savia pixels on Linux ARM64

The [frame adapter](frame.aivl) draws Savia in Aiv. It uses the same five [application modules](../../../examples/savia/src) as the browser and terminal. A Linux ARM64 executable writes a phone-sized surface to a pipe. A host can blit the bytes and send taps back. The executable runs without Swift, JavaScript, a browser or external font files.

## Build and check

From the repository root, build `bin/native/aivk` with stable Rust, then run the opt-in check.

```sh
just native-kit
bash bench/savia/frame/check.sh
```

[check.sh](check.sh) stages the client unchanged in a temporary project, changes the entry in its manifest and adds four Aiv modules with the `Machine` grant. The application keeps its existing imports, exports and grants. [paint.aivl](paint.aivl) clips and fills rectangles, rounded shapes and lines. [art.aivl](art.aivl) draws the landscape, logo and controls. [font.aivl](font.aivl) draws an original proportional bitmap font with Spanish accents. Only the frame entry reads input or writes output.

On Linux ARM64 the check runs locally. Other hosts need Docker with the [native check](../../arm64/check.sh) image already cached. The container runs as a non-root user with the network disabled, a read-only filesystem and all Linux capabilities dropped. To cross-build only, use `bash bench/savia/frame/check.sh --build`. Set `AIVK` to an alternate Kit executable to check compatibility.

The build emits `target/savia/frame/frame.elf`. The default check saves five raw frames in that directory. The Aiv replay checks button targets and samples the actual pixels for progress, completion, filter selection, priority and the star. The shell compares this output byte for byte with a second run driven through stdin.

| Saved frame | Input line | Change |
| --- | --- | --- |
| `initial.bgra` | None | All eight tasks, two complete |
| `toggle.bgra` | `32 312` | Complete task 1. Progress moves to three of eight and task 2 moves to the first row. |
| `done.bgra` | `336 215` | Show completed tasks 1, 4 and 8. |
| `priority.bgra` | `331 312` | Change task 1 from high to medium priority. |
| `star.bgra` | `377 312` | Remove the star from task 1. |

## Frame and tap protocol

Start the ELF with no arguments for streaming. The wrapper supplies this mode with `--stream`. The ELF reserves an extra argument for the built-in check.

```sh
printf '32 312\n336 215\n331 312\n377 312\n' |
  bash bench/savia/frame/check.sh --stream > /tmp/savia.bgra
```

- **Output** is a sequence of headerless 412 × 915 frames. Each pixel is four bytes in blue, green, red, alpha order. Alpha is 255. Rows run from top to bottom at a stride of 1,648 bytes. Read exactly 1,507,920 bytes per frame, allowing for short reads. The program retries interrupted system calls and short writes.
- **Input** is ASCII. Write one to four decimal digits for x, one space, one to four decimal digits for y and a line feed. The top left pixel is `0 0`. Drain the initial frame before the first tap, then read one frame per line. A miss returns the unchanged screen. End the session by closing stdin. Malformed or incomplete lines return exit code 2.
- **Controls** are resolved against the current frame. The first row starts at y = 281. Its checkbox, flag and star are centered at x = 32, 331 and 377. Tap the filters at y = 215 with x = 76, 206 or 336. Tap `330 260` to cycle through the order options. The adapter passes the selected action to `app.receive` and draws the next `app.view`.

## Limits and checks

This proof renders the eight synthetic tasks on 20 December 2026. A session is limited to 64 taps to bound the arena used by successive models and views. The host receives a complete frame after each tap. There is no window manager, hardware display driver, scrolling, accessibility bridge, editor, navigation drawer or storage. The fixed layout uses the screen's current style names. Text wraps at a space into at most two lines. The font covers the seed labels and a small Latin subset.

During development the landscape initially covered the wordmark. Drawing the main panel before the sidebar restored the branding. A first pass clipped four long titles, which now wrap in the fixed rows. Local checks covered the two alternate sort orders, malformed input, the session bound, and byte-identical output with the UI and native Kit builds. These were synthetic replays on Linux ARM64 in Docker. A physical phone and a native compositor remain untested.
