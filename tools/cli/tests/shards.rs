#![cfg(feature = "server")]
//! Opt in with `sh packages/postgres/shards.sh check`. The two independent
//! PostgreSQL 19 servers are disposable and receive the same namespace.
#![cfg(unix)]
#[path = "shards/support.rs"]
mod support;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpStream,
    os::unix::fs::OpenOptionsExt,
    process::Command,
    thread,
    time::{Duration, Instant},
};
use support::{Cluster, PROJECTS, Web, checked, everybody_reads, flow, placement};

fn edit(id: &str, version: u64) -> Value {
    json!({"id":id,"version":version,"changes":[
        {"collection":"nodes","edit":"a","set":{"text":id}}
    ]})
}

fn page(web: &Web, token: &str, limit: u8, after: &str, expected: &[&str], next: Value) {
    let mut path = format!("/projects?limit={limit}");
    if !after.is_empty() {
        path.push_str(&format!("&after={after}"));
    }
    let items: Vec<_> = expected
        .iter()
        .map(|key| json!({"key":key,"version":1}))
        .collect();
    assert_eq!(
        web.as_user(token, "GET", &path, Value::Null),
        (200, json!({"items":items,"next":next}))
    );
}

fn snapshots(web: &Web, key: &str) -> impl Iterator<Item = Value> {
    let mut socket = TcpStream::connect(&web.address).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(socket,"GET /projects/{key}/flows/main/events HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\n\r\n",
        web.address,web.owner).unwrap();
    let mut lines = BufReader::new(socket).lines();
    assert_eq!(lines.next().unwrap().unwrap(), "HTTP/1.1 200 OK");
    let deadline = Instant::now() + Duration::from_secs(5);
    lines.filter_map(move |line| {
        assert!(Instant::now() < deadline, "room did not refresh");
        line.unwrap()
            .strip_prefix("data: ")
            .map(|data| serde_json::from_str(data).unwrap())
    })
}

#[test]
#[ignore = "requires two disposable PostgreSQL servers and loopback sockets"]
fn a_project_is_read_from_the_database_that_has_it() {
    let cluster = Cluster::open(4, false);
    let web = cluster.start_web();
    // Nobody has written a title yet.
    assert_eq!(web.call("GET", "/projects/a", Value::Null).0, 404);
    assert_eq!(web.ask(None, "GET", "/projects/a", Value::Null).0, 403);
    web.seed();
    everybody_reads(&cluster, &web);
}

#[test]
#[ignore = "requires two disposable PostgreSQL servers and loopback sockets"]
fn project_routing_preserves_history_roles_pages_and_cross_host_rooms() {
    let cluster = Cluster::start();
    let a = cluster.start_web();
    a.seed();
    let b = cluster.start_web();
    for db in &cluster.primaries {
        // Four metadata frames, four documents and four catalogs.
        assert_eq!(db.count(), 12);
    }
    page(&a, &a.editor, 3, "", &["a", "b", "c"], json!("c"));
    page(&b, &b.editor, 3, "c", &["d", "e", "f"], json!("f"));
    page(&a, &a.editor, 3, "f", &["g", "h"], Value::Null);
    page(&b, &cluster.member, 2, "", &["a", "c"], json!("c"));
    page(&a, &cluster.member, 2, "c", &["e", "g"], Value::Null);
    page(&a, &cluster.member, 1, "g", &[], Value::Null);
    assert_eq!(
        a.as_user(&cluster.member, "GET", "/projects/b", Value::Null)
            .0,
        403
    );

    for key in PROJECTS {
        let id = placement(&cluster.ns, key);
        let placement = checked(cluster.command("placement").args(["--key", key]));
        assert_eq!(placement["shard"], id);
        let url = format!("/projects/{key}/flows/main");
        let changes = format!("{url}/changes");
        let counts: Vec<_> = cluster.primaries.iter().map(|db| db.count()).collect();
        let reply = a.call("POST", &changes, edit("line", 1));
        assert_eq!(
            reply,
            (
                200,
                json!({"key":key,"commit":true,"id":"line","version":2})
            )
        );
        assert_eq!(b.call("POST", &changes, edit("line", 1)), reply);
        assert_eq!(b.call("POST", &changes, flow()).1["version"], 1);
        assert_eq!(
            b.call("GET", &url, Value::Null).1["value"]["nodes"][0]["text"],
            "line"
        );
        for (db, count) in cluster.primaries.iter().zip(counts) {
            assert_eq!(db.count(), count + i64::from(db.id == id));
        }
    }

    for db in &cluster.primaries {
        let key = PROJECTS
            .into_iter()
            .find(|k| placement(&cluster.ns, k) == db.id)
            .unwrap();
        let path = format!("/projects/{key}/flows/main/presence");
        let cursor = json!({"x":8,"y":11});
        let mut events = snapshots(&b, key);
        let mut snapshot = events.next().unwrap();
        assert_eq!(snapshot["key"], key);
        assert_eq!(snapshot["version"], 2);
        assert_eq!(snapshot["peers"], json!([]));
        let (status, reply) = a.call("POST", &path, json!({"cursor":cursor}));
        assert_eq!(status, 200);
        snapshot["peers"] = json!([{"peer":reply["peer"],"cursor":cursor}]);
        assert_eq!(events.next().unwrap(), snapshot);
        assert_eq!(
            a.call(
                "POST",
                &format!("/projects/{key}/flows/main/changes"),
                edit("revision", 2)
            )
            .0,
            200
        );
        snapshot["version"] = json!(3);
        assert_eq!(events.next().unwrap(), snapshot);
        let report = checked(cluster.node("audit", db).args(["--deep", "--json"]));
        assert_eq!(report["history_rows"], 17);
        assert_eq!(report["shard"], db.id);
    }

    // Both databases have the same namespace and root secret. A valid row
    // copied out of its assigned primary must still fail history verification.
    let [east, west] = cluster.primaries.as_slice() else {
        unreachable!()
    };
    let table = format!("aiv_tx_{}.ledger", cluster.ns);
    let row = east
        .db()
        .query_one(
            &format!("SELECT request_id,entity_key,frame FROM {table} WHERE revision=1 LIMIT 1"),
            &[],
        )
        .unwrap();
    west.db()
        .execute(
            &format!(
                "INSERT INTO {table}(request_id,entity_key,revision,frame) VALUES ($1,$2,1,$3)"
            ),
            &[
                &row.get::<_, Vec<u8>>(0),
                &row.get::<_, Vec<u8>>(1),
                &row.get::<_, Vec<u8>>(2),
            ],
        )
        .unwrap();
    fails_closed(cluster.node("audit", west).args(["--deep", "--json"]));
}

fn fails_closed(cmd: &mut Command) {
    let output = cmd.output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("postgresql://"));
}

#[test]
#[ignore = "requires two disposable PostgreSQL servers and loopback sockets"]
fn topology_is_bound_on_each_primary_and_independent_of_manifest_order_or_key_rotation() {
    let mut cluster = Cluster::start();
    let east = &cluster.primaries[0];
    let west = &cluster.primaries[1];
    let web = cluster.start_web();
    web.seed();
    drop(web);
    let config = cluster.root.path().join("aiv.toml");
    let original = fs::read_to_string(&config).unwrap();
    let swapped = original.replace("'east', 'west'", "'west', 'east'");
    fs::write(&config, &swapped).unwrap();
    // The administrative selector cannot force direct access on the service.
    let mut run = cluster.command("run");
    run.env("AIV_SHARD", "west")
        .env("AIV_DATABASE_URL", &west.service);
    assert!(run.output().unwrap().status.success());
    fails_closed(run.env_remove("AIV_DATABASE_URL_EAST"));
    fails_closed(run.env("AIV_DATABASE_URL_EAST", &west.service));
    fails_closed(run.env("AIV_DATABASE_URL_WEST", &east.service));
    fails_closed(cluster.node("audit", east).env("AIV_SHARD", "west"));
    fails_closed(cluster.node("audit", east).env_remove("AIV_SHARD"));
    // The same server cannot silently start under another distribution or
    // be used by a standalone document host with the same encryption key.
    fs::write(&config, original.replace("'west'", "'south'")).unwrap();
    fails_closed(
        cluster
            .command("run")
            .env("AIV_DATABASE_URL_SOUTH", &west.service),
    );
    fs::write(&config, original.replace("shards = ['east', 'west']", "")).unwrap();
    fails_closed(
        cluster
            .command("run")
            .env("AIV_DATABASE_URL", &east.service),
    );
    // Rotate each primary, verify all history and retry an original request.
    let old = cluster.root.path().join("old.toml");
    fs::write(&old, original.replace("AIV_DOCUMENTS_KEY", "AIV_OLD_KEY")).unwrap();
    fs::write(&config, swapped.replace("v1", "v2")).unwrap();
    let key = std::mem::replace(&mut cluster.key, support::secret());
    for db in &cluster.primaries {
        let rotated = checked(
            cluster
                .node("migrate", db)
                .arg("--leaked")
                .arg("--from")
                .arg(&old)
                .env("AIV_OLD_KEY", &key),
        );
        assert_eq!(rotated["rows"], 12);
        assert_eq!(rotated["shard"], db.id);
        let audit = checked(cluster.node("audit", db).args(["--deep", "--json"]));
        assert_eq!(audit["history_rows"], 12);
        assert_eq!(audit["storage_format"], 1);
        let declaration = checked(cluster.node("audit", db).args(["--format-only", "--json"])
            .env_remove("AIV_DOCUMENTS_KEY"));
        assert_eq!(declaration["declared_storage_format"], 1);
        assert_eq!(declaration["requested_shard"], db.id);
        assert!(declaration.get("shard").is_none());
    }
    let web = cluster.start_web();
    web.seed();
    drop(web);
    // A compatible primary cannot vouch for a second, unnumbered one.
    let report = checked(cluster.command("audit").arg("--json"));
    assert_eq!(report["storage_format"], 1);
    west.db().batch_execute(&format!("ALTER TABLE aiv_tx_{}.contract DROP COLUMN storage_format", cluster.ns)).unwrap();
    fails_closed(cluster.command("audit").arg("--json"));
    fails_closed(&mut cluster.command("run"));
    for db in &cluster.primaries {
        assert_eq!(db.count(), 12);
    }
}

#[test]
#[ignore = "terminates only the temporary test role sessions on one disposable primary"]
fn revoked_or_unreachable_owner_cannot_redirect_reads_writes_or_return_partial_lists() {
    let cluster = Cluster::start();
    let web = cluster.start_web();
    web.seed();
    let [east, west] = cluster.primaries.as_slice() else {
        unreachable!()
    };
    let project = |node| {
        PROJECTS
            .into_iter()
            .find(|k| placement(&cluster.ns, k) == node)
            .unwrap()
    };
    let east_path = format!("/projects/{}/flows/main", project("east"));
    let west_path = format!("/projects/{}/flows/main", project("west"));
    let denied = (403, json!({"error":"denied"}));
    let blocked = || {
        assert_eq!(web.call("GET", "/projects?limit=1", Value::Null), denied);
        assert_eq!(web.call("GET", &west_path, Value::Null), denied);
        assert_eq!(
            web.call("POST", &format!("{west_path}/changes"), edit("denied", 1)),
            denied
        );
        assert_eq!(web.call("GET", &east_path, Value::Null).0, 200);
        assert_eq!(east.count(), 12);
        assert_eq!(west.count(), 12);
    };
    checked(
        cluster
            .node("grants", west)
            .args(["--expect", "1", "--disable"]),
    );
    blocked();
    checked(cluster.node("grants", west).args(["--expect", "2"]));
    assert_eq!(web.call("GET", "/projects", Value::Null).0, 200);
    // Same roles but different exact bytes. This host has the old snapshot.
    let staged = cluster.root.path().join("staged");
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&staged)
        .unwrap();
    writeln!(
        file,
        "{}",
        fs::read_to_string(cluster.root.path().join("directory")).unwrap()
    )
    .unwrap();
    drop(file);
    checked(
        cluster
            .node("grants", west)
            .args(["--expect", "3"])
            .env("AIV_IDENTITY_FILE", &staged),
    );
    blocked();
    checked(cluster.node("grants", west).args(["--expect", "4"]));
    assert_eq!(web.call("GET", "/projects", Value::Null).0, 200);
    // Simulate network loss for the temporary login alone. Avoid perturbing
    // any other process or requiring Docker control from the test binary.
    let mut admin = west.db();
    admin
        .batch_execute(&format!("ALTER ROLE {} NOLOGIN", west.login))
        .unwrap();
    let sessions = admin
        .query(
            "SELECT pg_terminate_backend(pid,5000) FROM pg_stat_activity WHERE usename=$1",
            &[&west.login],
        )
        .unwrap();
    assert!(!sessions.is_empty() && sessions.iter().all(|row| row.get::<_, bool>(0)));
    blocked();
    assert_eq!(
        web.call("POST", &format!("{east_path}/changes"), edit("ok", 1))
            .0,
        200
    );
    assert_eq!(east.count(), 13);
    assert_eq!(west.count(), 12);
}

#[test]
#[ignore = "requires two disposable PostgreSQL primaries and loopback HTTP"]
fn a_locked_contract_does_not_block_writes_on_another_primary() {
    let cluster = Cluster::start();
    let web = cluster.start_web();
    web.seed();
    let [east, west] = cluster.primaries.as_slice() else {
        unreachable!()
    };
    let [east_key, west_key] = [east, west].map(|db| {
        PROJECTS
            .into_iter()
            .find(|key| placement(&cluster.ns, key) == db.id)
            .unwrap()
    });
    let counts = || [east.count(), west.count()];
    let [before_east, before_west] = counts();
    let write = |key: &str| {
        web.call(
            "POST",
            &format!("/projects/{key}/flows/main/changes"),
            edit("line", 1),
        )
    };
    let receipt = |key: &str| {
        (
            200,
            json!({"key":key,"commit":true,"id":"line","version":2}),
        )
    };

    thread::scope(|scope| {
        let mut admin = east.db();
        let mut hold = admin.transaction().unwrap();
        let contract = format!("aiv_tx_{}.contract", cluster.ns);
        hold.batch_execute(&format!("LOCK TABLE {contract} IN ACCESS EXCLUSIVE MODE"))
            .unwrap();
        let waiting = scope.spawn(|| write(east_key));
        // Identify the service transaction blocked by this exact session.
        let sql = format!(
            "SELECT pid FROM pg_locks WHERE relation='{contract}'::regclass
             AND mode='AccessShareLock' AND NOT granted
             AND pg_backend_pid()=ANY(pg_blocking_pids(pid))"
        );
        let mut waiter = || {
            hold.query_opt(&sql, &[])
                .unwrap()
                .map(|row| row.get::<_, i32>(0))
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        let pid = loop {
            if let Some(pid) = waiter() {
                break pid;
            }
            assert!(
                !waiting.is_finished(),
                "east write returned without waiting"
            );
            assert!(Instant::now() < deadline, "no waiter on the east contract");
            thread::sleep(Duration::from_millis(10));
        };

        let west_receipt = write(west_key);
        assert_eq!(west_receipt, receipt(west_key));
        assert_eq!(counts(), [before_east, before_west + 1]);
        assert_eq!(write(west_key), west_receipt);
        assert_eq!(counts(), [before_east, before_west + 1]);
        assert_eq!(waiter(), Some(pid), "east stopped waiting before release");
        assert!(!waiting.is_finished());
        hold.commit().unwrap();
        assert_eq!(waiting.join().unwrap(), receipt(east_key));
    });

    let committed = [before_east + 1, before_west + 1];
    assert_eq!(counts(), committed);
    for key in [east_key, west_key] {
        assert_eq!(write(key), receipt(key));
    }
    assert_eq!(counts(), committed);
}

#[test]
#[ignore = "holds a temporary membership lock on one disposable primary"]
fn a_page_retains_earlier_membership_until_the_last_owner_is_read() {
    let cluster = Cluster::start();
    let web = cluster.start_web();
    let [east, west] = cluster.primaries.as_slice() else {
        unreachable!()
    };
    let key = PROJECTS
        .into_iter()
        .find(|k| placement(&cluster.ns, k) == "east")
        .unwrap();
    let mut observer = east.db();
    let mut blocker = west.db();
    let mut hold = blocker.transaction().unwrap();
    let schema = format!("aiv_tx_{}", cluster.ns);
    hold.query_one(
        "SELECT pg_advisory_xact_lock(1095325205,hashtext($1))",
        &[&schema],
    )
    .unwrap();
    let mut wait_lock = |granted: bool| {
        let start = Instant::now();
        while observer
            .query_one(
                "SELECT count(*) FROM pg_locks WHERE locktype='advisory' AND classid=1095325205
             AND objid=hashtext($1)::oid AND granted=$2",
                &[&schema, &granted],
            )
            .unwrap()
            .get::<_, i64>(0)
            == 0
        {
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "missing membership lock"
            );
            thread::sleep(Duration::from_millis(10));
        }
    };
    thread::scope(|scope| {
        let page_before = scope.spawn(|| web.call("GET", "/projects", Value::Null));
        wait_lock(true);
        let create = scope.spawn(|| {
            web.call(
                "PUT",
                &format!("/projects/{key}"),
                json!({"id":"first","version":0,"value":{"title":key}}),
            )
        });
        wait_lock(false);
        hold.commit().unwrap();
        assert_eq!(
            page_before.join().unwrap(),
            (200, json!({"items":[],"next":null}))
        );
        assert_eq!(create.join().unwrap().0, 200);
    });
    page(&web, &web.editor, 1, "", &[key], Value::Null);
}
