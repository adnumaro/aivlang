import ids.{type ChapterId, type Revision}
import narrative/store

pub type State =
  store.Snapshot

pub type Actor =
  store.Actor

pub type Error =
  store.Error

pub fn run(
  state: State,
  actor: Actor,
  id: ChapterId,
  revision: Revision,
) -> Result(State, Error) {
  case store.prepare(state, actor, id, revision) {
    Error(reason) -> Error(reason)
    Ok(permit) ->
      case store.commit(state, permit) {
        Error(reason) -> Error(reason)
        Ok(#(updated, _published)) -> Ok(updated)
      }
  }
}
