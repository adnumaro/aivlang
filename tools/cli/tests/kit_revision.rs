//! Public fixtures recorded before source fingerprints in 0.2.0-dev.15.
//! A fresh approval may bind the same application to a different Kit.
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

const OLD_BASE: &str = "dbe6b658c4fdfe8e2dbc7dda43557bd06c0deab6cdff3d397d10191987a80019";
const OLD_REVISION: &str = "e2373172e5f3f8300bad94b48f61c8f56c0cc518e7d74ccea97d16f2bc5d7398";
const OLD_ARTIFACT: &str = "c431ac7f52b6523ff68a889e519fa4efdc81c3a29a9969eaa4be976e51f03f40";

fn kit(args: &[&str], input: &str, error: Option<&str>) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.success(), error.is_none(), "{args:?} {out:?}");
    if let Some(code) = error {
        assert!(out.stdout.is_empty());
        let diagnostic: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(diagnostic["code"], code);
        diagnostic
    } else {
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

#[test]
fn old_dev15_pins_are_stale_and_fresh_pins_work() {
    let op = "waitlist.offer";
    let project = "../../bench/priority";
    let ticket = kit(&["ticket", op, project], "", None);
    let compose = |base: &str, error| {
        let batch = json!([{"base":base, "operation":op, "body":"0"}]);
        kit(
            &["compose", project, "--allow", op],
            &batch.to_string(),
            error,
        )
    };
    compose(OLD_BASE, Some("C006"));
    let fresh = compose(ticket["base"].as_str().unwrap(), None);
    assert_eq!(fresh["ok"], true);
    assert_eq!(fresh["base"], ticket["base"]);

    let spec = "../../examples/review";
    let preview = kit(&["derive", spec], "", None);
    let approve = |pin: &str, error| kit(&["derive", spec, "--revision", pin], "", error);
    approve(OLD_REVISION, Some("S004"));
    let fresh = approve(preview["revision"].as_str().unwrap(), None);
    assert_eq!(fresh["ok"], true);
    assert_eq!(fresh["revision"], preview["revision"]);
    assert_eq!(fresh["artifact"], preview["artifact"]);
    if ticket["version"] == "0.2.0-dev.15" {
        assert_eq!(fresh["artifact"], OLD_ARTIFACT);
    }
}
