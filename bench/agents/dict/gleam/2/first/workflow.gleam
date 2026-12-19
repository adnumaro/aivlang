import aiv/dict

fn lookup(map, key, fallback) {
  case dict.get(map, key) {
    Ok(value) -> value
    Error(_) -> fallback
  }
}

fn walk(nodes, id, seen, score) {
  case id {
    0 -> Ok(#(score, dict.size(seen)))
    _ -> case dict.get(seen, id) {
      Ok(_) -> Error(14)
      Error(_) -> case dict.get(nodes, id) {
        Error(_) -> Error(13)
        Ok(#(delta, next)) ->
          walk(nodes, next, dict.insert(seen, id, True), score + delta)
      }
    }
  }
}

fn mutate(op, a, b, c, version, editors, nodes, snapshot) {
  case op {
    1 -> Ok(#(version, dict.insert(editors, a, b), nodes, snapshot))
    2 -> Ok(#(version, editors, dict.insert(nodes, a, #(b, c)), snapshot))
    3 -> case dict.get(nodes, a) {
      Error(_) -> Error(13)
      Ok(_) -> Ok(#(version, editors, dict.delete(nodes, a), snapshot))
    }
    _ -> case walk(nodes, a, dict.new(), 0) {
      Error(code) -> Error(code)
      Ok(#(score, count)) -> Ok(#(version, editors, nodes, #(version, score, count)))
    }
  }
}

fn observe(code, project) {
  let #(version, _, _, #(published, score, count)) = project
  #(code, version, published, score, count)
}

fn step(event, projects, history) {
  let #(id, actor, request, op, a, b, c, expected) = event
  let project = lookup(projects, id, #(0, dict.new(), dict.new(), #(0, 0, 0)))
  let #(version, editors, nodes, snapshot) = project
  let key = #(id, actor, request)
  let allowed = actor == 1 || { { op == 2 || op == 3 } && lookup(editors, actor, 0) == 1 }
  case op, allowed {
    5, _ -> #(projects, history, observe(0, project))
    _, False -> #(projects, history, observe(10, project))
    _, True -> case dict.get(history, key) {
      Ok(#(saved, row)) if saved == event -> #(projects, history, row)
      Ok(_) -> #(projects, history, observe(11, project))
      Error(_) if expected != version -> #(projects, history, observe(12, project))
      Error(_) -> case mutate(op, a, b, c, version + 1, editors, nodes, snapshot) {
        Error(code) -> #(projects, history, observe(code, project))
        Ok(updated) -> {
          let row = observe(0, updated)
          #(dict.insert(projects, id, updated), dict.insert(history, key, #(event, row)), row)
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

fn process(events, projects, history, rows) {
  case events {
    [] -> reverse(rows, [])
    [event, ..rest] -> {
      let #(next, saved, row) = step(event, projects, history)
      process(rest, next, saved, [row, ..rows])
    }
  }
}

pub fn run(events) {
  process(events, dict.new(), dict.new(), [])
}
