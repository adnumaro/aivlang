Route energy in a spaceship simulator. Mode 2 sends solar energy to the engine, 5 sends solar energy to the shield, 7 drains shield energy into reserve, and 9 returns reserve energy to solar. State values are nonnegative integers.

Check failures in order. Return 31 unless pulses is between 1 and 8 inclusive and both boost and locked are either 0 or 1. Return 32 when locked is 1 and the mode is 5 or 7. Return 33 for any unknown mode. Each pulse costs three energy units with boost or two without. Return 34 if the source cannot supply the entire amount.

On success move that amount, add the number of pulses to ticks and return code 0. Leave all state unchanged on failure.
State order is solar, engine, shield, reserve, ticks. Return those fields followed by the status.

# Aiv 0.2.0-dev.5 · trialop.apply_event · transition
Return only clauses, one per line. All fields are Int.
Balances: solar, engine, shield, reserve
Metadata: ticks
Inputs: mode, pulses, boost, locked
In order, replace uppercase placeholders:
stop CODE if CONDITION
move AMOUNT by SELECTOR invalid CODE short CODE
VALUE: SOURCE -> DESTINATION
set FIELD = EXPRESSION
Repeat stop and set as needed. One move, one or more distinct unsigned decimal routes between different balances. First matching stop, unknown route or shortage preserves state with its positive status code. Success moves the amount, applies simultaneous metadata assignments and returns 0. Negative amount counts as shortage. Use fields, integers, parentheses, + - * % (positive literal divisor), comparisons, == != && ||. No function wrapper.
Keep the answer concise. No Markdown fences.
