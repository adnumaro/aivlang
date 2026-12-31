// What the Kit writes for the fields of a form. The checker reads these types, so a control
// gets a field of its own type. No program contains this module, and no source can name it.
import aiv/html.{type Field, type Local, type Secret}

/// In place of a value that a person still has to give.
@external(erlang, "aiv@pages", "blank")
pub fn blank() -> value

@external(erlang, "aiv@pages", "field")
pub fn words(name: String) -> Field(String)

@external(erlang, "aiv@pages", "field")
pub fn whole(name: String) -> Field(Int)

@external(erlang, "aiv@pages", "field")
pub fn truth(name: String) -> Field(Bool)

@external(erlang, "aiv@pages", "field")
pub fn secret(name: String) -> Field(Secret)

/// A field of the type of this value.
@external(erlang, "aiv@pages", "like")
pub fn like(name: String, value: value) -> Field(value)

/// The same for one that can stay empty.
@external(erlang, "aiv@pages", "liked")
pub fn liked(name: String, value: Result(value, Nil)) -> Field(value)

/// What a local form has fields for, with the place of the form in the source.
@external(erlang, "aiv@pages", "local")
pub fn local(place: String, value: value) -> Local
