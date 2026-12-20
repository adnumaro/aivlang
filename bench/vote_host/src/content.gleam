import aiv/text
import domain
pub fn main(next: domain.Document) -> Bool {
  next.title != "" && text.nonblank(next.content)
}
