# Aiv in native applications, games, and extended reality

A search completes after the requesting tab has switched documents. The user sees incorrect results even though the algorithm, module permissions, and response type are correct. The compiler can limit **who may change the view**. When applying the response, the view owner must check **whether that change still makes sense**.

I would first try Aiv for desktop application logic. Windows, images, and the presentation clock would remain under native platform ownership. This study compares eight projects. Recommendations for Aiv are design proposals.

## What we can check today

Aiv 0.1.0 [analyzes calls and effects](../../tools/cli/src/effects.rs) and uses [Gleam to generate Erlang](../../tools/cli/src/backend.rs). If a `pure` function computes a selection and its helper reads the clock, the compiler detects that `Clock` exceeds the contract. The [module and operation policy](../../README.md#two-independent-checks) also allows excluding a specific public function through `calls`. The restriction loses effectiveness if the agent writing the function can also expand the approved policy.

The [packager](../../tools/cli/src/runtime.rs) produces a BEAM program. [Runtime support](../../runtime/beam/aiv_rt.erl) provides a console, system time in seconds, and process-private storage. Interfaces to graphics systems, subscriptions, cancellation, and control over external resource lifetimes are still missing. A pure rule may take too long or never terminate. Current analysis restricts only the effects it can produce.

## Identifying the view that will receive the response

### Zed on desktop

[Zed's project panel](https://github.com/zed-industries/zed/blob/ea378e1a69fad0984c8507b5dfa1f3e126348d6c/crates/project_panel/src/project_panel.rs#L145-L165) holds a weak reference to the workspace. In [GPUI](https://github.com/zed-industries/zed/blob/ea378e1a69fad0984c8507b5dfa1f3e126348d6c/AGENTS.md#L67-L79), updating through a weak reference can fail if the entity has disappeared. A UI thread handles entities and drawing. Background tasks can return results to that thread.

For an Aiv search feature, the search task would receive only a copy of the query and an opaque request reference. The UI adapter keeps the relationship between request, window, document, and revision. Back on the UI thread, it checks all four and applies the change in the same turn without intermediate waits. A weak reference detects view destruction. The revision covers a tab that remains open while its contents change. Changing a filter without editing the document must also change the current request.

### Now in Android

The [For You screen](https://github.com/android/nowinandroid/blob/2982e63cb691ad49cd009aab43dc206fee6699c2/feature/foryou/impl/src/main/kotlin/com/google/samples/apps/nowinandroid/feature/foryou/impl/ForYouScreen.kt#L110-L122) observes state according to the lifecycle. Its [ViewModel](https://github.com/android/nowinandroid/blob/2982e63cb691ad49cd009aab43dc206fee6699c2/feature/foryou/impl/src/main/kotlin/com/google/samples/apps/nowinandroid/feature/foryou/impl/ForYouViewModel.kt#L61-L97) stores the news ID from a link in `SavedStateHandle` and configures `WhileSubscribed(5_000)`. The five seconds represent [the delay before stopping the shared upstream](https://kotlinlang.org/api/kotlinx.coroutines/kotlinx-coroutines-core/kotlinx.coroutines.flow/-sharing-started/-companion/-while-subscribed.html) after the last subscriber leaves. On [notification of an open](https://github.com/android/nowinandroid/blob/2982e63cb691ad49cd009aab43dc206fee6699c2/feature/foryou/impl/src/main/kotlin/com/google/samples/apps/nowinandroid/feature/foryou/impl/ForYouViewModel.kt#L134-L145), the model clears the pending identifier only if it matches the opened item.

If A's open notification arrives when B is already pending, the app can record A as opened while keeping B pending. In Aiv I would separate `record_open` from `consume_pending_if_matching`. For consecutive links to the same news item, assign a request identity if each open matters independently. To [recreate the screen after process death](https://developer.android.com/topic/libraries/architecture/viewmodel/viewmodel-savedstate), save small navigation values and query content again.

### Firefox for iOS and iPadOS

When restoring multiple iPad windows, [Firefox associates tabs and events with a UUID](https://github.com/mozilla-mobile/firefox-ios/wiki/Window-Management). [WindowManager](https://github.com/mozilla-mobile/firefox-ios/blob/5cb7b7d4786bbf4bede832ac385159ca476fa7b2/firefox-ios/Client/Application/WindowManager.swift#L184-L261) excludes open windows and those reserved during setup. [Registering a configured window](https://github.com/mozilla-mobile/firefox-ios/blob/5cb7b7d4786bbf4bede832ac385159ca476fa7b2/firefox-ios/Client/Application/WindowManager.swift#L130-L133) releases its reservation. This prevents two simultaneous opens from choosing the same saved session.

I would distinguish persistent window identity from the **generation** of each opening. Restoring identity recovers tabs. Checking generation before applying a change prevents a previous response from modifying the restored window. The adapter must also release reservations after failed opens. The cost lies in maintaining the registry and defining invalidation on close, cancellation, or restart.

## When the consumer falls behind

### Oboe and interactive audio

The [Oboe LiveEffect example](https://github.com/google/oboe/blob/e1ec366ce03864d4b2bbe67e2f499035c8dc4e0b/samples/LiveEffect/src/main/cpp/LiveEffectEngine.cpp#L163-L211) delegates audio processing to a duplex stream and separates blocking shutdown. The [`onAudioReady` contract](https://google.github.io/oboe/classoboe_1_1_audio_stream_data_callback.html) discourages memory allocation, locking, sleeping, and file or network access inside that function. The amount of data requested per block can vary.

Keep each block's processing in native code with preallocated memory. Aiv could compute parameter changes. For volume control, retain the latest target and smooth the transition locally. For an instrument, losing a key-release event can leave a note playing. Reserve a way to silence all notes under overload. Overload handling is part of the instrument's audible behavior.

### Godot and frame pacing

[Godot](https://docs.godotengine.org/en/stable/tutorials/physics/interpolation/physics_interpolation_introduction.html) separates periodic physics steps from rendered frames. On teleporting a character, [resetting interpolation](https://docs.godotengine.org/en/stable/tutorials/physics/interpolation/using_physics_interpolation.html) sets the previous transform equal to the current one and prevents a fictitious trajectory. Even with correct simulation, producing frames too quickly can fill the compositor queue and increase input latency. The [Android frame pacing library](https://developer.android.com/games/sdk/frame-pacing) uses presentation times and completion fences to regulate delivery.

I would test a movement type with variants for ordinary motion and instantaneous relocation. The simulation would receive a step number and ordered inputs. The graphics engine could interpolate compatible snapshots. A level change, respawn, or relocation would invalidate the previous pair. Separating phases costs memory to retain snapshots and requires choosing how much visual delay the game can tolerate.

### OpenTTD and multiplayer commands

The [OpenTTD server](https://github.com/OpenTTD/OpenTTD/blob/f541b67a9d811857728b677e1b2803284f55e9db/src/network/network_command.cpp#L302-L355) assigns each distributed command an execution step and limits commands distributed per client per step. The [local execution queue](https://github.com/OpenTTD/OpenTTD/blob/f541b67a9d811857728b677e1b2803284f55e9db/src/network/network_command.cpp#L255-L286) waits for future commands and treats an overdue command as fatal. A command to build a track cannot be replaced by a subsequent command to buy a train.

In Aiv I would distinguish accepted commands from replaceable samples. Alongside the per-step work limit, set a maximum queue size beyond which requests are rejected. Require an explicit admission response and a recovery policy for late commands. Replay a game with identical inputs and different rendering rates to check the state at each step.

## What “now” means in virtual and augmented reality

### Monado and OpenXR

[Monado](https://monado.pages.freedesktop.org/monado/frame-pacing.html) describes the path from application wake-up through GPU work, composition, and display illumination. [OpenXR recommends](https://github.com/KhronosGroup/OpenXR-Docs/blob/18ebc0374da23c020ef4c949f9b144ffae6160ef/specification/sources/chapters/rendering.adoc#L805-L834) using the same target time for all stages of a frame. When `shouldRender` is false and the session is still running, [the specification](https://github.com/KhronosGroup/OpenXR-Docs/blob/18ebc0374da23c020ef4c949f9b144ffae6160ef/specification/sources/chapters/rendering.adoc#L891-L905) recommends avoiding heavy graphics work and maintaining the frame cycle, even ending the frame with no layers.

I would keep `xrWaitFrame`, `xrBeginFrame`, and `xrEndFrame` under a single native coordinator. A late Aiv decision could update the next compatible scene. The coordinator would retain deadline control and keep running while the logic process pauses. Use distinct types for predicted display time, duration, simulation step, and wall-clock time. Converting between clocks would require explicit platform correlation.

### ARCore and spatial tracking

In [Hello AR](https://github.com/google-ar/arcore-android-sdk/blob/a56a896df693ff71080fb7e27469cdc0569da613/samples/hello_ar_kotlin/app/src/main/java/com/google/ar/core/examples/kotlin/helloar/HelloArRenderer.kt#L304-L388) the application closes the depth image after transfer, compares point-cloud timestamps, and filters anchors by tracking state. An [anchor's position and orientation](https://developers.google.com/ar/reference/java/com/google/ar/core/Anchor) may change on session update. The [frame API](https://developers.google.com/ar/reference/java/com/google/ar/core/Frame) distinguishes data that is not yet available, requests on stale frames, and resource exhaustion from retained images.

Pass Aiv a small observation containing session, anchor, coordinate system, capture time, and tracking status. Retain the image in the adapter and require release on every exit, including failure. Suspend placement if tracking is lost. On recovery, query the anchor pose again. Copying coordinates into a persistent record without a spatial reference could place the object somewhere else.

## Contracts to test in Aiv

Each operation crossing into the native system should specify its destination, who determines whether it is still valid, and what happens when capacity runs out. The table proposes a division of responsibility between compiler and adapter.

| Operation | Compile-time constraint | Adapter check or action |
|---|---|---|
| Display results | Only the UI module can confirm a request | Verify destination, generation, revision, and request at application time |
| Update a pointer | The channel accepts replaceable samples | Keep the latest per pointer and discard earlier ones |
| Execute a command | The command channel requires an admission policy | Bound pending work and report rejection to the producer |
| Present a VR frame | The instant belongs to the OpenXR clock domain | Associate it with the current frame and complete the cycle |
| Read depth | The operation returns copyable observations | Retain and release the image within native scope |

Backpressure limits production according to receiver capacity. I would test a credit protocol for commands. Admission consumes a slot and completion returns it. If none remain, the sender waits off the UI thread or receives a rejection. Replacing samples at the destination after queuing all of them still incurs the cost of transporting the excess.

To justify extending the language, I would ask for a compiler diagnostic identifying the incompatible operation, resource, and reason. If an agent connects `release_key` to the replaceable-sample channel, the error should explain that a key release could be lost and offer the command channel. The contract author decides whether an operation is replaceable. Automatic checking of its use starts once that classification has been approved.

### Cost of communicating between BEAM and the native application

[Erlang copies messages between processes](https://www.erlang.org/doc/system/eff_guide_processes.html) with local exceptions for literals and certain reference-counted binaries. [Selective receive](https://www.erlang.org/doc/system/expressions.html#receive) may scan messages preceding the desired one. I would send identifiers and compact changes, avoiding one image per frame in the mailbox that also receives the stop-session command.

For an initial desktop experiment, an [Erlang port](https://www.erlang.org/doc/system/ports.html) can exchange bytes with an external program. The implementation needs a protocol, serialization, and disconnect detection. Native functions within the VM introduce another risk. [OTP warns](https://www.erlang.org/doc/apps/erts/erl_nif.html) that a native failure can crash the VM and long calls require special treatment. Neither option proves an audio or display deadline will be met. Mobile packaging and on-device behavior await validation.

## Reproducible counterexample

Assume a single pending query in a window with a stable identifier, generation 7, and revision 3. Editing (`E`) increments the revision. Reopening (`R`) changes the generation and restores revision 3 in one step. Checking (`C`) precedes applying (`A`). Other events can intervene. Accept the response if and only if it is applied before any edit or reopening. This model assumes atomic events and excludes loss, failure, and additional requests.

This Python 3 block enumerates all 12 possible orders. The first strategy always returns `True` because every reopening retains the original identifier.

```python
from itertools import permutations

def evaluate(order):
    generation, revision = initial = (7, 3)
    for event in order:
        if event == "E":
            revision += 1
        if event == "R":
            generation += 1
            revision = 3
        if event == "C":
            valid = (generation, revision) == initial
        if event == "A":
            return (True, generation == initial[0], valid, (generation, revision) == initial)

errors = [0] * 4
for order in permutations("ERCA"):
    if order.index("C") > order.index("A"):
        continue
    expected = order.index("A") < min(order.index("E"), order.index("R"))
    for i, decision in enumerate(evaluate(order)):
        errors[i] += decision != expected
print(errors)
```

The counts of incorrect decisions were `[10, 2, 4, 0]` for checking only stable identity, checking generation when applying, checking both versions at `C`, and checking both at `A`, respectively. Sequence `C E A R` illustrates a failure of the third strategy. The response was valid when checked and became stale on edit. These are counts from a logical model. The program neither runs Aiv nor measures performance.

The next trial would use desktop search with induced delays, tab closure, and reopening. Compare the native version with one delegating decisions to Aiv on identical inputs. Record visible stale results, maximum queue depth, bytes transferred, input-to-display latency, and the distribution of frame intervals. A single response applied to the wrong document would be enough to reject the protocol.
