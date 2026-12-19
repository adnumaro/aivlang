import ids.{type ChapterId, type ProjectId, type Revision}

pub opaque type Draft {
  Draft(project: ProjectId, id: ChapterId, revision: Revision)
}

pub opaque type Reviewed {
  Reviewed(draft: Draft)
}

pub opaque type Published {
  Published(chapter: Reviewed)
}

pub fn draft(project: ProjectId, id: ChapterId, revision: Revision) -> Draft {
  Draft(project, id, revision)
}

// The example starts after editorial review. Only the test setup creates the data.
pub fn review(draft: Draft) -> Reviewed {
  Reviewed(draft)
}

pub fn publish(chapter: Reviewed) -> Published {
  Published(chapter)
}

pub fn project(chapter: Reviewed) -> ProjectId {
  chapter.draft.project
}

pub fn id(chapter: Reviewed) -> ChapterId {
  chapter.draft.id
}

pub fn revision(chapter: Reviewed) -> Revision {
  chapter.draft.revision
}
