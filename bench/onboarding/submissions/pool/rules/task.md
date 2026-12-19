Handle one request to reassign workers. Action 1 sends idle workers to busy, 2 sends busy workers to cooling, 3 returns cooling workers to idle, and 4 returns busy workers directly to idle. The current state contains nonnegative integers.

Use the first applicable failure. Return 21 for an unknown action or a count outside 1 through 16. Return 22 if expected differs from revision. Return 23 if action 1 requests a count that is not a multiple of four. Return 24 if the source has fewer workers than requested. Every failure preserves the entire state.

On success move exactly count workers, increment revision by one, set last_batch to count and return code 0.
State order is idle, busy, cooling, revision, last_batch. Return those fields followed by the status.

# Aiv 0.2.0-dev.5 · trialop.apply_event · transition
Return only clauses, one per line. All fields are Int.
Balances: idle, busy, cooling
Metadata: revision, last_batch
Inputs: expected, action, count
In order, replace uppercase placeholders:
stop CODE if CONDITION
move AMOUNT by SELECTOR invalid CODE short CODE
VALUE: SOURCE -> DESTINATION
set FIELD = EXPRESSION
Repeat stop and set as needed. One move, one or more distinct unsigned decimal routes between different balances. First matching stop, unknown route or shortage preserves state with its positive status code. Success moves the amount, applies simultaneous metadata assignments and returns 0. Negative amount counts as shortage. Use fields, integers, parentheses, + - * % (positive literal divisor), comparisons, == != && ||. No function wrapper.
Keep the answer concise. No Markdown fences.
