import aiv/dict

fn walk(nodes, id, seen, score, version) {
  case id {
    0 -> Ok(#(version, score, dict.size(seen)))
    _ -> case dict.get(seen, id), dict.get(nodes, id) {
      Ok(_), _ -> Error(14)
      _, Error(_) -> Error(13)
      _, Ok(#(delta, next)) ->
        walk(nodes, next, dict.insert(seen, id, Nil), score + delta, version)
    }
  }
}

fn change(op, a, b, c, version, editors, nodes, published) {
  case op {
    1 -> Ok(#(dict.insert(editors, a, b), nodes, published))
    2 -> Ok(#(editors, dict.insert(nodes, a, #(b, c)), published))
    3 -> case dict.get(nodes, a) {
      Error(_) -> Error(13)
      Ok(_) -> Ok(#(editors, dict.delete(nodes, a), published))
    }
    _ -> case walk(nodes, a, dict.new(), 0, version) {
      Error(code) -> Error(code)
      Ok(snapshot) -> Ok(#(editors, nodes, snapshot))
    }
  }
}

fn observe(code, version, published) {
  let #(revision, score, count) = published
  #(code, version, revision, score, count)
}

fn step(project, event) {
  let #(version, editors, nodes, published, history) = project
  let #(_, actor, request, op, a, b, c, expected) = event
  let key = #(actor, request)
  let editing = op == 2 || op == 3
  let allowed = actor == 1 || { editing && dict.get(editors, actor) == Ok(1) }
  case op, allowed {
    5, _ -> #(project, observe(0, version, published))
    _, False -> #(project, observe(10, version, published))
    _, True -> case dict.get(history, key) {
      Ok(#(saved, row)) if saved == event -> #(project, row)
      Ok(_) -> #(project, observe(11, version, published))
      Error(_) if expected != version -> #(project, observe(12, version, published))
      Error(_) -> {
        let next = version + 1
        case change(op, a, b, c, next, editors, nodes, published) {
          Error(code) -> #(project, observe(code, version, published))
          Ok(#(access, graph, snapshot)) -> {
            let row = observe(0, next, snapshot)
            let saved = dict.insert(history, key, #(event, row))
            #(#(next, access, graph, snapshot, saved), row)
          }
        }
      }
    }
  }
}

fn reverse(rows, acc) {
  case rows {
    [] -> acc
    [row, ..rest] -> reverse(rest, [row, ..acc])
  }
}

fn process(events, projects, rows) {
  case events {
    [] -> reverse(rows, [])
    [event, ..rest] -> {
      let #(id, _, _, _, _, _, _, _) = event
      let project = case dict.get(projects, id) {
        Ok(existing) -> existing
        Error(_) -> #(0, dict.new(), dict.new(), #(0, 0, 0), dict.new())
      }
      let #(updated, row) = step(project, event)
      process(rest, dict.insert(projects, id, updated), [row, ..rows])
    }
  }
}

pub fn run(events: List(#(Int, Int, Int, Int, Int, Int, Int, Int))) {
  process(events, dict.new(), [])
}
