// A pure, partitioned stream. This module owns revision checks, successful
// receipts and ordering. The caller owns authorization and state transitions.
import aiv/dict

pub type Gate(id, code) {
  Read
  Deny(code)
  Change(id, Int)
}

pub type Codes(code) {
  Codes(success: code, conflict: code, stale: code)
}

pub fn run(
  events: List(event),
  initial: state,
  key: fn(event) -> partition,
  gate: fn(state, event) -> Gate(id, code),
  change: fn(state, event, Int) -> Result(state, code),
  render: fn(state, Int, code) -> output,
  codes: Codes(code),
) -> List(output) {
  loop(events, initial, key, gate, change, render, codes, dict.new(), dict.new(), [])
}

fn loop(events, initial, key, gate, change, render, codes: Codes(code), states, receipts, output) {
  case events {
    [] -> reverse(output, [])
    [event, ..rest] -> {
      let partition = key(event)
      let #(state, version) = case dict.get(states, partition) {
        Ok(pair) -> pair
        Error(_) -> #(initial, 0)
      }
      let #(next, saved, reply) = case gate(state, event) {
        Read -> #(states, receipts, render(state, version, codes.success))
        Deny(code) -> #(states, receipts, render(state, version, code))
        Change(id, expected) -> {
          let address = #(partition, id)
          case dict.get(receipts, address) {
            Ok(#(original, prior)) if original == event -> #(states, receipts, prior)
            Ok(_) -> #(states, receipts, render(state, version, codes.conflict))
            Error(_) if version != expected -> #(states, receipts, render(state, version, codes.stale))
            Error(_) -> case change(state, event, version + 1) {
              Error(code) -> #(states, receipts, render(state, version, code))
              Ok(updated) -> {
                let result = render(updated, version + 1, codes.success)
                #(
                  dict.insert(states, partition, #(updated, version + 1)),
                  dict.insert(receipts, address, #(event, result)),
                  result,
                )
              }
            }
          }
        }
      }
      loop(rest, initial, key, gate, change, render, codes, next, saved, [reply, ..output])
    }
  }
}

fn reverse(xs, acc) {
  case xs {
    [] -> acc
    [x, ..rest] -> reverse(rest, [x, ..acc])
  }
}
