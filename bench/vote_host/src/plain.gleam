import domain
pub fn main(next: domain.Document) -> Bool {
  next.title != "" && next.content != ""
}
