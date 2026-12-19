pub fn alarm(reading: Int, limit: Int, muted: Bool) -> String {
  case reading < 0, muted, reading >= limit {
    True, _, _ -> "invalid"
    False, True, _ -> "quiet"
    False, False, True -> "alert"
    False, False, False -> "normal"
  }
}
