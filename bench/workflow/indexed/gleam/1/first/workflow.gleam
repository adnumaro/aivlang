import aiv/dict

type Event = #(Int, Int, Int, Int, Int, Int, Int, Int)

type Observation = #(Int, Int, Int, Int, Int)

type Project {
  Project(
    version: Int,
    editors: dict.Dict(Int, Int),
    nodes: dict.Dict(Int, #(Int, Int)),
    published: Int,
    score: Int,
    count: Int,
  )
}

type History = dict.Dict(#(Int, Int, Int), #(Event, Observation))

pub fn run(
  events: List(#(Int, Int, Int, Int, Int, Int, Int, Int)),
) -> List(#(Int, Int, Int, Int, Int)) {
  process(events, dict.new(), dict.new(), [])
}

fn reverse(xs: List(Observation), acc: List(Observation)) -> List(Observation) {
  case xs {
    [] -> acc
    [x, ..rest] -> reverse(rest, [x, ..acc])
  }
}

fn observe(p: Project, code: Int) -> Observation {
  #(code, p.version, p.published, p.score, p.count)
}

fn process(
  events: List(Event),
  projects: dict.Dict(Int, Project),
  history: History,
  results: List(Observation),
) -> List(Observation) {
  case events {
    [] -> reverse(results, [])
    [event, ..rest] -> {
      let #(id, actor, request, _, _, _, _, _) = event
      let p = case dict.get(projects, id) {
        Ok(project) -> project
        Error(_) -> Project(0, dict.new(), dict.new(), 0, 0, 0)
      }
      let key = #(id, actor, request)
      case dispatch(p, event, key, history) {
        Error(result) -> process(rest, projects, history, [result, ..results])
        Ok(next) -> {
          let result = observe(next, 0)
          process(
            rest,
            dict.insert(projects, id, next),
            dict.insert(history, key, #(event, result)),
            [result, ..results],
          )
        }
      }
    }
  }
}

// Only fresh successful mutations need a commit. All other events already
// have a complete observation, including reads and historical replies.
fn dispatch(
  p: Project,
  event: Event,
  key: #(Int, Int, Int),
  history: History,
) -> Result(Project, Observation) {
  let #(_, actor, _, op, a, b, c, expected) = event
  let allowed = case op {
    2 | 3 -> actor == 1 || dict.get(p.editors, actor) == Ok(1)
    _ -> actor == 1
  }
  case op, allowed {
    5, _ -> Error(observe(p, 0))
    _, False -> Error(observe(p, 10))
    _, True -> {
      case dict.get(history, key) {
        Ok(#(previous, original)) -> {
          case previous == event {
            True -> Error(original)
            False -> Error(observe(p, 11))
          }
        }
        Error(_) -> {
          case expected == p.version {
            False -> Error(observe(p, 12))
            True -> mutate(p, op, a, b, c)
          }
        }
      }
    }
  }
}

fn mutate(
  p: Project,
  op: Int,
  a: Int,
  b: Int,
  c: Int,
) -> Result(Project, Observation) {
  let version = p.version + 1
  case op {
    1 -> {
      let editors = case b {
        1 -> dict.insert(p.editors, a, 1)
        _ -> dict.delete(p.editors, a)
      }
      Ok(Project(..p, version: version, editors: editors))
    }
    2 -> {
      let nodes = dict.insert(p.nodes, a, #(b, c))
      Ok(Project(..p, version: version, nodes: nodes))
    }
    3 -> {
      case dict.get(p.nodes, a) {
        Error(_) -> Error(observe(p, 13))
        Ok(_) -> {
          let nodes = dict.delete(p.nodes, a)
          Ok(Project(..p, version: version, nodes: nodes))
        }
      }
    }
    _ -> {
      case walk(p.nodes, a, dict.new(), 0) {
        Error(code) -> Error(observe(p, code))
        Ok(#(score, count)) -> {
          Ok(Project(..p, version: version, published: version, score: score, count: count))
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
            Ok(#(delta, successor)) -> {
              walk(nodes, successor, dict.insert(seen, current, 1), score + delta)
            }
          }
        }
      }
    }
  }
}
