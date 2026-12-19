import aiv/store

pub fn claim(key: String, actor: String, enabled: Bool) -> String {
  case enabled {
    False -> "closed"
    True ->
      case store.get(key) {
        Error(Nil) -> {
          store.put(key, actor)
          "granted"
        }
        Ok(holder) if holder == actor -> "granted"
        Ok(_) -> "busy"
      }
  }
}
