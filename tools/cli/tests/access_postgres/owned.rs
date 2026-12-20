//! Exercise the private collection through independent listeners over one ledger.
use super::*;

const BASE: &str = "/tasks";

pub(super) fn project(f: &Fixture) -> (PathBuf, Value) {
    project_with_quota(f, 2)
}

fn project_with_quota(f: &Fixture, quota: u8) -> (PathBuf, Value) {
    deploy_tasks(f, |root| {
        let path = root.join("aiv.toml");
        let text = fs::read_to_string(&path).unwrap().replace(
            "[web]",
            &format!("[web]\ncollection = true\nowned = {quota}"),
        );
        fs::write(path, text).unwrap();
    })
}

pub(super) fn directory(f: &Fixture, policy: &Value) -> Value {
    let (a, b) = (secret(), secret());
    json!({
        "namespace":f.ns, "policy":policy["access"]["policy"],
        "tokens":{(digest(&f.owner)):a, (digest(&f.editor)):b, (digest(&f.member)):secret()},
        "owners":[a,b]
    })
}

fn creation(id: &str) -> Value {
    json!({"id":id,"value":{"title":"Private task","status":"Open","effort":9,"notes":PRIVATE}})
}

fn create(url: &str, token: &str, body: &Value, status: u16) -> Value {
    request(url, token, "POST", BASE, &body.to_string(), status)
}

fn created<'a>(receipt: &'a Value, id: &str, slot: &str) -> &'a str {
    let key = receipt["key"].as_str().unwrap();
    let (scope, suffix) = key.split_once('.').unwrap();
    assert_eq!(scope.len(), 64);
    assert!(
        scope
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    assert_eq!(suffix, slot);
    assert_eq!(
        receipt,
        &json!({"commit":true, "id":id,"key":key,"version":1})
    );
    key
}

// Check the number of facts and distinct records independently of the HTTP projection.
fn ledger(f: &mut Fixture, rows: i64, records: i64) {
    let sql = format!(
        "SELECT count(*), count(DISTINCT entity_key),
         count(*) FILTER (WHERE position('private-content-marker'::bytea IN frame)>0)
         FROM aiv_tx_{}.ledger",
        f.ns
    );
    let row = f.admin.query_one(&sql, &[]).unwrap();
    assert_eq!(row.get::<_, i64>(0), rows);
    assert_eq!(row.get::<_, i64>(1), records);
    assert_eq!(row.get::<_, i64>(2), 0);
}

// Suspend a winning INSERT, then observe the second host waiting on it
// before releasing the table lock. No timing assumption about the requests.
fn race(f: &Fixture, first: &str, second: &str, left: &str, right: &str) -> [Value; 2] {
    let mut blocker = Client::connect(&f.admin_url, NoTls).unwrap();
    let mut lock = blocker.transaction().unwrap();
    let table = format!("aiv_tx_{}.ledger", f.ns);
    lock.batch_execute(&format!("LOCK TABLE {table} IN SHARE MODE"))
        .unwrap();
    let token = f.owner.as_str();
    thread::scope(|scope| {
        let winner = scope.spawn(|| create(first, token, &creation(left), 200));
        let pid = blocked(
            &mut lock,
            &format!("relation='{table}'::regclass AND mode='RowExclusiveLock'"),
        );
        let contender = scope.spawn(|| {
            create(
                second,
                token,
                &creation(right),
                if left == right { 200 } else { 403 },
            )
        });
        blocked(&mut lock, &format!("{pid}=ANY(pg_blocking_pids(pid))"));
        lock.commit().unwrap();
        [winner.join().unwrap(), contender.join().unwrap()]
    })
}

#[test]
fn two_hosts_serialize_retries_and_the_final_slot_per_owner() {
    let mut f = Fixture::new();
    let (project, policy) = project(&f);
    let grants = directory(&f, &policy);
    f.replace_directory(&grants);
    f.activate(&project, 0);
    let one = f.start(&project);
    let two = f.start(&project);
    let (a, b) = (&one.address, &two.address);
    let empty = json!({"items":[],"next":null});
    assert_eq!(request(a, &f.owner, "GET", BASE, "", 200), empty);

    let body = creation("shared");
    let mut bad = body.clone();
    bad["value"]["title"] = json!("");
    create(a, &f.owner, &bad, 403);
    ledger(&mut f, 0, 0);
    let [first, retry] = race(&f, a, b, "shared", "shared");
    assert_eq!(first, retry);
    let key = created(&first, "shared", "01");
    assert!(!key.contains(grants["owners"][0].as_str().unwrap()));
    ledger(&mut f, 1, 1);
    let path = format!("{BASE}/{key}");
    let query = format!("{path}/estimate");
    let mut done = creation("finish");
    done["version"] = json!(1);
    done["value"]["status"] = json!("Done");
    let update = done.to_string();
    assert_eq!(request(b, &f.editor, "GET", BASE, "", 200), empty);
    request(b, &f.editor, "GET", &path, "", 403);
    request(b, &f.editor, "POST", &query, CAPACITY, 403);
    request(b, &f.editor, "PUT", &path, &update, 403);

    // Reusing the exact same ID and body as another subject must create an
    // independent record. Neither actor can recover the other's receipt.
    let other = create(b, &f.editor, &body, 200);
    let other_key = created(&other, "shared", "01");
    assert_ne!(other_key, key);
    assert_eq!(
        request(a, &f.editor, "GET", BASE, "", 200),
        json!({"items":[{"key":other_key,"version":1}],"next":null})
    );
    request(a, &f.owner, "GET", &format!("{BASE}/{other_key}"), "", 403);
    let mut conflict = body.clone();
    conflict["value"]["notes"] = json!("different");
    create(a, &f.owner, &conflict, 403);
    let mut reused = done.clone();
    reused["id"] = json!("shared");
    request(a, &f.owner, "PUT", &path, &reused.to_string(), 403);

    let prefix = key.split_once('.').unwrap().0;
    let next = format!("{prefix}.02");
    let mut forced = body.clone();
    forced["version"] = json!(0);
    // Even an exact replay of the create cannot turn a PUT into an allocation.
    request(a, &f.owner, "PUT", &path, &forced.to_string(), 403);
    forced["id"] = json!("forced");
    request(
        b,
        &f.owner,
        "PUT",
        &format!("{BASE}/{next}"),
        &forced.to_string(),
        403,
    );
    for suffix in ["1", "001", "00", "03", "01.extra"] {
        request(
            a,
            &f.owner,
            "GET",
            &format!("{BASE}/{prefix}.{suffix}"),
            "",
            403,
        );
    }
    assert_eq!(
        request(a, &f.owner, "GET", BASE, "", 200),
        json!({"items":[{"key":key,"version":1}],"next":null})
    );
    ledger(&mut f, 2, 2);

    let updated = request(b, &f.owner, "PUT", &path, &update, 200);
    assert_eq!(
        updated,
        json!({"id":"finish","key":key,"commit":true,"version":2})
    );
    assert_eq!(
        request(a, &f.owner, "GET", &path, "", 200),
        json!({"key":key,"version":2,"value":done["value"]})
    );
    assert_eq!(
        request(a, &f.owner, "POST", &query, CAPACITY, 200),
        json!({"key":key,"version":2,"value":{"completed":true,"days":0}})
    );
    create(a, &f.owner, &creation("finish"), 403);
    let [last, _] = race(&f, a, b, "last", "overflow");
    assert_eq!(created(&last, "last", "02"), next);
    assert_eq!(
        request(b, &f.owner, "GET", "/tasks?limit=1", "", 200),
        json!({"items":[{"key":key,"version":2}],"next":key})
    );
    assert_eq!(
        request(a, &f.owner, "GET", &format!("{BASE}?after={key}"), "", 200),
        json!({"items":[{"key":next,"version":1}],"next":null})
    );
    ledger(&mut f, 4, 3);

    drop((one, two));
    let restarted = f.start(&project);
    let url = &restarted.address;
    assert_eq!(create(url, &f.owner, &body, 200), first);
    assert_eq!(create(url, &f.editor, &body, 200), other);
    assert_eq!(request(url, &f.owner, "PUT", &path, &update, 200), updated);
    assert_eq!(create(url, &f.owner, &creation("last"), 200), last);
    create(url, &f.owner, &creation("overflow"), 403);
    ledger(&mut f, 4, 3);
}

#[test]
fn maximum_quota_pages_across_decimal_boundaries_and_preserves_receipts() {
    let mut f = Fixture::new();
    let (project, policy) = project_with_quota(&f, 64);
    f.replace_directory(&directory(&f, &policy));
    f.activate(&project, 0);
    let host = f.start(&project);
    let url = &host.address;

    let receipts: Vec<_> = (1..=64)
        .map(|slot| {
            let id = format!("slot-{slot}");
            let receipt = create(url, &f.owner, &creation(&id), 200);
            created(&receipt, &id, &format!("{slot:02}"));
            receipt
        })
        .collect();
    let prefix = receipts[0]["key"]
        .as_str()
        .unwrap()
        .split_once('.')
        .unwrap()
        .0;
    let items: Vec<_> = (1..=64)
        .map(|slot| json!({"key":format!("{prefix}.{slot:02}"),"version":1}))
        .collect();

    // The first cursor must be .09 and the second page must begin at .10.
    // Follow the returned cursor, checking every key through the final .64.
    let mut path = format!("{BASE}?limit=9");
    let mut pages = items.chunks(9).peekable();
    while let Some(batch) = pages.next() {
        let page = request(url, &f.owner, "GET", &path, "", 200);
        let next = if pages.peek().is_some() {
            batch.last().unwrap()["key"].clone()
        } else {
            Value::Null
        };
        assert_eq!(page, json!({"items":batch,"next":next}));
        if let Some(after) = page["next"].as_str() {
            path = format!("{BASE}?limit=9&after={after}");
        }
    }
    assert_eq!(
        request(
            url,
            &f.owner,
            "GET",
            &format!("{BASE}?after={prefix}.64"),
            "",
            200
        ),
        json!({"items":[],"next":null})
    );
    create(url, &f.owner, &creation("slot-65"), 403);
    for slot in [9_usize, 10, 64] {
        assert_eq!(
            create(url, &f.owner, &creation(&format!("slot-{slot}")), 200),
            receipts[slot - 1]
        );
    }
    ledger(&mut f, 64, 64);
    let other = create(url, &f.editor, &creation("slot-65"), 200);
    assert_ne!(
        created(&other, "slot-65", "01"),
        receipts[0]["key"].as_str().unwrap()
    );
    ledger(&mut f, 65, 65);
}

// The pipe must not reinterpret a complete write or a create envelope as
// permission to allocate a key, even within the authenticated owner's range.
fn deny_pipe_creation(f: &Fixture, project: &Path, next: &str) {
    let mut pipe = f
        .cli(project, "run")
        .env("AIV_IDENTITY_FILE", f.root.path().join("directory"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = pipe.stdin.take().unwrap();
    let mut body = creation("pipe");
    writeln!(input, "{} {body}", f.owner).unwrap();
    body["key"] = json!(next);
    body["version"] = json!(0);
    writeln!(input, "{} {body}", f.owner).unwrap();
    drop(input);
    let out = pipe.wait_with_output().unwrap();
    assert!(out.status.success());
    let replies = serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter::<Value>()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(replies, vec![json!({"error":"denied"}); 2]);
}

#[test]
fn no_implicit_owners_and_no_commit_or_receipt_after_revocation() {
    let mut f = Fixture::new();
    let (project, policy) = project(&f);
    let mut grants = directory(&f, &policy);
    let actor = grants["owners"][0].clone();
    let mut mixed = grants.clone();
    mixed["records"] = json!({});
    f.replace_directory(&mixed);
    output(&mut f.grants(&project, 0), false);
    for owners in [json!(["*"]), json!(["alice"]), json!([actor, actor])] {
        let mut bad = grants.clone();
        bad["owners"] = owners;
        f.replace_directory(&bad);
        output(&mut f.grants(&project, 0), false);
    }
    f.replace_directory(&grants);
    f.activate(&project, 0);
    let host = f.start(&project);
    let url = &host.address;
    let body = creation("new");
    for token in ["", &secret(), &f.member] {
        create(url, token, &body, 403);
        request(url, token, "GET", BASE, "", 403);
    }
    request(url, &f.owner, "PUT", BASE, "", 405);
    request(
        url,
        &f.owner,
        "POST",
        "/tasks?limit=1",
        &body.to_string(),
        400,
    );
    for extra in ["key", "version", "owner", "actor", "publish"] {
        let mut invalid = body.clone();
        invalid[extra] = json!("forged");
        create(url, &f.owner, &invalid, 400);
    }
    for raw in ["{}", r#"{"id":"a","id":"b","value":{}}"#, r#"{"value":{}}"#] {
        request(url, &f.owner, "POST", BASE, raw, 400);
    }
    ledger(&mut f, 0, 0);
    let receipt = create(url, &f.owner, &body, 200);
    let key = created(&receipt, "new", "01");
    let path = format!("{BASE}/{key}");
    let next = format!("{}.02", key.split_once('.').unwrap().0);
    deny_pipe_creation(&f, &project, &next);
    ledger(&mut f, 1, 1);

    // Revoke the subject while the second insertion is waiting at the
    // ledger. After the final file check fails the entire write must vanish.
    let mut revoked = grants.clone();
    revoked["owners"].as_array_mut().unwrap().remove(0);
    let mut blocker = Client::connect(&f.admin_url, NoTls).unwrap();
    let mut lock = blocker.transaction().unwrap();
    let table = format!("aiv_tx_{}.ledger", f.ns);
    lock.batch_execute(&format!("LOCK TABLE {table} IN SHARE MODE"))
        .unwrap();
    let token = f.owner.as_str();
    let second = creation("second");
    thread::scope(|scope| {
        let attempt = scope.spawn(|| create(url, token, &second, 403));
        blocked(
            &mut lock,
            &format!("relation='{table}'::regclass AND mode='RowExclusiveLock'"),
        );
        f.replace_directory(&revoked);
        lock.commit().unwrap();
        attempt.join().unwrap();
    });
    ledger(&mut f, 1, 1);
    create(url, &f.owner, &body, 403);
    f.activate(&project, 1);
    create(url, &f.owner, &body, 403);
    create(url, &f.owner, &second, 403);
    request(url, &f.owner, "GET", &path, "", 403);
    request(url, &f.owner, "GET", BASE, "", 403);
    assert_eq!(
        request(url, &f.editor, "GET", BASE, "", 200),
        json!({"items":[],"next":null})
    );

    // Restore the same subject under a fresh credential. The original
    // receipt and the unused final slot must both survive the interruption.
    let replacement = secret();
    grants["tokens"]
        .as_object_mut()
        .unwrap()
        .remove(&digest(&f.owner));
    grants["tokens"][digest(&replacement)] = actor;
    f.replace_directory(&grants);
    f.activate(&project, 2);
    create(url, &f.owner, &body, 403);
    assert_eq!(create(url, &replacement, &body, 200), receipt);
    let saved = create(url, &replacement, &second, 200);
    assert_eq!(created(&saved, "second", "02"), next);
    ledger(&mut f, 2, 2);

    // Recheck the file even when the transaction only recovers a receipt.
    replace_during_read(
        &f,
        || create(url, &replacement, &body, 403),
        || f.replace_directory(&revoked),
    );
    f.activate(&project, 3);
    drop(host);
    let restarted = f.start(&project);
    for token in [&replacement, &f.owner] {
        create(&restarted.address, token, &body, 403);
        request(&restarted.address, token, "GET", BASE, "", 403);
    }
    ledger(&mut f, 2, 2);
}
