import ids.{ChapterId, ProjectId, Revision}
import narrative/chapter
import narrative/store
import projects/access
import web

// In-memory setup and tests. Each let assert checks one expectation.
pub fn main() {
  let id = ChapterId(42)
  let v7 = Revision(7)
  let project = ProjectId(10)
  let editor = access.editor()
  let reviewed = chapter.review(chapter.draft(project, id, v7))
  let db = store.snapshot(reviewed, False)

  let assert Ok(updated) = web.post(db, editor, id, v7)
  let assert Error(store.AlreadyPublished) = web.post(updated, editor, id, v7)
  let assert Error(store.Forbidden) = web.post(db, access.visitor(), id, v7)
  let assert Error(store.NotFound) = web.post(db, editor, ChapterId(900), v7)
  let assert Error(store.StaleRevision) = web.post(db, editor, id, Revision(6))

  let assert Ok(permit) = store.prepare(db, editor, id, v7)
  let revoked = store.snapshot(reviewed, True)
  let assert Error(store.Forbidden) = store.commit(revoked, permit)
  let edited = chapter.review(chapter.draft(project, id, Revision(8)))
  let assert Error(store.StaleRevision) =
    store.commit(store.snapshot(edited, False), permit)
  let other = chapter.review(chapter.draft(ProjectId(11), id, v7))
  let assert Error(store.Forbidden) =
    store.commit(store.snapshot(other, False), permit)
  let assert Error(store.AlreadyPublished) = store.commit(updated, permit)
  Nil
}
