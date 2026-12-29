// The result of every outbound call. Only the host chooses the row, because
// only the host knows whether the request left and what came back.
pub type Outcome(reply, refusal) {
  Answered(reply: reply, kept: List(#(String, String)))
  Refused(status: Int, refusal: refusal, kept: List(#(String, String)))
  Unsent(reason: Reason)
  Unknown(cause: Cause, kept: List(#(String, String)))
}

pub type Reason {
  Denied
  Unreachable
  Tls
  // An answer asked for one call more than the approved sequence has.
  Exhausted
}

pub type Cause {
  Timeout
  Interrupted
  TooLarge
  // The provider answered, but the new record is over 1 MiB. Settle gets the
  // record as it was before this answer.
  RecordFull
  Unexpected
  Status(Int)
}

pub fn header(kept: List(#(String, String)), name: String) -> Result(String, Nil) {
  case kept {
    [] -> Error(Nil)
    [#(key, value), ..] if key == name -> Ok(value)
    [_, ..rest] -> header(rest, name)
  }
}
