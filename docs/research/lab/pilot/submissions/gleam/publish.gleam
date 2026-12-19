import aiv/store

pub fn publish(key: String, current: Int, requested: Int) -> String {
  case requested == current {
    False -> "conflict"
    True ->
      case store.get(key) {
        Ok(_) -> "duplicate"
        Error(Nil) -> {
          store.put(key, "live")
          "published"
        }
      }
  }
}
