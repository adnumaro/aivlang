//! Optional product inputs shared by review and scoped edit snapshots.
//! A fingerprint detects drift against a trusted baseline. It cannot certify approval.
use crate::{Diagnostic, advice};
use std::{io::Read, path::Path};

const MAX_DECISION_BYTES: u64 = 4096;

pub(crate) fn product(path: &Path) -> Result<Option<String>, Diagnostic> {
    Ok(declaration(path)?.map(|(_, revision)| revision))
}

pub(crate) fn declaration(path: &Path) -> Result<Option<(advice::Spec, String)>, Diagnostic> {
    let spec = path.join("product.toml");
    Ok(match spec.symlink_metadata() {
        Ok(meta) if meta.is_file() => Some(advice::load(&spec)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        _ => {
            return Err(Diagnostic::project(
                "D005",
                "Expected a regular product.toml file.",
            ));
        }
    })
}

// A generated service can carry a decision binding without the original
// product text. Only derive --verify checks that binding against approval.
pub(crate) fn decision(path: &Path) -> Result<Option<String>, Diagnostic> {
    let file = path.join("decision.json");
    let invalid = || Diagnostic::project("D005", "Expected a small regular decision.json object.");
    match file.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Ok(meta) if meta.is_file() && meta.len() <= MAX_DECISION_BYTES => {}
        _ => return Err(invalid()),
    }
    let mut bytes = Vec::new();
    std::fs::File::open(file)?
        .take(MAX_DECISION_BYTES + 1)
        .read_to_end(&mut bytes)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| invalid())?;
    if bytes.len() as u64 > MAX_DECISION_BYTES
        || !serde_json::from_slice::<serde_json::Value>(&bytes).is_ok_and(|v| v.is_object())
    {
        return Err(invalid());
    }
    Ok(Some(crate::runtime::shape_id(text)))
}
