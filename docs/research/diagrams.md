# Architecture and ownership

Start with the invariant you need. Aiv checks who can request an effect. Only the component that owns the state can attest that a particular effect occurred. The diagrams follow the document service from its product contract to an observed retry.

See the [workspace map](workspace.md#develop-a-component) for ownership of compiler, backend, runtime and official package code.

## 1. From product request to checked program

```diagram
Product owner | Defines outcomes, readers, authority, replay and what counts as delivery
Agent | Identifies undecided cases and records explicit choices in product.toml
Advisor | Checks declared risks and returns a witness when approval decisions differ
Controller | Approves a specific revision and holds independent cases
Generator or author | Produces the typed domain, manifest, operation and any generation evidence
Reviewer | Checks the approved input against the delivered tree and runs independent cases
```

[Derivation](advice.md) handles one document profile. Its evidence binds an approved requirement to generated artifacts. A sentence may contradict the choices. Recognition of a narrow quorum change leaves that wider problem open. The controller must keep its approval outside the editable directory.

### Finite decisions and authorized edits

```diagram
Reviewer | Fix a total policy or supply a baseline ticket and exact change list
Resolver | Enumerate the finite domain and stop at conflicting or undecided inputs
Independent rules | Block inherited or proposed decisions that violate protected outcomes
Generator | Factor the table into checked Aiv patterns or replace one typed body
Observer | Execute the packaged predicate on every tuple and compare the results
Controller | Keep the reviewed pin and reproduce the exact compiler inputs before delivery
```

The [worked policy](reference.md#generate-a-finite-decision) resolves twelve combinations. Three obligations cover nine of them. A perfect match on all twelve still leaves three product decisions without a second check.

## 2. Source to executable

### Start a local service

```diagram
Project | aivk new with --web or --records creates the edition 4 domain, operation and manifest
Preparation | aivk prepare verifies the local driver or installs it from the embedded lockfile
Compiler | aivk dev checks the source, derives codecs and compiles one BEAM program
Development database | The Kit provisions separate logins on disposable loopback PostgreSQL
Access | A deployment login activates the private directory. The service login checks the installed policy
Application | The generated listener calls the typed Aiv decision and returns a receipt or a filtered reply
Shutdown | The local controller removes temporary credentials, the listener and database
```

The [development controller](../../tools/cli/src/dev.rs) keeps the deployment login away from the generated program. The [HTTP test](../../tools/cli/tests/dev_web.rs) exercises the installed service outside the source tree.

### Compiler pipeline

```diagram
Edition 4 | Enforce one source grammar per project and resolve ordered parameter contracts
Chain | Feed all inputs to the first stage. Each later stage takes the result first and any fixed arguments next.
Transaction entry | Derive the key and prior types from the host contract and the declared proposal type
Compiler core | Parse, infer and resolve nominal records, tags and function signatures
Resolved calls | Check labels and primitive identity after inference. Keep compiler-owned effects behind sigils
Project checker | Enforce allowed imports, calls, transitive effects and mandatory result handling
Optional checks | Verify protocol use, privacy, typed vote and field disclosure
Runtime generation | Emit BEAM modules and record when a string guard needs the alias correction
Record deployment | Bind the correction to the write policy and package the same emitted modules
Execution | Run the application with only the inputs required by this profile
```

The [core](../../compiler/README.md) is in this repository. [Input inference](../../tools/cli/src/inputs.rs) cannot grant a new dependency. [Authority](../../tools/cli/src/effects.rs) and [protocol rules](protocol.md) apply to the typed project. An ordinary pure function can still contain the wrong business decision. The [native transition](../../compiler/transition/src/lib.rs) covers a narrower integer subset.

### From a typed query to an HTTP result

```diagram
Manifest | Declare the service, routes, read roles and deployment settings
Module graph | Derive the two modules or check the explicit entry, exports and imports
Compiler | Prove each query view contains only permitted names and exact domain types
Generated host | Validate the actor and read a sealed PostgreSQL snapshot
Projection | Select the query fields before starting the process
Aiv worker | Decode the view and request, return an answer or typed refusal within the budget
HTTP | Encode versioned data and record only the route category, status and elapsed time
```

The [web service](web.md) releases the database transaction before running this pure query. A write uses the separate vote and commit path below.

### Choosing one revision

```diagram
Manifest | Declare lists, limits, reference fields, writers and optional document roots
Compiler | Infer required parent links, reject ambiguous ownership and impossible creation cycles
Identity | Resolve the project role and authorize every proposed operation before receipt lookup
Revision | Lock one aggregate or one document and compare the submitted base and edited fields
Decision | Validate local references and run the pure Aiv vote on the selected state
PostgreSQL | Lock changed targets, verify links and commit the sealed state, indexes and receipt together
Room | Notify subscribers after commit and recheck permission when refreshing the snapshot
```

The [aggregate](related.md) can enforce a business rule across all lists. In [document mode](documents.md) a change affects one root item and its children. The host maintains inbound references to other roots. A vote cannot count those other roots. Keep a project-wide rule in one aggregate or redesign the rule before splitting the data.

### One typed command under a project

```diagram
Compiler | Bind the operation, typed input, permitted context fields and output record
Listener | Check the active directory, actor and operation before replay
Transaction | Lock the project and look up this actor's request ID
Prior receipt | Return only the matching command's original result under current access
Fresh command | Fetch the parent, balance and up to eight sealed child rows in one ordered lookup
Vote | Open the next child, assign a position or check its version and apply the pure rule
Next group | Fetch remaining keys eight at a time under the same lock
Balance | Sum the accepted changes in units when selected and check capacity on the final total
Commit | Persist children, counter when needed and sealed evidence together, or roll back all changes
```

[Record operations](records.md) serialize on a parent even when two edits touch different children. A separate activation transaction takes the exclusive contract lock. It checks prior defaults and switches the active policy together. The old policy loses access at commit. A failed activation preserves the existing policy and data.

### Placing and reading a project

```diagram
Manifest | Declare stable primary names once for the document service
Compiler | Bind the sorted names and routing algorithm to the storage contract
Listener | Check each primary's identity at startup and the relevant grant on each request
Router | Select the same owner for every operation on a project, even during an outage
Primary | Commit changes, references and receipts together or authenticate the requested page
Project listing | Merge authorized pages from all primaries and fail if any page is missing
```

[Document pages](indexes.md) use the active owner. A project listing spans the [deployment](shards.md). Active cluster audit also checks ownership for [movable projects](rebalance.md).

### Online project handoff

```diagram
Planner | Count granted projects and select the minimum transfers to meet equal quotas
Source | Record the destination and atomically track revisions during the warm copy
Receiver | Verify the existing prefix and newly sealed history while the source serves requests
Fence | Drain concurrent writes, lock this project and commit the remaining changes to a dormant receiver
Source | Commit a release for the next generation and stop serving this key
Receiver | Confirm the committed release and activate exactly that generation
Listeners | Check local authority on every transaction and reconnect moved rooms
```

A stopped split uses a different, single-primary protocol.

```diagram
Operator | Stop writers, save a backup and disable aggregate grants
Temporary worker | Replay the authenticated history and both applications' checks
PostgreSQL | Verify the new namespace and block grant activation on the old one in the same commit
Controller | Check both histories and activate just one grant directory
Rollback | Disable both, verify unchanged copies and transfer the constraint before reusing the source
```

See [split and rollback](repartition.md) for the precise checks and the point at which a new write requires a different recovery plan.

## 3. Who sees a private document

```diagram
Caller | Requests a record by key with a bearer issued outside Aiv
Trusted host | Reads a validated local directory for this namespace and policy
PostgreSQL | Locks the contract and verifies the active digest before the host resolves the actor
Database | Returns a sealed frame and any deliberately public SQL projection
Trusted host | Authenticates the frame and verifies its projection before release
Field filter | Includes only approved top-level fields for this role
Final check | Rechecks the same bytes and holds the shared SQL lock through transaction end
```

The [role filter](access.md) handles application disclosure. [Database permissions](storage.md) limit the service login. Plaintext `Exp` fields remain visible to a reader of the database. The separately protected contact service has a stricter, opaque email reply type. Ordinary services use trusted clients.

## 4. Publication, retry and recovery

```diagram
Editor | Supplies the exact draft revision, key, stable request ID and publication intent
Operator | Activates the reviewed directory under an exclusive contract lock
Transaction | Checks the active digest under a shared lock, locks request and record, then looks for a receipt
Host | Checks the grant, live editor set, revision, quorum and stored draft
Aiv rule | Can reject the complete proposal. Only the host can append it
PostgreSQL | Commits one encrypted revision and approved projection together
After a lost reply | An authorized retry checks its receipt and avoids repeating the write
Dispatcher | Scans durable causes, leases work and materializes an opaque marker in its local inbox
```

[Dispatcher tests](../../tools/cli/tests/dispatch.rs) exercise cancellation, interruption, lost acknowledgements and contention. A person receiving a notification is a different observation. No external delivery guarantee follows from one inbox row.

## 5. Evidence boundaries

```diagram
Reviewer | Keeps the expected ticket base and independent acceptance cases outside the editable project
Compiler | Binds raw sources and declarations to a Kit and counts visible SQL fields
Decision witness | Executes the selected pure function on all supported tuples and checks the exact authorized changes when supplied
Independent reference | Detects mistakes shared by both versions and untouched by the change
Service login | Verifies catalog policy, key binding, retained frames and guarded directory at observation time
Sender login | Reconciles source, ownership and local inbox without advancing delivery
Collector | Writes counts, fixed statuses and failure codes to a new private file
External custodian | Retains the pin, schedule, target, reviewer and exception record separately
```

The [record](evidence.md#collect-a-record) and [decision comparison](reference.md#compare-a-boolean-decision) are separate commands linked by the same ticket base. A working tree, an approved interpretation and a deployed binary require separate checks.

## 6. How to investigate a discrepancy

| Observation | Evidence to inspect | Remaining blind spot |
|---|---|---|
| A denial looks like success | [Outcome and actual state](../../tools/cli/tests/intent.rs) | An application can report success on the wrong branch |
| A model changed the target | Approved request, [call policy](../../tools/cli/tests/resources.rs), [impact](impact.md) | The request issuer may choose the wrong target |
| A field is visible | `inspect --json`, `audit --deep` and the observed role-specific reply | A compromised authorized host can read data in memory |
| A response was lost | Retry the exact command, verify one receipt, history length and revision | An unavailable database can leave a caller uncertain |
| Publication exists without delivery | [Pending causes and local inbox](dispatch.md) | Scanning cost grows with retained history |
| Tests pass against the wrong rule | [Independent observations](innovation.md) and a product-level counterexample | An incomplete oracle can miss the same mistake |

Keep the independent observer outside the code it grades. Redact payloads and credentials from traces. Retain the expected result, decision revision and case identifiers separately. A local digest detects drift against a trusted copy. It cannot establish who approved a rule.

## 7. A checked call to a foreign package

```diagram
Project | Declares the approved module, External grant and release policy
Aiv compiler | Checks the native code, argument and result types, imports and transitive effects
Hex decision | Checks exact releases or records an explicit skip, with status in evidence
Kit linker | Checks installed bytes, exports and license files against the trusted catalog and local index
OTP executable | Runs the selected adapter in a monitored process and returns a typed result
```

The [advisory decision](external.md) cannot authorize arbitrary bytecode. The bytecode still runs inside the same VM. A trusted operator controls both the Kit installation and the approved manifest.
