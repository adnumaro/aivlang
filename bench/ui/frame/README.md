# Aiv UI on Linux ARM64

[The native adapter](surface.aivl) draws the absolute rectangles from `app.draw(model,412,915)` in order. It reads no style tokens or application-specific actions. It uses [Savia's paint primitives](../../savia/frame/paint.aivl) and [bitmap font](../../savia/frame/font.aivl). The staged client supplies the theme, controls, action values and state.

## Try Prisma

From the repository root, use a fresh staging directory.

```sh
just native-kit
mkdir -p target/ui
project=$(mktemp -d "$PWD/target/ui/client.XXXXXXXX")
bash bench/ui/stage.sh "$project"
bash bench/ui/frame/build.sh "$project" target/ui/prisma.elf
bash bench/ui/frame/check.sh "$project"
printf '327 40\n204 632\n250 730\n182 875\n' |
  bash bench/ui/frame/run.sh target/ui/prisma.elf > target/ui/prisma.bgra
bash bench/ui/frame/run.sh target/ui/prisma.elf 1 </dev/null > target/ui/alternate.bgra
```

The example writes five frames. The first shows the initial design. Taps select Espacio, Órbita, Duna and Otra combinación. The final command starts directly in Espacio.

[build.sh](build.sh) takes an installed project and output path. It copies the sources and manifest into a temporary directory, changes the entry and grants only the new adapter modules machine access. It uses `bin/native/aivk` and accepts `AIVK` as an override. The output is a static Linux ARM64 ELF. Execution on other hosts needs Docker and the cached image from the [ARM64 check](../../arm64/check.sh). The container runs read-only with no network or elevated capabilities.

## Host contract

- Start without arguments for `app.start(0)`. One argument selects `app.start(1)`. The client model has type `domain.Model`.
- If the client returns an empty projection, the process exits with status 3 before sending that frame. Use a filled root panel for an intentionally blank screen.
- Read exactly 1,507,920 bytes per frame from stdout. Each frame has 915 top-down rows of 412 pixels, a stride of 1,648 bytes and straight BGRA channels. The adapter fills the frame with `layout.paper` before every draw, so a page without a fill is white here as in the browser.
- Drain the first frame, then send one tap at a time as `x y` followed by a line feed. Each coordinate has one to four ASCII digits. The top left pixel is `0 0`. The current `layout.hit` resolves the action passed to `app.receive(model,name,key,value)`. A tap on a [covered control](../../../docs/research/ui.md#covered-controls) is a miss. A miss repeats the frame. EOF ends the session. Malformed input exits with status 2. A session accepts at most 64 taps.
- Panels and controls draw their fills and corner radii. A fill of −1 leaves earlier pixels intact. Only captions paint text. Padding and alignment apply inside the allocated rectangle. The line height follows the rule size in pixels. Four mask samples approximate edge coverage and heavier weights. Long labels truncate to one line. The [shared layout](../../../docs/research/ui.md#controls-that-paint-nothing) decides whether a label has room at all. The font has a limited Latin repertoire with Spanish accents.

[check.sh](check.sh) checks framing, misses, malformed input and the tap limit. The [Prisma oracle](../prisma/checks.aivl) checks app behavior independently. This is a raw pixel and input transport. Window creation, text entry, native accessibility and storage are outside the adapter. The pixel buffer is reused and temporary drawing allocations are reset. Models and layout items still accumulate in the fixed arena of 128 MiB. When it is full the process writes one line to stderr and exits with status 120, after a whole frame. [memory.sh](memory.sh) checks it.

An early build needed spaces around subtraction after a call. A generic equality check in the layout module also needed explicit parameter types on ARM64. The added punctuation and uppercase accents were checked against all five Savia frames, which remained byte-identical.

During a Docker replay on macOS, the alternate snapshot wrote a complete frame and then waited for input despite the `</dev/null` redirection. The launcher now leaves Docker stdin detached for that redirection and forwards taps from pipes and terminals. Three subsequent snapshots matched the second frame of the tap replay byte for byte.
