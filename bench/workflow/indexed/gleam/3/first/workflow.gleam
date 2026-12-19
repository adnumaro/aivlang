import aiv/dict

type Project {
  Project(Int, Int, Int, Int, dict.Dict(Int, Int), dict.Dict(Int, #(Int, Int)))
}

type Receipt {
  Receipt(#(Int, Int, Int, Int, Int, Int, Int, Int), #(Int, Int, Int, Int, Int))
}

fn observe(project: Project, code: Int) -> #(Int, Int, Int, Int, Int) {
  let Project(version, published, score, count, _, _) = project
  #(code, version, published, score, count)
}

fn authorized(project: Project, actor: Int, operation: Int) -> Bool {
  let Project(_, _, _, _, editors, _) = project
  case actor == 1 {
    True -> True
    False -> {
      case operation == 2 || operation == 3 {
        False -> False
        True -> {
          case dict.get(editors, actor) {
            Ok(_) -> True
            Error(_) -> False
          }
        }
      }
    }
  }
}

fn walk(
  nodes: dict.Dict(Int, #(Int, Int)),
  current: Int,
  seen: dict.Dict(Int, Int),
  score: Int,
) -> Result(#(Int, Int), Int) {
  case current {
    0 -> Ok(#(score, dict.size(seen)))
    _ -> {
      case dict.get(seen, current) {
        Ok(_) -> Error(14)
        Error(_) -> {
          case dict.get(nodes, current) {
            Error(_) -> Error(13)
            Ok(#(delta, successor)) ->
              walk(nodes, successor, dict.insert(seen, current, 1), score + delta)
          }
        }
      }
    }
  }
}

fn mutate(
  project: Project,
  operation: Int,
  a: Int,
  b: Int,
  c: Int,
  expected: Int,
) -> Result(Project, Int) {
  let Project(version, published, score, count, editors, nodes) = project
  let next = version + 1
  case expected == version {
    False -> Error(12)
    True -> {
      case operation {
        1 -> {
          let updated = case b {
            1 -> dict.insert(editors, a, 1)
            _ -> dict.delete(editors, a)
          }
          Ok(Project(next, published, score, count, updated, nodes))
        }
        2 -> {
          let updated = dict.insert(nodes, a, #(b, c))
          Ok(Project(next, published, score, count, editors, updated))
        }
        3 -> {
          case dict.get(nodes, a) {
            Error(_) -> Error(13)
            Ok(_) -> {
              let updated = dict.delete(nodes, a)
              Ok(Project(next, published, score, count, editors, updated))
            }
          }
        }
        _ -> {
          case walk(nodes, a, dict.new(), 0) {
            Error(code) -> Error(code)
            Ok(#(total, length)) ->
              Ok(Project(next, next, total, length, editors, nodes))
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
  receipts: dict.Dict(#(Int, Int, Int), Receipt),
  results: List(#(Int, Int, Int, Int, Int)),
) -> List(#(Int, Int, Int, Int, Int)) {
  case events {
    [] -> reverse(results, [])
    [event, ..rest] -> {
      let #(id, actor, request, operation, a, b, c, expected) = event
      let project = case dict.get(projects, id) {
        Ok(existing) -> existing
        Error(_) -> Project(0, 0, 0, 0, dict.new(), dict.new())
      }
      case operation {
        5 -> process(rest, projects, receipts, [observe(project, 0), ..results])
        _ -> {
          case authorized(project, actor, operation) {
            False ->
              process(rest, projects, receipts, [observe(project, 10), ..results])
            True -> {
              let key = #(id, actor, request)
              case dict.get(receipts, key) {
                Ok(Receipt(original, saved)) -> {
                  let output = case original == event {
                    True -> saved
                    False -> observe(project, 11)
                  }
                  process(rest, projects, receipts, [output, ..results])
                }
                Error(_) -> {
                  case mutate(project, operation, a, b, c, expected) {
                    Error(code) ->
                      process(rest, projects, receipts, [observe(project, code), ..results])
                    Ok(updated) -> {
                      let output = observe(updated, 0)
                      let new_projects = dict.insert(projects, id, updated)
                      let new_receipts = dict.insert(receipts, key, Receipt(event, output))
                      process(rest, new_projects, new_receipts, [output, ..results])
                    }
                  }
                }
              }
            }
          }
        }
      }
    }
  }
}

pub fn run(events: List(#(Int, Int, Int, Int, Int, Int, Int, Int))) -> List(#(Int, Int, Int, Int, Int)) {
  process(events, dict.new(), dict.new(), [])
}
