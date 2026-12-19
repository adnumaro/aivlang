@external(erlang, "aiv_rt", "get_value")
pub fn get(key: String) -> Result(String, Nil)

@external(erlang, "aiv_rt", "put_value")
pub fn put(key: String, value: String) -> Nil
