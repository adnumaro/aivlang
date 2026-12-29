//! The service and external issuer have separate logins on one disposable primary.
//! Observe ordering in PostgreSQL itself, independently of HTTP response ordering.
#[path = "issuer/load.rs"]
mod load;

use super::*;
use std::os::unix::{
    fs::{FileTypeExt, PermissionsExt},
    net::UnixListener,
};

const LOCK: i32 = 1095325210;

struct Issuer {
    admin: Client,
    login: String,
    url: String,
    ns: String,
    socket: PathBuf,
    child: Option<Child>,
}

impl Issuer {
    fn new(f: &Fixture) -> Self {
        let socket = f.root.path().join("directory.issuer");
        assert!(socket.is_absolute() && socket.as_os_str().len() < 104);
        fs::set_permissions(f.root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let login = format!("issuer_{}", f.ns);
        let password = secret();
        let endpoint = f.admin_url.split_once('@').unwrap().1;
        let mut admin = Client::connect(&f.admin_url, NoTls).unwrap();
        admin
            .batch_execute(&format!(
                "CREATE ROLE {login} LOGIN NOINHERIT PASSWORD '{password}'"
            ))
            .unwrap();
        Self {
            admin,
            url: format!("postgresql://{login}:{password}@{endpoint}"),
            login,
            ns: f.ns.clone(),
            socket,
            child: None,
        }
    }

    fn deploy(&self, f: &Fixture, project: &Path, accept: bool) {
        output(
            f.cli(project, "deploy").env("AIV_ISSUER_ROLE", &self.login),
            accept,
        );
    }

    fn command(&self, action: &str) -> Command {
        let mut command = Command::new(std::env::var_os("AIV_TEST_ISSUER").unwrap());
        command
            .env_clear()
            .env("AIV_ISSUER_DATABASE_URL", &self.url)
            .args([action, &self.ns])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn issue(&self, snapshot: &Value, accept: bool) {
        let mut child = self.command("issue").stdin(Stdio::piped()).spawn().unwrap();
        let bytes = serde_json::to_vec(snapshot).unwrap();
        child.stdin.take().unwrap().write_all(&bytes).unwrap();
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.success(), accept, "unexpected issue decision");
        if accept {
            let serial = snapshot["issuer"]["serial"].as_u64().unwrap();
            assert!(result.stdout == format!("{serial}\n").as_bytes());
        } else {
            assert!(result.stdout.is_empty());
        }
    }

    fn start(&mut self) {
        assert!(self.child.is_none());
        let mut child = self.command("serve").arg(&self.socket).spawn().unwrap();
        let mut pipe = BufReader::new(child.stdout.take().unwrap());
        self.child = Some(child);
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let mut ready = String::new();
            let _ = tx.send(pipe.read_line(&mut ready).is_ok() && ready == "ready\n");
        });
        assert!(
            rx.recv_timeout(Duration::from_secs(8)).unwrap_or(false),
            "issuer did not become ready"
        );
    }

    fn unlink_socket(&self) {
        let file = fs::symlink_metadata(&self.socket).unwrap();
        assert!(file.file_type().is_socket());
        fs::remove_file(&self.socket).unwrap();
    }

    fn stop(&mut self) {
        let mut child = self.child.take().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
        self.unlink_socket();
    }
}

impl Drop for Issuer {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let result = self.admin.batch_execute(&format!(
            "DROP SCHEMA IF EXISTS aiv_issuer_{} CASCADE; DROP ROLE {}",
            self.ns, self.login
        ));
        if !thread::panicking() {
            result.unwrap();
        }
    }
}

fn revoke(mut command: Command, serial: u64) -> Duration {
    let start = Instant::now();
    let result = command.arg(serial.to_string()).output().unwrap();
    assert!(result.status.success() && result.stdout == format!("{}\n", serial + 1).as_bytes());
    start.elapsed()
}

fn packaged(f: &Fixture, project: &Path) -> Host {
    let out = f.root.path().join("deployment");
    let build = aivlang::beam_command(KIT, &[])
        .env("AIV_PRIVATE_TERMS", "none")
        .arg("bundle")
        .arg(project)
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert!(build.status.success(), "guarded bundle failed");
    let mut command = aivlang::beam_command("escript", &[]);
    command
        .current_dir(out)
        .arg("app.escript")
        .args(["--postgres", &f.ns, "--port", "0"])
        .env_remove("ERL_LIBS")
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .env("AIV_DATABASE_URL", &f.db)
        .env("AIV_EDITORIAL_KEY", &f.key)
        .env("AIV_IDENTITY_FILE", f.root.path().join("directory"));
    f.start_command(command)
}

fn ledger_barrier<'a>(db: &'a mut Client, schema: &str) -> postgres::Transaction<'a> {
    let mut lock = db.transaction().unwrap();
    lock.batch_execute(&format!("LOCK TABLE {schema}.ledger IN SHARE MODE"))
        .unwrap();
    lock
}

fn inserting(lock: &mut postgres::Transaction<'_>, schema: &str) -> i32 {
    blocked(
        lock,
        &format!(
            "relation='{schema}.ledger'::regclass AND mode='RowExclusiveLock' AND pg_backend_pid()=ANY(pg_blocking_pids(pid))"
        ),
    )
}

// Two clients per host read a separate document. Report the observed
// distribution, without imposing a machine-dependent performance threshold.
fn readers(a: &str, b: &str, token: &str) -> Value {
    let mut samples = thread::scope(|scope| {
        [a, b, a, b]
            .map(|host| {
                scope.spawn(move || {
                    std::array::from_fn::<_, 8, _>(|_| {
                        let start = Instant::now();
                        assert_eq!(post(host, token, &json!({"key":"a"}), 200)["version"], 2);
                        start.elapsed().as_micros()
                    })
                })
            })
            .into_iter()
            .flat_map(|job| job.join().unwrap())
            .collect::<Vec<_>>()
    });
    samples.sort_unstable();
    let p = |n: usize| samples[(n * samples.len()).div_ceil(100) - 1];
    json!({"samples":samples.len(),"p50_us":p(50),"p95_us":p(95),"max_us":p(100)})
}

fn enrollment(f: &Fixture, issuer: &Issuer, policy: &Value) -> Value {
    json!({
        "namespace":f.ns,"policy":policy["access"]["policy"],
        "issuer":{"id":issuer.login,"serial":1,"subjects":{
            "alice":"person1","bob":"person2","cam":"person3","dan":"person4"}},
        "tokens":{(digest(&f.owner)):"alice",(digest(&f.editor)):"bob"},
        "records":{"a":{"owner":"dan","members":[],"editors":["alice","bob","cam"],
                        "revision":1,"approvals":["alice","cam"]}}
    })
}

#[test]
#[ignore = "requires AIV_TEST_ISSUER, a disposable PostgreSQL 19 primary and OTP"]
fn identity_mode_is_fixed_before_the_first_grant() {
    // A transfer must not let the original author count as a new subject.
    let mut f = Fixture::new();
    f.root = tempfile::tempdir_in("/tmp").unwrap();
    let (project, policy) = f.generate(2);
    let issuer = Issuer::new(&f);
    output(&mut f.cli(&project, "deploy"), true);
    issuer.deploy(&f, &project, false);
    f.directory(&policy, 1, &["bob", "cam"], false);
    f.activate(&project, 0);
    let host = f.start(&project);
    post(&host.address, &f.owner, &draft("a"), 200);
    let foreign = enrollment(&f, &issuer, &policy);
    f.replace_directory(&foreign);
    issuer.issue(&foreign, false);
    issuer.deploy(&f, &project, false);
    output(&mut f.grants(&project, 1), false);
    post(&host.address, &f.editor, &publish("a"), 403);
    output(f.grants(&project, 1).arg("--disable"), true);
    issuer.deploy(&f, &project, false);
    output(&mut f.grants(&project, 2), false);
    f.assert_grants(&project, 2, false);
    assert_eq!(f.count(), 1);

    // Initial enrollment requires a pristine ledger *and* epoch zero.
    let mut g = Fixture::new();
    g.root = tempfile::tempdir_in("/tmp").unwrap();
    let (project, policy) = g.generate(2);
    let authority = Issuer::new(&g);
    authority.deploy(&g, &project, true);
    let another = Fixture::new();
    let (other, _) = another.generate(2);
    authority.deploy(&another, &other, false);
    let first = enrollment(&g, &authority, &policy);
    g.replace_directory(&first);
    output(&mut g.grants(&project, 0), false);
    // Simulate an operator importing history before first enrollment.
    // The deployer's test transaction copies only this synthetic row.
    g.admin
        .batch_execute(&format!(
            "INSERT INTO aiv_tx_{}.ledger SELECT * FROM aiv_tx_{}.ledger",
            g.ns, f.ns
        ))
        .unwrap();
    authority.issue(&first, false);
    g.admin
        .batch_execute(&format!("DELETE FROM aiv_tx_{}.ledger", g.ns))
        .unwrap();
    output(g.grants(&project, 0).arg("--disable"), true);
    authority.issue(&first, false);
    g.directory(&policy, 1, &["bob", "cam"], false);
    output(&mut g.grants(&project, 1), false);
    output(&mut g.cli(&project, "deploy"), false);
    // A restore missing schema comments is not a local-mode namespace.
    g.admin
        .batch_execute(&format!("COMMENT ON SCHEMA aiv_tx_{} IS NULL", g.ns))
        .unwrap();
    output(&mut g.grants(&project, 1), false);
    g.assert_grants(&project, 1, false);
}

#[test]
#[ignore = "requires AIV_TEST_ISSUER, a disposable PostgreSQL 19 primary and OTP"]
fn publication_is_ordered_with_the_online_issuer() {
    let mut f = Fixture::new();
    f.root = tempfile::tempdir_in("/tmp").unwrap();
    let (project, policy) = f.generate(2);
    let mut issuer = Issuer::new(&f);
    issuer.deploy(&f, &project, true);
    let recipient = super::recipient::Recipient::subscribe(&f, &project);
    let schema = format!("aiv_tx_{}", f.ns);
    let names = f
        .admin
        .query_one(
            &format!(
                "SELECT has_schema_privilege('{}', '{schema}', 'USAGE'),
                has_schema_privilege('{}', 'aiv_issuer_{}', 'USAGE')",
                issuer.login, f.login, f.ns
            ),
            &[],
        )
        .unwrap();
    assert!(!names.get::<_, bool>(0) && !names.get::<_, bool>(1));
    let (cam, dan, former) = (secret(), secret(), secret());
    let grant = json!({"owner":"alice","members":["reader","former"],
        "editors":["alice","bob","cam","dan"],"revision":1,"approvals":["cam","dan"]});
    let mut snapshot = json!({
        "namespace":f.ns,"policy":policy["access"]["policy"],
        "issuer":{"id":issuer.login,"serial":1,"subjects":{
            "alice":"person1","bob":"person2","cam":"person3","dan":"person4",
            "reader":"person5","former":"person6"}},
        "tokens":{(digest(&f.owner)):"alice",(digest(&f.editor)):"bob",
            (digest(&f.member)):"reader",(digest(&cam)):"cam",
            (digest(&dan)):"dan",(digest(&former)):"former"},
        "records":{"a":grant,"b":grant,"duplicate":grant,"old":grant,"author":grant}
    });
    snapshot["records"]["duplicate"]["approvals"] = json!(["cam", "cam"]);
    snapshot["records"]["old"]["revision"] = json!(0);
    snapshot["records"]["author"]["approvals"] = json!(["alice", "dan"]);
    issuer.issue(&snapshot, true);
    issuer.start();
    f.replace_directory(&snapshot);
    f.activate(&project, 0);
    let first = f.start(&project);
    let second = packaged(&f, &project);
    let (a, b) = (&first.address, &second.address);
    let editor = f.editor.clone();
    for key in ["a", "b", "duplicate", "old", "author"] {
        assert_eq!(post(a, &f.owner, &draft(key), 200)["version"], 1);
    }
    for key in ["duplicate", "old", "author"] {
        post(b, &editor, &publish(key), 403);
    }
    post(a, &f.member, &publish("a"), 403);
    post(a, &f.owner, &publish("a"), 403);
    assert_eq!(f.count(), 5);
    for (path, unsafe_mode, private) in [
        (issuer.socket.as_path(), 0o660, 0o600),
        (f.root.path(), 0o755, 0o700),
    ] {
        fs::set_permissions(path, fs::Permissions::from_mode(unsafe_mode)).unwrap();
        post(a, &f.owner, &json!({"key":"a"}), 403);
        fs::set_permissions(path, fs::Permissions::from_mode(private)).unwrap();
    }

    // Disconnect at INSERT. The final confirmation must roll back this vote.
    let mut barrier = Client::connect(&f.admin_url, NoTls).unwrap();
    let mut lock = ledger_barrier(&mut barrier, &schema);
    thread::scope(|scope| {
        let pending = scope.spawn(|| post(a, &editor, &publish("a"), 403));
        inserting(&mut lock, &schema);
        issuer.stop();
        lock.commit().unwrap();
        pending.join().unwrap();
    });
    post(b, &editor, &publish("a"), 403);
    post(a, &f.owner, &json!({"key":"a"}), 403);

    // A listener that accepts connections but never answers must not extend
    // the life of a previous authorization. Check the attempted connection.
    let silent = UnixListener::bind(&issuer.socket).unwrap();
    fs::set_permissions(&issuer.socket, fs::Permissions::from_mode(0o600)).unwrap();
    silent.set_nonblocking(true).unwrap();
    let start = Instant::now();
    post(b, &editor, &publish("b"), 403);
    let stalled = start.elapsed();
    assert!(silent.accept().is_ok());
    assert!(stalled < Duration::from_secs(3));
    // An impostor with the correct socket mode and a real backend PID
    // still cannot prove the challenge on the issuer's login.
    let pid: i32 = barrier
        .query_one("SELECT pg_backend_pid()", &[])
        .unwrap()
        .get(0);
    thread::scope(|scope| {
        let pending = scope.spawn(|| post(a, &editor, &publish("b"), 403));
        let start = Instant::now();
        let mut stream = loop {
            if let Ok((stream, _)) = silent.accept() {
                break stream;
            }
            assert!(start.elapsed() < Duration::from_secs(3));
            thread::sleep(Duration::from_millis(5));
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        stream.read_exact(&mut [0u8; 88]).unwrap();
        stream.write_all(&pid.to_be_bytes()).unwrap();
        assert_eq!(stream.read(&mut [0]).unwrap(), 0);
        pending.join().unwrap();
    });
    drop(silent);
    issuer.unlink_socket();
    issuer.start();
    assert_eq!(f.count(), 5);
    assert_eq!(post(b, &f.owner, &json!({"key":"a"}), 200)["version"], 1);

    // A blocked write cannot hold the revocation fence indefinitely.
    let mut lock = ledger_barrier(&mut barrier, &schema);
    let start = Instant::now();
    thread::scope(|scope| {
        let pending = scope.spawn(|| post(b, &editor, &publish("b"), 403));
        inserting(&mut lock, &schema);
        pending.join().unwrap();
        lock.commit().unwrap();
    });
    let expired = start.elapsed();
    assert!(expired < Duration::from_secs(4));
    assert_eq!(f.count(), 5);

    // Writer first: the request owns the shared fence until COMMIT.
    let mut lock = ledger_barrier(&mut barrier, &schema);
    let revoke_one = issuer.command("revoke");
    let (receipt, waited) = thread::scope(|scope| {
        let pending = scope.spawn(|| post(a, &editor, &publish("a"), 200));
        let writer = inserting(&mut lock, &schema);
        let change = scope.spawn(move || revoke(revoke_one, 1));
        blocked(
            &mut lock,
            &format!(
                "locktype='advisory' AND classid={LOCK} AND mode='ExclusiveLock' AND {writer}=ANY(pg_blocking_pids(pid))"
            ),
        );
        lock.commit().unwrap();
        (pending.join().unwrap(), change.join().unwrap())
    });
    assert_eq!(
        receipt,
        json!({"commit":true,"id":"publish-a","key":"a","version":2})
    );
    recipient.check(&f, &project);
    // The local operator has not changed either the file or its enabled epoch.
    f.assert_grants(&project, 1, true);
    for host in [a, b] {
        post(host, &editor, &publish("a"), 403);
        post(host, &editor, &publish("b"), 403);
    }
    assert_eq!(f.count(), 6);

    // A stale issue cannot re-enable the previous serial. An actor omitted
    // on resumption retires both the stable binding and the old credential.
    issuer.issue(&snapshot, false);
    snapshot["issuer"]["serial"] = json!(3);
    snapshot["issuer"]["subjects"]
        .as_object_mut()
        .unwrap()
        .remove("former");
    let tokens = snapshot["tokens"].as_object_mut().unwrap();
    tokens.remove(&digest(&former));
    tokens.remove(&digest(&editor));
    let renewed = secret();
    tokens.insert(digest(&renewed), json!("bob"));
    for grant in snapshot["records"].as_object_mut().unwrap().values_mut() {
        grant["members"] = json!(["reader"]);
    }
    snapshot["records"]["author"]["owner"] = json!("dan");
    snapshot["records"]["author"]["approvals"] = json!(["alice", "cam"]);
    let start = Instant::now();
    issuer.issue(&snapshot, true);
    let issued = start.elapsed();
    issuer.stop();
    issuer.start();
    post(a, &editor, &publish("b"), 403);
    post(b, &f.owner, &json!({"key":"b"}), 403);
    f.replace_directory(&snapshot);
    let start = Instant::now();
    f.activate(&project, 1);
    let activated = start.elapsed();
    post(b, &cam, &publish("a"), 403);
    post(a, &editor, &publish("a"), 403);
    let editor = renewed;
    post(a, &editor, &publish("author"), 403);
    assert_eq!(post(b, &editor, &publish("a"), 200), receipt);

    // Invalid changes must neither spend the next serial nor revive a name,
    // a person ID or a token under a different binding.
    let mut next = snapshot.clone();
    next["issuer"]["serial"] = json!(4);
    for (actor, person) in [
        ("bob", "other"),
        ("bob", "person3"),
        ("former", "other"),
        ("former", "person6"),
        ("alias", "person6"),
    ] {
        let mut bad = next.clone();
        bad["issuer"]["subjects"][actor] = json!(person);
        if actor != "bob" {
            bad["tokens"][digest(&secret())] = json!(actor);
            bad["records"]["b"]["members"] = json!(["reader", actor]);
        }
        issuer.issue(&bad, false);
    }
    let mut bad = next.clone();
    bad["tokens"][digest(&former)] = json!("reader");
    issuer.issue(&bad, false);
    bad = next.clone();
    bad["tokens"][digest(&f.editor)] = json!("bob");
    issuer.issue(&bad, false);
    bad = next;
    bad["issuer"]["id"] = json!("different_issuer");
    issuer.issue(&bad, false);

    // Revoker first: queue its exclusive lock behind the test's shared lock.
    // The packaged service must wait behind it and observe the new decision.
    let mut lock = barrier.transaction().unwrap();
    lock.query_one(
        "SELECT pg_advisory_xact_lock_shared($1, hashtext($2))",
        &[&LOCK, &f.ns],
    )
    .unwrap();
    let revoke_three = issuer.command("revoke");
    let cutoff = thread::scope(|scope| {
        let change = scope.spawn(move || revoke(revoke_three, 3));
        let operator = blocked(
            &mut lock,
            &format!(
                "locktype='advisory' AND classid={LOCK} AND mode='ExclusiveLock' AND pg_backend_pid()=ANY(pg_blocking_pids(pid))"
            ),
        );
        let pending = scope.spawn(|| post(b, &editor, &publish("b"), 403));
        blocked(
            &mut lock,
            &format!(
                "locktype='advisory' AND classid={LOCK} AND mode='ShareLock' AND {operator}=ANY(pg_blocking_pids(pid))"
            ),
        );
        lock.commit().unwrap();
        let elapsed = change.join().unwrap();
        pending.join().unwrap();
        elapsed
    });
    post(a, &editor, &publish("b"), 403);
    assert_eq!(f.count(), 6);

    snapshot["issuer"]["serial"] = json!(5);
    issuer.issue(&snapshot, true);
    f.replace_directory(&snapshot);
    f.activate(&project, 2);
    assert_eq!(post(b, &editor, &publish("b"), 200)["version"], 2);
    let current = post(a, &f.owner, &json!({"key":"b"}), 200);
    assert_eq!(current["value"]["status"], "Published");
    let reader = f.member.as_str();
    let baseline = readers(a, b, reader);
    // Hold the activation until at least one unrelated read is queued
    // behind it. Reactivate identical bytes to isolate the wait.
    let mut lock = barrier.transaction().unwrap();
    lock.batch_execute(&format!(
        "LOCK TABLE {schema}.contract IN ACCESS SHARE MODE"
    ))
    .unwrap();
    let mut command = f.grants(&project, 3);
    let queued = thread::scope(|scope| {
        let change = scope.spawn(|| output(&mut command, true));
        let operator = blocked(
            &mut lock,
            &format!(
                "relation='{schema}.contract'::regclass AND mode='AccessExclusiveLock' AND pg_backend_pid()=ANY(pg_blocking_pids(pid))"
            ),
        );
        let jobs = scope.spawn(|| readers(a, b, reader));
        blocked(
            &mut lock,
            &format!(
                "relation='{schema}.contract'::regclass AND mode='AccessShareLock' AND {operator}=ANY(pg_blocking_pids(pid))"
            ),
        );
        lock.commit().unwrap();
        assert_eq!(change.join().unwrap()["epoch"], 4);
        jobs.join().unwrap()
    });
    let idle = revoke(issuer.command("revoke"), 5);
    post(b, &editor, &publish("b"), 403);
    post(a, &f.owner, &json!({"key":"b"}), 403);
    output(f.grants(&project, 4).arg("--disable"), true);
    f.directory(&policy, 1, &["bob", "cam"], false);
    output(&mut f.grants(&project, 5), false);
    output(&mut f.cli(&project, "deploy"), false);
    f.replace_directory(&snapshot);
    output(&mut f.grants(&project, 5), false);
    f.assert_grants(&project, 5, false);
    assert_eq!(f.count(), 7);
    let audit = output(f.cli(&project, "audit").args(["--deep", "--json"]), true);
    assert_eq!(audit["history_rows"], 7);
    println!(
        "{}",
        json!({
            "read_baseline":baseline, "read_during_activation":queued,
            "issuer_issue_us":issued.as_micros(), "operator_activation_us":activated.as_micros(),
            "revoke_idle_us":idle.as_micros(), "revoke_writer_first_us":waited.as_micros(),
            "revoke_issuer_first_us":cutoff.as_micros(), "issuer_stall_us":stalled.as_micros(),
            "blocked_write_us":expired.as_micros(), "history_rows":audit["history_rows"]
        })
    );
}
