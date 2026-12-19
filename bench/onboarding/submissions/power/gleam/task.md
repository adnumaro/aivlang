Route energy in a spaceship simulator. Mode 2 sends solar energy to the engine, 5 sends solar energy to the shield, 7 drains shield energy into reserve, and 9 returns reserve energy to solar. State values are nonnegative integers.

Check failures in order. Return 31 unless pulses is between 1 and 8 inclusive and both boost and locked are either 0 or 1. Return 32 when locked is 1 and the mode is 5 or 7. Return 33 for any unknown mode. Each pulse costs three energy units with boost or two without. Return 34 if the source cannot supply the entire amount.

On success move that amount, add the number of pulses to ticks and return code 0. Leave all state unchanged on failure.
State order is solar, engine, shield, reserve, ticks. Return those fields followed by the status.

# Gleam with Aiv policy · Kit 0.2.0-dev.5 · trialop.apply_event
pub fn apply_event(state: #(Int, Int, Int, Int, Int), mode: Int, pulses: Int, boost: Int, locked: Int) -> #(Int, Int, Int, Int, Int, Int)
Return only the body. Use Gleam expressions. Group with braces, never parentheses. Use let for bindings, #(a, b) for tuples and case n { 0 -> 1 _ -> n } for branches. Last expression returns. No closures or new imports.
Pure. No I/O, panic or assert.
Keep the answer concise. No Markdown fences.
