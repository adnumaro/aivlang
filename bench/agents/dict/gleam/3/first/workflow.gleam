import aiv/dict

type Project {
  Project(
    version: Int,
    editors: dict.Dict(Int, Bool),
    nodes: dict.Dict(Int, #(Int, Int)),
    snapshot: #(Int, Int, Int),
  )
}

fn view(project: Project, code) {
  let #(published, score, count) = project.snapshot
  #(code, project.version, published, score, count)
}

fn walk(nodes, id, seen, score) {
  case id {
    0 -> Ok(#(score, dict.size(seen)))
    _ -> case dict.get(seen, id), dict.get(nodes, id) {
      Ok(_), _ -> Error(14)
      _, Error(_) -> Error(13)
      _, Ok(#(delta, successor)) ->
        walk(nodes, successor, dict.insert(seen, id, True), score + delta)
    }
  }
}

fn mutate(project: Project, op, a, b, c) {
  let next = Project(..project, version: project.version + 1)
  case op {
    1 -> Ok(Project(..next, editors: dict.insert(project.editors, a, b == 1)))
    2 -> Ok(Project(..next, nodes: dict.insert(project.nodes, a, #(b, c))))
    3 -> case dict.get(project.nodes, a) {
      Error(_) -> Error(13)
      Ok(_) -> Ok(Project(..next, nodes: dict.delete(project.nodes, a)))
    }
    _ -> case walk(project.nodes, a, dict.new(), 0) {
      Error(code) -> Error(code)
      Ok(#(score, count)) ->
        Ok(Project(..next, snapshot: #(next.version, score, count)))
    }
  }
}

fn decide(project: Project, event, prior) {
  let #(_, actor, _, op, a, b, c, expected) = event
  let allowed = actor == 1 || {
    { op == 2 || op == 3 } && dict.get(project.editors, actor) == Ok(True)
  }
  let version = project.version
  case op, allowed, prior {
    5, _, _ -> Error(view(project, 0))
    _, False, _ -> Error(view(project, 10))
    _, _, Ok(#(saved, row)) if event == saved -> Error(row)
    _, _, Ok(_) -> Error(view(project, 11))
    _, _, Error(_) if expected != version -> Error(view(project, 12))
    _, _, Error(_) -> case mutate(project, op, a, b, c) {
      Error(code) -> Error(view(project, code))
      Ok(next) -> Ok(next)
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
      let #(id, actor, request, _, _, _, _, _) = event
      let key = #(id, actor, request)
      let project = case dict.get(projects, id) {
        Ok(found) -> found
        Error(_) -> Project(0, dict.new(), dict.new(), #(0, 0, 0))
      }
      case decide(project, event, dict.get(history, key)) {
        Error(row) -> process(rest, projects, history, [row, ..rows])
        Ok(next) -> {
          let row = view(next, 0)
          process(
            rest,
            dict.insert(projects, id, next),
            dict.insert(history, key, #(event, row)),
            [row, ..rows],
          )
        }
      }
    }
  }
}

pub fn run(events) {
  process(events, dict.new(), dict.new(), [])
}
