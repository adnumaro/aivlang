#![cfg(feature = "server")]
//! Only the Aiv host decides a write. Exercise a separate pair of sender and
//! ledger logins in disposable PostgreSQL schemas with generated credentials.
#![cfg(unix)]
use postgres::{Client, NoTls};
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::{TempDir, tempdir};

#[path = "dispatch/followers.rs"]
mod followers;
#[path = "dispatch/follower_recovery.rs"]
mod followers_recovery;
mod projects;
#[path = "dispatch/ownership.rs"]
mod ownership;
#[path = "dispatch/recovery.rs"]
mod recovery;

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const CHAPTER: &str = "State = Draft | Published\nChapter(status State, text String)\n";
const VOTER: &str = "main _key next Chapter _prior =
  next.text == \"\" -> Reject(\"empty\")
  _ -> Commit
";
const MARK: &str = "private-synthetic-chapter";
fn random() -> String {
    let mut bytes = [0; 32];
    File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut bytes)
        .unwrap();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

struct Fixture {
    project: TempDir,
    owner_url: String,
    service_url: String,
    sender_url: String,
    ns: String,
    service: String,
    sender: String,
    key: String,
    dispatch_key: String,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if let Ok(mut db) = Client::connect(&self.owner_url, NoTls) {
            let done=db.batch_execute(&format!(
                "DROP SCHEMA IF EXISTS aiv_events_{} CASCADE; DROP SCHEMA IF EXISTS aiv_tx_{} CASCADE; DROP ROLE {}; DROP ROLE {};",
                self.ns,self.ns,self.service,self.sender));
            if !thread::panicking() {
                done.unwrap();
            }
        }
    }
}

impl Fixture {
    fn new() -> Self {
        Self::configure("")
    }

    fn configure(access: &str) -> Self {
        let owner_url = std::env::var("AIV_TEST_DATABASE_URL").unwrap();
        let (_, endpoint) = owner_url.split_once('@').unwrap();
        assert!(!endpoint.contains(['@', ',', '?', '#']));
        assert!(endpoint.starts_with("127.0.0.1:") || endpoint.starts_with("localhost:"));
        let mut db = Client::connect(&owner_url, NoTls).unwrap();
        let ns = format!("q_{}", &random()[..16]);
        let service = format!("voter_{ns}");
        let sender = format!("sender_{ns}");
        let login = |db: &mut Client, name: &str| {
            let password = random();
            db.batch_execute(&format!(
                "CREATE ROLE {name} LOGIN NOINHERIT PASSWORD '{password}'"
            ))
            .unwrap();
            format!("postgresql://{name}:{password}@{endpoint}")
        };
        let service_url = login(&mut db, &service);
        let sender_url = login(&mut db, &sender);
        let project = tempdir().unwrap();
        fs::create_dir(project.path().join("src")).unwrap();
        fs::write(project.path().join("src/chapter.aivl"), VOTER).unwrap();
        fs::write(project.path().join("src/domain.aivl"), CHAPTER).unwrap();
        let manifest = format!(
            "entry='chapter'\n[modules.chapter]\nexports=['main']\nimports=['aiv/tx','domain']\ncalls=[]\n[modules.domain]\n[encryption]\ncipher='aes-256-gcm'\nkey_id='v1'\nkey_env='AIV_SECRET'\n[postgres]\nrole='{service}'\n{access}"
        );
        projects::manifest(project.path(), &manifest);
        let f = Self {
            project,
            owner_url,
            service_url,
            sender_url,
            ns,
            sender,
            service,
            key: random(),
            dispatch_key: random(),
        };
        f.ok(f.cmd("build"));
        f.ok(f.cmd("deploy"));
        f
    }

    fn cmd(&self, action: &str) -> Command {
        let mut cmd = Command::new(KIT);
        cmd.arg(action)
            .arg(self.project.path())
            .env("ERL_FLAGS", "+S 1:1 +A 1")
            .env_remove("AIV_TEST_DATABASE_URL")
            .env_remove("AIV_DATABASE_URL")
            .env_remove("AIV_ADMIN_DATABASE_URL")
            .env_remove("AIV_DISPATCH_DATABASE_URL")
            .env_remove("AIV_IDENTITY_FILE")
            .env("AIV_PRIVATE_TERMS", "none")
            .env("AIV_SECRET", &self.key)
            .env("AIV_DISPATCH_KEY", &self.dispatch_key);
        if !matches!(action, "build" | "inspect") {
            cmd.args(["--postgres", &self.ns]);
        }
        if matches!(action, "deploy" | "migrate" | "grants") {
            cmd.env("AIV_ADMIN_DATABASE_URL", &self.owner_url);
        } else {
            cmd.env("AIV_DATABASE_URL", &self.service_url)
                .env("AIV_DISPATCH_DATABASE_URL", &self.sender_url);
        }
        cmd
    }

    fn run(&self, args: &[&str]) -> Command {
        let mut c = self.cmd("dispatch");
        c.args(["--on", "status=Published"]).args(args);
        if args.contains(&"--install") {
            c.env_remove("AIV_DATABASE_URL")
                .env_remove("AIV_DISPATCH_DATABASE_URL")
                .env("AIV_ADMIN_DATABASE_URL", &self.owner_url);
        }
        c
    }

    #[track_caller]
    fn exec(&self, mut c: Command, success: bool) -> Output {
        let is_evidence = c.get_args().next().is_some_and(|s| s == "evidence");
        self.checked_output(c.output().unwrap(), success, is_evidence)
    }

    #[track_caller]
    fn checked_output(&self, out: Output, success: bool, is_evidence: bool) -> Output {
        for stream in [&out.stdout, &out.stderr] {
            let text = String::from_utf8_lossy(stream);
            for secret in [
                MARK,
                &self.key,
                &self.dispatch_key,
                &self.owner_url,
                &self.service_url,
                &self.sender_url,
            ] {
                assert!(
                    !text.contains(secret),
                    "Dispatch leaked content or credentials"
                );
            }
        }
        assert_eq!(
            out.status.success(),
            success,
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        if success || is_evidence {
            let said = String::from_utf8_lossy(&out.stderr);
            // The comparison needs an address of the service, and this program has none.
            let mut others = said.lines().filter(|line| !line.starts_with("Nobody has looked at all of what this program tells"));
            assert_eq!(others.next(), None, "{said}");
        } else {
            assert!(out.stdout.is_empty());
        }
        out
    }
    #[track_caller]
    fn ok(&self, c: Command) -> Output {
        self.exec(c, true)
    }
    #[track_caller]
    fn dispatch(&self, args: &[&str]) -> Value {
        let out = self.ok(self.run(args));
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["ok"], true);
        report
    }
    fn evidence(&self, ok: bool) -> Value {
        let mut c = self.cmd("evidence");
        c.args(["--inbox", "--on", "status=Published", "--profile", "soc2"]);
        let out = self.exec(c, ok);
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["ok"], ok);
        assert_eq!(report["controls"]["postgres"]["status"], "pass");
        assert!(!report.to_string().contains(&self.ns));
        report["controls"]["inbox"].clone()
    }
    #[track_caller]
    fn install(&self) {
        assert_eq!(
            self.dispatch(&["--install", &self.sender])["installed"],
            true
        );
    }
    fn owner(&self) -> Client {
        let mut db = Client::connect(&self.owner_url, NoTls).unwrap();
        db.batch_execute(&format!(
            "SET search_path TO aiv_events_{},pg_temp",
            self.ns
        ))
        .unwrap();
        db
    }
    fn count(&self, sql: &str) -> i64 {
        self.owner().query_one(sql, &[]).unwrap().get(0)
    }

    fn publish(&self, count: usize) {
        self.publish_range(0..count);
    }

    fn publish_range(&self, ids: std::ops::Range<usize>) -> Instant {
        let mut host = Command::new("escript")
            .arg(self.project.path().join("build/chapter.escript"))
            .args(["--postgres", &self.ns])
            .env("ERL_FLAGS", "+S 1:1 +A 1")
            .env_remove("ERL_LIBS")
            .env_remove("AIV_TEST_DATABASE_URL")
            .env_remove("AIV_ADMIN_DATABASE_URL")
            .env("AIV_DATABASE_URL", &self.service_url)
            .env("AIV_SECRET", &self.key)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = host.stdin.take().unwrap();
        let mut output = BufReader::new(host.stdout.take().unwrap());
        let mut ask = |id: String, stage: &str, text: &str| {
            let command =
                json!({"id":id,"key":id,"version":0,"value":{"status":stage,"text":text}});
            writeln!(input, "{command}").unwrap();
            let mut line = String::new();
            assert!(output.read_line(&mut line).unwrap() > 0);
            let result: Value = serde_json::from_str(&line).unwrap();
            if text.is_empty() {
                assert_eq!(result["reject"], "empty");
            } else {
                assert_eq!(result, json!({"commit":true,"id":id,"key":id,"version":1}));
            }
        };
        ask("rejected".into(), "Published", "");
        ask("draft".into(), "Draft", MARK);
        let mut first_ack = None;
        for i in ids {
            ask(format!("r{i}"), "Published", MARK);
            first_ack.get_or_insert_with(Instant::now);
        }
        ask("r0".into(), "Published", MARK);
        drop(input);
        assert!(host.wait().unwrap().success());
        first_ack.unwrap()
    }
}

#[test]
fn inbox_observation_never_stages_and_checks_delivery_identity_beyond_counts() {
    let f = Fixture::new();
    f.install();
    f.publish(3);
    let before = f.dispatch(&["--status"]);
    assert_eq!(before["backlog"], 3);
    assert_eq!(before["pending"], 0);
    assert!(before.get("tickets").is_none());
    assert_eq!(f.count("SELECT count(*) FROM jobs"), 0);
    let staged = f.dispatch(&["--stage-only", "--limit", "1"]);
    let ticket = staged["tickets"][0].as_str().unwrap();
    let partial = f.evidence(true);
    assert_eq!(partial["pending"], 1);
    assert_eq!(partial["backlog"], 2);
    assert!(!partial.to_string().contains(ticket));
    assert_eq!(f.count("SELECT count(*) FROM jobs"), 1);
    assert_eq!(f.dispatch(&["--cancel", ticket])["cancelled"], true);
    f.dispatch(&[]);
    let done = f.evidence(true);
    assert_eq!(done["sent"], 2);
    assert_eq!(done["backlog"], 0);
    assert_eq!(done["cancelled"], 1);
    // Simulate an inconsistent restore. The two totals still agree.
    f.owner()
        .batch_execute("UPDATE jobs SET owner=decode(repeat('00',16),'hex') WHERE state='sent'")
        .unwrap();
    assert_eq!(f.count("SELECT count(*) FROM jobs WHERE state='sent'"), 2);
    assert_eq!(f.count("SELECT count(*) FROM inbox"), 2);
    f.exec(f.run(&["--status"]), false);
    let bad = f.evidence(false);
    assert_eq!(bad["code"], "Q502");
    assert!(bad.get("sent").is_none());
    assert_eq!(f.count("SELECT count(*) FROM inbox"), 2);
}

#[test]
fn replay_drains_only_eligible_commits_and_preserves_service_isolation() {
    let f = Fixture::new();
    f.install();
    f.publish(4);
    let staged = f.dispatch(&["--stage-only", "--limit", "2"]);
    assert_eq!(staged["scanned"], 5);
    assert_eq!(staged["matched"], 4);
    assert_eq!(staged["backlog"], 2);
    assert_eq!(staged["pending"], 2);
    let ticket = staged["tickets"][0].as_str().unwrap();
    assert_eq!(f.dispatch(&["--cancel", ticket])["cancelled"], true);
    assert_eq!(f.dispatch(&["--cancel", ticket])["cancelled"], false);
    let first = f.dispatch(&["--workers", "4"]);
    assert_eq!(first["sent"], 3);
    assert_eq!(first["cancelled"], 1);
    let again = f.dispatch(&[]);
    assert_eq!(again["sent"], 3);
    assert_eq!(again["claims"], 0);
    assert_eq!(f.count("SELECT count(*) FROM ownership"), 3);
    assert_eq!(f.count("SELECT count(*) FROM inbox"), 3);
    assert_eq!(f.count("SELECT count(*) FROM jobs"), 4);
    let mut audit = f.cmd("audit");
    audit.args(["--json", "--deep"]);
    f.ok(audit);
    for (url, table) in [
        (&f.service_url, format!("aiv_events_{}.jobs", f.ns)),
        (&f.sender_url, format!("aiv_tx_{}.ledger", f.ns)),
    ] {
        let mut db = Client::connect(url, NoTls).unwrap();
        let error = db
            .query(&format!("SELECT * FROM {table}"), &[])
            .unwrap_err();
        assert_eq!(error.code().unwrap().code(), "42501");
    }
    f.owner()
        .batch_execute(&format!("GRANT DELETE ON inbox TO {}", f.sender))
        .unwrap();
    f.exec(f.run(&[]), false);
    assert_eq!(f.count("SELECT count(*) FROM inbox"), 3);
}

// The production pool is compiled unchanged against a test-only query adapter.
// Fault scheduling is never compiled into aivk or an application escript.
// Only this synthetic sender is reachable. No source login or key is provided.
const SCHEDULE: &str = r#"#!/usr/bin/env escript
-mode(compile).
-compile(nowarn_unused_function).
main([Mode,Namespace]) ->
    ok = logger:set_primary_config(level,none),
    try
        Options = pg_options("AIV_DISPATCH_DATABASE_URL"),
        Pool = pg_driver(lists:keystore(pool_size,1,Options,{pool_size,2})),
        S = list_to_binary("aiv_events_"++Namespace),
        ets:new(phase,[public,named_table]),
        run(Mode,Pool,S)
    catch _:_ -> halt(74) end.

run("before",Pool,S) ->
    [_] = claim(Pool,S,1),
    wait_for_kill();
run("claim",Pool,S) ->
    [_] = claim(Pool,S,1);
run("after",Pool,S) ->
    [{Ticket,Fresh}] = claim(Pool,S,1),
    #{rows:=[[Old]]} = pg_query(Pool,<<"SELECT owner FROM ",S/binary,
                          ".ownership WHERE ticket=$1 AND attempt=1">>,[Ticket]),
    true = Old =/= Fresh,
    no_authority = deliver(Pool,S,Ticket,Old),
    #{rows:=[[0]]} = pg_query(Pool,<<"SELECT count(*) FROM ",S/binary,".inbox">>,[]),
    committed = deliver(Pool,S,Ticket,Fresh),
    wait_for_kill();
run("partial",Pool,S) ->
    Committed = claim(Pool,S,4),
    4 = length(Committed),
    4 = length(claim(Pool,S,4)),
    lists:foreach(fun({Ticket,Owner}) -> committed = deliver(Pool,S,Ticket,Owner) end,Committed),
    wait_for_kill();
run("supervisor",Pool,S) ->
    #{claims:=2,worker_failures:=1} = wave(Pool,S,2,before_commit),
    #{claims:=1,worker_failures:=1} = wave(Pool,S,1,after_commit),
    #{claims:=3,worker_failures:=3} = wave(Pool,S,3,permanent),
    ok.

wave(Pool,S,N,Mode) ->
    ets:insert(phase,{fault,Mode}),
    supervise(Pool,S,1,N,#{claims=>0,worker_failures=>0}).

wait_for_kill() ->
    ok = io:put_chars("ready\n"),
    receive after 15000 -> halt(75) end.

pg_query(Conn,<<"WITH completed",_/binary>>=SQL,Params) ->
    case ets:take(phase,fault) of
        [{_,before_commit}] -> exit(self(),kill);
        [{_,after_commit}] -> sender_query(Conn,SQL,Params),exit(self(),kill);
        [{_,permanent}=Fault] -> ets:insert(phase,Fault),exit(self(),kill);
        [] -> sender_query(Conn,SQL,Params)
    end;
pg_query(Conn,SQL,Params) -> sender_query(Conn,SQL,Params).
"#;

fn sender_script(schedule: &str) -> String {
    // Keep the production lease protocol intact. Give the fixture a separate
    // name for the driver's query entry so it can schedule a lost response.
    let server = include_str!("../../../packages/server/postgres.hrl");
    let start = server.find("\npg_driver(Options) ->").unwrap();
    let end = server.find("\npg_binding(").unwrap();
    let client = server[start..end].replace("\npg_query(", "\nsender_query(");
    [
        schedule,
        include_str!("../../../packages/server/dispatch_pool.hrl"),
        include_str!("../../../packages/postgres/connect.hrl"),
        include_str!("../../../packages/postgres/query.hrl"),
        &client,
    ]
    .join("\n")
}

fn scheduler(f: &Fixture, mode: &str) -> Command {
    let path = f.project.path().join("scheduler.escript");
    fs::write(&path, sender_script(SCHEDULE)).unwrap();
    let mut cmd = Command::new("escript");
    cmd.env_clear();
    for var in ["PATH", "HOME", "TMPDIR", "LANG"] {
        if let Some(value) = std::env::var_os(var) {
            cmd.env(var, value);
        }
    }
    cmd.arg(path)
        .arg(mode)
        .arg(&f.ns)
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .env("ERL_CRASH_DUMP_SECONDS", "0")
        .env("AIV_DISPATCH_DATABASE_URL", &f.sender_url);
    cmd
}

fn interrupt(f: &Fixture, mode: &str) {
    use std::os::unix::process::ExitStatusExt;
    let mut actor = scheduler(f, mode).stdout(Stdio::piped()).spawn().unwrap();
    let pipe = actor.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut ready = String::new();
        let _ = BufReader::new(pipe).read_line(&mut ready);
        let _ = tx.send(ready);
    });
    let ready = rx.recv_timeout(Duration::from_secs(30));
    let _ = actor.kill();
    let result = actor.wait().unwrap();
    assert_eq!(
        ready.as_deref(),
        Ok("ready\n"),
        "{mode} barrier failed {result:?}"
    );
    assert_eq!(result.signal(), Some(9));
}

#[test]
#[ignore = "bounded load and process kills, requires disposable PostgreSQL and OTP"]
fn dispatch_sustained_recovery() {
    recovery::run();
}

#[test]
fn a_waiting_sweep_keeps_its_cutoff_and_the_next_claim_has_a_full_lease() {
    let f = Fixture::new();
    f.install();
    let mut db = f.owner();
    db.batch_execute(
        "INSERT INTO jobs(ticket,state,attempt,owner,expires)
         SELECT repeat(n::text,32)::bytea,'active',n,repeat(n::text,16)::bytea,'-infinity'
         FROM (VALUES (1),(3)) attempts(n);
         INSERT INTO ownership(ticket,attempt,owner)
         SELECT ticket,n,repeat(n::text,16)::bytea FROM jobs, generate_series(1,attempt) n",
    ).unwrap();
    let mut tx = db.transaction().unwrap();
    tx.query("SELECT ticket FROM jobs FOR UPDATE", &[]).unwrap();
    let actor = scheduler(&f, "claim").stderr(Stdio::piped()).spawn().unwrap();
    followers::blocked(&mut tx, "locktype='transactionid' AND pg_backend_pid()=ANY(pg_blocking_pids(pid))");
    // Both leases now end after the sweep started but before the selection starts.
    tx.batch_execute("UPDATE jobs SET expires=statement_timestamp()").unwrap();
    tx.commit().unwrap();
    f.checked_output(actor.wait_with_output().unwrap(), true, false);
    // Rechecking the locked row with a moving clock would already mark it dead.
    // A transaction timestamp would miss the retry or shorten its two seconds.
    assert_eq!(f.count(
        "SELECT count(*) FROM jobs a, jobs b
         WHERE a.attempt=3 AND a.state='active' AND b.attempt=2 AND b.state='active'
         AND b.expires>=a.expires+interval '2 seconds'"
    ), 1);
}

#[test]
fn interrupted_leases_and_lost_acknowledgements_preserve_one_materialization() {
    let f = Fixture::new();
    f.install();
    f.publish(4);
    assert_eq!(f.dispatch(&["--stage-only"])["pending"], 4);
    interrupt(&f, "before");
    assert_eq!(f.count("SELECT count(*) FROM inbox"), 0);
    assert_eq!(f.count("SELECT count(*) FROM jobs WHERE state='active'"), 1);
    // Advance only the test lease. Avoid depending on scheduler timing.
    f.owner()
        .batch_execute(
            "UPDATE jobs SET expires=clock_timestamp()-interval '1 second' WHERE state='active'",
        )
        .unwrap();
    let expired = f.dispatch(&["--status"]);
    assert_eq!(expired["expired"], 1);
    assert_eq!(expired["active"], 1);
    assert_eq!(expired["retries"], 0);
    interrupt(&f, "after");
    assert_eq!(f.count("SELECT count(*) FROM inbox"), 1);
    assert_eq!(
        f.count(
            "SELECT count(*) FROM ownership o JOIN inbox i USING(ticket,owner) WHERE attempt=2"
        ),
        1
    );
    f.ok(scheduler(&f, "supervisor"));
    let report = f.dispatch(&[]);
    assert_eq!(report["sent"], 3);
    assert_eq!(report["dead"], 1);
    let reviewed = f.evidence(false);
    assert_eq!(reviewed["code"], "Q503");
    assert_eq!(reviewed["dead"], 1);
    assert_eq!(reviewed["retries"], 4);
    assert_eq!(reviewed["sent"], 3);
    assert_eq!(report["claims"], 0);
    assert_eq!(f.count("SELECT count(*) FROM ownership"), 8);
    assert_eq!(f.count("SELECT count(DISTINCT owner) FROM ownership"), 8);
    assert_eq!(
        f.count("SELECT count(*) FROM jobs WHERE state='dead' AND attempt=3"),
        1
    );
    assert_eq!(
        f.count("SELECT count(*) FROM inbox JOIN jobs USING(ticket,owner) WHERE state='sent'"),
        3
    );
    assert_eq!(f.count("SELECT count(*) FROM jobs WHERE state='active'"), 0);
}

fn rotate(f: &mut Fixture) {
    let manifest = f.project.path().join("aiv.toml");
    let previous = f.project.path().join("previous.toml");
    let old = fs::read_to_string(&manifest).unwrap();
    fs::write(&previous, old.replace("AIV_SECRET", "AIV_PREVIOUS_SECRET")).unwrap();
    fs::write(&manifest, old.replace("v1", "v2")).unwrap();
    let old_key = std::mem::replace(&mut f.key, random());
    let mut migrate = f.cmd("migrate");
    migrate
        .arg("--leaked")
        .arg("--from")
        .arg(&previous)
        .env("AIV_PREVIOUS_SECRET", &old_key);
    f.ok(migrate);
}

#[test]
fn two_independent_dispatchers_share_one_inbox_and_rotation_preserves_tickets() {
    let mut f = Fixture::new();
    f.install();
    const N: i64 = 128;
    f.publish(N as usize);
    let start = Instant::now();
    let reports = thread::scope(|s| {
        let run = || f.dispatch(&["--workers", "4", "--limit", "128"]);
        let a = s.spawn(run);
        let b = s.spawn(run);
        [a.join().unwrap(), b.join().unwrap()]
    });
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(60));
    assert_eq!(
        reports
            .iter()
            .map(|r| r["claims"].as_i64().unwrap())
            .sum::<i64>(),
        N
    );
    assert_eq!(f.count("SELECT count(*) FROM inbox"), N);
    assert_eq!(f.count("SELECT count(*) FROM ownership"), N);
    println!(
        "dispatch: {N} notifications, two processes x four workers, {} ms including startup",
        elapsed.as_millis()
    );
    let mut wrong_key = f.run(&[]);
    wrong_key.env("AIV_DISPATCH_KEY", random());
    f.exec(wrong_key, false);
    let mut wrong_selector = f.cmd("dispatch");
    wrong_selector.args(["--on", "status=Draft"]);
    f.exec(wrong_selector, false);
    let mut invalid_selector = f.cmd("dispatch");
    invalid_selector.args(["--on", "text=Draft"]);
    let failure = f.exec(invalid_selector, false);
    assert!(String::from_utf8_lossy(&failure.stderr).contains("Q501"));
    rotate(&mut f);
    let rotated = f.dispatch(&[]);
    assert_eq!(rotated["matched"], N);
    assert_eq!(rotated["sent"], N);
    assert_eq!(rotated["staged"], 0);
    assert_eq!(rotated["claims"], 0);
    // Existing tickets are protected against replay from an older source.
    f.owner()
        .batch_execute(&format!("DELETE FROM aiv_tx_{}.ledger", f.ns))
        .unwrap();
    f.exec(f.run(&[]), false);
    assert_eq!(f.count("SELECT count(*) FROM inbox"), N);
}

#[test]
fn protected_publication_derives_its_selector_and_rechecks_quorum_at_execution() {
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::OpenOptionsExt;
    let f =
        Fixture::configure("[access]\npublish='status'\nminimum=2\nread={status='member Exp'}\n");
    let mut inspect = f.cmd("inspect");
    inspect.arg("--json");
    let details: Value = serde_json::from_slice(&f.ok(inspect).stdout).unwrap();
    let policy = details["access"]["policy"].as_str().unwrap();
    let owner = random();
    let editor = random();
    let digest = |s: &str| {
        Sha256::digest(s.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    let file = f.project.path().join("actors.json");
    let grant = |reviewers: [&str; 2]| {
        let pending = f.project.path().join("pending.json");
        let writer = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&pending)
            .unwrap();
        serde_json::to_writer(writer,&json!({
            "namespace":f.ns,"policy":policy,"tokens":{(digest(&owner)):"alice",(digest(&editor)):"bob"},
            "records":{"k":{"owner":"alice","members":[],"editors":["bob","cam"],"revision":1,"approvals":reviewers}}
        })).unwrap();
        fs::rename(pending, &file).unwrap();
    };
    let activate = |expected: &str| {
        let mut command = f.cmd("grants");
        command
            .args(["--expect", expected])
            .env("AIV_IDENTITY_FILE", &file)
            .env_remove("AIV_DISPATCH_KEY");
        f.ok(command);
    };
    grant(["bob", "bob"]);
    activate("0");
    let mut install = f.cmd("dispatch");
    install
        .args(["--install", &f.sender])
        .env_remove("AIV_DATABASE_URL")
        .env_remove("AIV_DISPATCH_DATABASE_URL")
        .env("AIV_ADMIN_DATABASE_URL", &f.owner_url);
    f.ok(install);
    let mut other = f.cmd("dispatch");
    other.args(["--on", "status=Draft"]);
    let denied = f.exec(other, false);
    assert!(String::from_utf8_lossy(&denied.stderr).contains("Q501"));
    let mut host = f
        .cmd("run")
        .env("AIV_IDENTITY_FILE", &file)
        .env_remove("AIV_DISPATCH_KEY")
        .env_remove("AIV_DISPATCH_DATABASE_URL")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = host.stdin.take().unwrap();
    let mut output = BufReader::new(host.stdout.take().unwrap());
    let mut request = |credential: &str, command: &Value| {
        writeln!(input, "{credential} {command}").unwrap();
        let mut line = String::new();
        assert!(output.read_line(&mut line).unwrap() > 0);
        assert!(!line.contains(MARK) && !line.contains(credential));
        serde_json::from_str::<Value>(&line).unwrap()
    };
    let draft = json!({"id":"r1","key":"k","version":0,"value":{"status":"Draft","text":MARK}});
    let publish = json!({"id":"r2","key":"k","version":1,"publish":true});
    assert_eq!(request(&owner, &draft)["commit"], true);
    assert_eq!(request(&editor, &publish)["error"], "denied");
    let dispatch = || serde_json::from_slice::<Value>(&f.ok(f.cmd("dispatch")).stdout).unwrap();
    assert_eq!(dispatch()["matched"], 0);
    grant(["bob", "cam"]);
    // Replacing the file alone must not grant access to the pending publication.
    assert_eq!(request(&editor, &publish)["error"], "denied");
    activate("1");
    let saved = request(&editor, &publish);
    assert_eq!(saved["commit"], true);
    assert_eq!(request(&editor, &publish), saved);
    drop(input);
    let result = host.wait_with_output().unwrap();
    assert!(result.status.success() && result.stderr.is_empty());
    let sent = dispatch();
    assert_eq!(sent["matched"], 1);
    assert_eq!(sent["sent"], 1);
    assert_eq!(dispatch()["claims"], 0);
    // A changed plaintext projection cannot silently alter dispatch.
    f.owner()
        .batch_execute(&format!("UPDATE aiv_tx_{}.ledger SET visible='{{}}'", f.ns))
        .unwrap();
    f.exec(f.cmd("dispatch"), false);
    assert_eq!(f.count("SELECT count(*) FROM inbox"), 1);
}
