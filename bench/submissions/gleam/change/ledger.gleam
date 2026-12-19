pub fn step(
  state: #(Int, Int, Int, Int, Int, Int, Int, Int),
  id: Int,
  expected: Int,
  op: Int,
  qty: Int,
) -> #(Int, Int, Int, Int, Int, Int, Int, Int, Int) {
  let #(available, reserved, shipped, returned, version, last_id, last_op, last_qty) = state
  let previous_version = version - 1
  let bundle_remainder = qty % 3
  let code = case op {
    _ if id <= 0 || expected < 0 || op < 1 || op > 6 || qty < 1 || qty > 1000 -> 10
    _ if id == last_id && op == last_op && qty == last_qty && expected == previous_version -> 1
    _ if id == last_id -> 11
    _ if id < last_id -> 12
    _ if expected != version -> 13
    6 if bundle_remainder != 0 -> 15
    1 if available < qty -> 14
    2 if reserved < qty -> 14
    3 if reserved < qty -> 14
    4 if shipped < qty -> 14
    5 if returned < qty -> 14
    6 if available < qty -> 14
    _ -> 0
  }

  case code {
    0 -> {
      let #(a, r, s, t) = case op {
        1 -> #(available - qty, reserved + qty, shipped, returned)
        2 -> #(available + qty, reserved - qty, shipped, returned)
        3 -> #(available, reserved - qty, shipped + qty, returned)
        4 -> #(available, reserved, shipped - qty, returned + qty)
        5 -> #(available + qty, reserved, shipped, returned - qty)
        _ -> #(available - qty, reserved, shipped + qty, returned)
      }
      #(a, r, s, t, version + 1, id, op, qty, 0)
    }
    _ -> #(available, reserved, shipped, returned, version, last_id, last_op, last_qty, code)
  }
}
