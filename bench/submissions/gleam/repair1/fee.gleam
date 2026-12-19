pub fn fee(km: Int, items: Int, priority: Int) -> Int {
  case km < 0 || km > 500 || items < 1 || items > 50 || priority < 0 || priority > 1 {
    True -> -1
    False -> {
      let distance_fee = case km > 5 {
        True -> { km - 5 } * 12
        False -> 0
      }
      let item_fee = case items > 3 {
        True -> { items - 3 } * 35
        False -> 0
      }
      let subtotal = 275 + distance_fee + item_fee
      let capped = case subtotal > 2200 {
        True -> 2200
        False -> subtotal
      }
      capped + 150 * priority
    }
  }
}
