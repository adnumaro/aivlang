// An immutable Erlang map. Only this module creates entries. Each stored
// value uses Ok so a failed lookup never conflicts with a user's value.
pub type Dict(key, value)

@external(erlang, "maps", "new")
pub fn new() -> Dict(k, v)

@external(erlang, "maps", "get")
fn fetch(key: k, dict: Dict(k, v), missing: Result(v, Nil)) -> Result(v, Nil)

pub fn get(dict: Dict(k, v), key: k) -> Result(v, Nil) {
  fetch(key, dict, Error(Nil))
}

@external(erlang, "maps", "put")
fn put(key: k, value: Result(v, Nil), dict: Dict(k, v)) -> Dict(k, v)

pub fn insert(dict: Dict(k, v), key: k, value: v) -> Dict(k, v) {
  put(key, Ok(value), dict)
}

@external(erlang, "maps", "remove")
fn remove(key: k, dict: Dict(k, v)) -> Dict(k, v)

pub fn delete(dict: Dict(k, v), key: k) -> Dict(k, v) {
  remove(key, dict)
}

@external(erlang, "maps", "size")
pub fn size(dict: Dict(k, v)) -> Int
