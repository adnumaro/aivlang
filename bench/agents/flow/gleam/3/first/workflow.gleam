import aiv/dict
import aiv/flow

type State {
  State(
    editors: dict.Dict(Int, Bool),
    nodes: dict.Dict(Int, #(Int, Int)),
    published: Int,
    score: Int,
    count: Int,
  )
}

pub fn run(events) {
  let initial = State(dict.new(), dict.new(), 0, 0, 0)
  flow.run(events, initial, key, gate, change, render, flow.Codes(0, 11, 12))
}

fn key(event) {
  let #(project, _, _, _, _, _, _, _) = event
  project
}

fn gate(state: State, event) {
  let #(_, actor, request, op, _, _, _, expected) = event
  case op, actor {
    5, _ -> flow.Read
    _, 1 -> flow.Change(#(actor, request), expected)
    2, _ | 3, _ -> case dict.get(state.editors, actor) {
      Ok(True) -> flow.Change(#(actor, request), expected)
      _ -> flow.Deny(10)
    }
    _, _ -> flow.Deny(10)
  }
}

fn change(state: State, event, version) {
  let #(_, _, _, op, a, b, c, _) = event
  case op {
    1 -> Ok(State(..state, editors: dict.insert(state.editors, a, b == 1)))
    2 -> Ok(State(..state, nodes: dict.insert(state.nodes, a, #(b, c))))
    3 -> case dict.get(state.nodes, a) {
      Error(_) -> Error(13)
      Ok(_) -> Ok(State(..state, nodes: dict.delete(state.nodes, a)))
    }
    _ -> publish(state, version, a, dict.new(), 0)
  }
}

fn publish(state: State, version, id, seen, total) {
  case id {
    0 -> Ok(State(..state, published: version, score: total, count: dict.size(seen)))
    _ -> case dict.get(seen, id), dict.get(state.nodes, id) {
      Ok(_), _ -> Error(14)
      _, Error(_) -> Error(13)
      _, Ok(#(delta, next)) ->
        publish(state, version, next, dict.insert(seen, id, True), total + delta)
    }
  }
}

fn render(state: State, version, code) {
  #(code, version, state.published, state.score, state.count)
}
