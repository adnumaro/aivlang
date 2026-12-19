import ids.{type ChapterId, type Revision}
import narrative/chapter
import projects/access

pub type Actor =
  access.Session

// Single-row model. A production store would load state within a transaction.
pub opaque type Snapshot {
  Snapshot(current: chapter.Reviewed, revoked: Bool, published: Bool)
}

// Bind the operation to the actor and the exact revision authorized.
pub opaque type Permit {
  Permit(actor: Actor, reviewed: chapter.Reviewed)
}

pub type Error {
  NotFound
  Forbidden
  StaleRevision
  AlreadyPublished
}

pub fn snapshot(current: chapter.Reviewed, revoked: Bool) -> Snapshot {
  Snapshot(current, revoked, False)
}

pub fn prepare(
  db: Snapshot,
  actor: Actor,
  id: ChapterId,
  revision: Revision,
) -> Result(Permit, Error) {
  case check(db, actor, id, revision) {
    Ok(Nil) -> Ok(Permit(actor, db.current))
    Error(reason) -> Error(reason)
  }
}

fn check(
  db: Snapshot,
  actor: Actor,
  id: ChapterId,
  revision: Revision,
) -> Result(Nil, Error) {
  let current = db.current
  let allowed = access.can_publish(actor, chapter.project(current), db.revoked)
  case
    chapter.id(current) == id,
    allowed,
    chapter.revision(current) == revision,
    db.published
  {
    False, _, _, _ -> Error(NotFound)
    _, False, _, _ -> Error(Forbidden)
    _, _, False, _ -> Error(StaleRevision)
    _, _, _, True -> Error(AlreadyPublished)
    _, _, _, _ -> Ok(Nil)
  }
}

// Check again to simulate an edit or revocation between the two phases.
// A real service must read, check and write atomically.
pub fn commit(
  db: Snapshot,
  permit: Permit,
) -> Result(#(Snapshot, chapter.Published), Error) {
  let reviewed = permit.reviewed
  case
    check(db, permit.actor, chapter.id(reviewed), chapter.revision(reviewed))
  {
    Error(reason) -> Error(reason)
    Ok(Nil) ->
      case chapter.project(db.current) == chapter.project(reviewed) {
        False -> Error(Forbidden)
        True ->
          Ok(#(Snapshot(..db, published: True), chapter.publish(db.current)))
      }
  }
}
