Control access to a station that handles batteries. Return the first applicable status. Return 41 for an action outside 1 through 3, a role outside 1 through 2, or a locked flag outside 0 through 1. Return 42 if the station is locked, except that action 2 is always allowed while locked for either valid role. Return 43 for action 3 unless role is 2. Otherwise return zero.

# Aiv edition 2 · Kit 0.2.0-dev.5 · access.gate
pub pure gate(action: Int, role: Int, locked: Int) -> Int
Return only the body. Use Gleam expressions. Parentheses can group expressions. Use let for bindings, #(a, b) for tuples and case n { 0 -> 1 _ -> n } for branches. Last expression returns. No closures or new imports.
Pure. No I/O, panic or assert.
