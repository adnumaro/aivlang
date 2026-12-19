type Event =
  #(Int, Int, Int, Int, Int, Int, Int, Int)

type Observation =
  #(Int, Int, Int, Int, Int)

type Slot(value) {
  Missing
  Found(value)
}

// Each step consumes the low bit of a nonnegative integer key.
type Table(value) {
  Empty
  Branch(Slot(value), Table(value), Table(value))
}

fn lookup(table: Table(value), key: Int) -> Slot(value) {
  case table {
    Empty -> Missing
    Branch(item, even, odd) ->
      case key {
        0 -> item
        _ ->
          case key % 2 {
            0 -> lookup(even, key / 2)
            _ -> lookup(odd, key / 2)
          }
      }
  }
}

fn put(table: Table(value), key: Int, slot: Slot(value)) -> Table(value) {
  let #(item, even, odd) = case table {
    Empty -> #(Missing, Empty, Empty)
    Branch(current, left, right) -> #(current, left, right)
  }
  case key {
    0 -> Branch(slot, even, odd)
    _ ->
      case key % 2 {
        0 -> Branch(item, put(even, key / 2, slot), odd)
        _ -> Branch(item, even, put(odd, key / 2, slot))
      }
  }
}

type Project {
  Project(
    version: Int,
    published: Int,
    score: Int,
    count: Int,
    editors: Table(Bool),
    nodes: Table(#(Int, Int)),
    receipts: Table(#(Event, Observation)),
  )
}

fn observe(project: Project, code: Int) -> Observation {
  #(code, project.version, project.published, project.score, project.count)
}

fn allowed(project: Project, actor: Int, operation: Int) -> Bool {
  case actor {
    1 -> True
    _ ->
      case operation {
        2 | 3 -> lookup(project.editors, actor) == Found(True)
        _ -> False
      }
  }
}

fn walk(
  nodes: Table(#(Int, Int)),
  id: Int,
  seen: Table(Bool),
  score: Int,
  count: Int,
) -> Result(#(Int, Int), Int) {
  case id {
    0 -> Ok(#(score, count))
    _ ->
      case lookup(seen, id) {
        Found(_) -> Error(14)
        Missing ->
          case lookup(nodes, id) {
            Missing -> Error(13)
            Found(#(delta, successor)) ->
              walk(
                nodes,
                successor,
                put(seen, id, Found(True)),
                score + delta,
                count + 1,
              )
          }
      }
  }
}

fn change(project: Project, event: Event) -> Result(Project, Int) {
  let #(_, _, _, operation, a, b, c, expected) = event
  case expected == project.version {
    False -> Error(12)
    True -> {
      let version = project.version + 1
      case operation {
        1 -> {
          let editors = put(project.editors, a, Found(b == 1))
          Ok(Project(..project, version: version, editors: editors))
        }
        2 -> {
          let nodes = put(project.nodes, a, Found(#(b, c)))
          Ok(Project(..project, version: version, nodes: nodes))
        }
        3 ->
          case lookup(project.nodes, a) {
            Missing -> Error(13)
            Found(_) -> {
              let nodes = put(project.nodes, a, Missing)
              Ok(Project(..project, version: version, nodes: nodes))
            }
          }
        4 ->
          case walk(project.nodes, a, Empty, 0, 0) {
            Error(code) -> Error(code)
            Ok(#(score, count)) ->
              Ok(Project(
                ..project,
                version: version,
                published: version,
                score: score,
                count: count,
              ))
          }
        _ -> Error(10)
      }
    }
  }
}

fn mutate(
  projects: Table(Project),
  project: Project,
  event: Event,
) -> #(Table(Project), Observation) {
  let #(id, actor, request, _, _, _, _, _) = event
  // Requests range from 1 to 10000, so each actor has a disjoint range.
  let key = actor * 10001 + request
  case lookup(project.receipts, key) {
    Found(#(original, answer)) ->
      case original == event {
        True -> #(projects, answer)
        False -> #(projects, observe(project, 11))
      }
    Missing ->
      case change(project, event) {
        Error(code) -> #(projects, observe(project, code))
        Ok(updated) -> {
          let answer = observe(updated, 0)
          let receipts = put(updated.receipts, key, Found(#(event, answer)))
          let saved = Project(..updated, receipts: receipts)
          #(put(projects, id, Found(saved)), answer)
        }
      }
  }
}

fn step(projects: Table(Project), event: Event) -> #(Table(Project), Observation) {
  let #(id, actor, _, operation, _, _, _, _) = event
  let project = case lookup(projects, id) {
    Missing -> Project(0, 0, 0, 0, Empty, Empty, Empty)
    Found(existing) -> existing
  }
  case operation {
    5 -> #(projects, observe(project, 0))
    _ ->
      case allowed(project, actor, operation) {
        False -> #(projects, observe(project, 10))
        True -> mutate(projects, project, event)
      }
  }
}

fn reverse(items: List(Observation), acc: List(Observation)) -> List(Observation) {
  case items {
    [] -> acc
    [head, ..tail] -> reverse(tail, [head, ..acc])
  }
}

fn process(
  events: List(Event),
  projects: Table(Project),
  answers: List(Observation),
) -> List(Observation) {
  case events {
    [] -> reverse(answers, [])
    [event, ..rest] -> {
      let #(updated, answer) = step(projects, event)
      process(rest, updated, [answer, ..answers])
    }
  }
}

pub fn run(events: List(#(Int, Int, Int, Int, Int, Int, Int, Int))) -> List(#(Int, Int, Int, Int, Int)) {
  process(events, Empty, [])
}
