Update the station. The approved transfer table already maps actions 1, 2 and 3. Use the first applicable failure. Return 51 for nonpositive quantity or serial. Return 52 for a serial no greater than last. Return 53 for an expected version that differs from version. Return 54 for an unknown action and 55 for insufficient batteries. On success move the authorized quantity, increment version once and store serial in last. Errors keep the original state.

# Aiv 0.2.0-dev.5 · rack.step · transition
Return only clauses, one per line. All fields are Int.
Balances: ready, out, charging
Metadata: version, last
Inputs: action, quantity, expected, serial
In order, replace uppercase placeholders:
stop CODE if CONDITION
move invalid CODE short CODE
set FIELD = EXPRESSION
Repeat stop and set as needed. One move. Policy fixes quantity by action and all routes. Omit route lines. First matching stop, unknown route or shortage preserves state with its positive status code. Success moves the amount, applies simultaneous metadata assignments and returns 0. Negative amount counts as shortage. Use fields, integers, parentheses, + - * % (positive literal divisor), comparisons, == != && ||. No function wrapper.
