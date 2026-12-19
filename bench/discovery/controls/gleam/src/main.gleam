import aiv/json
import domain

pub fn main(r: json.Value) -> json.Value {
  let crate = domain.Crate(
    json.integer(json.get(r,"x"),0), json.integer(json.get(r,"y"),0),
    json.integer(json.get(r,"z"),0), json.integer(json.get(r,"mass"),0),
    json.bool(json.get(r,"fragile"),False))
  let limits = domain.Limits(
    json.integer(json.get(r,"load"),0), json.integer(json.get(r,"side"),0),
    json.integer(json.get(r,"wrap"),0), json.integer(json.get(r,"flat"),0))
  json.obj([#("result",json.str(route(crate,limits)))])
}

pub fn route(crate: domain.Crate, limits: domain.Limits) -> String {
  case crate.mass > limits.max_mass, crate.fragile {
    True, _ -> "freight"
    _, True -> "manual"
    _, _ -> "standard"
  }
}
