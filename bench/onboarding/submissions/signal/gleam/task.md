Score a radio observation. Return -1 for any invalid input. Valid ranges are 0 through 100 for level, 0 through 20 for noise, 0 through 60 for age, and 0 or 1 for urgent. All bounds are inclusive.

The margin is level minus twice the noise. Return 0 if the margin is below 5, or if age exceeds 30 and urgent is 0. Otherwise start with three times the margin, add 7 if age is at most 5 and cap the result at 200. After the cap, add 15 if urgent is 1. Return the final integer score.

# Gleam with Aiv policy · Kit 0.2.0-dev.5 · trialop.apply_event
pub fn apply_event(level: Int, noise: Int, age: Int, urgent: Int) -> Int
Return only the body. Use Gleam expressions. Group with braces, never parentheses. Use let for bindings, #(a, b) for tuples and case n { 0 -> 1 _ -> n } for branches. Last expression returns. No closures or new imports.
Pure. No I/O, panic or assert.
Keep the answer concise. No Markdown fences.
