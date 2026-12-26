//! Exercise the real transport decoder and Aiv decision together. No database or host hooks.
mod projects;
use serde_json::Value;
#[cfg(feature = "server")]
use serde_json::json;
use std::fs;
use std::process::Command;
#[cfg(feature = "server")]
use std::{io::Write, process::Stdio};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
#[cfg(feature = "server")]
const PRIVATE: &str = "sensitive-token-must-stay-local";

fn booking() -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    for file in ["aiv.toml", "src/domain.aivl", "src/reserve.aivl"] {
        fs::copy(
            format!("../../examples/booking/{file}"),
            dir.path().join(file),
        )
        .unwrap();
    }
    projects::copy("../../examples/booking/contracts".as_ref(), &dir.path().join("contracts"));
    dir
}

fn fixture(domain: &str, body: &str) -> TempDir {
    let dir = booking();
    fs::write(dir.path().join("src/domain.aivl"), domain).unwrap();
    fs::write(dir.path().join("src/reserve.aivl"), body).unwrap();
    dir
}

fn check(dir: &TempDir) -> Result<Value, Value> {
    let out = Command::new(KIT)
        .args(["check", "--json"])
        .arg(dir.path())
        .output()
        .unwrap();
    if out.status.success() {
        Ok(serde_json::from_slice(&out.stdout).unwrap())
    } else {
        Err(serde_json::from_slice(&out.stderr).expect("Expected structured compiler diagnostic"))
    }
}

#[cfg(feature = "server")]
fn probe(dir: &TempDir, frames: &[String]) -> Vec<Value> {
    check(dir).unwrap();
    let build = Command::new(KIT)
        .arg("build")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");
    let mut child = Command::new("escript")
        .arg(dir.path().join("build/reserve.escript"))
        .arg("--transaction")
        .env("ERL_FLAGS", "+S 1:1 +A 1 +SDcpu 1 +SDio 1")
        .env_remove("AIV_DATABASE_URL")
        .env_remove("AIV_TEST_DATABASE_URL")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for line in frames {
        writeln!(input, "{line}").unwrap()
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    for bytes in [&output.stdout, &output.stderr] {
        assert!(
            !String::from_utf8_lossy(bytes).contains(PRIVATE),
            "A value escaped the decision boundary"
        );
    }
    let votes = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| {
            if line.is_empty() {
                Value::Null
            } else {
                serde_json::from_str(line).unwrap()
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        votes.len(),
        frames.len(),
        "One response per request, including failures"
    );
    votes
}

#[cfg(feature = "server")]
fn frame(version: u64, value: &Value, state: &Value) -> String {
    json!({"intent":{"id":"request","key":"r","version":version,"value":value},"state":state})
        .to_string()
}

#[cfg(feature = "server")]
fn reservation(status: &str) -> Value {
    json!({"stage":status,"items":[{"sku":PRIVATE,"units":1},{"sku":"Crème 🍵","units":2}]})
}

#[cfg(feature = "server")]
#[test]
fn positional_vote_types_reach_the_packaged_transaction_without_access_or_web() {
    let rule = r#"main id value Data previous =
  allowed = case previous
    Error(Nil) -> value.n == 1
    Ok(old) -> value.n == old.n + 1
  id != "r" -> Reject("key")
  !allowed -> Reject("order")
  _ -> Commit"#;
    let first = json!({"n":1});
    let second = json!({"n":2});
    let cases = [
        frame(0, &first, &json!({})),
        frame(0, &second, &json!({})),
        frame(1, &second, &first),
        frame(1, &first, &first),
        frame(1, &second, &json!({"n":"1"})),
        frame(1, &second, &first).replace("\"key\":\"r\"", "\"key\":\"s\""),
    ];
    let explicit = rule.replace(
        "id value Data previous",
        "id value Data previous Result(Data,Nil)",
    );
    let dir = fixture("Data(n Int)", rule);
    assert_eq!(
        probe(&dir, &cases),
        [
            json!({"commit":true}),
            json!({"reject":"order"}),
            json!({"commit":true}),
            json!({"reject":"order"}),
            json!({"reject":"invalid_record"}),
            json!({"reject":"key"}),
        ]
    );
    // The host already gives these two types.
    let dir = fixture("Data(n Int)", &explicit);
    assert_eq!(check(&dir).unwrap()["ok"], true);
}

/// The time to write a number grows with the square of its length, so one
/// request with a million digits would hold the service for half a minute.
#[cfg(feature = "server")]
#[test]
fn an_integer_of_a_record_has_as_many_digits_as_the_queue_accepts() {
    let dir = fixture(
        "Data(n Int)",
        "main id value Data previous =\n  id != \"r\" -> Reject(\"key\")\n  _ -> Commit",
    );
    let with = |digits: &str| {
        frame(0, &json!({"n":"HERE"}), &json!({})).replace("\"HERE\"", digits)
    };
    let nines = "9".repeat(2466);
    let commit = json!({"commit":true});
    assert_eq!(
        probe(
            &dir,
            &[
                with(&nines),
                with(&format!("-{nines}")),
                with(&format!("1{nines}")),
                with(&format!("-1{nines}")),
            ]
        ),
        // The host reads a frame as a worker does. A worker answers a number of more than
        // 8,192 bits with a blank frame, before anything checks the types of the record.
        [commit.clone(), commit, Value::Null, Value::Null]
    );
}

#[cfg(feature = "server")]
#[test]
fn booking_votes_follow_the_aiv_rule_and_cannot_replace_the_write() {
    let held = reservation("Held");
    let paid = reservation("Paid");
    let mut changed = paid.clone();
    changed["items"][0]["units"] = json!(2);
    let mut zero = held.clone();
    zero["items"][0]["units"] = json!(0);
    let commit = json!({"commit":true});
    let transition = json!({"reject":"bad_transition"});
    let items = json!({"reject":"bad_items"});
    let votes = probe(
        &booking(),
        &[
            frame(0, &held, &json!({})),
            frame(1, &paid, &held),
            frame(1, &reservation("Cancelled"), &held),
            frame(1, &changed, &held),
            frame(2, &paid, &paid),
            frame(0, &paid, &json!({})),
            frame(0, &zero, &json!({})),
            frame(0, &json!({"stage":"Held","items":[]}), &json!({})),
        ],
    );
    assert_eq!(
        votes,
        [
            commit.clone(),
            commit.clone(),
            commit,
            transition.clone(),
            transition.clone(),
            transition,
            items.clone(),
            items
        ]
    );
}

#[cfg(feature = "server")]
#[test]
fn closed_records_validate_both_sides_before_invoking_the_rule() {
    let held = reservation("Held");
    let paid = reservation("Paid");
    let mut invalid = vec![
        Value::Null,
        json!({}),
        json!([]),
        json!({"stage":"Held"}),
        json!({"stage":"Held","items":{}}),
        json!({"stage":"Held","items":[null]}),
        json!({"stage":"Held","items":[{"sku":PRIVATE}]}),
        json!({"stage":"Held","items":[{"units":1,"renamed":PRIVATE}]}),
    ];
    for stage in [json!("held"), json!("Pending"), json!(1), json!(false)] {
        let mut bad = held.clone();
        bad["stage"] = stage;
        invalid.push(bad);
    }
    for units in [
        json!(false),
        json!("1"),
        json!(1.0),
        json!(1.25),
        Value::Null,
    ] {
        let mut bad = held.clone();
        bad["items"][1]["units"] = units;
        invalid.push(bad);
    }
    let mut extra = held.clone();
    extra["private"] = json!(PRIVATE);
    invalid.push(extra);
    let mut extra = held.clone();
    extra["items"][0]["private"] = json!(PRIVATE);
    invalid.push(extra);
    let mut frames = vec![frame(0, &held, &held), frame(1, &paid, &json!({}))];
    for bad in invalid {
        frames.push(frame(0, &bad, &json!({})));
        frames.push(frame(1, &paid, &bad))
    }
    let good = frame(0, &held, &json!({}));
    let count = frames.len();
    frames.push(good);
    let votes = probe(&booking(), &frames);
    for (i, vote) in votes[..count].iter().enumerate() {
        assert_eq!(vote, &json!({"reject":"invalid_record"}), "frame {i}")
    }
    assert_eq!(votes[count], json!({"commit":true}));
}

#[cfg(feature = "server")]
#[test]
fn malformed_frames_cannot_leak_or_desynchronize_the_next_vote() {
    let frame = frame(0, &reservation("Held"), &json!({}));
    let votes = probe(
        &booking(),
        &[
            frame.replacen("\"id\":\"request\",", "", 1),
            frame.replacen("\"id\":\"request\"", "\"id\":false", 1),
            frame.replacen("\"key\":\"r\"", "\"key\":\"r\",\"extra\":true", 1),
            frame.replacen("\"version\":0", "\"version\":9223372036854775807", 1),
            frame.replacen("\"version\":0", "\"version\":-1", 1),
            frame.replacen("\"version\":0", "\"version\":true", 1),
            frame.replacen("\"key\":\"r\"", "\"key\":2", 1),
            frame.replacen("\"units\":1", "\"units\":1,\"units\":1", 1),
            frame.replacen("\"state\":{}", "\"extra\":1,\"state\":{}", 1),
            frame.replacen("\"state\":{}", "\"previous\":{}", 1),
            format!("{frame} trailing"),
            frame,
        ],
    );
    assert!(votes[..votes.len() - 1].iter().all(Value::is_null));
    assert_eq!(votes.last(), Some(&json!({"commit":true})));
}

#[cfg(feature = "server")]
#[test]
fn nullable_values_lists_enums_and_utf8_are_decoded_without_defaults() {
    let dir = fixture(
        r#"Role = TeamLead | Member
Data(name Result(String, Nil), flags List(List(Bool)), people List(Result(Role, Nil)))"#,
        r#"main key next Data prior =
  next.name == Error(Nil) -> Reject("empty")
  next.name != Ok("水🌱") -> Reject("unicode")
  next.flags != [[True,False],[]] -> Reject("flags")
  next.people != [Ok(TeamLead),Error(Nil)] -> Reject("roles")
  _ -> Commit"#,
    );
    let good = json!({"name":"水🌱","flags":[[true,false],[]],"people":["TeamLead",null]});
    let mut frames = vec![frame(0, &good, &json!({}))];
    for (key, value) in [
        ("name", Value::Null),
        ("name", json!(0)),
        ("flags", json!([[1, false], []])),
        ("flags", json!([true, false])),
        ("people", json!(["team_lead", null])),
    ] {
        let mut bad = good.clone();
        bad[key] = value;
        frames.push(frame(0, &bad, &json!({})));
    }
    let mut missing = good.clone();
    missing.as_object_mut().unwrap().remove("name");
    frames.push(frame(0, &missing, &json!({})));
    let votes = probe(&dir, &frames);
    assert_eq!(votes[0], json!({"commit":true}));
    assert_eq!(votes[1], json!({"reject":"empty"}));
    assert!(
        votes[2..]
            .iter()
            .all(|v| v == &json!({"reject":"invalid_record"}))
    );
}

#[test]
fn transport_requires_the_same_concrete_public_nominal_record() {
    let main = "main key String next Data prior Result(Data,Nil) = Commit";
    for (domain, signature, reason) in [
        (
            "Data(n Int)\nOther(n Int)",
            main.replace("Result(Data", "Result(Other"),
            "same nominal",
        ),
        (
            "Data(n Int)",
            main.replace("key String", "key Int"),
            "same nominal",
        ),
        (
            "Data(n Int)",
            main.replace(",Nil)", ",String)"),
            "same nominal",
        ),
        // A type beside equations belongs to its module, so the host cannot build one.
        (
            "Data(n Int)\nsample = Data(1)",
            main.into(),
            "only its equations build one",
        ),
        (
            "Data(n Result(Result(Int,Nil),Nil))",
            main.into(),
            "ambiguous",
        ),
        ("Data(Int)", main.into(), "named"),
        ("Data = Empty | Full(n Int)", main.into(), "single record"),
        ("Data = A | B", main.into(), "non-empty public record"),
        ("Data(children List(Data))", main.into(), "Recursive"),
        ("Data(n Float)", main.into(), "Int"),
    ] {
        let dir = fixture(domain, &signature);
        if domain.contains("sample") {
            projects::fill(dir.path(), "modules/domain", &["exports=sample"]);
        }
        let err = check(&dir).unwrap_err();
        assert_eq!(err["code"], "D004", "{domain} {err}");
        assert!(err.to_string().contains(reason), "{domain} {err}");
        assert!(!dir.path().join("build").exists());
    }
}

#[cfg(feature = "server")]
#[test]
fn transaction_version_is_bounded_independently_of_domain_integers() {
    let big = frame(0, &reservation("Held"), &json!({})).replacen(
        "\"units\":1",
        "\"units\":184467440737095516160",
        1,
    );
    let at_limit = frame(
        i64::MAX as u64 - 1,
        &reservation("Paid"),
        &reservation("Held"),
    );
    let votes = probe(&booking(), &[big, at_limit]);
    assert_eq!(votes, [json!({"commit":true}), json!({"commit":true})]);
}

#[cfg(feature = "server")]
#[test]
fn pure_text_and_list_operations_link_without_json_imports() {
    let dir = fixture(
        "Data(title String, tags List(String))",
        r#"main key next Data prior =
  title = text.trim(next.title)
  text.length(title) != 3 -> Reject("length")
  text.bytes(title) > 8 -> Reject("bytes")
  !text.matches(title, "^A..$") -> Reject("pattern")
  list.length(next.tags) != 2 -> Reject("tags")
  _ -> Commit"#,
    );
    let more = ["imports+=aiv/list, aiv/text"];
    projects::fill(dir.path(), "modules/reserve", &more);
    let input =
        |title: &str, tags: &[&str]| frame(0, &json!({"title":title,"tags":tags}), &json!({}));
    let tags = ["β", "ñ"];
    let votes = probe(
        &dir,
        &[
            input("  A水🌱  ", &tags),
            input("A🌱", &tags),
            input("A🌱🌱", &tags),
            input("B水🌱", &tags),
            input("ABC", &[]),
            input("ABC", &tags),
        ],
    );
    assert_eq!(
        votes,
        [
            json!({"commit":true}),
            json!({"reject":"length"}),
            json!({"reject":"bytes"}),
            json!({"reject":"pattern"}),
            json!({"reject":"tags"}),
            json!({"commit":true})
        ]
    );
}
