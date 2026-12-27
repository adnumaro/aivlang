//! The tables and functions without a service. The service login sends the
//! statements, and the deployment login is no superuser, as in a deployment.
use aiv_postgres::policy::{self, Forms, Plan, Token};
use postgres::{Client, NoTls, error::SqlState};
use sha2::{Digest, Sha256};
use std::{
    thread,
    time::{Duration, Instant},
};

const PROOF: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const FORMS: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const OTHER: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const SHAPE: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";

fn hash(text: &str) -> Vec<u8> {
    Sha256::digest(text.as_bytes()).to_vec()
}

pub(super) struct Space {
    pub(super) admin: Client,
    endpoint: String,
    pub(super) ns: String,
    share: &'static str,
    owned: i32,
}

impl Drop for Space {
    fn drop(&mut self) {
        let ns = &self.ns;
        let done = self.admin.batch_execute(&format!(
            "SELECT pg_advisory_xact_lock(4711);
             DROP SCHEMA IF EXISTS aiv_tx_{ns} CASCADE;
             DROP OWNED BY deploy_{ns}; DROP ROLE deploy_{ns}; DROP ROLE serve_{ns}"
        ));
        if !thread::panicking() {
            done.unwrap();
        }
    }
}

impl Space {
    // Two rights on one database cannot change at once, so the tests take turns.
    pub(super) fn empty() -> Self {
        let url = std::env::var("AIV_TEST_DATABASE_URL").unwrap();
        let (_, endpoint) = url.split_once('@').unwrap();
        assert!(endpoint.starts_with("127.0.0.1:") || endpoint.starts_with("localhost:"));
        let mut admin = Client::connect(&url, NoTls).unwrap();
        let id: String = admin
            .query_one("SELECT substr(md5(gen_random_uuid()::text), 1, 12)", &[])
            .unwrap()
            .get(0);
        let ns = format!("p{id}");
        let db = endpoint.split_once('/').unwrap().1;
        admin
            .batch_execute(&format!(
                "SELECT pg_advisory_xact_lock(4711);
                 CREATE ROLE deploy_{ns} LOGIN NOINHERIT PASSWORD '{id}';
                 CREATE ROLE serve_{ns} LOGIN NOINHERIT PASSWORD '{id}';
                 GRANT CREATE ON DATABASE {db} TO deploy_{ns}"
            ))
            .unwrap();
        Self {
            endpoint: endpoint.into(),
            admin,
            ns,
            share: "none",
            owned: 0,
        }
    }

    fn new(share: &'static str, owned: i32) -> Self {
        let mut space = Self::empty();
        (space.share, space.owned) = (share, owned);
        let role = space.role();
        let plan = space.plan(&role, true);
        let mut db = space.deployer();
        policy::deploy(&mut db, &plan).unwrap();
        let forms = Forms {
            digest: FORMS,
            share,
            owned,
        };
        assert_eq!(policy::activate_people(&mut db, &plan, 0, &forms), Ok(1));
        space
    }

    pub(super) fn role(&self) -> String {
        format!("serve_{}", self.ns)
    }

    fn plan<'a>(&'a self, role: &'a str, people: bool) -> Plan<'a> {
        Plan {
            namespace: &self.ns,
            role,
            read_only: false,
            projected: false,
            guarded: true,
            people,
            sessions: false,
            shape: SHAPE,
            cipher: "aes-256-gcm",
            key_id: "v1",
            proof: PROOF,
        }
    }

    pub(super) fn url(&self, kind: &str) -> String {
        let (ns, endpoint) = (&self.ns, &self.endpoint);
        format!("postgresql://{kind}_{ns}:{}@{endpoint}", &ns[1..])
    }

    fn login(&self, kind: &str) -> Client {
        Client::connect(&self.url(kind), NoTls).unwrap()
    }

    fn deployer(&self) -> Client {
        self.login("deploy")
    }

    fn service(&self) -> Service {
        let mut db = self.login("serve");
        // The functions refuse a connection without a limit for its statements.
        db.batch_execute("SET statement_timeout = '4s'").unwrap();
        Service {
            db,
            schema: format!("aiv_tx_{}", self.ns),
            proof: PROOF,
            share: self.share,
            owned: self.owned,
        }
    }

    fn add(&self, name: &str, secret: &str) {
        let role = self.role();
        let row = Token {
            token: &hash_twice(secret),
            person: &hash(name),
            sealed: &seal(secret),
        };
        assert_eq!(
            policy::add_token(&mut self.deployer(), &self.plan(&role, true), &row),
            Ok(true)
        );
    }

    fn issues(&self) -> Vec<String> {
        let role = self.role();
        policy::audit(&mut self.deployer(), &self.plan(&role, true)).unwrap()
    }

    pub(super) fn one<T: postgres::types::FromSqlOwned>(&mut self, sql: &str) -> T {
        let sql = sql.replace("$S", &format!("aiv_tx_{}", self.ns));
        self.admin.query_one(&sql, &[]).unwrap().get(0)
    }

    pub(super) fn run(&mut self, sql: &str) {
        let sql = sql.replace("$S", &format!("aiv_tx_{}", self.ns));
        self.admin.batch_execute(&sql).unwrap();
    }
}

fn hash_twice(secret: &str) -> Vec<u8> {
    Sha256::digest(hash(secret)).to_vec()
}

/// The database cannot tell a seal from other bytes. It only compares them.
fn seal(text: &str) -> Vec<u8> {
    hash(&format!("seal {text}"))
}

struct Service {
    db: Client,
    schema: String,
    proof: &'static str,
    share: &'static str,
    owned: i32,
}

impl Service {
    /// Each person has a token with their own name here.
    fn create(&mut self, name: &str, record: &str) -> bool {
        let sql = format!(
            "SELECT {}.create_record($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
            self.schema
        );
        self.db
            .query_one(
                &sql,
                &[
                    &self.proof,
                    &FORMS,
                    &hash(name),
                    &seal(name),
                    &hash(record),
                    &hash(&format!("create {record}")),
                    &seal("frame"),
                    &seal(&format!("{record} {name}")),
                    &seal("history"),
                    &self.owned,
                ],
            )
            .unwrap()
            .get(0)
    }

    fn share(&mut self, name: &str, record: &str, person: &str, role: i16) -> bool {
        self.share_with(name, record, person, role, &hash(name))
    }

    fn share_with(
        &mut self,
        name: &str,
        record: &str,
        person: &str,
        role: i16,
        token: &[u8],
    ) -> bool {
        let sql = format!(
            "SELECT {}.share($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
            self.schema
        );
        self.db
            .query_one(
                &sql,
                &[
                    &self.proof,
                    &FORMS,
                    &token,
                    &seal(name),
                    &hash(record),
                    &seal(&format!("{record} {name}")),
                    &hash(person),
                    &role,
                    &seal(&format!("{record} {person}")),
                    &seal("history"),
                    &self.share,
                ],
            )
            .unwrap()
            .get(0)
    }

    /// The least role is that of an editor, so that a grant can be revoked at all.
    fn write(&mut self, name: &str, record: &str, request: &str, revision: i64) -> Option<i64> {
        self.write_with(
            name,
            record,
            request,
            revision,
            &seal(&format!("{record} {name}")),
        )
    }

    fn write_with(
        &mut self,
        name: &str,
        record: &str,
        request: &str,
        revision: i64,
        grant: &[u8],
    ) -> Option<i64> {
        let sql = write(&self.schema);
        self.db
            .query_one(
                &sql,
                &[
                    &self.proof,
                    &FORMS,
                    &hash(name),
                    &seal(name),
                    &hash(record),
                    &grant,
                    &2i16,
                    &hash(request),
                    &revision,
                    &seal("frame"),
                ],
            )
            .unwrap()
            .get(0)
    }
}

fn write(schema: &str) -> String {
    format!("SELECT {schema}.write($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)")
}

/// Wait until somebody in this database waits for a lock.
pub(super) fn waiting(space: &mut Space, wanted: i64) {
    let role = space.ns.clone();
    let start = Instant::now();
    loop {
        let found: i64 = space
            .admin
            .query_one(
                "SELECT count(*) FROM pg_stat_activity WHERE wait_event_type = 'Lock' AND usename LIKE '%' || $1::text",
                &[&role],
            )
            .unwrap()
            .get(0);
        if found == wanted {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(3), "{found} wait");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_service_login_changes_no_table_by_itself() {
    let space = Space::new("owner", 5);
    space.add("alice", "alice");
    let mut service = space.service();
    assert!(service.create("alice", "one"));
    let rows = "decode(repeat('ab', 32), 'hex')";
    for table in [
        "contract",
        "ledger",
        "people",
        "tokens",
        "grants",
        "grant_history",
    ] {
        let name = format!("{}.{table}", service.schema);
        let column = match table {
            "contract" => "share = 'none'".to_owned(),
            "ledger" | "grants" => format!("entity_key = {rows}"),
            _ => format!("person = {rows}"),
        };
        for sql in [
            format!("INSERT INTO {name} DEFAULT VALUES"),
            format!("UPDATE {name} SET {column}"),
            format!("DELETE FROM {name}"),
            format!("TRUNCATE {name}"),
        ] {
            let error = service.db.batch_execute(&sql).unwrap_err();
            assert_eq!(
                error.code(),
                Some(&SqlState::INSUFFICIENT_PRIVILEGE),
                "{sql}"
            );
        }
        let read = service
            .db
            .query(&format!("SELECT count(*) FROM {name}"), &[]);
        assert_eq!(
            read.is_ok(),
            !matches!(table, "people" | "grant_history"),
            "{table}"
        );
    }
    let next = format!("SELECT nextval('{}.grant_seq')", service.schema);
    assert!(service.db.query(&next, &[]).is_err());
    assert_eq!(space.issues(), Vec::<String>::new());
}

#[test]
fn only_the_form_and_the_own_role_say_who_may_share() {
    let mut space = Space::new("owner", 5);
    for name in ["alice", "bob", "carol"] {
        space.add(name, name);
    }
    let mut service = space.service();
    assert!(service.create("alice", "one"));
    assert!(service.share("alice", "one", "bob", 2));
    assert!(service.share("alice", "one", "carol", 1));
    // Neither an editor nor a member nor a token that nobody has.
    assert!(!service.share("bob", "one", "carol", 2));
    assert!(!service.share("carol", "one", "bob", 0));
    assert!(!service.share("nobody", "one", "bob", 1));
    // What the table holds of a token is no token.
    assert!(!service.share_with("alice", "one", "bob", 1, &hash_twice("alice")));
    // No second owner, no change of the own role, no other number.
    assert!(!service.share("alice", "one", "bob", 3));
    assert!(!service.share("alice", "one", "alice", 1));
    assert!(!service.share("alice", "one", "bob", -1));
    // A name that nobody has yet gets the same answer as any other.
    assert!(service.share("alice", "one", "dora", 1));
    assert!(service.share("alice", "one", "erin", 0));
    // The same again changes nothing, and the history has each change once.
    assert!(service.share("alice", "one", "bob", 2));
    assert!(service.share("alice", "one", "bob", 0));
    assert!(service.share("alice", "one", "bob", 0));
    let history: String =
        space.one("SELECT string_agg(role::text, ',' ORDER BY at) FROM $S.grant_history");
    assert_eq!(history, "3,2,1,1,0");
    let state: String = space.one("SELECT string_agg(role::text, ',' ORDER BY seq) FROM $S.grants");
    assert_eq!(state, "3,1,1");

    // With share.by=editor an editor gives and takes only the role below.
    let role = space.role();
    let forms = Forms {
        digest: FORMS,
        share: "editor",
        owned: 5,
    };
    policy::activate_people(&mut space.deployer(), &space.plan(&role, true), 1, &forms).unwrap();
    // The service names the rule of its forms, and another one in the table stops it.
    assert!(!service.share("alice", "one", "bob", 2));
    service.share = "editor";
    assert!(service.share("alice", "one", "bob", 2));
    assert!(service.share("alice", "one", "frank", 2));
    assert!(service.share("bob", "one", "dora", 0));
    assert!(service.share("bob", "one", "dora", 1));
    assert!(!service.share("bob", "one", "dora", 2));
    assert!(!service.share("bob", "one", "frank", 1));
    assert!(!service.share("bob", "one", "alice", 0));
    assert!(!service.share("carol", "one", "dora", 0));
    // Without the permission of the form not even the owner shares.
    let forms = Forms {
        digest: FORMS,
        share: "none",
        owned: 5,
    };
    policy::activate_people(&mut space.deployer(), &space.plan(&role, true), 2, &forms).unwrap();
    service.share = "none";
    assert!(!service.share("alice", "one", "dora", 1));
}

#[test]
fn whoever_does_not_own_a_record_can_leave_it() {
    let mut space = Space::new("owner", 5);
    for name in ["alice", "bob", "carol"] {
        space.add(name, name);
    }
    let mut service = space.service();
    assert!(service.create("alice", "one"));
    assert!(service.share("alice", "one", "bob", 2));
    assert!(service.share("alice", "one", "carol", 1));
    assert!(!service.share("bob", "one", "bob", 1));
    assert!(service.share("bob", "one", "bob", 0));
    assert!(!service.share("bob", "one", "bob", 0));
    assert!(!service.share("alice", "one", "alice", 0));
    // Also when the form lets nobody share any more.
    space.run("UPDATE $S.contract SET share = 'none'");
    service.share = "none";
    assert!(service.share("carol", "one", "carol", 0));
    assert_eq!(space.one::<i64>("SELECT count(*) FROM $S.grants"), 1);
    assert_eq!(
        space.one::<i64>("SELECT count(*) FROM $S.grant_history WHERE role = 0 AND actor = person"),
        2
    );
}

#[test]
fn an_editor_removes_no_grant_that_an_owner_has_just_given() {
    let mut space = Space::new("editor", 5);
    for name in ["alice", "bob"] {
        space.add(name, name);
    }
    let mut service = space.service();
    assert!(service.create("alice", "one"));
    assert!(service.share("alice", "one", "bob", 2));
    for (role, removed) in [(2i16, false), (1, true)] {
        // The lock lets the function look for a row, and holds what removes it.
        let schema = service.schema.clone();
        let url = std::env::var("AIV_TEST_DATABASE_URL").unwrap();
        let mut blocker = Client::connect(&url, NoTls).unwrap();
        let mut owner = blocker.transaction().unwrap();
        owner
            .batch_execute(&format!("LOCK TABLE {schema}.grants IN SHARE MODE"))
            .unwrap();
        let answer = thread::scope(|scope| {
            let editor = scope.spawn(|| service.share("bob", "one", "carol", 0));
            waiting(&mut space, 1);
            owner
                .execute(
                    &format!("INSERT INTO {schema}.grants VALUES ($1, $2, $3, 100, $4)"),
                    &[&hash("one"), &hash("carol"), &role, &seal("one carol")],
                )
                .unwrap();
            owner.commit().unwrap();
            editor.join().unwrap()
        });
        assert_eq!(answer, removed);
        let left: i64 = space.one("SELECT count(*) FROM $S.grants WHERE seq = 100");
        assert_eq!(left, i64::from(!removed));
        space.run("DELETE FROM $S.grants WHERE seq = 100");
    }
}

#[test]
fn a_write_needs_the_next_number_and_a_new_request() {
    let mut space = Space::new("owner", 5);
    for name in ["alice", "carol"] {
        space.add(name, name);
    }
    let mut service = space.service();
    assert!(service.create("alice", "one"));
    assert!(service.share("alice", "one", "carol", 1));
    assert_eq!(service.write("alice", "one", "r2", 2), Some(2));
    assert_eq!(service.write("alice", "one", "r2", 3), None);
    assert_eq!(service.write("alice", "one", "r9", 9), None);
    assert_eq!(service.write("alice", "one", "again", 2), None);
    assert_eq!(service.write("carol", "one", "r3", 3), None);
    assert_eq!(service.write("nobody", "one", "r3", 3), None);
    assert_eq!(service.write("alice", "other", "r3", 1), None);
    // The service names the sealed bytes that it opened. Other ones are another row.
    assert_eq!(
        service.write_with("alice", "one", "r3", 3, &seal("one carol")),
        None
    );
    service.proof = OTHER;
    assert_eq!(service.write("alice", "one", "r3", 3), None);
    assert!(!service.create("alice", "two"));
    assert!(!service.share("alice", "one", "carol", 0));
    service.proof = PROOF;
    // A connection that could lose a commit gets nothing.
    service
        .db
        .batch_execute("SET synchronous_commit = off")
        .unwrap();
    assert_eq!(service.write("alice", "one", "r3", 3), None);
    service
        .db
        .batch_execute("RESET synchronous_commit")
        .unwrap();
    // Neither does one on which a statement has no end.
    service
        .db
        .batch_execute("SET statement_timeout = 0")
        .unwrap();
    assert_eq!(service.write("alice", "one", "r3", 3), None);
    service
        .db
        .batch_execute("SET statement_timeout = '4s'")
        .unwrap();
    assert_eq!(service.write("alice", "one", "r3", 3), Some(3));
    assert_eq!(space.one::<i64>("SELECT count(*) FROM $S.ledger"), 3);
}

/// Hold a write of `name` open, let `then` start against it, and end the write.
fn against_writer<T: Send>(
    space: &mut Space,
    name: &str,
    revision: i64,
    waits: bool,
    then: impl FnOnce() -> T + Send,
) -> T {
    let mut writer = space.service();
    let sql = write(&writer.schema);
    let mut tx = writer.db.transaction().unwrap();
    let done: Option<i64> = tx
        .query_one(
            &sql,
            &[
                &PROOF,
                &FORMS,
                &hash(name),
                &seal(name),
                &hash("one"),
                &seal(&format!("one {name}")),
                &2i16,
                &hash(&format!("held {revision}")),
                &revision,
                &seal("frame"),
            ],
        )
        .unwrap()
        .get(0);
    assert_eq!(done, Some(revision));
    thread::scope(|scope| {
        let other = scope.spawn(then);
        if waits {
            waiting(space, 1);
            assert!(!other.is_finished());
            tx.commit().unwrap();
            other.join().unwrap()
        } else {
            let value = other.join().unwrap();
            tx.commit().unwrap();
            value
        }
    })
}

#[test]
fn a_revocation_waits_only_for_the_writer_with_that_grant() {
    let mut space = Space::new("owner", 5);
    for name in ["alice", "bob"] {
        space.add(name, name);
    }
    let mut service = space.service();
    assert!(service.create("alice", "one"));
    assert!(service.create("alice", "two"));
    for name in ["bob", "carol"] {
        assert!(service.share("alice", "one", name, 2));
        assert!(service.share("alice", "two", name, 2));
    }
    // Another person of the record and another record go on at once.
    let mut other = space.service();
    against_writer(&mut space, "bob", 2, false, || {
        assert!(other.share("alice", "one", "carol", 0));
        assert!(other.share("alice", "two", "bob", 0));
    });
    let mut other = space.service();
    assert!(against_writer(&mut space, "bob", 3, true, || {
        other.share("alice", "one", "bob", 0)
    }));
    assert_eq!(service.write("bob", "one", "late", 4), None);
    // A token that an operator removes waits for its writer too.
    let role = space.role();
    assert!(service.share("alice", "one", "bob", 2));
    let (mut deployer, ns) = (space.deployer(), space.ns.clone());
    let removed = against_writer(&mut space, "bob", 4, true, || {
        let plan = Plan {
            namespace: &ns,
            role: &role,
            read_only: false,
            projected: false,
            guarded: true,
            people: true,
            sessions: false,
            shape: SHAPE,
            cipher: "aes-256-gcm",
            key_id: "v1",
            proof: PROOF,
        };
        policy::remove_tokens(&mut deployer, &plan, &hash("bob"), None)
    });
    assert_eq!(removed, Ok(1));
    assert_eq!(service.write("bob", "one", "gone", 5), None);
}

#[test]
fn one_of_two_writers_of_a_revision_wins() {
    let mut space = Space::new("owner", 5);
    space.add("alice", "alice");
    let mut service = space.service();
    assert!(service.create("alice", "one"));
    let second = against_writer(&mut space, "alice", 2, true, || {
        service.write("alice", "one", "other", 2)
    });
    assert_eq!(second, None);
    assert_eq!(space.one::<i64>("SELECT max(revision) FROM $S.ledger"), 2);
}

#[test]
fn a_change_of_the_forms_waits_for_the_writer_and_stops_the_next_one() {
    let mut space = Space::new("owner", 5);
    space.add("alice", "alice");
    let mut service = space.service();
    assert!(service.create("alice", "one"));
    let (role, ns) = (space.role(), space.ns.clone());
    let mut deployer = space.deployer();
    let epoch = against_writer(&mut space, "alice", 2, true, || {
        let plan = Plan {
            namespace: &ns,
            role: &role,
            read_only: false,
            projected: false,
            guarded: true,
            people: true,
            sessions: false,
            shape: SHAPE,
            cipher: "aes-256-gcm",
            key_id: "v1",
            proof: PROOF,
        };
        let forms = Forms {
            digest: OTHER,
            share: "owner",
            owned: 5,
        };
        policy::activate_people(&mut deployer, &plan, 1, &forms)
    });
    assert_eq!(epoch, Ok(2));
    assert_eq!(service.write("alice", "one", "old", 3), None);
    // A writer that waits behind the change sees it.
    space.run("UPDATE $S.contract SET grant_digest = repeat('b', 64)");
    let mut blocker =
        Client::connect(&std::env::var("AIV_TEST_DATABASE_URL").unwrap(), NoTls).unwrap();
    let mut change = blocker.transaction().unwrap();
    change
        .batch_execute(&format!(
            "LOCK TABLE aiv_tx_{0}.contract IN ACCESS EXCLUSIVE MODE;
             UPDATE aiv_tx_{0}.contract SET grant_digest = ''",
            space.ns
        ))
        .unwrap();
    let waited = thread::scope(|scope| {
        let writer = scope.spawn(|| service.write("alice", "one", "waits", 3));
        waiting(&mut space, 1);
        change.commit().unwrap();
        writer.join().unwrap()
    });
    assert_eq!(waited, None);
}

#[test]
fn the_limit_of_records_holds_for_two_creations_at_once() {
    let mut space = Space::new("none", 2);
    space.add("alice", "alice");
    space.add("bob", "bob");
    let mut service = space.service();
    assert!(service.create("alice", "one"));
    assert!(!service.create("alice", "one"));
    let mut first = space.service();
    let sql = format!(
        "SELECT {}.create_record($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        first.schema
    );
    let mut tx = first.db.transaction().unwrap();
    let made: bool = tx
        .query_one(
            &sql,
            &[
                &PROOF,
                &FORMS,
                &hash("alice"),
                &seal("alice"),
                &hash("two"),
                &hash("create two"),
                &seal("frame"),
                &seal("two alice"),
                &seal("history"),
                &2i32,
            ],
        )
        .unwrap()
        .get(0);
    assert!(made);
    // Another person does not wait.
    assert!(space.service().create("bob", "bobs"));
    let third = thread::scope(|scope| {
        let third = scope.spawn(|| service.create("alice", "three"));
        waiting(&mut space, 1);
        tx.commit().unwrap();
        third.join().unwrap()
    });
    assert!(!third);
    assert_eq!(
        space.one::<i64>("SELECT count(*) FROM $S.grants WHERE role = 3"),
        3
    );
    assert_eq!(
        space.one::<i64>("SELECT count(*) FROM $S.ledger"),
        space.one::<i64>("SELECT sum(owned) FROM $S.people")
    );
}

#[test]
fn a_person_has_several_tokens_and_loses_them_one_by_one() {
    let mut space = Space::new("none", 5);
    space.add("alice", "alice");
    space.add("alice", "second");
    let mut service = space.service();
    assert!(service.create("alice", "one"));
    let role = space.role();
    // Nobody else gets a token that somebody has.
    let taken = Token {
        token: &hash_twice("second"),
        person: &hash("bob"),
        sealed: &seal("bob"),
    };
    assert_eq!(
        policy::add_token(&mut space.deployer(), &space.plan(&role, true), &taken),
        Ok(false)
    );
    let remove = |token: Option<&[u8]>| {
        policy::remove_tokens(
            &mut space.deployer(),
            &space.plan(&role, true),
            &hash("alice"),
            token,
        )
    };
    assert_eq!(remove(Some(&hash_twice("second"))), Ok(1));
    assert!(service.create("alice", "two"));
    assert_eq!(remove(None), Ok(1));
    assert!(!service.create("alice", "three"));
    space.add("alice", "alice");
    assert!(service.create("alice", "three"));
    assert_eq!(space.one::<i32>("SELECT max(owned) FROM $S.people"), 3);
}

#[test]
fn a_namespace_has_one_mode_and_the_audit_sees_every_change() {
    let space = Space::empty();
    let role = space.role();
    policy::deploy(&mut space.deployer(), &space.plan(&role, false)).unwrap();
    let refused = policy::deploy(&mut space.deployer(), &space.plan(&role, true)).unwrap_err();
    assert!(refused.contains("Choose a new namespace"), "{refused}");
    assert!(!space.issues().is_empty());
    drop(space);

    let mut space = Space::new("owner", 5);
    let role = space.role();
    let refused = policy::deploy(&mut space.deployer(), &space.plan(&role, false)).unwrap_err();
    assert!(refused.contains("--people-in-database"), "{refused}");
    // The same deployment again only adds the months that are missing.
    space.run(
        "DO $$ BEGIN EXECUTE 'DROP TABLE $S.grant_history_' || to_char(now() AT TIME ZONE 'UTC', 'YYYY_MM'); END $$",
    );
    policy::deploy(&mut space.deployer(), &space.plan(&role, true)).unwrap();
    assert_eq!(
        space.one::<i64>(
            "SELECT count(*) FROM pg_inherits WHERE inhparent = '$S.grant_history'::regclass"
        ),
        25
    );
    assert_eq!(space.issues(), Vec::<String>::new());
    // Each change is undone before the next one.
    let deploy = format!("deploy_{}", space.ns);
    for (change, undo) in [
        (
            "GRANT INSERT ON $S.grants TO $R",
            "REVOKE INSERT ON $S.grants FROM $R",
        ),
        (
            "GRANT SELECT ON $S.grant_history TO $R",
            "REVOKE SELECT ON $S.grant_history FROM $R",
        ),
        (
            "GRANT SELECT ON $S.grant_history_default TO $R",
            "REVOKE SELECT ON $S.grant_history_default FROM $R",
        ),
        (
            "GRANT USAGE ON SEQUENCE $S.grant_seq TO $R",
            "REVOKE USAGE ON SEQUENCE $S.grant_seq FROM $R",
        ),
        (
            "ALTER FUNCTION $S.share SET search_path = public",
            "ALTER FUNCTION $S.share SET search_path = pg_catalog, pg_temp",
        ),
        (
            "ALTER FUNCTION $S.write STRICT",
            "ALTER FUNCTION $S.write CALLED ON NULL INPUT",
        ),
        (
            "GRANT EXECUTE ON FUNCTION $S.write TO PUBLIC",
            "REVOKE EXECUTE ON FUNCTION $S.write FROM PUBLIC",
        ),
        (
            "CREATE FUNCTION $S.more() RETURNS integer LANGUAGE sql AS 'SELECT 1'",
            "DROP FUNCTION $S.more()",
        ),
        (
            "ALTER TABLE $S.tokens NO FORCE ROW LEVEL SECURITY",
            "ALTER TABLE $S.tokens FORCE ROW LEVEL SECURITY",
        ),
        (
            "DROP INDEX $S.grants_owner",
            "SET ROLE $D; CREATE UNIQUE INDEX grants_owner ON $S.grants (entity_key) WHERE role = 3; RESET ROLE",
        ),
        ("CREATE TABLE $S.extra (a integer)", "DROP TABLE $S.extra"),
        (
            "CREATE POLICY more ON $S.grants FOR SELECT TO $R USING (true)",
            "DROP POLICY more ON $S.grants",
        ),
    ] {
        let named = |sql: &str| sql.replace("$R", &role).replace("$D", &deploy);
        space.run(&named(change));
        assert!(!space.issues().is_empty(), "{change}");
        space.run(&named(undo));
        assert_eq!(space.issues(), Vec::<String>::new(), "{undo}");
    }
}
