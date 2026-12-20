// The compiler instantiates this module once per named store.
pub opaque type Key {
  Key(String)
}

pub opaque type Receipt {
  Receipt(Key, String)
}

pub fn key(id: String) -> Key {
  Key(id)
}

pub fn key_of(receipt: Receipt) -> Key {
  let Receipt(k, _) = receipt
  k
}

pub fn value(receipt: Receipt) -> String {
  let Receipt(_, stored) = receipt
  stored
}

pub fn get(key: Key) -> Result(String, Nil) {
  let Key(id) = key
  read("$resource", id)
}

pub fn put(key: Key, value: String) -> Receipt {
  let Key(id) = key
  write("$resource", id, value)
  Receipt(key, value)
}

@external(erlang, "aiv_rt", "get_scoped")
fn read(resource: String, id: String) -> Result(String, Nil)

@external(erlang, "aiv_rt", "put_scoped")
fn write(resource: String, id: String, value: String) -> Nil
