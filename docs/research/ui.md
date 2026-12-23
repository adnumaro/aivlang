# Design a shared interface with Aiv UI

Aiv UI 0.1.0 is a source library for Edition 4. A product supplies ordinary functions that return a tree of controls and a list of style rules. The same Aiv code can then place controls, draw a picture and decide what a press means on a web page or a Linux ARM64 display. A host that already owns its layout can consume the tree alone.

## Try Prisma

Prisma builds a geometric print. Select a shape, color palette and number of layers. Switch between Papel and Espacio. On a wide screen the controls change sides. On a narrow screen they stay below the artwork. Both layouts keep the edits. The Espacio web enhancement extrudes the layers into a 3D object that follows the pointer.

Run these commands from the Kit checkout. The browser packer needs Node and npm. Set `npm_config_offline=true` to require cached packages. Installing the Aiv sources, checking the model on OTP and emitting JavaScript modules all work without Node. Native rendering uses a separate adapter.

```sh
just ui
just ui-check
just ui-native
```

| Artifact under `target/ui/` | Contents |
|---|---|
| `portable.html` | Generated HTML, minified JavaScript and CSS, portable graphics and notices |
| `index.html` | Same client with selected Tailwind utilities, Bootstrap utility CSS and Three.js |
| `prisma.elf` | Static Linux ARM64 application and Aiv rasterizer |
| `prisma.bgra` | Five 412 × 915 frames from the initial state and four taps |

Open either HTML file directly. Neither page fetches code, fonts or images. Changes live in memory until reload. The [pixel protocol](../../bench/ui/frame/README.md) describes the stream, host requirements and tap limit. The local Docker socket and an existing image are needed for native execution outside Linux ARM64. Keep that test separate from the offline suite.

To check compatibility with a service Kit, run `AIVK=/absolute/path/to/aivk just ui-otp`. This needs only an existing Kit, a shell and OTP. A separate dev.30 build checked Prisma's nine modules and 95 functions, then ran the layout, selector and Prisma oracles successfully. This includes state transitions, component trees, styles, placement and hit testing. Generating browser modules and freestanding ELF still requires a Kit with the corresponding experimental backends.

## Choose the dependencies

| Task | Required pieces |
|---|---|
| Install Aiv UI | Copy `install.sh`, `modules.toml` and `src/` from [packages/ui](../../packages/ui/INSTALL.md). Run the installer with Bash and standard local tools. |
| Check the model on OTP | Run `just kit ui-otp` with local OTP. For the console Kit, run `just console-kit` and then `AIVK="$PWD/bin/console/aivk" just ui-otp`. |
| Emit browser modules | Install the [JavaScript Kit](../../backends/javascript/README.md) with `just javascript-kit`. For a Cargo build, use `cargo build --locked -p aivlang --no-default-features --features javascript`. |
| Package Prisma for a browser | `just ui` builds the JavaScript Kit and uses the optional [web tools](../../packages/ui/web/package.json). |
| Draw native pixels | `just ui-native` uses the [native Kit](arm64.md#build-a-program), adds a machine entry to a temporary copy and exercises the Linux ARM64 adapter. |

To select a separate Kit for a prepared client source tree, run `just kit-for PROJECT DESTINATION javascript`. [The plan](workspace.md#build-a-browser-client) depends on the explicit target. Installing UI alone retains the default selection.

The [console and server Kits](workspace.md#select-a-kit) omit both optional backends. `just javascript-kit` installs `bin/javascript/aivk`. `just native-kit` installs `bin/native/aivk`. Use `build --help` on either executable to check its targets. Installing UI adds only the selected Aiv modules to the client. A normal service needs none of these UI files or host adapters.

Run `bash bench/ui/install.sh` to check a detached installation. The [test](../../bench/ui/install.sh) copies just the source package, restricts the available tools and compares the installed project with the result from a full checkout.

In a local run with an empty executable search path, the console, server, native and JavaScript Kits checked a fresh Prisma installation. All four reported a console plan by default and a JavaScript plan with `prepare --target javascript --plan`. Both plans had empty component lists. The four Kits issued distinct tickets for the same synthetic edit. Only the JavaScript Kit accepted `build --target javascript`. Its complete `build/js` directory matched the one produced by the previous Kit byte for byte. Both standalone pages, the ARM64 executable and the captured pixel buffer also matched their earlier SHA-256 digests.

In the original comparison, Kit builds with and without the JavaScript feature issued different tickets for the same synthetic edit. For [Hello](../../examples/hello/src/main.aivl), both plans required zero optional components. Comparing the complete escripts found differences in the archive metadata. Extracting the archives yielded the same three byte-identical BEAM files in each case, `aiv_entry.beam`, `aiv_rt.beam` and `aivapp@@main.beam`.

A detached Prisma installation passed the default Kit's checks for nine modules and 95 functions. The JavaScript Kit built the client with an empty executable search path. A first comparison expected the desktop count of 98 items at 412 × 915 and found 97. The [header](../../examples/prisma/src/screen.aivl) adds a subtitle only in the wide layout. Comparing the entire module directory and then each projection at matching sizes (412 × 915 and 1160 × 782) found no change after the move.

## Start with a component

[Install the sources](../../packages/ui/INSTALL.md) into a copy of an Edition 4 project. The installer copies only declared modules, leaves existing grants alone and rejects conflicting files. Both example directories are templates. The checks stage them in temporary directories. The library version is independent of the Kit version.

```sh
mkdir -p target/ui
project=$(mktemp -d "$PWD/target/ui/example.XXXXXXXX")
cp -R examples/selector/{src,aiv.toml} "$project/"
bash packages/ui/install.sh "$project" --components
bash packages/ui/install.sh "$project" --components --check
bin/aivk check "$project"
```

The [selector](../../examples/selector/src/selector.aivl) builds four choices and a conditional detail group. A component can be as small as this function in a module importing `ui` and `compose`.

```aiv
period selected:Int =
  let day = compose.segment("Day","mode",10,"day",selected == 10)
  let week = compose.segment("Week","mode",20,"week",selected == 20)
  compose.group("period",[day,week])
```

A segment emits an action with an accessible label, selection state and child caption. Its default tokens are `segment`, `segment.selected` and their `.label` variants. For a different structure use `compose.button` with arbitrary non-interactive children. Prisma's [palette swatch](../../examples/prisma/src/screen.aivl) uses four color panels inside a button. It needs no new constructor, compiler keyword or platform widget.

Use a stable pair of action name and integer key. Reserve the value for the payload. Reversing the row must leave the meaning of key 20 intact. At a process boundary send the displayed revision too. The selector checks the revision and the full offered action before changing state. Product authorization stays with the receiver. An action arriving from another process is untrusted.

## Give the product its own design

Start by agreeing on what the user manipulates, which actions must survive rearrangement, which visual details carry meaning and what remains usable without optional hardware. For Prisma, the print consists of colored planar layers. The [print functions](../../examples/prisma/src/print.aivl) calculate the size, order, offset and color of every disc. The [theme](../../examples/prisma/src/theme.aivl) sets the page composition, rhythm, typography and selection treatment. Either presenter can use those decisions without understanding what a print is.

A rule binds a token to values. Use `compose.rule` for defaults and update only the fields that matter.

```aiv
period_rule =
  let base = compose.rule("period")
  design.Rule(..base,axis: design.Across,height: 48,gap: 4,pad: 4,radius: 12,fill: compose.rgb(237,235,229))
```

Supply one rule per token used by the tree, including the four segment and caption tokens in the example. For a full working sheet see [Prisma's style functions](../../examples/prisma/src/theme.aivl).

| Module | Contract |
|---|---|
| [ui](../../packages/ui/src/ui.aivl) | The unchanged [Savia](savia.md) types, including `Node`, `Action`, `Input` and `Plan` |
| [design](../../packages/ui/src/design.aivl) | Integer geometry, type size and weight, RGB colors, direction, alignment, drawing items and hits |
| [compose](../../packages/ui/src/compose.aivl) | Groups, text, buttons, segments, headings, hints, default rules and RGB packing |
| [layout](../../packages/ui/src/layout.aivl) | Validation, projection in paint order, the open part of each control and hit testing |

`layout.valid(tree,rules)` checks the portable subset. It rejects missing and duplicate style tokens, unsupported nodes, invalid ranges, nested actions, empty action names, blank labels, [controls that paint nothing](#controls-that-paint-nothing) and duplicate name/key pairs. The portable nodes are `Box`, `Text`, `Action` and `Empty`. Rich controls in the older contract still require a specialized host. Validation checks shape and ranges. It cannot guarantee that content will fit.

`layout.project(tree,rules,width,height)` returns a flat list of panels, captions and controls. Invalid inputs and an empty view both yield an empty list. The [rejection check](../../bench/ui/reject.sh) injects a missing style. The packer refuses to write HTML and the native process exits with status 3 before writing a frame. Check validity before sending a tree to a native host. The root occupies the viewport. In a row or column the parent applies padding and gaps. Zero-sized children share the remaining length and fill the cross axis. Empty children use no space. Layers use offsets relative to the padded origin. A fill of −1 is transparent. A control without visible children gets a caption from its label.

`layout.hit(items,x,y)` returns the control whose [open part](#covered-controls) contains the point. The left and top edges are included. The bottom and right edges are excluded. A radius rounds the paint only. Hosts restrict input to the canvas and deliver the name, key and payload to [app.receive](../../examples/prisma/src/app.aivl). Shared layout gives the hosts the same rectangles at the same size. A bitmap font and the browser's system font have different glyph metrics.

## Choose a presenter

The [web profile](../../examples/prisma/web.json) associates style tokens with optional utility classes, identifies headings and one-shot commands, and chooses the scene and its constituent panels. The [packer](../../packages/ui/web/pack.mjs) validates the requested utility names. Keep geometry and essential state in Aiv. Framework-specific CSS is an enhancement and can override shared geometry if the author requests conflicting utilities.

For a new product, copy the five client modules and manifest into an empty project, install the full library and build the client with `bin/javascript/aivk build PROJECT --target javascript`. The web host expects `app.start(initial)`, `app.view(model,width)`, `app.draw(model,width,height)` and `app.receive(model,name,key,value)`. The native adapter also expects a `domain.Model`. Replace the print, screen and theme functions freely while preserving those calls.

```sh
node packages/ui/web/pack.mjs PROJECT PROFILE.json OUTPUT.html
node packages/ui/web/pack.mjs PROJECT PROFILE.json PORTABLE.html --bare
node packages/ui/web/pack.mjs PROJECT PROFILE.json CUSTOM.html ./presenter.mjs
```

The optional last argument selects a trusted, build-time JavaScript adapter for a configured scene. It exports a default function taking the root and scene settings, returning an update function that receives the projected rows and a map from row ID to element. See the [Three.js presenter](../../packages/ui/web/discs.mjs). Only hide the underlying drawing after successful initialization. Restore it on context loss. Include notices for any dependencies added by a custom presenter. A profile cannot supply executable module paths.

The [DOM host](../../packages/ui/web/browser.mjs) reuses the initial HTML. Each change recomputes the Aiv projection and writes only the DOM differences. It retains buttons by action identity and restores surviving focus across moves. Non-interactive layers use positional identity. The native presenter draws a complete frame. Neither renderer asks an application author to predict which elements changed.

## Check activation

The browser draws a rounded fill on a button's `::before` layer. Its real target stays rectangular, including over a second button. The shared layout decides which [part of a control is open](#covered-controls). One with nothing open, because it has no area, lies outside the canvas or is covered, keeps its identity but has no event binding. The [web projection](../../packages/ui/web/project.mjs) marks it disabled and inert in both generated HTML and live updates. It can receive focus again when space returns. The host does not steal focus back. A partially visible control stays usable. Clipping the canvas prevents keyboard focus from scrolling the drawing out of alignment.

Run `just ui-chromium` with Node 20 or newer and a local Playwright Chromium headless shell. Alternatively set `AIV_CHROMIUM` to an absolute Chromium executable path. The recipe installs the [locked browser driver](../../bench/ui/activation/package-lock.json) separately from the web build. Use `npm_config_offline=true` to require cached packages. The [observer](../../bench/ui/activation/observe.mjs) opens local HTML files, sends pointer and keyboard input and reads actual focus and output. Keep this browser test and the Docker-backed native replay outside `just offline`.

At 412 × 915, start Prisma in Espacio. On the earlier browser surface, clicking (19, 848) left Eco selected. The native surface advanced to Órbita. The same discrepancy at (217, 23) prevented switching to Papel in the browser. The [shared samples](../../bench/ui/activation/src/points.aivl) include each corner, its center and a miss at (17, 847). The [Prisma oracle](../../bench/ui/prisma/checks.aivl) checks the selected action. `just ui-native` also compares entire ARM64 frame streams for corner and center taps on Prisma and repeats the 61 taps of the [covered controls](#covered-controls). A miss must leave the image unchanged and each activation must change it.

The [keyboard fixture](../../bench/ui/activation/src/app.aivl) includes a 12 × 14 box with padding 10. Its button formerly accepted Tab and Enter at 0 × 0. On the old adapter, shrinking a focused button to zero height and pressing Enter changed the value from `Ready` to `Flex`. In Chromium 160.0.8195.19 the corrected adapter kept `Ready`. At width 320, Tab reached the partially visible `Edge` button on the right. After returning to 412, the observer repeated the same Aiv check before sending any input. Focus and value were both still `Edge`.

Four more buttons touch the outside of the canvas exactly, one per side. All four were disabled and inert in the initial HTML with scripting off and after resizing. A one-pixel strip inside the left, top or bottom edge was enough for Tab and Enter. Neither scroll offset changed. Eight temporary adapter mutations failed the replay. One forced focus back to `Flex`, four admitted a button just outside and three rejected a visible strip.

The portable page clipped the Prisma wordmark at a viewport width of 320. The narrow [header](../../examples/prisma/src/theme.aivl) now gives the label 90 pixels instead of 81 by taking three pixels from each gap. Both pages showed the complete label at widths 320, 360, 390, 412, 899, 900 and 1120 in the same Chromium run. Other fonts can change text metrics. Custom CSS can still hide a control, change its target or obscure another layer.

The corner and center streams matched byte for byte on Linux ARM64 under Docker. Both surfaces reached Órbita 02 after the first corner press. The native surface uses a bitmap font and has no keyboard or accessibility bridge. This replay covers taps and output frames on a fixed canvas. Physical devices remain untested.

### Covered controls

**What a person cannot see, they cannot activate.** `layout.project` gives every control its open part, a list of rectangles. That is the area of the control that is inside the canvas and that no later layer covers. The rule is written once, in [the shared layout](../../packages/ui/src/layout.aivl). `layout.hit` and the browser host read the list and decide nothing themselves.

- A press counts only inside the open part. On a covered part it does nothing, and it reaches nothing below.
- A control with no open part leaves the tab order. If it had the focus, it loses it, as a hidden control does.
- A control that is open in part stays usable with the pointer and the keyboard, even when only one pixel shows. This is also the rule at the edge of the canvas.
- A panel or a text covers when it has a fill. Without a fill it covers nothing.
- A control covers with or without a fill, because it takes the press itself. Its own children never cover it.
- A control is live only if some of its own [paint](#controls-that-paint-nothing) surely shows in its open part. One whose paint is hidden takes no press from the control that a person sees.
- A cover is a rectangle, like a target. The corner of a rounded panel covers too, although the control below shows there.

The [fixture](../../bench/ui/activation/src/app.aivl) puts an upper layer in the same 80 × 40 rectangle as a button. This table was recorded again on 22 December 2026 in Chromium 160.0.8195.19 and on Linux ARM64 under Docker.

| Upper layer in the same rectangle | Tab and Enter in Chromium | Click at the center, both surfaces |
|---|---|---|
| Button named `Cover` | Activated `Cover`. Tab passed `Covered` | Activated `Cover` |
| Panel without an action | Tab passed `Masked` and went on to the next button | Activated nothing |

Before the rule, Enter activated `Covered` and `Masked`, and a click through the panel activated `Masked`. The new checks fail on that library, with `Keyboard step 9 focus=Covered value=Covered` in the browser and `Tap at 270,250 did not draw Flex` on ARM64.

Aiv states the [61 taps](../../bench/ui/activation/src/app.aivl) and the value that must follow each one. Of these, 32 are probes and 29 press `Flex` between two probes, so that a wrong press cannot hide behind the one before. Both surfaces replay the same list, at the center, at the edges and one pixel outside. It holds the two rows above, a button under half a panel, one with its visible half outside the canvas, one under a panel without a fill, one under a button without a fill, four under a button whose paint is hidden, lies outside the canvas or has no room, one under a button whose only child has no room and one that covers itself when pressed. The browser also checks that a tap on a cover moves no focus to the control below, that a script cannot press a covered control and that a second Enter does nothing after the button covered itself. The ARM64 surface has no keyboard, so only its taps are checked. Its frames must equal those of a second run that draws the stated values whatever was pressed.

[The recipe](../../bench/ui/activation/check.sh) removes one guard at a time in a copy. Each wrong build must fail at the named check. The last column is the [pure oracle](../../bench/ui/oracle/checks.aivl) with the same guard removed by hand.

| Guard removed | Browser | ARM64 taps | Oracle |
|---|---|---|---|
| Any cover | `Keyboard step 9 focus=Covered` | `Tap at 270,250` | `layer-failed` |
| A panel or text with a fill covers | `Keyboard step 10 focus=Masked` | `Tap at 270,250` | `cover-failed` |
| A control covers without a fill | `Keyboard step 10 focus=Under` | Not run | `layer-failed` |
| A layer without a fill does not cover | `Keyboard step 16 focus=Half` | Not run | `cover-failed` |
| A control that shows no paint has no area | `Keyboard step 11 focus=Void` | `Tap at 270,295` | `ghost-failed` |
| The paint of a text is its letters | `Keyboard step 12 focus=Shy` | `Tap at 50,190` | `ghost-failed` |
| A text without room is not drawn | `Keyboard step 14 focus=Tall` | `Tap at 140,190` | `ghost-failed` |
| Limit to the canvas | `Outside enabled after resize` | Not run | `cover-failed` |
| The browser disables a control with nothing open | `Keyboard step 1 focus=Flex` | None | None |
| The browser takes the pointer only in the open part | `Tap at 360,110` | None | None |

Twenty-six guards of the layout were also removed by hand, one at a time, and the oracle rejected every one. Four passed at first. For two of them the case counted only the presses on the lower button and did not ask whether the upper one was dead. One had no case, and one guard was not needed and is gone.

### Controls that paint nothing

A button without a fill can hold only an unfilled group, or a text made of blanks. The label names it for the platform and nothing shows it. The library accepted such a button in five spellings. Over a visible `Delete` it took the click, so a person pressed `Delete` and something else happened.

`layout.valid` refuses a control that would paint nothing even on the largest canvas, and a control whose label is blank. The web packer writes no page and the ARM64 program exits with status 3 before its first frame. [One check](../../bench/ui/reject.sh) breaks Prisma in this way on both surfaces. The packer sees the first view at three sizes. A later view that breaks the rule is refused when it appears, like a missing style. The browser keeps the last screen and reports an error, and the ARM64 program stops.

A control can also paint something that nobody sees in this view. The layout then has three answers.

| What is certain | The control | The control below it |
|---|---|---|
| Some of its paint shows | Takes the press on its whole open part | Retired where they overlap |
| None of its paint shows | Has no area | Takes the press |
| Neither | Takes no press | Takes no press where they overlap |

**The paint of a text is its letters, not its box.** The layout computes a box around the letters of an unfilled button and both surfaces draw them inside it. Letters show only when that whole box is open and is as high as the letters. The paint of a fill is its color. It shows only where it is not under a child of the same control, not in a rounded corner, and not in the color of what lies behind the control. Two colors count as the same when their red, green and blue differ by 24 or less in total. A child of a control is cut to the rectangle of the control, because a size that fits on one screen may not fit on another and refusing would stop the view there.

When some of its paint shows, a control is pressed on its whole open part, empty padding included, because the rule retires a control that nobody can see and smaller targets would be a new defect.

**The layout decides whether a text has room.** It needs a size of at least 5, a width of 0.6 and a height of half the size, after padding. A text without that room is projected as empty, so both surfaces draw nothing. Before, ARM64 dropped some texts that the browser drew. `bash bench/ui/activation/check.sh --text` draws 3,234 texts and counts their ink. The 888 with room show ink on both surfaces and the 2,346 without room show none.

### Ask the pixels

The first check of this rule compared random views with a painter that also took the box of a text for its paint. It had the picture of the world that the code had, so 7,500 views agreed and [the defect passed](escapes.md#five-in-the-aiv-ui-library). [The new check](../../bench/ui/activation/pixels/observe.mjs) has no painter. It looks at the frames of each surface.

- One control is red and the rest is gray. If the layout says that it takes a press, red must show.
- The colors are mixed and some are almost equal. If a control takes a press, the frame must differ from the same frame without the paint of that control.
- Each piece has its own flat fill. A press must not go to a control under a later fill.

`just ui-pixels` asks both surfaces, and `just ui-chromium` asks the browser. On 23 December 2026 six runs with 3,024 views in Chromium and 2,178 on ARM64 found no such press. In red views 1,403 controls were live in Chromium and 976 on ARM64. In mixed colors 777 and 531 were. The version before, `a5d1d12`, failed in 102 of the first 480 views. In 25 of them a control took a press in Chromium without any red in sight, and in 12 on ARM64. The check also found that Chromium drew a filled text wider than its rectangle when the padding did not fit, over buttons that still took the press. The web host now limits that padding.

The rule for covered controls, the refusal, the letters and the colors add 198 lines to the layout.

### Limits of the rule

**A control that sticks out still works.** Think of `Delete` under a confirmation panel. If one pixel of it shows beside the panel, a click on that pixel and Tab with Enter both activate it. A larger threshold would create controls that take a click and not the keyboard. The answer to a dialog is a [modal layer](#next-step-a-modal-layer).

**The focus mark of a sliver can be out of sight.** Chromium draws the ring around the button, from two to five pixels outside its edge. It is never inside the part that shows, and later layers paint over it. `bash bench/ui/activation/check.sh --focus` counts the ring pixels that a person sees around an 80 × 40 button. It observes and rejects nothing.

| What shows of the button | Ring pixels in sight | What a person sees |
|---|---|---|
| All of it | 804 | The whole ring |
| One column at the left, beside a cover of the same height | 684 | Three sides of the ring |
| One column at the left, beside a cover that is larger on the other sides | 168 | A blue bar to the left of the column |
| One row between two wide covers | 6 | Two dots. The focus is practically invisible |

In the last case Enter still activates the button. This is not fixed.

**Other limits.**

- The rule holds inside one projection. An application that joins the items of two projections gets no cover between them. A run on OTP joined a filled panel after a button in this way, and `layout.hit` still pressed the button. The web host refuses such a list when it does not match the view. The native surface does not notice. Put both layers in one tree.
- **A visible control can take no press.** This is the side on which the layout errs when it cannot be sure. In the 3,024 views, which are built to overlap, 143 of 1,546 controls in sight took no press. Of these, 27 showed whole, 39 at least half, 53 at least a tenth and 24 less. In mixed colors it was 252 of 1,029. The usual cause is an unfilled button whose label is cut by an edge or a panel. Of the 27, the margin of the letter box passed the edge of the canvas in 18, another button lay over the label in 5 and the box was lower than 1.2 times the letters in 4. A first count said 161 and 37, because it took a yellow emoji of another piece for red.
- None of these is in an example. Prisma was projected in 432 states at nine widths, 73,872 controls, and the selector in 168 views. Every control was live, except `Espacio` in Prisma at a width of 320, where its label passes the edge. The profile of Prisma starts at 360 and scales the page below that. Savia and the server-rendered examples do not use this layout.
- The box is an estimate for the font of the browser. For 20 labels in Helvetica Neue and Arial at three weights no letters were wider than the box. At 14 pixels the box was 9 pixels wider than the letters in the median and 25 at most. A panel that touches this margin retires the button. A wider font or a class that spaces the letters can end in an ellipsis. A text with a letter outside the table, such as Chinese, Hebrew or an emoji, takes the whole width as its box.
- The label of an unfilled button can lie beside the label of a button below it. A person who presses the lower label then activates the upper button, because its padding is part of it.
- The layout has no partly transparent fill. A web class can add one, and the layer still counts as a cover. A web class that hides a cover leaves the control below retired.
- A web class can also hide a live control, because the layout does not see classes. With `z-10` on an earlier panel, the panel is painted over a later button and the button still takes the press and the focus. With `opacity-0` on a button nobody sees it, and it still works. Only the author of the page can cause this.
- The layout knows the characters that draw nothing: 166 one by one, with every default-ignorable one below U+20000, and the whole range from U+E0000 to U+E0FFF. A label that begins with a character of that range counts as blank, even when a letter follows, because the range is known only by its first two bytes. In Chromium on this machine 23 unassigned code points also draw nothing. An unfilled button whose label has only those is invisible and takes the press.
- A view can still declare a control that nobody can reach, and nothing reports it. [The proposal](ideas.md#a-control-that-nobody-can-reach) waits for a measurement.

**Failed attempts.** The first wrong build for controls without a fill was accepted, because the filled caption of the upper button covered too. The fixture now has a button without a fill. The browser taps first aimed at the middle of each pixel and hit the next one, and a canvas centered on half a pixel did the same. They now use whole pixels, like the native surface. The first version of the color rule retired a white button on a white page although its black label was in plain sight. An older case of the fixture caught it. The next version compared each piece of a button with the piece under it and not with what lies behind the button. Chromium drops the focus of a disabled button on the next frame, so the observer sends the second Enter before it reads the focus. The first native check asked only that each value always draw the same frame. It accepted a build that activated `Void` every time instead of `Real`. The second run with the stated values replaced it.

### Next step: a modal layer

Not built. The owner decides after the review of this rule. A modal layer would promise four things while it is in the view.

- No control painted before it is live, whether it shows or not. The `Delete` that sticks out does nothing.
- A press outside the layer does nothing.
- Tab stays among the controls of the layer. The focus enters it when it appears, and returns to the control that had it when the layer goes, if that control is open again.
- The shared layout decides this, so both surfaces agree.

## Replay a moving control

With an existing Edition 4 Kit and OTP, run `just ui-equivalence`. Set `AIVK` to an absolute binary path to use a service-only Kit. This command runs offline without Node, a browser or a Docker socket. The same check passed with the service Kits dev.30 and dev.31. It succeeds only when the original passes and each [temporary mutation](../../bench/ui/equivalence/check.sh) fails with the expected diagnostic.

The [trace](../../bench/ui/equivalence/journey.aivl) drives the production selector. The Month action and the row's order action both have key 30. The action name distinguishes them. Year, key 40, is the focus target.

| Step | Event | Expected observation |
|---|---|---|
| 0 | Start on Day | Revision 0, Year last |
| 1 | Select Month | Revision 1, details appear |
| 2 | Reverse the choices | Revision 2, Year first, Month still selected |
| 3 | Deliver a Week press from revision 1 | Unchanged revision, order, selection and handles |
| 4 | Repeat the same press at revision 2 | Revision 3, Week selected, details removed |
| 5 | Rebuild directly from revision 3, key 20 and reversed order | Same final projection as step 4 |

**Pure Aiv.** The [oracle](../../bench/ui/equivalence/checks.aivl) threads the model through the events and compares ordered drawing items against a fresh view from independently specified expected states. The [reference patcher](../../bench/ui/equivalence/patch.aivl) retains handles, applies changes and drops omitted items. It models logical focus by following the original Year handle. Its serial allocation assumes fewer than 100 items per view in this fixture. Positional identity and key-only identity each produce `identity-failed`. Keeping an outdated item produces `rebuild-failed`. These checks exercise a reference algorithm. They cannot observe browser objects.

**Browser.** With the experimental JavaScript backend and cached build dependencies, run `just ui-equivalence-dom`. This runs the pure oracle in generated JavaScript and builds two standalone pages under `target/ui/equivalence/`. Open both in a browser to execute the DOM checks. The [Aiv driver](../../bench/ui/equivalence/dom/app.aivl) supplies actions, validates the refreshed payload and decides the verdict. The [observer](../../bench/ui/equivalence/dom/observe.mjs) measures actual element references, ordered DOM equality and `document.activeElement` through the production adapter. At the final step it probes the order action's changed payload without changing selection. In a local browser `index.html` reported `dom-equivalence-ok` at step 5. The positional build `positional.html` reported `dom-identity-failed` at step 2. HTML still matched while focus had moved to Day. A build alone provides no DOM result.

**Linux ARM64.** Run `just ui-equivalence-native` with the experimental native backend. It tests the same pure inputs and runs a [frame comparison](../../bench/ui/equivalence/native/check.sh). On other hosts this uses the local Docker socket and cached image. Four taps advance the scripted trace. The rasterizer redraws every frame. Steps 1, 2 and 4 changed pixels, the stale press left the bytes unchanged, and an independent fresh process produced exactly the final 1,507,920 bytes. The surface has no DOM or keyboard focus.

During development a multiline chain needed an explicit binding and the native checker required concrete integer types on positional equality. The first browser fixture moved the order button when details appeared, catching the positional defect at step 1. Placing that button first isolated the reversal at step 2. The new Aiv sources measured 1,617 o200k_base tokens for the pure trace and checks, 290 for the browser driver and 81 for the native shim. This excludes repairs, wrappers and the existing library.

## Replay out-of-order replies

`just ui-replies` runs offline with an existing Kit and OTP. The earlier selector checked a stale **press**. This experiment starts with valid requests and varies the order of their **replies**. There is no service or new UI component.

The [client](../../bench/ui/replies/src/client.aivl) tracks one active editor. Only a pending ticket matching project, local key, visit and request serial can replace its value. Acceptance consumes the ticket. Logical focus belongs to the client and a reply cannot set it. A local edit cancels the wait.

The [independent oracle](../../bench/ui/replies/src/checks.aivl) supplies explicit expected snapshots. Start a request in A, switch to B with the same key 7, request there, return to A and issue two requests. Move focus to 9. Accept the newest response, move focus to 11 and deliver the older replies and a duplicate separately. The value stays `Latest` and focus stays at 11. After an edit, the same duplicate must preserve `Local` and focus 12. A new valid request must still be accepted. A separate collision case holds every ticket field constant except the project.

The [runner](../../bench/ui/replies/check.sh) removes one guard at a time or restores old focus in temporary copies. The original expected failures are `scope-failed`, `visit-failed`, `order-failed`, `late-failed` and `duplicate-failed`. The unmodified model returns `replies-ok`. Use `bash bench/ui/replies/check.sh --js` or `--arm64` with the experimental backends. Only the latter may require a local Docker socket.

The duplicate case consumed the pending ticket before editing. Removing cancellation from `client.edit` still passed that check. The new `pending_edit` case edits first, delivers the matching old ticket and then requests again. The draft must keep focus 12 with no pending request. Only the next reply may replace it. The mutation now returns `pending-edit-failed`.

### Closing and reopening the editor

Calling `client.start` twice on project 1, key 7 produces the same first ticket twice, including visit 1 and serial 1. The oracle reproduces the failure directly. Passing the old reply to the reopened model writes `Old` and consumes the new request. It leaves logical focus at 12 because the client owns focus.

The [lifetime fixture](../../bench/ui/replies/src/lifetime.aivl) keeps a generation outside the editor. Capture it when issuing the request. Unmounting invalidates delivery immediately. A fresh mount advances the generation and fails closed at the integer limit. At delivery, read the current owner and check the captured generation before changing any state. A mounted flag alone becomes true again after reopening. Unsubscribing alone can also leave a callback already in the queue.

Two more mutations produce `closed-failed` and `remount-failed`. The protected trace keeps `Reopened`, focus 12 and a pending request, then accepts `New` once. This suffices for a serialized in-memory owner that survives teardown and gates every delivery.

### Two owners with identical local tickets

The [routing oracle](../../bench/ui/replies/src/routing.aivl) gives two active owners the same generation 1 and ticket (project 1, key 7, visit 1, request 1). The old guard accepts a crossed response, writes the left value into the right editor and consumes its pending request. A [single-message inbox](../../bench/ui/replies/src/mailbox.aivl) retains the locally assigned destination at dispatch. With separate routes the two editors reject each other's replies and accept their own.

| Rebuild experiment | Result |
|---|---|
| Empty the inbox after the reply arrived | The replacement keeps its pending request, value and focus. |
| Let the old producer deliver again to the reused route | The old reply overwrites the replacement and consumes the new request. |
| Retire the route and give the replacement a fresh local destination | The old reply is ignored. The new response succeeds. |

This trace needs no global identifier. A destination must distinguish all producers that can still deliver to it. Reuse requires discarding existing entries **and** preventing further delivery from prior producers. The route belongs to a trusted local dispatcher. Its illustrative names are neither credentials nor a persistent identity scheme. Real transport teardown, server authorization and DOM focus remain untested.

The final two mutations report `route-failed` and `queue-failed`. All ten mutations produced their expected diagnostics on OTP, JavaScript and Linux ARM64. The model, client, lifetime and inbox total 557 o200k_base source tokens. The two oracles grew from 1,481 to 1,624 with the pending edit check, excluding wrappers, repairs and review.

## Evidence and limits

- [Layout checks](../../bench/ui/oracle/checks.aivl) cover ten groups including boundaries, empty children, layering, covered controls, controls that paint nothing, bad styles and duplicate identities. A temporary mutation that included the right edge failed the hit check.
- [Selector checks](../../bench/ui/selector/checks.aivl) compare the expected trees and transitions on OTP, JavaScript and ARM64, including a reversed row and invalid or stale events.
- [Prisma checks](../../bench/ui/prisma/checks.aivl) verify 19 controls, both themes, 412 × 915 and 1120 × 764 layouts, visible edits and state preservation on all three targets. Copies with frozen artwork, lost edits or the wrong wide ordering failed.
- Run `AIV_UI_AUDIT=1 just ui` for an instrumented build. After every change, it compares the ordered tags, attributes and text with freshly generated HTML before enhancement. A local browser run matched 11 enhanced projections and four portable projections, including reordering, a resize and a layer count change. This comparison excludes canvas pixels and native text rendering. Run `just ui` again for normal output.
- The activation change took the portable page from 58,938 to 59,257 bytes and the enhanced page from 689,434 to 689,746 bytes, including notices. The ARM64 executable remained at 269,912 bytes. These measurements cover build size only.
- The rule for covered controls and the refusal of invisible ones took the portable page from 60,157 to 78,156 bytes and the enhanced page from 690,648 to 708,735 bytes, all built with the same Kit.
- The four library sources cost 2,287 o200k_base tokens before the rule for covered controls and the refusal of invisible ones, which add 198 lines to the layout. The lists of blank and measured characters are most of the added bytes. The sources were not counted again. Prisma's five Aiv files cost 4,171 and the selector cost 406, measured per file with tiktoken 0.14.0. These counts exclude manifests, adapters, tests, repairs and review. No fresh model trial or cost comparison was run.
- A separate per-file o200k_base count with tiktoken-rs 0.12.1 found Prisma still at 4,171 tokens. The keyboard fixture grew from 583 to 874 Aiv source tokens with the extra edges and layers. Its first expansion exceeded eight leading bindings (`P003`). Splitting out the overlays and positions fixed it. The shared points use 93 tokens. The Prisma and layout checks grew by 135 and five respectively. The first points module mixed a type declaration and a function and failed with `P001`. The working version uses tuples and the existing hit type. Counts cover final Aiv source only.
- Early attempts exposed a multiline function parse error, a shadowed label helper and an untyped equality unsupported on ARM64. Compiling a model-returning client directly as a native entry also failed. The machine adapter now supplies the integer exit status. The historical benchmark replay required a readable local Gleam 1.19.2 binary after an empty tool placeholder produced three mismatches.

This is a small-tree experiment. Duplicate checks and style lookup can take quadratic time. Native drawing uses a finite arena, fixed dimensions, a limited Latin font and a 64-tap session. Editable text, platform accessibility integration, persistence, complex shaping, native 3D and WebAssembly remain open. No syntax change or new compiler privilege was needed. Revisit the library boundary when a second independent product needs a capability that the current contracts cannot express.
