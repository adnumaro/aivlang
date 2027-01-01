//! Observe the receiver independently of both competing dispatch processes.
//! Only the Aiv oracle decides which chapter belongs in each inbox.
use super::*;

const ORACLE: &str = include_str!("concurrent.aivl");
const READERS: [&str; 4] = ["ash", "bea", "cy", "dee"];
const CHAPTERS: [&str; 3] = ["k", "east", "west"];

fn chapters(fx: &Followers) {
    // Reuse the protected fixture's actual principals and token commitments.
    let f = &fx.f;
    let file = f.project.path().join("actors.json");
    let mut directory: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let grant = directory["records"]["k"].clone();
    directory["records"]["west"] = grant.clone();
    directory["records"]["east"] = grant;
    directory["records"]["east"]["revision"] = json!(2);
    let pending = file.with_extension("pending");
    let writer = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&pending)
        .unwrap();
    serde_json::to_writer(writer, &directory).unwrap();
    fs::rename(pending, &file).unwrap();
    let mut grants = f.cmd("grants");
    grants
        .args(["--expect", "1"])
        .env("AIV_IDENTITY_FILE", file)
        .env_remove("AIV_DISPATCH_KEY");
    f.ok(grants);
    // The same text once more would be no change, and editors would still have the first number.
    for (chapter, version) in [("east", 0), ("east", 1), ("west", 0)] {
        let draft = json!({"id":format!("save-{chapter}-{version}"),"key":chapter,"version":version,
                           "value":{"status":"Draft","text":format!("{MARK} {version}")}});
        assert_eq!(fx.write(&fx.owner, draft)["commit"], true);
    }
}

fn publish(fx: &Followers, chapter: &str, version: u64) {
    let request =
        json!({"id":format!("issue-{chapter}"),"key":chapter,"version":version,"publish":true});
    assert_eq!(fx.write(&fx.editor, request)["commit"], true);
}

// Collect the sealed publications directly from PostgreSQL. Readback uses
// the storage codec and the original frame bytes, never the inbox or CLI
// receipts, to supply independent publication and recipient references.
fn references(fx: &Followers) -> Value {
    let f = &fx.f;
    let mut inspect = f.cmd("inspect");
    inspect.arg("--json");
    let info: Value = serde_json::from_slice(&f.ok(inspect).stdout).unwrap();
    let sql = format!(
        "SELECT jsonb_build_array(encode(request_id,'hex'),encode(entity_key,'hex'),revision,encode(frame,'hex'))
         FROM aiv_tx_{}.ledger WHERE visible::jsonb->>'status'='Published'", f.ns
    );
    let ledger: Vec<Value> = f
        .owner()
        .query(&sql, &[])
        .unwrap()
        .iter()
        .map(|row| row.get(0))
        .collect();
    let readers = READERS
        .into_iter()
        .map(|label| (label.to_owned(), json!(fx.identity(label))))
        .collect::<serde_json::Map<_, _>>();
    let keys = format!("SELECT jsonb_build_array(encode(mark,'hex'),encode(sealed,'hex')) FROM aiv_tx_{}.keys", f.ns);
    let keys: Value = f.owner().query_one(&keys, &[]).unwrap().get(0);
    let input = json!({"ns":f.ns,"shape":info["transaction"]["namespace_shape"],"keys":keys,"ledger":ledger,"readers":readers,
        "requests":{"k":"r2","east":"issue-east","west":"issue-west"}});
    let mut host = aivlang::beam_command("escript", &[]);
    host.arg("tests/dispatch/followers/readback.escript")
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .env("AIV_KEY_FILE", &f.key)
        .env("AIV_FOLLOWERS_KEY", &f.dispatch_key);
    let result = fx.input(host, &input.to_string(), &[], true);
    assert_eq!(result["events"].as_object().unwrap().len(), CHAPTERS.len());
    result
}

// Keep xmin too. A replacement with identical contents would otherwise
// pass a count check, even after losing every previously accepted row.
fn snapshot(f: &Fixture) -> Vec<Value> {
    let sql = format!(
        "SELECT jsonb_build_object('chapter',encode(chapter,'hex'),'reader',encode(recipient,'hex'),
         'publication',encode(publication,'hex'),'revision',revision,'proof',encode(proof,'hex'),'xmin',xmin::text)
         FROM aiv_followers_{}.inbox ORDER BY chapter,recipient",f.ns
    );
    f.owner()
        .query(&sql, &[])
        .unwrap()
        .iter()
        .map(|row| row.get(0))
        .collect()
}

fn cells(fx: &Followers, refs: &Value, rows: &[Value]) -> Value {
    let mut observed = json!({});
    for chapter in CHAPTERS {
        for label in READERS {
            let matching: Vec<_> = rows
                .iter()
                .filter(|row| {
                    row["chapter"] == refs["events"][chapter]["chapter"]
                        && row["reader"] == refs["readers"][label]
                })
                .collect();
            let receipt = fx.at("receipt", label, chapter);
            let mut cell = json!({"copies":matching.len(),"receipt":receipt});
            if let Some(row) = matching.first() {
                cell["publication"] = row["publication"].clone();
                cell["revision"] = row["revision"].clone();
            }
            observed[chapter][label] = cell;
        }
    }
    observed
}

// The swapped copy preserves all counts and revisions, including the
// agreement between the SQL row and what the reader actually received.
fn controls(cells: &Value) -> Value {
    let mut swapped = cells.clone();
    swapped["k"]["ash"] = cells["west"]["cy"].clone();
    swapped["west"]["cy"] = cells["k"]["ash"].clone();
    let mut leaked = cells.clone();
    leaked["east"]["bea"]["receipt"] = cells["east"]["ash"]["receipt"].clone();
    let mut duplicate = cells.clone();
    duplicate["east"]["dee"]["copies"] = json!(2);
    let mut missing = cells.clone();
    missing["west"]["cy"] = cells["west"]["ash"].clone();
    json!({"swapped":swapped,"duplicate":duplicate,"missing":missing,"leaked":leaked})
}

fn pause_inserts<'a>(f: &Fixture, db: &'a mut Client) -> (postgres::Transaction<'a>, String) {
    let inbox = format!("aiv_followers_{}.inbox", f.ns);
    let mut tx = db.transaction().unwrap();
    tx.batch_execute(&format!("LOCK TABLE {inbox} IN SHARE MODE"))
        .unwrap();
    let waiting = format!(
        "relation='{inbox}'::regclass AND mode='RowExclusiveLock' AND pg_backend_pid()=ANY(pg_blocking_pids(pid))"
    );
    (tx, waiting)
}

fn disconnect(fx: &Followers) {
    let f = &fx.f;
    thread::scope(|s| {
        let mut db = f.owner();
        let (mut tx, waiting) = pause_inserts(f, &mut db);
        let attempt = s.spawn(|| f.exec(fx.command("deliver"), false));
        let writer = blocked(&mut tx, &waiting);
        // Disable new connections independently of the already live writer.
        f.owner()
            .batch_execute(&format!("ALTER ROLE {} NOLOGIN", f.sender))
            .unwrap();
        let stopped: bool = tx
            .query_one(
                "SELECT pg_terminate_backend(pid,5000) FROM pg_stat_activity
             WHERE pid=$1 AND usename=$2 AND datname=current_database()
             AND pg_backend_pid()=ANY(pg_blocking_pids(pid))",
                &[&writer, &f.sender],
            )
            .unwrap()
            .get(0);
        assert!(stopped);
        tx.commit().unwrap();
        let lost = attempt.join().unwrap();
        assert!(String::from_utf8_lossy(&lost.stderr).contains("Q502"));
    });
}

fn contend(fx: &Followers) -> [Value; 2] {
    thread::scope(|s| {
        let mut db = fx.f.owner();
        let (mut tx, waiting) = pause_inserts(&fx.f, &mut db);
        let a = s.spawn(|| fx.run("deliver"));
        let b = s.spawn(|| fx.run("deliver"));
        // The first receiver owns the namespace and is trying to insert.
        // Confirm that the other live receiver is waiting on this very PID.
        let writer = blocked(&mut tx, &waiting);
        blocked(
            &mut tx,
            &format!(
                "locktype='advisory' AND classid=1095325211 AND mode='ExclusiveLock' AND {writer}=ANY(pg_blocking_pids(pid))"
            ),
        );
        tx.commit().unwrap();
        [a.join().unwrap(), b.join().unwrap()]
    })
}

#[test]
fn reconnect_and_race_preserve_each_publication_recipient_pair() {
    let fx = Followers::new();
    let f = &fx.f;
    chapters(&fx);
    for (chapter, readers) in [
        ("k", &["ash", "bea"][..]),
        ("east", &READERS[..]),
        ("west", &["ash", "cy"][..]),
    ] {
        for label in readers {
            fx.at("follow", label, chapter);
        }
    }
    assert_eq!(fx.publish()["commit"], true);
    let initial = fx.run("deliver");
    let original = snapshot(f);

    fx.at("unfollow", "bea", "east");
    publish(&fx, "east", 2);
    disconnect(&fx);
    let failure = f.exec(fx.command("deliver"), false);
    assert!(String::from_utf8_lossy(&failure.stderr).contains("Q502"));
    fx.at("unfollow", "cy", "east");
    fx.at("follow", "cy", "east");
    fx.at("follow", "bea", "west");
    fx.at("unfollow", "ash", "k");
    publish(&fx, "west", 1);
    fx.at("unfollow", "ash", "west");
    fx.at("follow", "dee", "west");
    let offline = snapshot(f);
    f.owner()
        .batch_execute(&format!("ALTER ROLE {} LOGIN", f.sender))
        .unwrap();

    let queued = fx.run("status");
    let refs = references(&fx);
    let [a, b] = contend(&fx);
    let accepted = snapshot(f);
    let retry = fx.run("deliver");
    let final_status = fx.run("status");
    let observed = cells(&fx, &refs, &accepted);

    // A caller cannot combine its own bearer with a different reader's id.
    let token = fx.token("bea");
    let other = fx.identity("ash");
    let mixed = json!({"chapter":"east","token":token,"recipient":other});
    fx.input(
        fx.command("receipt"),
        &mixed.to_string(),
        &[&token, &other],
        false,
    );
    check_observations(
        &fx,
        ORACLE,
        json!({
            "initial":initial,"queued":queued,"a":a,"b":b,"retry":retry,"final":final_status,
            "events":refs["events"],"cells":observed,"controls":controls(&observed),
            "rows":accepted.len(),"original":original.len(),
            "survived":offline==original && original.iter().all(|row|accepted.contains(row)),
            "unchanged":snapshot(f)==accepted
        }),
    );
}
