Handle one request to reassign workers. Action 1 sends idle workers to busy, 2 sends busy workers to cooling, 3 returns cooling workers to idle, and 4 returns busy workers directly to idle. The current state contains nonnegative integers.

Use the first applicable failure. Return 21 for an unknown action or a count outside 1 through 16. Return 22 if expected differs from revision. Return 23 if action 1 requests a count that is not a multiple of four. Return 24 if the source has fewer workers than requested. Every failure preserves the entire state.

On success move exactly count workers, increment revision by one, set last_batch to count and return code 0.
State order is idle, busy, cooling, revision, last_batch. Return those fields followed by the status.

# Gleam with Aiv policy · Kit 0.2.0-dev.5 · trialop.apply_event
pub fn apply_event(state: #(Int, Int, Int, Int, Int), expected: Int, action: Int, count: Int) -> #(Int, Int, Int, Int, Int, Int)
Return only the body. Use Gleam expressions. Group with braces, never parentheses. Use let for bindings, #(a, b) for tuples and case n { 0 -> 1 _ -> n } for branches. Last expression returns. No closures or new imports.
Pure. No I/O, panic or assert.
Keep the answer concise. No Markdown fences.
