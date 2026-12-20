//! Public calibration for the external observer protocol. Run only a
//! checked Aiv application built here, never a program supplied in JSONL.
mod cases;

use super::fingerprint;
use super::{Fixture, Host, KIT, exchange, output};
use cases::{Case, Error, Expect, History};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::{ChildStderr, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

type Rows = BTreeMap<Vec<u8>, (Vec<u8>, i64, Vec<u8>, String)>;

fn snapshot(f: &mut Fixture) -> Rows {
    let query = format!(
        "SELECT request_id,entity_key,revision,frame,visible FROM aiv_tx_{}.ledger",
        f.ns
    );
    f.admin
        .query(&query, &[])
        .unwrap()
        .iter()
        .map(|r| (r.get(0), (r.get(1), r.get(2), r.get(3), r.get(4))))
        .collect()
}

fn delta(old: &Rows, new: &Rows) -> History {
    if old == new {
        return History::Unchanged;
    }
    if new.len() == old.len() + 1 && old.iter().all(|(id, row)| new.get(id) == Some(row)) {
        let (_, row) = new.iter().find(|(k, _)| !old.contains_key(*k)).unwrap();
        return History::Appended { revision: row.1 };
    }
    History::Changed
}

// Keep reader's token valid. Removing the actor would deny every key and
// would not exercise the record-scoped membership check.
fn set_membership(directory: &mut Value, key: &str, member: bool) -> Result<(), Error> {
    let members = directory
        .get_mut("records")
        .and_then(|records| records.get_mut(key))
        .and_then(|record| record.get_mut("members"))
        .and_then(Value::as_array_mut)
        .ok_or(Error::Inconclusive)?;
    if members.iter().any(|name| name == "reader") == member {
        return Err(Error::Mismatch);
    }
    if member {
        members.push(json!("reader"));
    } else {
        members.retain(|name| name != "reader");
    }
    Ok(())
}

fn activate_membership(
    f: &mut Fixture,
    project: &Path,
    epoch: &mut u64,
    key: &str,
    member: bool,
) -> Result<(), Error> {
    let bytes = fs::read(f.root.path().join("directory")).map_err(|_| Error::Inconclusive)?;
    let mut directory = serde_json::from_slice(&bytes).map_err(|_| Error::Inconclusive)?;
    set_membership(&mut directory, key, member)?;
    let expected = fingerprint(&serde_json::to_vec(&directory).map_err(|_| Error::Inconclusive)?);
    f.replace_directory(&directory);
    f.activate(project, *epoch);
    *epoch += 1;
    // Independently confirm the exact directory the administrator activated.
    let query = format!(
        "SELECT grant_epoch,grant_digest FROM aiv_tx_{}.contract WHERE singleton",
        f.ns
    );
    let row = f
        .admin
        .query_one(&query, &[])
        .map_err(|_| Error::Inconclusive)?;
    if row.get::<_, i64>(0) != *epoch as i64 || row.get::<_, String>(1) != expected {
        return Err(Error::Mismatch);
    }
    Ok(())
}

#[test]
fn membership_changes_only_the_selected_record_and_never_replaces_the_actor() {
    let record = json!({"owner":"alice","members":["sam","reader"],"editors":["bob","cam"],
        "revision":1,"approvals":["bob","cam"]});
    let original = json!({"namespace":"scope","policy":"review","tokens":{"token":"reader"},
        "records":{"a":record,"b":record}});
    let mut directory = original.clone();
    assert_eq!(
        set_membership(&mut directory, "a", true),
        Err(Error::Mismatch)
    );
    assert_eq!(set_membership(&mut directory, "a", false), Ok(()));
    let mut revoked = original.clone();
    revoked["records"]["a"]["members"] = json!(["sam"]);
    assert_eq!(directory, revoked);
    assert_eq!(
        set_membership(&mut directory, "a", false),
        Err(Error::Mismatch)
    );
    assert_eq!(set_membership(&mut directory, "a", true), Ok(()));
    assert_eq!(directory, original);
}

fn events(pipe: ChildStderr) -> Receiver<Vec<u8>> {
    let (write, read) = mpsc::sync_channel(2);
    thread::spawn(move || {
        for line in BufReader::new(pipe).split(b'\n') {
            if write.send(line.unwrap_or_default()).is_err() {
                break;
            }
        }
    });
    read
}

fn start(f: &Fixture, program: &Path) -> (Host, Receiver<Vec<u8>>) {
    let mut child = aivlang::beam_command("escript", &[])
        .arg(program)
        .args(["--postgres", &f.ns, "--port", "0"])
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .env("AIV_TRACE", "1")
        .env("AIV_DATABASE_URL", &f.db)
        .env("AIV_EDITORIAL_KEY", &f.key)
        .env("AIV_IDENTITY_FILE", f.root.path().join("directory"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let logs = events(child.stderr.take().unwrap());
    let mut host = Host {
        child,
        address: String::new(),
    };
    let (send, recv) = mpsc::channel();
    thread::spawn(move || {
        let _ = send.send(BufReader::new(stdout).lines().next());
    });
    let line = recv
        .recv_timeout(Duration::from_secs(60))
        .expect("startup timeout")
        .expect("no startup evidence")
        .unwrap();
    let port: u16 = line
        .strip_prefix("http://127.0.0.1:")
        .unwrap()
        .strip_suffix('/')
        .unwrap()
        .parse()
        .unwrap();
    host.address = format!("127.0.0.1:{port}");
    (host, logs)
}

fn exercise(
    f: &mut Fixture,
    project: &Path,
    epoch: &mut u64,
    host: &Host,
    logs: &Receiver<Vec<u8>>,
    case: &mut Case,
) -> Result<usize, (usize, Error)> {
    let steps = case.steps.len();
    let mut before = snapshot(f);
    assert!(before.is_empty());
    for index in 0..steps {
        let step = &case.steps[index];
        if let Expect::Applied { member } = step.expected {
            let key = step.request["key"]
                .as_str()
                .ok_or((index, Error::Invalid))?;
            activate_membership(f, project, epoch, key, member).map_err(|e| (index, e))?;
            if before != snapshot(f) {
                return Err((index, Error::Mismatch));
            }
            continue;
        }
        let token = match step.actor.as_str() {
            "alice" => f.owner.clone(),
            "bob" => f.editor.clone(),
            "reader" => f.member.clone(),
            _ => return Err((index, Error::Unsupported)),
        };
        let (status, body) = exchange(&host.address, &token, &step.request);
        let trace = logs
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| (index, Error::Inconclusive))?;
        let after = snapshot(f);
        cases::verify(case, index, status, &body, &trace, delta(&before, &after))
            .map_err(|e| (index, e))?;
        if step.expected == Expect::Commit {
            // Validate the actual value even when the supplied case ends at
            // the receipt. The owner probe never reaches the author context.
            let visible = after
                .iter()
                .find(|(k, _)| !before.contains_key(*k))
                .unwrap()
                .1
                .3
                .as_str();
            let status = if step.request["publish"] == true {
                "Published"
            } else {
                step.request["value"]["status"].as_str().unwrap()
            };
            if serde_json::from_str::<Value>(visible).ok() != Some(json!({"status":status})) {
                return Err((index, Error::Mismatch));
            }
            let probes = [
                (cases::owner_probe(index, &step.request), f.owner.clone()),
                (cases::retry(index, step), token),
            ];
            for (probe, credential) in probes {
                let (code, body) = exchange(&host.address, &credential, &probe.request);
                let trace = logs
                    .recv_timeout(Duration::from_secs(5))
                    .map_err(|_| (index, Error::Inconclusive))?;
                case.steps.push(probe);
                let result = cases::verify(
                    case,
                    steps,
                    code,
                    &body,
                    &trace,
                    delta(&after, &snapshot(f)),
                );
                case.steps.pop();
                result.map_err(|e| (index, e))?;
            }
        }
        before = after;
    }
    Ok(before.len())
}

// Standalone protocol exercise. The standard test suite checks the parser
// and mutants without reading an external file. Use just observe for live I/O.
#[test]
#[ignore = "just observe starts a disposable cluster for the observer"]
fn run_cases() {
    let project = Path::new("../../examples/review");
    let path = std::env::var("AIV_OBSERVER_CASES").unwrap();
    let program_sha = std::env::var("AIV_OBSERVER_PROGRAM_SHA").unwrap();
    let case_sha = std::env::var("AIV_OBSERVER_CASE_SHA").unwrap();
    let mut f = Fixture::with_review_role(true);
    let program = f.root.path().join("review.escript");
    let package = if program_sha.is_empty() && case_sha.is_empty() {
        assert_eq!(
            path, "bench/observer/public.jsonl",
            "custom trials require both commitments"
        );
        let copy = f.root.path().join("candidate");
        fs::create_dir_all(copy.join("src")).unwrap();
        for file in ["aiv.toml", "src/review.aivl", "src/domain.aivl"] {
            fs::copy(project.join(file), copy.join(file)).unwrap();
        }
        let built = aivlang::beam_command(KIT, &[])
            .arg("build")
            .arg(&copy)
            .output()
            .unwrap();
        assert!(built.status.success(), "build failed");
        fs::read(copy.join("build/review.escript")).unwrap()
    } else {
        let bytes = fs::read(project.join("build/review.escript")).unwrap();
        assert_eq!(fingerprint(&bytes), program_sha, "wrong service package");
        bytes
    };
    fs::write(&program, &package).unwrap();
    let policy = output(
        aivlang::beam_command(KIT, &[])
            .arg("inspect")
            .arg(project)
            .arg("--json"),
        true,
    );
    let path = Path::new("../..").join(path);
    assert!(fs::metadata(&path).unwrap().len() <= 1_048_576);
    let input = fs::read(path).unwrap();
    if !program_sha.is_empty() || !case_sha.is_empty() {
        assert_eq!(fingerprint(&input), case_sha, "wrong revealed cases");
    }
    let mut cases = cases::parse(&input).expect("invalid observation profile");
    assert!(cases.len() <= 64);
    for case in &cases {
        assert!(case.steps.len() <= 128);
        assert!(
            case.steps
                .iter()
                .all(|s| matches!(s.actor.as_str(), "alice" | "bob" | "reader")
                    && matches!(s.request["key"].as_str(), Some("a" | "b" | "c"))),
            "unsupported actor or record"
        );
    }
    let mut results = Vec::new();
    for case in &mut cases {
        assert!(fs::read(&program).unwrap() == package);
        output(&mut f.cli(project, "deploy"), true);
        f.directory(&policy, 1, &["bob", "cam"], false);
        f.activate(project, 0);
        let mut epoch = 1;
        let (host, logs) = start(&f, &program);
        let observation = exercise(&mut f, project, &mut epoch, &host, &logs, case);
        drop(host);
        assert!(
            matches!(
                logs.recv_timeout(Duration::from_secs(5)),
                Err(mpsc::RecvTimeoutError::Disconnected)
            ),
            "ambiguous evidence"
        );
        let audit = output(
            f.cli(project, "audit")
                .args(["--active", "--deep", "--json"])
                .env("AIV_IDENTITY_FILE", f.root.path().join("directory")),
            true,
        );
        assert_eq!(audit["active_directory_match"], true);
        assert_eq!(audit["storage"]["sql_plaintext"], json!(["status"]));
        assert_eq!(audit["grants"], json!({"epoch":epoch,"enabled":true}));
        let result = match observation {
            Ok(rows) => {
                assert_eq!(audit["history_rows"], rows);
                json!({"case":case.id,"steps":case.steps.len(),"rows":rows,"epoch":epoch,"accepted":true})
            }
            Err((index, error)) => {
                json!({"case":case.id,"step":index,"accepted":false,"error":format!("{error:?}")})
            }
        };
        results.push(result);
        f.admin
            .batch_execute(&format!("DROP SCHEMA aiv_tx_{} CASCADE", f.ns))
            .unwrap();
    }
    let accepted = results.iter().all(|r| r["accepted"] == true);
    println!(
        "{}",
        json!({"ok":accepted,"cases":results,"format":1,
        "kit":fingerprint(&fs::read(KIT).unwrap()),
        "input":fingerprint(&input),
        "program":fingerprint(&package)})
    );
    assert!(accepted, "case mismatch or inconclusive evidence");
}
