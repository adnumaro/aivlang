import ids.{type ChapterId, type Revision}
import narrative/publish

// Minimal adapter. The caller supplies an authenticated session.
pub fn post(
  state: publish.State,
  actor: publish.Actor,
  id: ChapterId,
  revision: Revision,
) -> Result(publish.State, publish.Error) {
  publish.run(state, actor, id, revision)
}
