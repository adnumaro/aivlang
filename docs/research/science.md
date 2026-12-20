# Robotics, simulation, and scientific computing · When to accept a result

An application reconstructs motion from simulator samples, runs a computation on a GPU, and saves the estimated trajectory. When can it trust that trajectory? A sample could belong to a different step, the GPU might still have work queued, or the numerical method might have reached its iteration limit. Each case calls for a different response. The same write permission lets the application save an accepted trajectory or a diagnostic report from a failed computation.

In Aiv 0.1, the first step would be to distinguish these outcomes in the signatures the agent sees. [Effect analysis](../../tools/cli/src/effects.rs) checks calls on the typed syntax tree, and [`aivk context`](../../tools/cli/src/context.rs) reports types, effects, and permitted operations. The [`Reviewed` example](../../examples/chapters/src/narrative/chapter.aivl) already shows how to restrict value construction to one module. The scientific interfaces below are proposals. The [prototype](../../README.md#scope-of-the-prototype) still restricts calls to external code.

## From file to physical model

### Mars Climate Orbiter and the cost of an implicit unit

The ground software `SM_FORCES` wrote impulse values to the AMD file in `lbf·s` (pound-force seconds). The interface specification required `N·s` (newton seconds). The navigation team interpreted the numbers according to the specification and underestimated the effect on the trajectory by a factor of 4.45. The investigation board identified the ground software's failure to follow the specification as the root cause of the loss of the spacecraft. The onboard calculation used metric units. [NASA investigation board report, sections 4 and 5](https://discovery.larc.nasa.gov/PDF_FILES/MCO_report_2.pdf#page=16).

**Both units have the same physical dimension.** A checker that recognized only force multiplied by time would accept both. We could test distinct opaque types, `PoundForceSecond` and `NewtonSecond`, with an explicit conversion in the units library. The reader must map each field to its format version and source unit. If the producer mislabels a number, the reader can construct a perfectly well-typed value that is wrong. We need to check the file against an independently calculated reference case.

### PX4 and signal history

By default, PX4's uORB keeps one sample per topic. The next publication can overwrite it before anyone reads it. Message definitions can increase the queue length using `ORB_QUEUE_LENGTH` in powers of two. Samples can still be lost when the queue fills up. The same guide requires renaming a field when its meaning changes, for example when switching from degrees to radians, so that older logs remain interpretable. [uORB guide to queues and field evolution](https://docs.px4.io/main/en/middleware/uorb#uorb-buffer-length-orb-queue-length).

The latest sample suffices to draw the current orientation. When integrating a sequence, replacing two readings with the last one changes the calculation. Aiv could expose `latest` and `read_segment` as separate operations. The latter would return a continuous segment, a detected gap, or unknown continuity. It could report continuity only when the source provides a verifiable sequence and the expected start is known. The adapter would manage the queue size and capture counters.

## From connection to simulation time

### ROS 2 and the endpoints of a connection

With DDS, ROS 2 compares each subscriber's requirements with each publisher's offer. The sensor profile favors fresh readings and tolerates losses. A subscriber requiring reliable delivery cannot connect to that publisher even if the topic and type match. Reversing the requirements satisfies the reliability rule. Other policies, such as durability, can still prevent a connection. [ROS 2 Jazzy compatibility matrix](https://github.com/ros2/ros2_documentation/blob/52d72ee0c4554b92f8c64109bec3e0f73a3a4718/source/Concepts/Intermediate/About-Quality-of-Service-Settings.rst#qos-compatibilities).

A configuration checker could flag the specific pair that fails in a declared topology. When defaults depend on the vendor, the checker should leave compatibility unresolved until it can be verified. The adapter would observe [ROS 2 incompatibility and connection events](https://github.com/ros2/ros2_documentation/blob/52d72ee0c4554b92f8c64109bec3e0f73a3a4718/source/Concepts/Intermediate/About-Quality-of-Service-Settings.rst#qos-events). The agent should see the unmet requirement before editing the consumer. Automatically relaxing reliability to restore traffic could invalidate the reconstruction.

### Gazebo and the phases of a simulation step

Gazebo Sim 8 grants write access to the world during `PreUpdate` and `Update`. Systems read the result in `PostUpdate`. A controller can observe the final state and apply its response at the start of the next step. The value of `simTime` indicates the time the simulation will have reached at the end of the step. During a pause, updates can run without advancing that clock. [Gazebo system interfaces](https://gazebosim.org/api/sim/8/createsystemplugins.html).

A pure rule could take a finalized snapshot and return a proposal. The simulator would retain the identifiers of the run and step the proposal targets. It would check both before applying the proposal, including after a simulation restart. This would allow an observation to be logged during a pause without integrating the same interval twice. The [Aiv clock](../../runtime/beam/aiv_rt.erl) reports system time in seconds and knows nothing about these phases.

## From dispatch to numerical result

### JAX and effects that disappear from the computation

When JAX traces a Python function, an ordinary `print` call runs during tracing and is absent from the `jaxpr` intermediate representation. Counting those messages as GPU executions would confuse tracing with actual device work. [JAX example of tracing and effects](https://github.com/jax-ml/jax/blob/1b8a6f1ea2ab1eef2a11048d391c931b08bf2e70/docs/jit-compilation.md). Asynchronous dispatch also lets the caller keep queuing operations. The tutorial shows how a timer can end up measuring only the dispatch of a multiplication. Calling `block_until_ready()` waits for the computation without copying the result to the host. [JAX asynchronous dispatch](https://github.com/jax-ml/jax/blob/1b8a6f1ea2ab1eef2a11048d391c931b08bf2e70/docs/async_dispatch.rst).

Aiv could reserve `pure` for the mathematical operation. A future adapter would expose dispatch, waiting, and transfer separately. A pending job could feed another computation on the device. Only consumers that read the data locally would require a copy. Waiting after every call would prevent that overlap.

### Halide and the choice between storing and recomputing

[Halide lesson 8](https://github.com/halide/Halide/blob/22de792fe87e530d9ec494d1cbe7efda4dee9948/tutorial/lesson_08_scheduling_2.cpp#L69-L160) produces a 4 × 4 output by averaging groups of four neighboring values. Inlining the expression at each use requires 64 sine evaluations. With `compute_root`, Halide computes the 25 distinct values up front and allocates temporary storage for them. These counts come from the published example. Actual runtime depends in part on the cost of memory access. In the [GPU lesson](https://github.com/halide/Halide/blob/22de792fe87e530d9ec494d1cbe7efda4dee9948/tutorial/lesson_12_using_the_gpu.cpp#L127-L158), the schedule maps blocks and threads to image regions.

The specialized compiler would control memory layout, reuse, and block size. The Aiv contract would identify the operation, acceptable input shape, and precision the consumer requires. To evaluate a schedule change, we would compare the outputs with a reference using the agreed tolerance.

### PETSc and successful returns from collective calls

[PETSc documents `KSPSolve`](https://petsc.org/release/manualpages/KSP/KSPSolve/) as a collective operation that can normally return without error even when preconditioner construction fails. Callers must inspect [`KSPGetConvergedReason`](https://petsc.org/release/manualpages/KSP/KSPGetConvergedReason/) or configure failure handling. In nested methods, an inner solve can legitimately reach its iteration limit. Treating every such outcome as a global error would rule out these uses.

Even a positive reason code requires interpretation. [`KSP_CONVERGED_ITS`](https://petsc.org/release/manualpages/KSP/KSP_CONVERGED_ITS/) can mean that the preconditioner ran once. If publication requires a reduction in the residual, that outcome must be distinguished from [`KSP_CONVERGED_RTOL`](https://petsc.org/release/manualpages/KSP/KSPConvergedReason/). The native process would coordinate the participants and return the reason, configured criterion, and measurements. The application would decide what evidence to accept for each use.

## Proposed responsibilities in Aiv

| Decision | What Aiv could require | Who provides the evidence |
|---|---|---|
| Ingest a measurement | Unit type and permitted conversion function | Version-aware reader and a test with independent data |
| Reconstruct an interval | Continuous segment as an argument | Adapter with sequence tracking and loss detection |
| Apply a proposal | Separate observation from application | Simulator that validates the run, step, and phase |
| Read a result locally | Value already transferred | Library that synchronizes and copies |
| Publish a solution | Result accepted under a specific policy | Numerical method and a reviewed acceptance rule |

For a first integration, we could investigate an [Erlang port](https://www.erlang.org/doc/system/ports.html#ports) connected to an external process. The process would keep matrices and buffers and send job identifiers and small reports to the BEAM. We would need to invalidate identifiers when the process restarts and measure message serialization costs before considering interactive use.

## Testing the result type

We tested the [current compiler with three synthetic reports](lab/reports.py). The exercise's policy accepts the requested relative reduction. It rejects reaching the iteration limit and applying a preconditioner just once. We neither installed nor ran PETSc. The test checks which arguments a publication operation can accept, using a function that returns text to represent publication.

| Variant | Observed outcome |
|---|---|
| `publish` accepts the original report | Published all three |
| `publish` requires `Accepted` and receives a report | Type error `T001` at the call site |
| The caller tries to construct `Accepted` directly | `T001` for using a private constructor |
| The acceptance rule supplies the opaque value | Published only the relative reduction case |
| The rule changes to accept a single application of the preconditioner as well | Compiles and publishes two of the three |

The last row is the decisive control. [The diagnostics and responses](lab/reports.json) show that opacity can force the caller to go through the rule. Validating the rule itself requires an independent oracle. The test module can still print any message, and the state of a real simulation could change. In production, we would protect the adapter and the actual publication operation. To repeat the trial from the Aivlang root, run `python3 docs/research/lab/reports.py`.

Measuring the benefit for AI still requires trials with agents, fresh examples, and the same library in Gleam. The success of this isolated test supports trying the existing types first.
