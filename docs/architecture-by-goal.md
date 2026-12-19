# Aiv · What should the compiler decide?

Design evaluation for Aiv 0.1.0, December 19, 2026. The rules and syntax proposed here await approval. The experiment uses the existing compiler without modification.

## Recommendation

Make limits on authority mandatory and test a small, fixed directory layout for stateful applications. A program that transforms text or calculates amounts has little use for persistence, event and service directories. Before introducing a restriction, ask for a real error it would prevent, a diagnostic that explains the fix and a valid alternative that remains easy to write.

Aiv aims to help agents reach a correct solution with less context and fewer attempts. Two programs with the same directory tree can make opposite business decisions. The design needs to specify which decisions the agent may make, which effects it may cause and which contracts it must respect.

## Chapter publishing experiment

The [reproducible experiment](experiments/structure_0_1.py) creates temporary copies of [chapters](../examples/chapters), compiles them with `bin/aivk`, runs each valid variant on BEAM and checks the output. We counted the written source files and manifest separately. Counts include comments and exclude filenames outside the text, tool calls, responses and retries. These measurements used the original Spanish revision, `tiktoken` 0.14.0 and `o200k_base`.

| Variant | Sources | Manifest | Total | Observation |
|---|---:|---:|---:|---|
| Original example | 363 | 109 | 472 | Three modules. `Reviewed` has a private constructor |
| Omit two redundant empty lists | 363 | 102 | 465 | Same `inspect` output |
| Introduce `domain/` and `ops/` paths | 366 | 117 | 483 | The current compiler treats paths as names |
| Separate the data and make the `Reviewed` constructor public | 321 | 112 | 433 | Accepted a fabricated review |
| Separate `Chapter` from an opaque `Reviewed` | 389 | 146 | 535 | Four modules. Restores the constructor restriction |
| Keep the original sources and derive the policy | 363 | 71 | 434 | Same effects and effective permissions in this example |

The 63 additional tokens in the fifth row include the wrapper type, accessors and manifest. Only part of that cost comes from the directories. Predictable paths could also reduce searches in a large project. This small experiment does not measure that benefit.

### English rerun

With the same encoding and counting rules, translating the example reduced the source size by 11 tokens in each variant. The relative costs and the counterexamples were unchanged.

| Variant | Sources | Manifest | Total |
|---|---:|---:|---:|
| Original example | 352 | 109 | 461 |
| Omit two redundant empty lists | 352 | 102 | 454 |
| Introduce `domain/` and `ops/` paths | 355 | 117 | 472 |
| Separate data and expose the constructor | 310 | 112 | 422 |
| Separate data and keep the constructor private | 378 | 146 | 524 |
| Derive the policy | 352 | 71 | 423 |

### Counterexamples

- **Construction.** If `Reviewed` keeps its private constructor and we ban every function in its module, even the example cannot create its sample. Making the constructor public lets an external operation fabricate a review even with `calls = []`. Aiv 0.1 restricts callable functions and treats constructors as data. The English example prints `Chapter published: Fabricated`.
- **Incorrect rule.** In the variant with an opaque type and role directories, replacing `Ok(_) -> True` with `Ok(_) -> False` in duplicate detection passed verification. The program announced two publications. This demonstrates an observable logic error. It establishes nothing about the number of persistent writes. We need a behavioral test or an explicit precondition in the operation contract.
- **Excessive authority.** The same variant accepted `"membership:42"` in place of the chapter key. The `Write` grant is generic. A directory rule cannot distinguish those two strings.

### The first simplification to test

The contract owner could approve a list of operations from which the compiler derives imports, exports, calls and grants. This is the input measured in the last row.

```toml
entry = "main"

[uses]
"main" = ["narrative/publish.run", "aiv/console.println"]
"narrative/publish" = ["narrative/chapter.sample", "narrative/chapter.key", "narrative/chapter.title", "aiv/store.get", "aiv/store.put"]
```

The experiment expands this information into an Aiv 0.1 manifest and compares `inspect` results after normalizing implicit permissions. The compact form saved 38 tokens, about 35% of the manifest and 8% of the example. This comparison measures representation size. Its impact on productivity is unknown. `aivk` does not yet support `[uses]` syntax.

The expansion deliberately covers only this case. A general design must also represent type-only dependencies, libraries with external consumers and primitives that share an effect. Two write operations may need different authorizations. Deriving permissions from imports added by the agent itself would defeat the protection.

## Design to evaluate in Aiv 0.2

### 1. Three roles with predictable locations

```text
src/
  main.aivl
  chapters/
    domain/chapter.aivl
    rules/publication.aivl
    ops/publish.aivl
    ops/show.aivl
```

The first level groups files by feature. Each file has one role. Create only the directories the feature needs. `main` connects approved operations to the outside world. In a larger application, another context such as `memberships` exposes explicit operations and data contracts. Importing its internal modules requires explicit permission.

| Role | Allows | Rejects |
|---|---|---|
| `domain` | Data structures, variants and data fields | Functions, even private ones, methods, executable defaults, callbacks and capabilities, including those hidden in aliases or nested types |
| `rules` | Pure rules and controlled construction of validated values | Storage, clock, network, printing and issuing credentials for external actions |
| `ops` | Read or change contracts and references to rules | Arbitrary storage keys, direct infrastructure access and unauthorized actions |

A directory limits what is allowed. Moving a file into `ops` never grants permissions. Effective policy is the intersection of the role's limits, the approved contract and runtime authority. The approved baseline must remain outside the set of changes the agent can authorize on its own. Integration checks must catch removed restrictions, role changes, renames and new operations.

Start with an experimental check for these roles. The verifier must inspect the typed syntax tree and the resolved identity of each symbol. Searching for words such as `fn` in the source or relying solely on directory names would cause false positives and leave ways around the checks.

### 2. Distinguish data, validity and authorization

- `struct Chapter` represents data. A field such as `status = Reviewed` could come from a tampered request.
- An opaque value such as `ValidTitle` can certify a local property. Its constructor stays private and a pure rule checks the text. Only some fields need opaque types.
- Checking whether a revision exists, is current and can be published by this user requires consulting authoritative state. A structure received from a client never grants that authority. The trusted adapter controls the commit.

The current example supplies a fixed sample through `sample()`. Opacity only prevents another module from constructing a different value. It cannot certify that someone actually reviewed a chapter.

### 3. Declare intent and select a known mechanism

Consider this sketch for `chapters/ops/publish.aivl`. The file provides the operation name. The change contract assumes typed inputs for resource identity and expected version. The authenticated environment supplies the user's identity.

```text
change Chapter.status Reviewed -> Published
require CanPublish
when publication.allowed
emit ChapterPublished
```

`when` refers to a pure rule. The agent can implement that rule within the approved contract. The compiler can generate a verifiable plan from a closed set of declarations.

| Explicit goal | Required plan | Reason to reject |
|---|---|---|
| Compute over local data | Pure function | A path uses an effectful primitive |
| Query authorized fields | Typed read and field projection | Requests a write or returns excluded fields |
| Change resource state | Authorize, evaluate the rule and commit only if resource, state and revision match | Wrong resource or adapter cannot enforce the conditions |
| Change state and emit an event | Record the change and pending event in one transaction | Adapter cannot guarantee atomicity |
| Send to another service | Authorized consumer with retries and deduplication if the contract requires them | Delivery or idempotency conditions are missing |
| Coordinate multiple data owners | Require an explicit consistency or recovery contract | Compiler would have to invent a business decision |

For publication, the adapter must also check that authorization still holds at commit time. Two distinct requests against the same revision must never produce two changes. For retries of one request, define an idempotency key and specify which response to recover. Recording a pending event alongside the change does not guarantee exactly-once external delivery.

Aiv 0.1 stores data in the current BEAM process. It lacks the transactional guarantees this proposal requires. A future version should reject that adapter for operations that require those guarantees.

## How to decide whether the restrictions are worthwhile

1. **First experiment.** Keep the current syntax, approve operations outside the agent's control and check writes by resource. Separate keys and storage namespaces as well as types. Show that the valid case still works and that changing a key, alias or path cannot expand permissions.
2. **Second experiment.** Compare an unrestricted directory layout and three fixed roles under the same policy. Use identical creation, change and repair tasks in a small application and one with several contexts. Measure file reads, total tokens, retries, false rejections and behavioral tests passed. Isolate the effect of paths from that of permissions.
3. **Third experiment.** Implement one transition using an adapter that supports real concurrency. Test a stale revision, permission revocation, two simultaneous writers and failure between the change and the event. Wait for a concrete need before generalizing to queues, actors or distributed processes.

If directories only improve navigation, an `aivk new` template is enough. If they consistently reduce violations or context requirements without introducing many exceptions, make them mandatory for that profile. The goal is to catch invalid programs through verification and behavioral tests, including programs generated by an agent.

## Reproduction

Run the experiment from the Aivlang directory with the local binary and Erlang/OTP available.

```sh
python3 docs/experiments/structure_0_1.py
```

Without `tiktoken`, the script checks compilation and program output. To measure token counts for the current English example as well, run it with `uv`. Compare the output with the English rerun above.

```sh
uv run --isolated --with tiktoken==0.14.0 python docs/experiments/structure_0_1.py
```

The script uses Python assertions. Run it without `-O`. It leaves Aiv's sources, manifest and executable unchanged.
