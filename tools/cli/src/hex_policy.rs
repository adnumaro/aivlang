//! Release advisories for the Kit's pinned, dependency-free external packages.
//! Local archive integrity, allowed exports and type checks apply in every mode.

use aiv_transition::show::{self, Name};
use crate::Diagnostic;
use serde_json::{Value, json};
use std::io::Read;
use std::process::{Command, Stdio};

const LIMIT: usize = 1 << 20;
const MAX_IDS: usize = 16;

pub(crate) fn check(
    name: &str,
    version: &str,
    checksum: &str,
    mode: &str,
) -> Result<Value, Diagnostic> {
    // A unit test never asks the registry. Whether it answers, and how fast, is not ours.
    #[cfg(test)]
    let mode = if matches!(mode, "strict" | "warn") { "skip" } else { mode };
    check_with(name, version, checksum, mode, fetch)
}

// Keep validation silent. Machine-only commands such as evidence must never
// forward advisory identifiers or package names to a second output stream.
pub(crate) fn announce(rows: &[Value]) {
    for row in rows {
        for line in messages(row) {
            show::warn(Name(&line).into());
        }
    }
}

fn messages(row: &Value) -> Vec<String> {
    let name = row["name"].as_str().unwrap_or_default();
    let version = row["version"].as_str().unwrap_or_default();
    let label = format!("{name}@{version}");
    let mut messages = Vec::new();
    if let Some(count) = row["count"].as_u64().filter(|n| *n > 0) {
        let ids = row["advisories"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        messages.push(format!(
            "DANGER {label} has {count} Hex security advisory entries ({ids})"
        ));
    }
    if row["retired"] == true {
        messages.push(format!("WARNING {label} retired by Hex"));
    }
    match row["status"].as_str() {
        Some("skipped") => messages.push(format!(
            "WARNING {label} Hex advisory check skipped. Release unverified."
        )),
        Some("unknown") => messages.push(format!(
            "WARNING {label} Hex metadata unavailable or incomplete. Release unverified."
        )),
        _ => {}
    }
    messages
}

fn fetch(url: &str) -> Option<Vec<u8>> {
    let mut child = Command::new("curl")
        .env_clear()
        .args([
            "-q",
            "--proto",
            "=https",
            "--silent",
            "--fail",
            "--connect-timeout",
            "4",
            "--max-time",
            "10",
            "--max-filesize",
            &LIMIT.to_string(),
            "--header",
            "Accept: application/json",
            "--write-out",
            "%{http_code}",
            "--url",
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    // Older curl versions cannot bound a chunked body with --max-filesize alone.
    let mut body = Vec::new();
    let result = child
        .stdout
        .take()?
        .take((LIMIT + 4) as u64)
        .read_to_end(&mut body);
    if result.is_err() || body.len() > LIMIT + 3 {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    // Never follow redirects. curl --fail alone would accept a 3xx.
    if !child.wait().ok()?.success() || !body.ends_with(b"200") {
        return None;
    }
    body.truncate(body.len() - 3);
    Some(body)
}

fn valid_pin(name: &str, version: &str, checksum: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.len() <= 64
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        && version.len() <= 32
        && version.split('.').count() == 3
        && version.split('.').all(|s| {
            !s.is_empty()
                && (s == "0" || !s.starts_with('0'))
                && s.bytes().all(|c| c.is_ascii_digit())
        })
        && checksum.len() == 64
        && checksum
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

fn advisory_id(value: &Value) -> &str {
    value
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| {
            (1..=96).contains(&id.len())
                && id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
        })
        .unwrap_or("unidentified")
}

fn check_with(
    name: &str,
    version: &str,
    checksum: &str,
    mode: &str,
    fetch_release: impl FnOnce(&str) -> Option<Vec<u8>>,
) -> Result<Value, Diagnostic> {
    if !matches!(mode, "strict" | "warn" | "skip") || !valid_pin(name, version, checksum) {
        return Err(Diagnostic::project(
            "X101",
            "Invalid Hex release pin or policy (strict, warn, skip).",
        ));
    }
    let package_url = format!("https://hex.pm/api/packages/{name}");
    let release_url = format!("{package_url}/releases/{version}");
    let label = format!("{name}@{version}");
    let mut report = json!({
        "name": name, "version": version, "policy": mode, "status": "unknown",
        "count": null, "advisories": null, "retired": null
    });

    if mode == "skip" {
        report["status"] = json!("skipped");
        return Ok(report);
    }

    let release: Value = fetch_release(&release_url)
        .filter(|data| data.len() <= LIMIT)
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or(Value::Null);

    // Check pins even if the advisory fields are absent. A warning can never
    // authorize a different release or add an unaudited runtime dependency.
    let mut complete = true;
    for (field, expected) in [
        (release.get("package_url"), package_url.as_str()),
        (release.get("url"), release_url.as_str()),
        (release.get("version"), version),
        (release.get("checksum"), checksum),
        (release.pointer("/meta/app"), name),
    ] {
        match field {
            Some(actual) if actual != expected => {
                return Err(Diagnostic::project(
                    "X102",
                    format!("{label} Hex release identity or checksum mismatch."),
                ));
            }
            None => complete = false,
            _ => {}
        }
    }

    if let Some(deps) = release.get("requirements").and_then(Value::as_object) {
        if deps
            .values()
            .any(|d| d.get("optional") != Some(&Value::Bool(true)))
        {
            return Err(Diagnostic::project(
                "X102",
                format!("{label} requires an unaudited dependency or has invalid requirements."),
            ));
        }
    } else {
        complete = false;
    }

    let advisories = release.get("security_advisories").and_then(Value::as_array);
    let retired = match release.get("retirement") {
        Some(Value::Null) => Some(false),
        Some(Value::Object(_)) => Some(true),
        _ => None,
    };
    if let Some(entries) = advisories {
        let ids: Vec<_> = entries.iter().take(MAX_IDS).map(advisory_id).collect();
        report["count"] = json!(entries.len());
        report["advisories"] = json!(ids);
    }
    report["retired"] = json!(retired);
    let flagged = retired == Some(true) || advisories.is_some_and(|entries| !entries.is_empty());
    complete &= advisories.is_some() && retired.is_some();
    if complete {
        report["status"] = json!(if flagged { "flagged" } else { "clear" });
    }
    if mode == "strict" && (flagged || !complete) {
        let code = if flagged { "X104" } else { "X103" };
        return Err(Diagnostic::project(code, messages(&report).join(". ")));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "d965b1477e3265351fa10f545c318b057254873bee9b86b26e9ed5c474483c75";
    const URL: &str = "https://hex.pm/api/packages/decimal/releases/3.2.1";

    fn metadata() -> Value {
        json!({
            "package_url": "https://hex.pm/api/packages/decimal", "url": URL,
            "version": "3.2.1", "checksum": SHA,
            "meta": {"app":"decimal", "elixir":"~> 1.12", "build_tools":["mix"]},
            "requirements": {}, "retirement": null, "security_advisories": []
        })
    }

    fn verify(mode: &str, data: &Value) -> Result<Value, Diagnostic> {
        check_with("decimal", "3.2.1", SHA, mode, |url| {
            assert_eq!(url, URL);
            Some(data.to_string().into_bytes())
        })
    }

    #[test]
    fn only_a_complete_release_can_be_clear() {
        let mut data = metadata();
        data["requirements"] =
            json!({"jason":{"app":"jason","optional":true,"requirement":"~> 1.0"}});
        let report = verify("strict", &data).unwrap();
        assert_eq!(report["policy"], "strict");
        assert!(messages(&report).is_empty());
        assert_eq!(report["status"], "clear");
        assert_eq!(report["count"], 0);
        assert_eq!(report["retired"], false);
        for field in [
            "meta",
            "requirements",
            "retirement",
            "security_advisories",
            "version",
            "checksum",
            "package_url",
            "url",
        ] {
            let mut partial = data.clone();
            partial.as_object_mut().unwrap().remove(field);
            assert_eq!(verify("strict", &partial).unwrap_err().code, "X103");
            assert_eq!(verify("warn", &partial).unwrap()["status"], "unknown");
        }
    }

    #[test]
    fn identity_integrity_and_required_dependencies_are_mandatory_even_in_warn() {
        for (field, value) in [
            ("meta", json!({"app":"different"})),
            ("package_url", json!("https://hex.pm/api/packages/another")),
            (
                "url",
                json!("https://hex.pm/api/packages/decimal/releases/3.2.0"),
            ),
            ("version", json!("3.2.0")),
            ("checksum", json!("0".repeat(64))),
            (
                "requirements",
                json!({"decimal":{"app":"decimal","optional":false,"requirement":"~> 3.0"}}),
            ),
            ("requirements", json!({"decimal":{"optional":"true"}})),
        ] {
            let mut data = metadata();
            data[field] = value;
            data.as_object_mut().unwrap().remove("security_advisories");
            for mode in ["strict", "warn"] {
                assert_eq!(verify(mode, &data).unwrap_err().code, "X102");
            }
        }
    }

    #[test]
    fn reports_retirement_and_advisories_without_echoing_remote_messages() {
        let mut data = metadata();
        data["retirement"] = json!({"reason":"security","message":"private"});
        assert_eq!(verify("strict", &data).unwrap_err().code, "X104");
        let retired = verify("warn", &data).unwrap();
        assert_eq!(retired["status"], "flagged");
        assert_eq!(retired["retired"], true);
        data["security_advisories"] = json!([
            {"id":"GHSA-rhv4-8758-jx7v","summary":"private"},
            {"id":"\nprivate"}, {"id":"x".repeat(97)}, {}
        ]);
        let error = verify("strict", &data).unwrap_err();
        assert_eq!(error.code, "X104");
        assert!(error.message.contains("DANGER") && error.message.contains("WARNING"));
        assert!(!error.message.contains("private"));
        let report = verify("warn", &data).unwrap();
        assert!(messages(&report)[0].starts_with("DANGER"));
        assert!(messages(&report)[1].starts_with("WARNING"));
        assert_eq!(report["count"], 4);
        assert_eq!(
            report["advisories"],
            json!([
                "GHSA-rhv4-8758-jx7v",
                "unidentified",
                "unidentified",
                "unidentified"
            ])
        );
        assert!(!report.to_string().contains("private"));
        data["retirement"] = Value::Null;
        data["security_advisories"] = json!(vec![json!({"id":"GHSA-1234"}); MAX_IDS + 1]);
        assert_eq!(verify("strict", &data).unwrap_err().code, "X104");
        let report = verify("warn", &data).unwrap();
        assert_eq!(report["count"], MAX_IDS + 1);
        assert_eq!(report["advisories"].as_array().unwrap().len(), MAX_IDS);
    }

    #[test]
    fn unverified_responses_never_claim_zero_findings() {
        for data in [
            None,
            Some(b"not JSON".to_vec()),
            Some(vec![b' '; LIMIT + 1]),
        ] {
            let run = |mode| check_with("decimal", "3.2.1", SHA, mode, |_| data.clone());
            assert_eq!(run("strict").unwrap_err().code, "X103");
            let report = run("warn").unwrap();
            assert_eq!(report["status"], "unknown");
            assert!(messages(&report)[0].contains("unverified"));
            assert!(report["count"].is_null() && report["retired"].is_null());
        }
        let report = check_with("decimal", "3.2.1", SHA, "skip", |_| {
            panic!("unexpected fetch")
        })
        .unwrap();
        assert_eq!(report["status"], "skipped");
        assert!(messages(&report)[0].contains("skipped"));
        assert!(report["count"].is_null());
    }

    #[test]
    fn invalid_pins_and_policies_fail_before_any_network_call() {
        for (name, version, checksum, mode) in [
            ("../package", "3.2.1", SHA, "strict"),
            ("decimal", "3.2.1?x", SHA, "warn"),
            ("decimal", "3.2.1", "short", "skip"),
            ("decimal", "3.2.1", SHA, "optional"),
        ] {
            let error = check_with(name, version, checksum, mode, |_| {
                panic!("unexpected fetch")
            })
            .unwrap_err();
            assert_eq!(error.code, "X101");
        }
    }

    #[test]
    #[ignore = "queries live release metadata over HTTPS without downloading packages"]
    fn live_hex_metadata() {
        for (name, version, checksum) in [
            ("decimal", "3.2.1", SHA),
            (
                "gleam_stdlib",
                "0.65.0",
                "7c69c71d8c493ae11a5184828a77110eb05a7786ebf8b25b36a72f879c3ee107",
            ),
            (
                "decimal",
                "2.0.0",
                "34666e9c55dea81013e77d9d87370fe6cb6291d1ef32f46a1600230b1d44f577",
            ),
        ] {
            let report = check(name, version, checksum, "warn").unwrap();
            announce(std::slice::from_ref(&report));
            show::json_error(&report);
            assert!(matches!(
                report["status"].as_str(),
                Some("flagged" | "clear")
            ));
            if version == "2.0.0" {
                assert!(report["count"].as_u64().unwrap() > 0);
            }
        }
    }
}
