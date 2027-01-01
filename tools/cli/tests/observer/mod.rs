//! Public calibration for the external observer protocol. Run only a
//! checked Aiv application built here, never a program supplied in JSONL.
mod binding;
mod cases;
mod policy;
mod target;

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
    activate(f, project, *epoch)?;
    *epoch += 1;
    contract(f, *epoch, &expected)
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
        .env("AIV_KEY_FILE", &f.key)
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

// Retain only explicit command settings from the fixture. The administration
// process must not inherit the case file, operator pins or signing inputs.
fn admin(cmd: &std::process::Command) -> Result<Value, Error> {
    let output = aivlang::beam_command(cmd.get_program().to_str().ok_or(Error::Invalid)?, &[])
        .args(cmd.get_args())
        .envs(
            cmd.get_envs()
                .filter_map(|(k, v)| v.map(|value| (k, value))),
        )
        .output()
        .map_err(|_| Error::Inconclusive)?;
    if !output.status.success() {
        return Err(Error::Inconclusive);
    }
    cases::decode(&output.stdout)
}

fn activate(f: &Fixture, project: &Path, epoch: u64) -> Result<(), Error> {
    if admin(&f.grants(project, epoch))?
        != json!({"ok":true,"namespace":f.ns,"epoch":epoch+1,"enabled":true})
    {
        return Err(Error::Mismatch);
    }
    Ok(())
}

fn contract(f: &mut Fixture, epoch: u64, directory: &str) -> Result<(), Error> {
    let query = format!(
        "SELECT grant_epoch,grant_digest,shape FROM aiv_tx_{}.contract WHERE singleton",
        f.ns
    );
    let row = f
        .admin
        .query_one(&query, &[])
        .map_err(|_| Error::Inconclusive)?;
    // The guarded SQL contract includes the grant protocol. The equality
    // indexes use the original storage shape instead.
    let approved = policy::approved();
    let shape = approved["transaction"]["namespace_shape"].as_str().unwrap();
    let binding = fingerprint(format!("aiv/access grants v1 {shape}").as_bytes());
    let binding = fingerprint(format!("aiv/storage 1 {binding}").as_bytes());
    if row.get::<_, i64>(0) != epoch as i64
        || row.get::<_, String>(1) != directory
        || row.get::<_, String>(2) != binding
    {
        return Err(Error::Mismatch);
    }
    Ok(())
}

#[derive(Clone)]
struct Reply {
    status: u16,
    body: Vec<u8>,
    trace: Vec<u8>,
}

fn http(host: &Host, logs: &Receiver<Vec<u8>>, token: &str, request: &Value) -> Reply {
    // The shared HTTP fixture panics on a broken transport. Keep a failed
    // observation and inspect the ledger even when no response survived.
    let (status, body) =
        std::panic::catch_unwind(|| exchange(&host.address, token, request)).unwrap_or_default();
    let trace = logs
        .recv_timeout(Duration::from_secs(5))
        .unwrap_or_default();
    Reply {
        status,
        body,
        trace,
    }
}

// Store the observable facts even on a failed verdict. Never retain JSON
// documents, bearer tokens, raw identifiers, error text or untrusted events.
fn assess(
    case: &Case,
    index: usize,
    reply: Reply,
    before: &Rows,
    after: &Rows,
    targets: &target::Targets,
) -> (Value, Result<(), Error>) {
    let step = &case.steps[index];
    let request = &step.request;
    let history = delta(before, after);
    let Reply {
        status,
        body,
        trace,
    } = reply;
    let receipt = status == 200
        && request.get("id").is_some()
        && cases::decode(&body).ok()
            == Some(json!({
                "commit":true, "id":request["id"], "key":request["key"],
                "version":request["version"].as_i64().unwrap() + 1
            }));
    let decoded = cases::decode(&body).unwrap_or_default();
    let version = decoded["version"].as_i64();
    let response = if receipt {
        "receipt"
    } else if decoded == json!({"error":"denied"}) {
        "denied"
    } else if decoded["value"].is_object() && decoded["key"] == request["key"] {
        if version == Some(0) {
            "absent"
        } else {
            "value"
        }
    } else {
        "invalid"
    };
    let event = cases::decode(&trace).unwrap_or_default();
    let outcome = event["outcome"].as_str().filter(|s| {
        matches!(
            *s,
            "commit" | "replay" | "read" | "denied" | "reject" | "invalid"
        )
    });
    let matched = targets.matches(before, after, request);
    let mut result = cases::verify(case, index, status, &body, &trace, history);
    if receipt
        && ((step.expected == Expect::Commit || outcome == Some("commit")) && !matched
            || step.expected == Expect::Replay && history != History::Unchanged)
    {
        result = Err(Error::ReceiptConflict);
    }
    if result.is_ok() && step.expected == Expect::Commit {
        let expected = if request["publish"] == true {
            json!("Published")
        } else {
            request["value"]["status"].clone()
        };
        let visible = after
            .iter()
            .find(|(k, _)| !before.contains_key(*k))
            .and_then(|(_, row)| cases::decode(row.3.as_bytes()).ok());
        if !matched || visible != Some(json!({"status":expected})) {
            result = Err(Error::Mismatch);
        }
    }
    let evidence = json!({
        "step":index, "key":request["key"], "status":status, "outcome":outcome,
        "response":response,"version":version,"receipt":receipt, "history":match history {
            History::Unchanged => json!("unchanged"), History::Changed => json!("changed"),
            History::Appended {revision} => json!({"appended":revision})
        }, "target_append":matched,
        "before":before.len(), "after":after.len(), "ok":result.is_ok()
    });
    (evidence, result)
}

fn exercise(
    f: &mut Fixture,
    project: &Path,
    epoch: &mut u64,
    host: &Host,
    logs: &Receiver<Vec<u8>>,
    case: &mut Case,
    observations: &mut Vec<Value>,
) -> Result<Rows, (usize, Error)> {
    let steps = case.steps.len();
    let query = format!("SELECT encode(sealed,'hex') FROM aiv_tx_{}.keys", f.ns);
    let keys: String = f
        .admin
        .query_one(&query, &[])
        .map_err(|_| (0, Error::Inconclusive))?
        .get(0);
    let targets = target::Targets::new(
        &f.ns,
        policy::approved()["transaction"]["namespace_shape"]
            .as_str()
            .unwrap(),
        &f.key,
        &keys,
        case,
    )
    .map_err(|e| (0, e))?;
    let mut before = snapshot(f);
    assert!(before.is_empty());
    for index in 0..steps {
        let step = &case.steps[index];
        if let Expect::Applied { member } = step.expected {
            let key = step.request["key"]
                .as_str()
                .ok_or((index, Error::Invalid))?;
            activate_membership(f, project, epoch, key, member).map_err(|e| (index, e))?;
            let unchanged = before == snapshot(f);
            observations.push(json!({"step":index,"key":key,"ok":unchanged,"epoch":*epoch,
                "member":member,"history_unchanged":unchanged}));
            if !unchanged {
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
        let reply = http(host, logs, &token, &step.request);
        let after = snapshot(f);
        let (evidence, result) = assess(case, index, reply.clone(), &before, &after, &targets);
        observations.push(evidence);
        result.map_err(|e| (index, e))?;
        if step.expected == Expect::Commit {
            // Challenge the observer with the actual receipt and the previous
            // snapshot. This is a counterfactual, never a second service call.
            let (_, omitted) = assess(case, index, reply, &before, &before, &targets);
            if omitted != Err(Error::ReceiptConflict) {
                observations[index]["ok"] = false.into();
                return Err((index, Error::Inconclusive));
            }
            observations[index]["missing_write_rejected"] = true.into();
            // Validate value and replay even if the case ends at the receipt.
            let probes = [
                (
                    "owner",
                    cases::owner_probe(index, &step.request),
                    f.owner.clone(),
                ),
                ("retry", cases::retry(index, step), token),
            ];
            for (name, probe, credential) in probes {
                let reply = http(host, logs, &credential, &probe.request);
                case.steps.push(probe);
                let (evidence, result) = assess(case, steps, reply, &after, &snapshot(f), &targets);
                case.steps.pop();
                observations[index][name] = evidence;
                if result.is_err() {
                    observations[index]["ok"] = false.into();
                }
                result.map_err(|e| (index, e))?;
            }
        }
        before = after;
    }
    Ok(before)
}

// Public calibration and independently pinned observation share every probe.
// The normal test suite exercises evidence controls without opening a socket.
#[test]
#[ignore = "just observe starts a disposable cluster for the observer"]
fn run_cases() {
    let path = std::env::var("AIV_OBSERVER_CASES").unwrap();
    let program_sha = std::env::var("AIV_OBSERVER_PROGRAM_SHA").unwrap();
    let case_sha = std::env::var("AIV_OBSERVER_CASE_SHA").unwrap();
    let run = binding::Run::open(&program_sha, &case_sha);
    let mut f = Fixture::with_review_role(true);
    let project = f.root.path().join("candidate");
    let project = project.as_path();
    let program = f.root.path().join("document.escript");
    let reference = Path::new("../../examples/review");
    let package = if let Some(run) = &run {
        let (kit, ns, bytes) = run.prepare(project);
        f.kit = kit;
        let schema = format!("aiv_tx_{ns}");
        let unused: bool = f
            .admin
            .query_one("SELECT to_regnamespace($1) IS NULL", &[&schema])
            .unwrap()
            .get(0);
        assert!(unused, "expected an unused observer namespace");
        f.key = crate::projects::RootKey::new(&ns);
        f.ns = ns;
        bytes
    } else {
        binding::copy_project(reference, project);
        if program_sha.is_empty() && case_sha.is_empty() {
            assert_eq!(
                path, "bench/observer/public.jsonl",
                "custom trials require both commitments"
            );
            let built = aivlang::beam_command(KIT, &[])
                .arg("build")
                .arg(project)
                .output()
                .unwrap();
            assert!(built.status.success(), "build failed");
            fs::read(project.join("build/document.escript")).unwrap()
        } else {
            assert!(!case_sha.is_empty());
            let bytes = fs::read(reference.join("build/document.escript")).unwrap();
            assert_eq!(fingerprint(&bytes), program_sha, "wrong service package");
            bytes
        }
    };
    fs::write(&program, &package).unwrap();
    let kit = fingerprint(&fs::read(&f.kit).unwrap());
    let policy = admin(
        std::process::Command::new(&f.kit)
            .arg("inspect")
            .arg(project)
            .arg("--json"),
    )
    .expect("inspection failed");
    policy::check(&policy).expect("unapproved access or storage");
    let path = Path::new("../..").join(path);
    assert!(fs::metadata(&path).unwrap().len() <= 1_048_576);
    let input = fs::read(path).unwrap();
    assert!(input.len() <= 1_048_576);
    if !program_sha.is_empty() || !case_sha.is_empty() {
        assert_eq!(fingerprint(&input), case_sha, "wrong revealed cases");
    }
    let mut cases = cases::parse(&input).expect("invalid observation profile");
    assert!(!cases.is_empty() && cases.len() <= 64);
    if let Some(run) = &run {
        run.start(&cases);
    }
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

    let mut report = json!({"format":1, "ok":false, "cases":[],
        "kit":kit, "input":fingerprint(&input), "program":fingerprint(&package),
        "target":{"namespace":f.ns,"project":"review","keys":["a","b","c"]},
        "evaluator":fingerprint(&fs::read(std::env::current_exe().unwrap()).unwrap()),
        "policy":policy});
    if let Some(run) = &run {
        run.bind(&mut report);
    }
    let mut accepted = true;
    for (number, case) in cases.iter_mut().enumerate() {
        if let Some(run) = &run {
            run.verify_target(&f.ns);
        }
        assert_eq!(fingerprint(&fs::read(&f.kit).unwrap()), kit);
        assert!(fs::read(&program).unwrap() == package);
        let deployment = admin(&f.cli(project, "deploy")).expect("deployment failed");
        assert!(
            deployment
                == json!({"ok":true,"namespace":f.ns,"role":"aiv_review","storage_format":1})
        );
        f.directory(&policy, 1, &["bob", "cam"], false);
        let directory = fingerprint(&fs::read(f.root.path().join("directory")).unwrap());
        activate(&f, project, 0).expect("activation failed");
        let mut epoch = 1;
        contract(&mut f, epoch, &directory).expect("wrong initial contract");
        let (mut host, logs) =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| start(&f, &program)))
                .unwrap_or_else(|_| {
                    if let Some(run) = &run {
                        run.save(
                            "discrepancy.json",
                            &json!({"pin":report["pin"],"case":number+1,"error":"Startup"}),
                        );
                    }
                    panic!("observer host failed to start")
                });
        let mut events = Vec::new();
        let observation = exercise(&mut f, project, &mut epoch, &host, &logs, case, &mut events);
        let live = matches!(host.child.try_wait(), Ok(None));
        drop(host);
        let id = if run.is_some() {
            json!(number + 1)
        } else {
            json!(case.id)
        };
        let mut result = json!({"case":id,"steps":case.steps.len(),"epoch":epoch,
            "observations":events,"accepted":false,"audit":false});
        if let Err((index, error)) = observation {
            result["step"] = json!(index);
            result["error"] = json!(format!("{error:?}"));
            // Persist first, before an independent audit or teardown could fail.
            if let Some(run) = &run {
                run.save(
                    "discrepancy.json",
                    &json!({"pin":report["pin"],
                    "target":report["target"],"program":report["program"],
                    "input":report["input"],"result":result}),
                );
            }
        }
        let drained = matches!(
            logs.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        let stopped = snapshot(&mut f);
        let rows = stopped.len();
        let stable = observation.as_ref() == Ok(&stopped);
        result["live"] = json!(live);
        result["stable"] = json!(stable);
        result["drained"] = json!(drained);
        let audited = admin(
            f.cli(project, "audit")
                .args(["--active", "--deep", "--json"])
                .env("AIV_IDENTITY_FILE", f.root.path().join("directory")),
        )
        .and_then(|audit| policy::audit(&audit, &f.ns, epoch, rows))
        .is_ok();
        let pass = live
            && stable
            && snapshot(&mut f) == stopped
            && drained
            && audited
            && events.len() == case.steps.len()
            && fs::read(&program).unwrap() == package
            && fingerprint(&fs::read(&f.kit).unwrap()) == kit;
        result["rows"] = json!(rows);
        result["audit"] = json!(audited);
        result["accepted"] = json!(pass);
        if !pass
            && observation.is_ok()
            && let Some(run) = &run
        {
            run.save(
                "discrepancy.json",
                &json!({"pin":report["pin"],"result":result}),
            );
        }
        report["cases"].as_array_mut().unwrap().push(result);
        accepted &= pass;
        f.admin
            .batch_execute(&format!("DROP SCHEMA aiv_tx_{} CASCADE", f.ns))
            .unwrap();
        if !accepted && run.is_some() {
            break;
        }
    }
    drop(f);
    report["ok"] = json!(accepted && report["cases"].as_array().unwrap().len() == cases.len());
    if let Some(run) = &run {
        run.save("report.json", &report);
    }
    if run.is_some() {
        println!(
            "{}",
            json!({"ok":report["ok"],"pin":report["pin"],
            "REPORT_SHA":fingerprint(&serde_json::to_vec(&report).unwrap())})
        );
    } else {
        println!("{report}");
    }
    assert_eq!(report["ok"], true, "case mismatch or inconclusive evidence");
}

#[test]
fn the_same_receipt_exposes_omissions_substitution_and_false_success() {
    // Replay a public exchange at the real comparison boundary. The service
    // and its encrypted history are independent inputs to this check.
    let mut case = cases::parse(include_bytes!("../../../../bench/observer/public.jsonl"))
        .unwrap()
        .remove(0);
    let targets = target::Targets::new(
        "scope",
        &"a".repeat(64),
        &"0".repeat(64),
        target::SCOPE,
        &case,
    )
    .unwrap();
    let empty = Rows::new();
    let receipt = || Reply {
        status: 200,
        body: br#"{"commit":true,"id":"r1","key":"a","version":1}"#.to_vec(),
        trace: br#"{"event":"transaction","status":200,"outcome":"commit","duration_us":1}"#
            .to_vec(),
    };
    let (missing, verdict) = assess(&case, 2, receipt(), &empty, &empty, &targets);
    assert_eq!(verdict, Err(Error::ReceiptConflict));
    assert_eq!(missing["receipt"], true);
    assert_eq!(missing["history"], "unchanged");
    assert_eq!(missing["target_append"], false);
    assert_eq!(missing["ok"], false);
    let swapped = Rows::from([(
        vec![1; 32],
        (vec![2; 32], 1, vec![3; 32], r#"{"status":"Draft"}"#.into()),
    )]);
    let (wrong, verdict) = assess(&case, 2, receipt(), &empty, &swapped, &targets);
    assert_eq!(verdict, Err(Error::ReceiptConflict));
    assert_eq!(wrong["history"], json!({"appended":1}));
    assert_eq!(wrong["target_append"], false);
    let mut success = receipt();
    success.trace =
        br#"{"event":"transaction","status":403,"outcome":"denied","duration_us":1}"#.to_vec();
    let (denial, verdict) = assess(&case, 1, success, &empty, &empty, &targets);
    assert!(verdict.is_err());
    assert_eq!(denial["outcome"], "denied");
    assert_eq!(denial["ok"], false);
    let lost = Reply {
        status: 0,
        body: vec![],
        trace: vec![],
    };
    let (transport, verdict) = assess(&case, 2, lost, &empty, &swapped, &targets);
    assert_eq!(verdict, Err(Error::Inconclusive));
    assert_eq!(transport["after"], 1);
    assert_eq!(transport["ok"], false);
    case.steps[2].request["value"]["content"] = json!("redacted-marker");
    let (redacted, _) = assess(&case, 2, receipt(), &empty, &empty, &targets);
    for text in ["redacted-marker", "r1", "alice", "First"] {
        assert!(!redacted.to_string().contains(text));
    }
}

#[test]
fn a_replay_cannot_be_authorized_by_another_actor() {
    let line = include_str!("../../../../bench/observer/public.jsonl")
        .lines()
        .next()
        .unwrap();
    let mut input: Value = serde_json::from_str(line).unwrap();
    input["steps"][4]["as"] = json!("bob");
    assert!(cases::parse(&serde_json::to_vec(&input).unwrap()).is_err());
}
