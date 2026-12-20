// Opaque at the application boundary. Unknown fields read back as null.
pub type Value

@external(erlang, "aiv_json", "integer")
pub fn integer(value: Value, fallback: Int) -> Int

// The checker requires a concrete String, Int, Bool or JSON value.
@external(erlang, "aiv_json", "value")
pub fn value(input: a) -> Value

@external(erlang, "aiv_json", "get")
pub fn get(value: Value, key: String) -> Value

@external(erlang, "aiv_json", "has")
pub fn has(value: Value, key: String) -> Bool

@external(erlang, "aiv_json", "at")
pub fn at(value: Value, index: Int) -> Value

@external(erlang, "aiv_json", "items")
pub fn items(value: Value) -> List(Value)

@external(erlang, "aiv_json", "keys")
pub fn keys(value: Value) -> List(String)

@external(erlang, "aiv_json", "size")
pub fn size(value: Value) -> Int

@external(erlang, "aiv_json", "kind")
pub fn kind(value: Value) -> String

@external(erlang, "aiv_json", "text")
pub fn text(value: Value, fallback: String) -> String

@external(erlang, "aiv_json", "int")
pub fn int(value: Value, fallback: Int) -> Int

@external(erlang, "aiv_json", "decimal")
pub fn decimal(value: Value, fallback: Float) -> Float

@external(erlang, "aiv_json", "bool")
pub fn bool(value: Value, fallback: Bool) -> Bool

@external(erlang, "aiv_json", "matches")
pub fn matches(text: String, regex: String) -> Bool

@external(erlang, "aiv_json", "split")
pub fn split(text: String, separator: String) -> List(String)

@external(erlang, "aiv_json", "trim")
pub fn trim(text: String) -> String

@external(erlang, "aiv_json", "utf16")
pub fn utf16(text: String) -> Int

@external(erlang, "aiv_json", "str")
pub fn str(text: String) -> Value

@external(erlang, "aiv_json", "num")
pub fn num(integer: Int) -> Value

@external(erlang, "aiv_json", "flag")
pub fn flag(boolean: Bool) -> Value

@external(erlang, "aiv_json", "array")
pub fn array(values: List(Value)) -> Value

@external(erlang, "aiv_json", "obj")
pub fn obj(fields: List(#(String, Value))) -> Value

@external(erlang, "aiv_json", "null")
pub fn null() -> Value
