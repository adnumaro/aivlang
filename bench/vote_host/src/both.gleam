import aiv/text
import domain
pub fn main(next: domain.Document) -> Bool {
  text.nonblank(next.title) && text.nonblank(next.content)
}
