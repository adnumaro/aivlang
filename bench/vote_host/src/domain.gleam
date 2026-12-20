pub type Status { Draft Published }
pub type Document { Document(status: Status, title: String, content: String) }
