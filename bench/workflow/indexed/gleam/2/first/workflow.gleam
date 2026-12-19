import aiv/dict

type Draft {
  Draft(Int, dict.Dict(Int, Int), dict.Dict(Int, #(Int, Int)), Int, Int, Int)
}

type Receipt {
  Receipt(#(Int, Int, Int, Int, Int), #(Int, Int, Int, Int, Int))
}

type Project {
  Project(Draft, dict.Dict(#(Int, Int), Receipt))
}

fn observe(draft: Draft, code: Int) -> #(Int, Int, Int, Int, Int) {
  let Draft(version, _, _, published, score, count) = draft
  #(code, version, published, score, count)
}

fn allowed(draft: Draft, actor: Int, operation: Int) -> Bool {
  let Draft(_, editors, _, _, _, _) = draft
  case actor == 1 {
    True -> True
    False -> case operation == 2 || operation == 3 {
      False -> False
      True -> case dict.get(editors, actor) {
        Ok(_) -> True
        Error(_) -> False
      }
    }
  }
}

fn walk(
  nodes: dict.Dict(Int, #(Int, Int)),
  node: Int,
  seen: dict.Dict(Int, Int),
  score: Int,
) -> Result(#(Int, Int), Int) {
  case node {
    0 -> Ok(#(score, dict.size(seen)))
    _ -> case dict.get(seen, node) {
      Ok(_) -> Error(14)
      Error(_) -> case dict.get(nodes, node) {
        Error(_) -> Error(13)
        Ok(#(delta, successor)) ->
          walk(nodes, successor, dict.insert(seen, node, 1), score + delta)
      }
    }
  }
}

fn change(
  draft: Draft,
  operation: Int,
  a: Int,
  b: Int,
  c: Int,
) -> Result(Draft, Int) {
  let Draft(version, editors, nodes, published, score, count) = draft
  let next = version + 1
  case operation {
    1 -> {
      let updated = case b {
        1 -> dict.insert(editors, a, 1)
        _ -> dict.delete(editors, a)
      }
      Ok(Draft(next, updated, nodes, published, score, count))
    }
    2 -> {
      let updated = dict.insert(nodes, a, #(b, c))
      Ok(Draft(next, editors, updated, published, score, count))
    }
    3 -> case dict.get(nodes, a) {
      Error(_) -> Error(13)
      Ok(_) -> {
        let updated = dict.delete(nodes, a)
        Ok(Draft(next, editors, updated, published, score, count))
      }
    }
    _ -> case walk(nodes, a, dict.new(), 0) {
      Error(code) -> Error(code)
      Ok(#(total, length)) -> Ok(Draft(next, editors, nodes, next, total, length))
    }
  }
}

fn step(
  projects: dict.Dict(Int, Project),
  event: #(Int, Int, Int, Int, Int, Int, Int, Int),
) -> #(dict.Dict(Int, Project), #(Int, Int, Int, Int, Int)) {
  let #(id, actor, request, operation, a, b, c, expected) = event
  let Project(draft, receipts) = case dict.get(projects, id) {
    Ok(project) -> project
    Error(_) -> Project(Draft(0, dict.new(), dict.new(), 0, 0, 0), dict.new())
  }
  let Draft(version, _, _, _, _, _) = draft
  case operation {
    5 -> #(projects, observe(draft, 0))
    _ -> case allowed(draft, actor, operation) {
      False -> #(projects, observe(draft, 10))
      True -> {
        let key = #(actor, request)
        let payload = #(operation, a, b, c, expected)
        case dict.get(receipts, key) {
          Ok(Receipt(previous, response)) -> case previous == payload {
            True -> #(projects, response)
            False -> #(projects, observe(draft, 11))
          }
          Error(_) -> case expected == version {
            False -> #(projects, observe(draft, 12))
            True -> case change(draft, operation, a, b, c) {
              Error(code) -> #(projects, observe(draft, code))
              Ok(updated) -> {
                let response = observe(updated, 0)
                let saved = dict.insert(receipts, key, Receipt(payload, response))
                let state = dict.insert(projects, id, Project(updated, saved))
                #(state, response)
              }
            }
          }
        }
      }
    }
  }
}

fn reverse(
  items: List(#(Int, Int, Int, Int, Int)),
  result: List(#(Int, Int, Int, Int, Int)),
) -> List(#(Int, Int, Int, Int, Int)) {
  case items {
    [] -> result
    [item, ..rest] -> reverse(rest, [item, ..result])
  }
}

fn process(
  events: List(#(Int, Int, Int, Int, Int, Int, Int, Int)),
  projects: dict.Dict(Int, Project),
  responses: List(#(Int, Int, Int, Int, Int)),
) -> List(#(Int, Int, Int, Int, Int)) {
  case events {
    [] -> reverse(responses, [])
    [event, ..rest] -> {
      let #(updated, response) = step(projects, event)
      process(rest, updated, [response, ..responses])
    }
  }
}

pub fn run(events: List(#(Int, Int, Int, Int, Int, Int, Int, Int))) -> List(#(Int, Int, Int, Int, Int)) {
  process(events, dict.new(), [])
}
