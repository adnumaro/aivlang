Convert a request into an integer number of batteries. For action 1 a pack contains four batteries, for action 2 it contains two, and for action 3 it contains one. Allow 1 through 12 packs inclusive. Return zero for invalid pack counts or unknown actions.

# Aiv edition 2 · Kit 0.2.0-dev.5 · access.units
pub pure units(action: Int, packs: Int) -> Int
Return only the body. Use Gleam expressions. Parentheses can group expressions. Use let for bindings, #(a, b) for tuples and case n { 0 -> 1 _ -> n } for branches. Last expression returns. No closures or new imports.
Pure. No I/O, panic or assert.
