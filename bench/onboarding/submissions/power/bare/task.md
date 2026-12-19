Route energy in a spaceship simulator. Mode 2 sends solar energy to the engine, 5 sends solar energy to the shield, 7 drains shield energy into reserve, and 9 returns reserve energy to solar. State values are nonnegative integers.

Check failures in order. Return 31 unless pulses is between 1 and 8 inclusive and both boost and locked are either 0 or 1. Return 32 when locked is 1 and the mode is 5 or 7. Return 33 for any unknown mode. Each pulse costs three energy units with boost or two without. Return 34 if the source cannot supply the entire amount.

On success move that amount, add the number of pulses to ticks and return code 0. Leave all state unchanged on failure.
State order is solar, engine, shield, reserve, ticks. Return those fields followed by the status.

# Aiv edition 2 · Kit 0.2.0-dev.5 · trialop.apply_event
pub pure apply_event(state: #(Int, Int, Int, Int, Int), mode: Int, pulses: Int, boost: Int, locked: Int) -> #(Int, Int, Int, Int, Int, Int)
Return only the pure function body. No imports.
Keep the answer concise. No Markdown fences.
