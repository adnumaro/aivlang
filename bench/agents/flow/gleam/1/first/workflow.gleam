import aiv/dict
import aiv/flow

type State {
  State(
    editors: dict.Dict(Int, Nil),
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
  case op, actor, dict.get(state.editors, actor) {
    5, _, _ -> flow.Read
    _, 1, _ | 2, _, Ok(_) | 3, _, Ok(_) ->
      flow.Change(#(actor, request), expected)
    _, _, _ -> flow.Deny(10)
  }
}

fn change(state: State, event, version) {
  let #(_, _, _, op, a, b, c, _) = event
  case op {
    1 -> {
      let editors = case b {
        1 -> dict.insert(state.editors, a, Nil)
        _ -> dict.delete(state.editors, a)
      }
      Ok(State(..state, editors: editors))
    }
    2 -> Ok(State(..state, nodes: dict.insert(state.nodes, a, #(b, c))))
    3 -> case dict.get(state.nodes, a) {
      Error(_) -> Error(13)
      Ok(_) -> Ok(State(..state, nodes: dict.delete(state.nodes, a)))
    }
    _ -> case walk(state.nodes, a, dict.new(), 0) {
      Error(code) -> Error(code)
      Ok(#(score, count)) ->
        Ok(State(..state, published: version, score: score, count: count))
    }
  }
}

fn walk(nodes, id, seen, score) {
  case id {
    0 -> Ok(#(score, dict.size(seen)))
    _ -> case dict.get(seen, id), dict.get(nodes, id) {
      Ok(_), _ -> Error(14)
      _, Error(_) -> Error(13)
      _, Ok(#(delta, next)) ->
        walk(nodes, next, dict.insert(seen, id, Nil), score + delta)
    }
  }
}

fn render(state: State, version, code) {
  #(code, version, state.published, state.score, state.count)
}
