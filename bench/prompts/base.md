Implement two independent pure functions, without input/output, unsafe code, dependencies or global state. Use only signed integers. Do not write a harness. Submit one source file per task. Additional private functions are allowed. The host supplies the state and records every response.

## Simple · delivery fee

Return the price in cents. Kilometres must be 0..500, items 1..50, priority 0 or 1. Invalid input returns -1. Base 275 includes the first 5 km and first 3 items. Each extra km costs 12 and each extra item 35. Cap the subtotal at 2200 then add 150 for priority.

## Complex · a replayable stock ledger

The eight state fields in order are available, reserved, shipped, returned, version, last successful request ID, its operation and its quantity. Initial state has a nonnegative available balance and seven zeros. Each invocation gets a valid state and four event fields in order: request ID, expected version, operation, quantity. All inputs are integers of absolute value below a million. Return the eight new fields followed by the outcome code. Nonzero codes must preserve every input state field.

Apply the following rules in order.
1. Reject nonpositive ID, negative expected version, operation outside 1..5 or quantity outside 1..1000 with code 10.
2. Same ID as last success returns 1 for an exact retry (same operation and quantity, expected version equals current version minus one), otherwise 11. Smaller ID returns 12.
3. Wrong expected version returns 13.
4. Move the quantity between balances. Operation 1 reserves available stock. 2 releases reserved stock to available. 3 moves reserved to shipped. 4 moves shipped to returned. 5 moves returned to available. Insufficient source balance returns 14. Reject a partial move that would leave a negative balance.
5. On success return 0, increment version once and remember the ID, operation and quantity. Failed requests consume no IDs. Conserve total stock. Do not assume events arrive in sorted order.
