# Publishing a chapter

“Publish the current revision of a chapter only once when two different people have approved it. Notify its followers.”

## Which decision changed the outcome?

Two people approve revision 7. Nobody presses “Publish.” Should it become public? The original sentence allows both answers. In this example, product engineering chose **manual publication**. The second approval enables the action. The [full conversation](specification.md) also settles who should receive notifications.

The AI can now derive tests that vary one condition at a time. Two occurrences of the same vote still represent one person. After an edit, neither approval of the previous revision applies. If the response is lost after commit, a publication exists even though the editor does not yet know it.

## What goes undetected when we test only the screen?

We read the acceptance case directly from the JSON block in the specification chapter. A [Python reference model](lab/acceptance.py) ran that case and eleven variants. We then introduced thirteen defects, one at a time. The unmodified model passed all twelve cases.

| What we checked | Defects detected out of 13 |
|---|---:|
| One case, including internal state observed by the evaluator | 5 |
| All twelve cases, observing public responses alone | 8 |
| All twelve cases, checking changes, notifications, receipt, recipients and intermediate state | 13 |

Five defects escaped response-only testing. A notification was missing, the change was repeated, the receipt belonged to a different revision, a new follower was included or an opt-out was ignored. “Published” can be correct on screen while the product behaves incorrectly.

**Decision for Aiv.** Each commitment needs an observation that can contradict the program. If the only way to check that something happened is to ask the code that just did it, an independent check is missing.

## What we actually tested

The explorer displays [saved results](lab/acceptance.json). It runs no agent and contacts no live service. We defined the variants and expected outcomes manually, separately from the model's calculations, but they share an author and a process. This is a sequential, in-memory trial with a single project. The thirteen defects are distinct from the thirteen rows of the [edge case matrix](errors.md). Outstanding work includes full isolation and external delivery tests.

To read the specification again and compare results, run the following from the Aivlang root.

```sh
cd docs/research
python3 lab/acceptance.py | diff -u lab/acceptance.json -
```

The [SQLite commit test](results.md) separately covers concurrent writes and local interruptions. The [observability design](observability.md) describes how to identify these faults across multiple services and real users.
