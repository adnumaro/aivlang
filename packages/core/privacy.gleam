// Only the trusted host supplies these values. The host checks any proposed
// release against its original authenticated request a second time.
pub opaque type Principal {
  Principal(String)
}

pub opaque type Email {
  Email(String, String)
}

pub opaque type Reply {
  Denied
  Reply(String, String, String)
}

pub fn reply(viewer: Principal, email: Email) -> Reply {
  let Principal(id) = viewer
  let Email(owner, address) = email
  case id == owner {
    True -> Reply(id, owner, address)
    False -> Denied
  }
}

pub fn deny() -> Reply {
  Denied
}
