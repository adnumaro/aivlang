import domain

pub fn longest(c: domain.Crate) -> Int {
  case c.length >= c.width && c.length >= c.height, c.width >= c.height {
    True, _ -> c.length
    _, True -> c.width
    _, _ -> c.height
  }
}

pub fn shortest(c: domain.Crate) -> Int {
  case c.length <= c.width && c.length <= c.height, c.width <= c.height {
    True, _ -> c.length
    _, True -> c.width
    _, _ -> c.height
  }
}

pub fn girth(c: domain.Crate) -> Int { 2 * (c.length + c.width + c.height - longest(c)) }
pub fn span(c: domain.Crate) -> Int { longest(c) + girth(c) }
pub fn volume(c: domain.Crate) -> Int { c.length * c.width * c.height }
