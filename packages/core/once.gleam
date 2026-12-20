// Instantiated once per resource. Only an authorized caller can issue a request.
pub opaque type Request {
  Request(String, Int, String)
}

pub opaque type Receipt {
  Receipt(Request, String)
}

pub type Failure {
  Invalid
  Missing
  Stale
  Duplicate
  Conflict
  Mismatch
}

pub fn stage(key: String, revision: Int, value: String) -> Result(Nil, Failure) {
  stage_once("$resource", key, revision, value)
}

pub fn request(key key: String, revision revision: Int, id id: String) -> Request {
  Request(key, revision, id)
}

pub fn commit(request: Request) -> Result(Receipt, Failure) {
  let Request(key, revision, id) = request
  case commit_once("$resource", key, revision, id) {
    Ok(value) -> Ok(Receipt(request, value))
    Error(reason) -> Error(reason)
  }
}

pub fn confirm(request: Request, receipt: Receipt) -> Result(String, Failure) {
  let Receipt(original, value) = receipt
  let Request(key, revision, id) = request
  case original == request {
    True -> confirm_once("$resource", key, revision, id, value)
    False -> confirm_mismatch("$resource")
  }
}

@external(erlang, "aiv_rt", "stage_once")
fn stage_once(resource: String, key: String, revision: Int, value: String) -> Result(Nil, Failure)

@external(erlang, "aiv_rt", "commit_once")
fn commit_once(resource: String, key: String, revision: Int, id: String) -> Result(String, Failure)

@external(erlang, "aiv_rt", "confirm_once")
fn confirm_once(resource: String, key: String, revision: Int, id: String, value: String) -> Result(String, Failure)

@external(erlang, "aiv_rt", "confirm_mismatch")
fn confirm_mismatch(resource: String) -> Result(String, Failure)
