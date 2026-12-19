import aiv/dict
import aiv/flow

type State {
  State(
    editors: dict.Dict(Int, Bool),
    nodes: dict.Dict(Int, #(Int, Int)),
    publication: #(Int, Int, Int),
  )
}

fn key(event) {
  let #(project, _, _, _, _, _, _, _) = event
  project
}

fn gate(state: State, event) {
  let #(_, actor, request, operation, _, _, _, expected) = event
  let mutation = flow.Change(#(actor, request), expected)
  case operation {
    5 -> flow.Read
    _ if actor == 1 -> mutation
    2 | 3 ->
      case dict.get(state.editors, actor) {
        Ok(True) -> mutation
        _ -> flow.Deny(10)
      }
    _ -> flow.Deny(10)
  }
}

fn publish(state: State, version, id, seen, score) {
  case id {
    0 -> Ok(State(..state, publication: #(version, score, dict.size(seen))))
    _ ->
      case dict.get(seen, id), dict.get(state.nodes, id) {
        Ok(_), _ -> Error(14)
        _, Error(_) -> Error(13)
        _, Ok(#(delta, successor)) ->
          publish(state, version, successor, dict.insert(seen, id, True), score + delta)
      }
  }
}

fn change(state: State, event, next_version) {
  let #(_, _, _, operation, a, b, c, _) = event
  case operation {
    1 -> Ok(State(..state, editors: dict.insert(state.editors, a, b == 1)))
    2 -> Ok(State(..state, nodes: dict.insert(state.nodes, a, #(b, c))))
    3 ->
      case dict.get(state.nodes, a) {
        Error(_) -> Error(13)
        Ok(_) -> Ok(State(..state, nodes: dict.delete(state.nodes, a)))
      }
    _ -> publish(state, next_version, a, dict.new(), 0)
  }
}

fn render(state: State, version, code) {
  let #(published, score, count) = state.publication
  #(code, version, published, score, count)
}

pub fn run(events) {
  let initial = State(dict.new(), dict.new(), #(0, 0, 0))
  flow.run(events, initial, key, gate, change, render, flow.Codes(0, 11, 12))
}
