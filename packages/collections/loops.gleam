// The loops behind the forms of the language. The checker reads the public functions, so a
// form has a type like any call. No program contains this module. The Kit copies the loop of
// each use into the module that uses it and writes the named function in the place of `f`.
// Every call to itself is the last one, so a long list takes no stack on any target.
pub fn map(list: List(a), f: fn(a, Int) -> b) -> List(b) {
  map_loop(list, f, 0, [])
}

fn map_loop(list, f, at, done) {
  case list {
    [] -> reverse(done, [])
    [first, ..rest] -> map_loop(rest, f, at + 1, [f(first, at), ..done])
  }
}

pub fn filter(list: List(a), f: fn(a, Int) -> Bool) -> List(a) {
  filter_loop(list, f, 0, [])
}

fn filter_loop(list, f, at, done) {
  case list {
    [] -> reverse(done, [])
    [first, ..rest] ->
      case f(first, at) {
        True -> filter_loop(rest, f, at + 1, [first, ..done])
        False -> filter_loop(rest, f, at + 1, done)
      }
  }
}

pub fn all(list: List(a), f: fn(a, Int) -> Bool) -> Bool {
  all_loop(list, f, 0)
}

fn all_loop(list, f, at) {
  case list {
    [] -> True
    [first, ..rest] ->
      case f(first, at) {
        True -> all_loop(rest, f, at + 1)
        False -> False
      }
  }
}

pub fn any(list: List(a), f: fn(a, Int) -> Bool) -> Bool {
  any_loop(list, f, 0)
}

fn any_loop(list, f, at) {
  case list {
    [] -> False
    [first, ..rest] ->
      case f(first, at) {
        True -> True
        False -> any_loop(rest, f, at + 1)
      }
  }
}

pub fn find(list: List(a), f: fn(a, Int) -> Bool) -> Result(a, Nil) {
  find_loop(list, f, 0)
}

fn find_loop(list, f, at) {
  case list {
    [] -> Error(Nil)
    [first, ..rest] ->
      case f(first, at) {
        True -> Ok(first)
        False -> find_loop(rest, f, at + 1)
      }
  }
}

pub fn fold(list: List(a), start: b, f: fn(b, a, Int) -> b) -> b {
  fold_loop(list, f, 0, start)
}

fn fold_loop(list, f, at, done) {
  case list {
    [] -> done
    [first, ..rest] -> fold_loop(rest, f, at + 1, f(done, first, at))
  }
}

/// `[..list, ..rest]`. Turning the list around twice puts it before the rest, and only `list`
/// is copied.
pub fn join(list: List(a), rest: List(a)) -> List(a) {
  reverse(reverse(list, []), rest)
}

fn reverse(list, done) {
  case list {
    [] -> done
    [first, ..rest] -> reverse(rest, [first, ..done])
  }
}
