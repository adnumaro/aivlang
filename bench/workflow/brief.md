Build an in-memory publishing application. Process a chronological batch of events from a clean start and return one observation per event. No I/O, network, randomness, global mutable state or third-party dependencies. Use signed integers. You may add private helpers and types. Implement a full solution in the requested file.

Input fields in order are project, actor, request, operation, a, b, c, expected. All inputs are well formed. Project, actor and request IDs are positive. Values have absolute value at most 10,000. Each batch has at most 2,000 events. The result fields in order are code, draft version, published version, score, node count.

Every project is isolated. Initially its version is 0, the draft graph and editor list are empty, and there is no publication. Actor 1 owns every project. An absent publication has published version, score and count all zero. After every event return the current versions and the last published score and count, including on failure. Only an exact replay returns a historical result.

Operation 5 is a public read and always returns code 0 without changes. Ignore request and expected version on reads. For all other operations check the following in order.

1. Check current authorization. Only the owner may grant or revoke access (operation 1) and publish (operation 4). The owner and current editors may upsert a node (operation 2) or delete one (operation 3). Forbidden returns code 10, even for retries.
2. Successful mutations are remembered by (project, actor, request). Identical retries including expected version and every payload field return the original result verbatim without side effects. Changed contents under a successful ID return 11. Never reserve a failed ID.
3. If expected differs from current draft version, return 12.
4. Apply the operation. Only success increments the draft version by one, including access changes, identical updates and publication. On success return 0 and remember the result after the increment. Any failure leaves all state untouched.

Operation 1 sets editor a (always >=2) to enabled for b=1 or disabled for b=0. Operation 2 creates or replaces node a (positive) with score delta b and successor c (nonnegative, 0 means stop). Forward references and cycles are allowed in drafts. Operation 3 removes node a without rewriting any incoming edges. A missing node returns 13.

Operation 4 publishes the path starting at positive node a. Follow successors to 0, summing deltas and counting visited nodes. A missing reachable node returns 13. Revisiting a node returns 14. Ignore unreachable nodes. On success snapshot the score, count and new version. Later changes to the draft or access list never change this snapshot. No other operations occur.
