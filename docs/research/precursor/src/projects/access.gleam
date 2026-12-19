import ids.{type ProjectId, ProjectId}

// Only this module can create sessions. Both users are test fixtures.
pub opaque type Session {
  Session(user: Int)
}

pub fn editor() -> Session {
  Session(1)
}

pub fn visitor() -> Session {
  Session(2)
}

// Only the editor of project 10 has permission in this simulation.
pub fn can_publish(actor: Session, project: ProjectId, revoked: Bool) -> Bool {
  actor.user == 1 && project == ProjectId(10) && !revoked
}
