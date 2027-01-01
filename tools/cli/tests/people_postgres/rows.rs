//! The tables and functions without a service. The service login sends the
//! statements, and the deployment login is no superuser, as in a deployment.
use aiv_postgres::policy::{self, Activation, Before, Forms, KindRow, Known, Named, Person, Plan, Start, Token, Wrapped};
use postgres::{Client, NoTls, error::SqlState};
use sha2::{Digest, Sha256};
use std::{
    sync::atomic::{AtomicI64, Ordering},
    thread,
    time::{Duration, Instant},
};

const PROOF: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const FORMS: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const OTHER: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const SHAPE: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
/// What the host says of a kind that an operator gives up.
const LEFT: &[u8] = &[9; 32];

/// A kind of which each person owns some, one that lies in it and has no owner, and one that an
/// operator starts.
const OWN: i64 = 7;
const CHILD: i64 = -8;
const STARTED: i64 = 9;

fn kinds(share: &str, owned: i32) -> Vec<KindRow> {
    let one = |kind, parent, share: &str, owned| KindRow {
        kind,
        parent,
        lowest: 2,
        share: share.into(),
        owned,
        said: vec![],
        sealed: seal("kind"),
    };
    vec![one(OWN, 0, share, owned), one(CHILD, OWN, share, 0), one(STARTED, 0, share, 0)]
}

/// The lock of a record is one of the whole database, and all tests share that. A test that
/// keeps one while it waits for something else needs a record name that no other test has.
fn hash(text: &str) -> Vec<u8> {
    Sha256::digest(text.as_bytes()).to_vec()
}

/// The number of a person. A service takes 16 random bytes.
fn number(name: &str) -> Vec<u8> {
    hash(name)[..16].to_vec()
}

/// What `keys` gets for somebody new. The first byte is the number of the key, as in the row of the service.
fn named(name: &str) -> Named {
    Named { sealed: [&seal("keys")[..1], &seal(name)].concat(), name: hash(&format!("name {name}")) }
}

pub(super) struct Space {
    pub(super) admin: Client,
    /// The host, the port and the database.
    pub(super) endpoint: String,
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
    pub(super) fn empty() -> Self {
        Self::at(&std::env::var("AIV_TEST_DATABASE_URL").unwrap())
    }

    // Two rights on one database cannot change at once, so the tests take turns.
    pub(super) fn at(url: &str) -> Self {
        let (_, endpoint) = url.split_once('@').unwrap();
        assert!(endpoint.starts_with("127.0.0.1:") || endpoint.starts_with("localhost:"));
        let mut admin = Client::connect(url, NoTls).unwrap();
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
        policy::deploy(&mut db, &plan, keys().as_ref()).unwrap();
        let forms = Forms { digest: FORMS, kinds: &kinds(share, owned), left: LEFT };
        assert_eq!(policy::activate_people(&mut db, &plan, 0, &forms, &row(), &[], nothing), Ok(1));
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
        let schema = format!("aiv_tx_{}", self.ns);
        Service { db, own: Program { schema, proof: PROOF, share: self.share, owned: self.owned, lowest: 2, left: false } }
    }

    /// Somebody by their name, with a row for `keys` if they are not there.
    fn person(&self, name: &str) -> Person {
        let role = self.role();
        let there = policy::person(&mut self.deployer(), &self.plan(&role, true), &named(name).name).unwrap();
        Person { number: number(name), row: there.map_or_else(|| Known::New(named(name)), |row| Known::There(row.keys.sealed)) }
    }

    fn add(&self, name: &str, secret: &str) {
        let role = self.role();
        let row = Token {
            token: &hash_twice(secret),
            person: &self.person(name),
            sealed: &seal(secret),
        };
        let added = policy::add_token(&mut self.deployer(), &self.plan(&role, true), &row);
        assert!(added.unwrap().is_some());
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

/// The database cannot tell a seal from other bytes. It compares them, and asks for a size that a
/// sealed value has.
fn seal(text: &str) -> Vec<u8> {
    hash(&format!("seal {text}")).repeat(10)
}

fn row() -> Activation {
    Activation { at: 1, sealed: seal("activation") }
}

fn keys() -> Option<Wrapped> {
    Some(Wrapped { mark: vec![7; 8], sealed: seal("keys") })
}

struct Service {
    db: Client,
    own: Program,
}

/// What a service names with each call: its namespace, the confirmation of its key and the
/// rules of its forms.
#[derive(Clone)]
struct Program {
    schema: String,
    proof: &'static str,
    share: &'static str,
    owned: i32,
    lowest: i16,
    /// The rules in the table of a kind that an operator has given up, and not the ones of any forms.
    left: bool,
}

impl Program {
    fn rules(&self, kind: i64) -> String {
        let all = kinds(self.share, self.owned);
        let own = all.iter().find(|own| own.kind == kind).unwrap();
        match self.left {
            true => format!("{kind} 3 none 0"),
            false => format!("{} {} {} {}", own.parent, self.lowest, own.share, own.owned),
        }
    }
}

/// No value here says anything about a record.
fn nothing(_: &[i64]) -> Result<Vec<policy::Said>, String> {
    Ok(Vec::new())
}

/// What a new record is and what it rests on. The grant is one on a record above it.
#[derive(Clone, Default)]
struct New {
    kind: i64,
    above: Vec<&'static str>,
    grant: Option<(&'static str, &'static str)>,
    named: Option<&'static str>,
    given: Vec<(&'static str, i64)>,
    /// Who has to own which record, because their key seals what is about them.
    owned: Vec<(&'static str, &'static str)>,
    /// Whose keys seal a part, each with the row of `keys` that the service has read.
    keys: Vec<(&'static str, Vec<u8>)>,
    /// The row of `keys` of a record that stands for a person.
    stands: [Vec<u8>; 3],
}

/// When a role changed, as the host says it: in microseconds since 2000, each later than the last.
fn at() -> i64 {
    static NEXT: AtomicI64 = AtomicI64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn given(all: &[(&str, i64)]) -> (Vec<Vec<u8>>, Vec<i64>) {
    all.iter().map(|(record, seen)| (hash(record), *seen)).unzip()
}

fn owners(all: &[(&str, &str)]) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    all.iter().map(|(record, name)| (hash(record), number(name))).unzip()
}

fn held(all: &[(&str, Vec<u8>)]) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    all.iter().map(|(name, row)| ([&[2], &number(name)[..]].concat(), row.clone())).unzip()
}

/// The row of a record that stands for a person, with this byte for the sort of holder.
fn standing(sort: u8, name: &str) -> [Vec<u8>; 3] {
    let Named { sealed, name: found } = named(name);
    [[&[sort][..], &number(name)].concat(), sealed, found]
}

fn create(
    db: &mut impl postgres::GenericClient,
    own: &Program,
    name: &str,
    record: &str,
    new: &New,
) -> i32 {
    let schema = &own.schema;
    let parent = new.above.last().map_or(Vec::new(), |own| hash(own));
    let above: Vec<_> = new.above.iter().map(|own| hash(own)).collect();
    let (on, sealed) = new.grant.map_or((Vec::new(), Vec::new()), |(record, name)| {
        (hash(record), seal(&format!("{record} {name}")))
    });
    let (records, seen) = given(&new.given);
    let (owned, owners) = owners(&new.owned);
    let (whose, rows) = held(&new.keys);
    let [holder, sealed_keys, found] = &new.stands;
    db.query_one(
        &format!("SELECT {schema}.create_record($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25,$26,$27,$28)"),
        &[
            &own.proof,
            &FORMS,
            &own.rules(new.kind),
            &hash(name),
            &seal(name),
            &hash(record),
            &new.kind,
            &parent,
            &above,
            &seal("record"),
            &true,
            &new.named.map_or(Vec::new(), hash),
            &on,
            &sealed,
            &hash(&format!("create {record}")),
            &seal("frame"),
            &records,
            &seen,
            &seal(&format!("{record} {name}")),
            &seal("history"),
            &at(),
            &owned,
            &owners,
            &whose,
            &rows,
            holder,
            sealed_keys,
            found,
        ],
    )
    .unwrap()
    .get(0)
}

/// A write with the grant of this person on `on`, which is the record or one above it.
struct Write<'a> {
    kind: i64,
    name: &'a str,
    record: &'a str,
    on: &'a str,
    request: &'a str,
    revision: i64,
    named: Option<&'a str>,
    given: Vec<(&'a str, i64)>,
    owned: Vec<(&'a str, &'a str)>,
    keys: Vec<(&'a str, Vec<u8>)>,
    sealed: Vec<u8>,
}

impl<'a> Write<'a> {
    fn new(name: &'a str, record: &'a str, request: &'a str, revision: i64) -> Self {
        let sealed = seal(&format!("{record} {name}"));
        Self { kind: OWN, name, record, on: record, request, revision, named: None, given: vec![], owned: vec![], keys: vec![], sealed }
    }

    /// A record that lies in another one, with the role of the person there.
    fn through(self, on: &'a str) -> Self {
        let sealed = seal(&format!("{on} {}", self.name));
        Self { kind: CHILD, on, sealed, ..self }
    }

    fn on(&self, db: &mut impl postgres::GenericClient, own: &Program) -> i32 {
        let (records, seen) = given(&self.given);
        let (owned, owners) = owners(&self.owned);
        let (whose, rows) = held(&self.keys);
        db.query_one(
            &format!("SELECT {}.write($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20)", own.schema),
            &[
                &own.proof,
                &FORMS,
                &own.rules(self.kind),
                &hash(self.name),
                &seal(self.name),
                &hash(self.record),
                &hash(self.on),
                &self.sealed,
                &hash(self.request),
                &self.revision,
                &seal("frame"),
                &true,
                &Vec::<u8>::new(),
                &self.named.map_or(Vec::new(), hash),
                &records,
                &seen,
                &owned,
                &owners,
                &whose,
                &rows,
            ],
        )
        .unwrap()
        .get(0)
    }
}

impl Service {
    /// Each person has a token with their own name here.
    fn create(&mut self, name: &str, record: &str) -> bool {
        self.make(name, record, &New { kind: OWN, ..New::default() }) == 1
    }

    fn make(&mut self, name: &str, record: &str, new: &New) -> i32 {
        create(&mut self.db, &self.own, name, record, new)
    }

    fn share(&mut self, name: &str, record: &str, person: &str, role: i16) -> bool {
        self.share_with(OWN, name, record, person, role, &hash(name))
    }

    /// A child is shared by the role on the shop in which it lies.
    fn share_with(
        &mut self,
        kind: i64,
        name: &str,
        record: &str,
        person: &str,
        role: i16,
        token: &[u8],
    ) -> bool {
        let row = self.arrival(person);
        self.share_row(kind, name, record, (person, &number(person)), role, token, &row) == Ok(1)
    }

    /// The row that a service sends along: one for a name that `keys` does not have yet, with its digest,
    /// or the one of whoever has the name.
    fn arrival(&mut self, person: &str) -> [Vec<u8>; 2] {
        let Named { sealed, name } = named(person);
        let there = format!("SELECT count(*) FROM {}.keys WHERE name = $1", self.own.schema);
        match self.db.query_one(&there, &[&name]).unwrap().get::<_, i64>(0) {
            0 => [sealed, name],
            _ => [sealed, vec![]],
        }
    }

    /// The same with any number and any row. An error is the one of PostgreSQL.
    #[allow(clippy::too_many_arguments)]
    fn share_row(
        &mut self,
        kind: i64,
        name: &str,
        record: &str,
        (person, number): (&str, &[u8]),
        role: i16,
        token: &[u8],
        [keys, digest]: &[Vec<u8>; 2],
    ) -> Result<i32, SqlState> {
        let sql = format!(
            "SELECT {}.share($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)",
            self.own.schema
        );
        let on = if kind == CHILD { "shop" } else { record };
        self.db
            .query_one(
                &sql,
                &[
                    &self.own.proof,
                    &FORMS,
                    &self.own.rules(kind),
                    &token,
                    &seal(name),
                    &hash(record),
                    &hash(on),
                    &seal(&format!("{on} {name}")),
                    &number,
                    &role,
                    &seal(&format!("{record} {person}")),
                    &seal("history"),
                    &at(),
                    keys,
                    digest,
                ],
            )
            .map(|row| row.get(0))
            .map_err(|error| error.code().unwrap().clone())
    }

    fn write(&mut self, name: &str, record: &str, request: &str, revision: i64) -> Option<i64> {
        self.written(Write::new(name, record, request, revision))
    }

    fn written(&mut self, write: Write) -> Option<i64> {
        let done = write.on(&mut self.db, &self.own);
        (done == 1).then_some(write.revision)
    }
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
        "keys",
        "ledger",
        "kinds",
        "records",
        "people",
        "tokens",
        "grants",
        "grant_history",
    ] {
        let name = format!("{}.{table}", service.own.schema);
        let column = match table {
            "contract" => "people = 'none'".to_owned(),
            "keys" => "sealed = mark".to_owned(),
            "kinds" => "share = 'none'".to_owned(),
            "ledger" | "records" | "grants" => format!("entity_key = {rows}"),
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
    let next = format!("SELECT nextval('{}.grant_seq')", service.own.schema);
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
    assert!(!service.share_with(OWN, "alice", "one", "bob", 1, &hash_twice("alice")));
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
    // It has the times of the host. These are from before its months, so none gets lost there.
    assert_eq!(space.one::<i64>("SELECT count(*) FROM $S.grant_history_default WHERE at < '2000-01-02'"), 5);
    let state: String = space.one("SELECT string_agg(role::text, ',' ORDER BY seq) FROM $S.grants");
    assert_eq!(state, "3,1,1");

    // With share.by=editor an editor gives and takes only the role below.
    let role = space.role();
    let forms = Forms { digest: FORMS, kinds: &kinds("editor", 5), left: LEFT };
    policy::activate_people(&mut space.deployer(), &space.plan(&role, true), 1, &forms, &row(), &[], nothing).unwrap();
    // The service names the rules of its forms, and other ones in the table stop it.
    assert!(!service.share("alice", "one", "bob", 2));
    service.own.share = "editor";
    assert!(service.share("alice", "one", "bob", 2));
    assert!(service.share("alice", "one", "frank", 2));
    assert!(service.share("bob", "one", "dora", 0));
    assert!(service.share("bob", "one", "dora", 1));
    assert!(!service.share("bob", "one", "dora", 2));
    assert!(!service.share("bob", "one", "frank", 1));
    assert!(!service.share("bob", "one", "alice", 0));
    assert!(!service.share("carol", "one", "dora", 0));
    // Without the permission of the form not even the owner shares.
    let forms = Forms { digest: FORMS, kinds: &kinds("none", 5), left: LEFT };
    policy::activate_people(&mut space.deployer(), &space.plan(&role, true), 2, &forms, &row(), &[], nothing).unwrap();
    service.own.share = "none";
    assert!(!service.share("alice", "one", "dora", 1));
}

/// The service login has no right on `keys` but to read it. The function `share` puts somebody in,
/// and only together with a role, under a name that nobody has, and with the key of today.
#[test]
fn only_a_role_brings_somebody_new_into_the_keys() {
    let mut space = Space::new("owner", 5);
    for name in ["alice", "bob"] {
        space.add(name, name);
    }
    let mut service = space.service();
    assert!(service.create("alice", "one"));
    let there = "SELECT count(*) FROM $S.keys";
    assert_eq!(space.one::<i64>(there), 3);
    let token = hash("alice");
    let row = |name: &str| { let Named { sealed, name } = named(name); [sealed, name] };
    let none = || [vec![], vec![]];
    let (carol, bob, dora) = (number("carol"), number("bob"), number("dora"));
    let mut share = |who: &str, person: (&str, &[u8]), role, token: &[u8], row: &[Vec<u8>; 2]| service.share_row(OWN, who, "one", person, role, token, row);
    // Refused: no right to share, a role that nobody gives, a token that nobody has.
    assert_eq!(share("bob", ("carol", &carol), 1, &hash("bob"), &row("carol")), Ok(0));
    assert_eq!(share("alice", ("carol", &carol), 3, &token, &row("carol")), Ok(0));
    assert_eq!(share("alice", ("carol", &carol), 1, &hash("nobody"), &row("carol")), Ok(0));
    // Nothing to take away is no refusal, and no role either.
    assert_eq!(share("alice", ("carol", &carol), 0, &token, &row("carol")), Ok(1));
    // Somebody has the name, or the number. Then the service has to look again.
    assert_eq!(share("alice", ("carol", &carol), 1, &token, &row("bob")), Ok(2));
    assert_eq!(share("alice", ("bob", &bob), 1, &token, &row("carol")), Ok(2));
    // The service has a key with another number by now.
    let [keys, digest] = row("carol");
    assert_eq!(share("alice", ("carol", &carol), 1, &token, &[[&[!keys[0]], &keys[1..]].concat(), digest]), Ok(2));
    // Nobody has this number, and no row comes along, or one without a name.
    assert_eq!(share("alice", ("carol", &carol), 1, &token, &none()), Ok(2));
    assert_eq!(share("alice", ("carol", &carol), 1, &token, &[keys, vec![]]), Ok(2));
    // The function makes the holder itself, so a longer number is no other sort of row.
    let long = [number("carol"), vec![0]].concat();
    assert_eq!(share("alice", ("carol", &long), 1, &token, &row("carol")), Err(SqlState::CHECK_VIOLATION));
    assert_eq!((space.one::<i64>(there), space.one::<i64>("SELECT count(*) FROM $S.grants")), (3, 1));

    // With the role the row is there, once. The next role says which row the service has read, because
    // somebody who is closed by now has another one.
    assert_eq!(share("alice", ("carol", &carol), 1, &token, &row("carol")), Ok(1));
    let [keys, _] = row("carol");
    for other in [none(), [row("bob")[0].clone(), vec![]]] {
        assert_eq!(share("alice", ("carol", &carol), 2, &token, &other), Ok(2));
    }
    assert_eq!(share("alice", ("carol", &carol), 2, &token, &[keys, vec![]]), Ok(1));
    assert_eq!(share("alice", ("carol", &carol), 0, &token, &none()), Ok(1));
    let new = "SELECT substr(holder, 1, 1) = '\\x02' AND octet_length(holder) = 17 FROM $S.keys WHERE name NOT IN (SELECT name FROM $S.keys ORDER BY ctid LIMIT 3)";
    assert!(space.one::<bool>(new));
    // Whoever is gone from `keys` gets no role any more.
    space.run("DELETE FROM $S.keys WHERE holder = '\\x02' || (SELECT person FROM $S.tokens ORDER BY ctid DESC LIMIT 1)");
    assert_eq!(share("alice", ("bob", &bob), 1, &token, &none()), Ok(2));

    // Two people bring the same new name at once. One of them has to look again.
    let mut first = space.service();
    let mut open = first.db.transaction().unwrap();
    let schema = service.own.schema.clone();
    let [keys, digest] = row("dora");
    open.execute(
        &format!("SELECT {schema}.share($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)"),
        &[&PROOF, &FORMS, &service.own.rules(OWN), &token, &seal("alice"), &hash("one"), &hash("one"), &seal("one alice"),
          &dora, &1i16, &seal("one dora"), &seal("history"), &at(), &keys, &digest],
    )
    .unwrap();
    let second = thread::scope(|scope| {
        let other = scope.spawn(|| service.share_row(OWN, "alice", "one", ("dora", &number("another dora")), 1, &token, &row("dora")));
        waiting(&mut space, 1);
        open.commit().unwrap();
        other.join().unwrap()
    });
    assert_eq!(second, Ok(2));
    assert_eq!(space.one::<i64>("SELECT count(*) FROM $S.grants WHERE role = 1"), 1);
    assert_eq!(space.issues(), Vec::<String>::new());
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
    space.run("UPDATE $S.kinds SET share = 'none'");
    service.own.share = "none";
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
        let schema = service.own.schema.clone();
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
                    &format!("INSERT INTO {schema}.grants VALUES ($1, $2, {OWN}, '', $3, 100, $4)"),
                    &[&hash("one"), &number("carol"), &role, &seal("one carol")],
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
    // The service hears of a request that is there already, and of a number that somebody else has taken.
    for (request, revision, answer) in [("r2", 3, 3), ("r9", 9, 2), ("again", 2, 2)] {
        assert_eq!(Write::new("alice", "one", request, revision).on(&mut service.db, &service.own), answer, "{request}");
    }
    assert_eq!(service.write("carol", "one", "r3", 3), None);
    assert_eq!(service.write("nobody", "one", "r3", 3), None);
    assert_eq!(service.write("alice", "other", "r3", 1), None);
    // The service names the sealed bytes that it opened. Other ones are another row.
    let other = Write { sealed: seal("one carol"), ..Write::new("alice", "one", "r3", 3) };
    assert_eq!(service.written(other), None);
    service.own.proof = OTHER;
    assert_eq!(service.write("alice", "one", "r3", 3), None);
    assert!(!service.create("alice", "two"));
    assert!(!service.share("alice", "one", "carol", 0));
    service.own.proof = PROOF;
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
    let own = writer.own.clone();
    let mut tx = writer.db.transaction().unwrap();
    let done = Write::new(name, "one", &format!("held {revision}"), revision).on(&mut tx, &own);
    assert_eq!(done, 1);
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
            proof: PROOF,
        };
        policy::remove_tokens(&mut deployer, &plan, &number("bob"), None)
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
            proof: PROOF,
        };
        let forms = Forms { digest: OTHER, kinds: &kinds("owner", 5), left: LEFT };
        policy::activate_people(&mut deployer, &plan, 1, &forms, &row(), &[], nothing)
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
    let own = first.own.clone();
    let mut tx = first.db.transaction().unwrap();
    let new = New { kind: OWN, ..New::default() };
    assert_eq!(create(&mut tx, &own, "alice", "two", &new), 1);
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
    // Nobody else gets a token that somebody has, and nobody comes in without one.
    let taken = Token {
        token: &hash_twice("second"),
        person: &space.person("bob"),
        sealed: &seal("bob"),
    };
    assert_eq!(policy::add_token(&mut space.deployer(), &space.plan(&role, true), &taken), Ok(None));
    assert_eq!(space.one::<i64>("SELECT count(*) FROM $S.keys"), 2);
    // Whoever is there gets one more, and the operator hears what they have already.
    let third = Token { token: &hash_twice("third"), person: &space.person("alice"), sealed: &seal("third") };
    assert_eq!(
        policy::add_token(&mut space.deployer(), &space.plan(&role, true), &third),
        Ok(Some(Before { tokens: 2, records: 1, roles: 0 }))
    );
    let remove = |token: Option<&[u8]>| {
        policy::remove_tokens(
            &mut space.deployer(),
            &space.plan(&role, true),
            &number("alice"),
            token,
        )
    };
    assert_eq!(remove(Some(&hash_twice("third"))), Ok(1));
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
    policy::deploy(&mut space.deployer(), &space.plan(&role, false), keys().as_ref()).unwrap();
    let refused = policy::deploy(&mut space.deployer(), &space.plan(&role, true), None).unwrap_err();
    assert!(refused.contains("Choose a new namespace"), "{refused}");
    assert!(!space.issues().is_empty());
    drop(space);

    let mut space = Space::new("owner", 5);
    let role = space.role();
    let refused = policy::deploy(&mut space.deployer(), &space.plan(&role, false), None).unwrap_err();
    assert!(refused.contains("Choose a new namespace"), "{refused}");
    // The same deployment again only adds the months that are missing.
    space.run(
        "DO $$ BEGIN EXECUTE 'DROP TABLE $S.grant_history_' || to_char(now() AT TIME ZONE 'UTC', 'YYYY_MM'); END $$",
    );
    policy::deploy(&mut space.deployer(), &space.plan(&role, true), None).unwrap();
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
        (
            "ALTER TABLE $S.records ALTER COLUMN shown SET DEFAULT true",
            "ALTER TABLE $S.records ALTER COLUMN shown DROP DEFAULT",
        ),
        (
            "GRANT UPDATE ON $S.kinds TO $R",
            "REVOKE UPDATE ON $S.kinds FROM $R",
        ),
        ("CREATE TABLE $S.extra (a integer)", "DROP TABLE $S.extra"),
        (
            "CREATE POLICY more ON $S.grants FOR SELECT TO $R USING (true)",
            "DROP POLICY more ON $S.grants",
        ),
        (
            "GRANT INSERT ON $S.keys TO $R",
            "REVOKE INSERT ON $S.keys FROM $R",
        ),
        (
            "ALTER POLICY service_person ON $S.keys WITH CHECK (true)",
            "ALTER POLICY service_person ON $S.keys WITH CHECK (SESSION_USER = '$R'::name AND (substr(holder, 1, 1) = '\\x02'::bytea OR substr(holder, 1, 1) = '\\x03'::bytea))",
        ),
        (
            "DROP INDEX $S.keys_name",
            "SET ROLE $D; CREATE UNIQUE INDEX keys_name ON $S.keys (name) WHERE octet_length(name) = 32; RESET ROLE",
        ),
    ] {
        let named = |sql: &str| sql.replace("$R", &role).replace("$D", &deploy);
        space.run(&named(change));
        assert!(!space.issues().is_empty(), "{change}");
        space.run(&named(undo));
        assert_eq!(space.issues(), Vec::<String>::new(), "{undo}");
    }
}

/// What a role on the record above gives. Nobody owns a child, and whoever owns its parent is an
/// editor there.
#[test]
fn a_role_on_the_record_above_counts_and_an_owner_there_is_an_editor() {
    let mut space = Space::new("owner", 5);
    for name in ["alice", "bob", "carol", "dora"] {
        space.add(name, name);
    }
    let mut service = space.service();
    assert!(service.create("alice", "shop"));
    assert!(service.create("dora", "other"));
    assert!(service.share("alice", "shop", "bob", 2));
    assert!(service.share("alice", "shop", "carol", 1));
    let child = |grant| New { kind: CHILD, above: vec!["shop"], grant, ..New::default() };
    // The owner and the editor create, a member and a stranger do not.
    assert_eq!(service.make("alice", "tea", &child(Some(("shop", "alice")))), 1);
    assert_eq!(service.make("bob", "milk", &child(Some(("shop", "bob")))), 1);
    assert_eq!(service.make("carol", "no", &child(Some(("shop", "carol")))), 0);
    assert_eq!(service.make("dora", "no", &child(Some(("other", "dora")))), 0);
    assert_eq!(service.make("dora", "no", &child(None)), 0);
    // The line above is the one of the parent, and the parent is of the right kind.
    let wrong = New { above: vec!["other", "shop"], ..child(Some(("shop", "bob"))) };
    assert_eq!(service.make("bob", "no", &wrong), 0);
    let wrong = New { above: vec!["tea"], ..child(Some(("shop", "bob"))) };
    assert_eq!(service.make("bob", "no", &wrong), 0);
    let wrong = New { above: vec![], ..child(Some(("shop", "bob"))) };
    assert_eq!(service.make("bob", "no", &wrong), 0);
    let wrong = New { kind: OWN, ..child(None) };
    assert_eq!(service.make("bob", "no", &wrong), 0);
    // Nobody creates what an operator starts, and nobody owns a child.
    assert_eq!(service.make("bob", "no", &New { kind: STARTED, ..New::default() }), 0);
    assert_eq!(space.one::<i64>("SELECT count(*) FROM $S.grants WHERE role = 3"), 2);
    assert_eq!(space.one::<i64>("SELECT count(*) FROM $S.records"), 4);

    // The same for a change, through the role above.
    let change = |name, request, revision| Write::new(name, "tea", request, revision).through("shop");
    assert_eq!(service.written(change("bob", "b", 2)), Some(2));
    assert_eq!(service.written(change("alice", "a", 3)), Some(3));
    assert_eq!(service.written(change("carol", "c", 4)), None);
    // A role on a record that is not above gives nothing.
    assert_eq!(service.written(Write::new("dora", "tea", "d", 4).through("other")), None);
    space.run("UPDATE $S.kinds SET lowest = 3");
    assert_eq!(service.write("alice", "shop", "s", 2), None);
    service.own.lowest = 3;
    // Now only an owner writes, and the owner above is an editor here.
    assert_eq!(service.written(change("alice", "o", 4)), None);
    assert_eq!(service.write("alice", "shop", "s", 2), Some(2));
    assert_eq!(service.write("bob", "shop", "t", 3), None);

    // Whoever shares by the role above gives only what is below an editor.
    space.run("UPDATE $S.kinds SET share = 'editor'");
    service.own.share = "editor";
    let mut share = |name: &str, person, role| service.share_with(CHILD, name, "tea", person, role, &hash(name));
    assert!(share("alice", "dora", 1));
    assert!(!share("alice", "dora", 2));
    assert!(!share("carol", "dora", 0));
    assert!(share("bob", "dora", 0));
}

#[test]
fn a_change_stops_if_a_record_that_it_rests_on_has_changed() {
    let mut space = Space::new("owner", 9);
    space.add("alice", "alice");
    let mut service = space.service();
    for record in ["cart", "mint", "milk"] {
        assert!(service.create("alice", record));
    }
    let order = |given| New { kind: OWN, given, ..New::default() };
    let own = service.own.clone();
    assert_eq!(service.write("alice", "milk", "price", 2), Some(2));
    assert_eq!(service.make("alice", "late", &order(vec![("cart", 1), ("milk", 1)])), 2);
    assert_eq!(service.make("alice", "gone", &order(vec![("cart", 1), ("nothing", 1)])), 2);
    let given = vec![("milk", 1)];
    let write = Write { given, ..Write::new("alice", "cart", "old", 2) };
    assert_eq!(write.on(&mut service.db, &own), 2);
    assert_eq!(service.make("alice", "order", &order(vec![("cart", 1), ("milk", 2), ("mint", 1)])), 1);

    // An order that waits for a price sees the new one.
    let answer = {
        let mut writer = space.service();
        let mut tx = writer.db.transaction().unwrap();
        assert_eq!(Write::new("alice", "mint", "dearer", 2).on(&mut tx, &own), 1);
        thread::scope(|scope| {
            let new = order(vec![("mint", 1)]);
            let service = &mut service;
            let order = scope.spawn(move || service.make("alice", "waits", &new));
            waiting(&mut space, 1);
            tx.commit().unwrap();
            order.join().unwrap()
        })
    };
    assert_eq!(answer, 2);
    // Two people order the same at once, and nobody waits for the other.
    space.add("bob", "bob");
    let mut first = space.service();
    let mut tx = first.db.transaction().unwrap();
    assert_eq!(create(&mut tx, &own, "alice", "hers", &order(vec![("mint", 2)])), 1);
    assert_eq!(space.service().make("bob", "his", &order(vec![("mint", 2)])), 1);
    tx.commit().unwrap();
}

/// Each takes what the other one changes. Without one order for the locks they would wait for
/// each other until PostgreSQL ends one of them.
#[test]
fn two_changes_that_rest_on_each_other_never_wait_for_ever() {
    let space = Space::new("owner", 9);
    space.add("alice", "alice");
    let mut service = space.service();
    assert!(service.create("alice", "left"));
    assert!(service.create("alice", "right"));
    let mut revisions = [1i64, 1];
    for round in 0..40 {
        let [left, right] = revisions;
        let run = |record: &'static str, at: i64, other: &'static str, seen: i64| {
            let Service { mut db, own } = space.service();
            move || {
                let request = format!("{record} {round}");
                let write = Write { given: vec![(other, seen)], ..Write::new("alice", record, &request, at + 1) };
                write.on(&mut db, &own)
            }
        };
        let (a, b) = (run("left", left, "right", right), run("right", right, "left", left));
        let done = thread::scope(|scope| {
            let (a, b) = (scope.spawn(a), scope.spawn(b));
            [a.join().unwrap(), b.join().unwrap()]
        });
        // One of them is first, and the other one has seen the record before it.
        assert!(done == [1, 2] || done == [2, 1], "{done:?}");
        revisions = [left + i64::from(done[0] == 1), right + i64::from(done[1] == 1)];
    }
}

/// Two people create in one record at the same moment, and the first one does not end. Only a
/// name that both want makes the second one wait.
#[test]
fn a_creation_does_not_wait_for_another_one_in_the_same_record() {
    let space = Space::new("owner", 9);
    for name in ["alice", "bob"] {
        space.add(name, name);
    }
    let mut service = space.service();
    assert!(service.create("alice", "shop"));
    assert!(service.share("alice", "shop", "bob", 2));
    let child = |who, named| New { kind: CHILD, above: vec!["shop"], grant: Some(("shop", who)), named: Some(named), ..New::default() };
    let Service { mut db, own } = space.service();
    let mut open = db.transaction().unwrap();
    assert_eq!(create(&mut open, &own, "alice", "oat", &child("alice", "oat")), 1);
    // The limit for a statement of this connection is far away, so it would show a wait.
    service.db.batch_execute("SET lock_timeout = '200ms'").unwrap();
    assert_eq!(service.make("bob", "rye", &child("bob", "rye")), 1);
    assert_eq!(service.make("alice", "corn", &child("alice", "corn")), 1);
    open.commit().unwrap();
}

/// A name belongs to one record. A change gives it back, two people who want the same one wait
/// for each other, and two who want others do not.
#[test]
fn two_records_never_have_the_same_name() {
    let mut space = Space::new("owner", 9);
    for name in ["alice", "bob"] {
        space.add(name, name);
    }
    let mut service = space.service();
    let one = |named| New { kind: OWN, named: Some(named), ..New::default() };
    assert_eq!(service.make("alice", "a", &one("start")), 1);
    assert_eq!(service.make("bob", "b", &one("start")), 3);
    assert_eq!(service.make("bob", "b", &one("rules")), 1);
    let rename = |record, request, revision, named| Write { named: Some(named), ..Write::new("alice", record, request, revision) };
    assert_eq!(rename("a", "take", 2, "rules").on(&mut service.db, &service.own), 3);
    assert_eq!(rename("a", "leave", 2, "first").on(&mut service.db, &service.own), 1);
    assert_eq!(service.make("bob", "c", &one("start")), 1);
    // A record without a name takes none away.
    for record in ["d", "e"] {
        assert_eq!(service.make("alice", record, &New { kind: OWN, ..New::default() }), 1);
    }

    let Service { mut db, own } = space.service();
    let mut open = db.transaction().unwrap();
    assert_eq!(create(&mut open, &own, "alice", "f", &one("late")), 1);
    // Another name goes on while this creation is open.
    assert_eq!(service.make("bob", "g", &one("other")), 1);
    let answer = thread::scope(|scope| {
        let same = scope.spawn(|| service.make("bob", "h", &one("late")));
        waiting(&mut space, 1);
        open.commit().unwrap();
        same.join().unwrap()
    });
    assert_eq!(answer, 3);
}

#[test]
fn an_operator_starts_a_record_and_gives_it_to_another_owner() {
    let mut space = Space::new("owner", 5);
    for name in ["alice", "bob"] {
        space.add(name, name);
    }
    let role = space.role();
    let own = |name: &str, kind| {
        let start = Start {
            entity: &hash("main"),
            kind,
            record: &seal("record"),
            person: &space.person(name),
            grant: &seal(&format!("main {name}")),
            history: &seal("history"),
            at: 820_454_400_123_457,
            role: 3,
            stands: Default::default(),
            seen: None,
            passed: None,
            keys: vec![],
        };
        policy::own_record(&mut space.deployer(), &space.plan(&role, true), &start)
    };
    assert_eq!(own("alice", STARTED), Ok(true));
    assert!(own("alice", OWN).unwrap_err().contains("People create"));
    let mut service = space.service();
    assert_eq!(service.written(Write { kind: STARTED, ..Write::new("alice", "main", "first", 1) }), Some(1));
    assert_eq!(service.written(Write { kind: STARTED, ..Write::new("bob", "main", "no", 2) }), None);
    let own = |name: &str| {
        let start = Start {
            entity: &hash("main"),
            kind: STARTED,
            record: &seal("record"),
            person: &space.person(name),
            grant: &seal(&format!("main {name}")),
            history: &seal("history"),
            at: at(),
            role: 3,
            stands: Default::default(),
            seen: None,
            passed: None,
            keys: vec![],
        };
        policy::own_record(&mut space.deployer(), &space.plan(&role, true), &start)
    };
    assert_eq!(own("bob"), Ok(false));
    assert_eq!(service.written(Write { kind: STARTED, ..Write::new("alice", "main", "late", 2) }), None);
    assert_eq!(service.written(Write { kind: STARTED, ..Write::new("bob", "main", "second", 2) }), Some(2));
    // The history has the time that the host has sealed, to the microsecond.
    let last = "SELECT to_char(max(at) AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS.US') FROM $S.grant_history";
    assert_eq!(space.one::<String>(last), "2025-12-31 00:00:00.123457");
}

/// A kind that has records stays until an operator gives it up, and then nobody reaches them.
#[test]
fn a_kind_with_records_does_not_go_without_a_word() {
    let mut space = Space::new("owner", 5);
    space.add("alice", "alice");
    let mut service = space.service();
    assert!(service.create("alice", "one"));
    let role = space.role();
    let rest: Vec<_> = kinds("owner", 5).into_iter().filter(|kind| kind.kind == STARTED).collect();
    let forms = Forms { digest: FORMS, kinds: &rest, left: LEFT };
    let activate = |space: &Space, leave: &[i64]| {
        policy::activate_people(&mut space.deployer(), &space.plan(&role, true), 1, &forms, &row(), leave, nothing)
    };
    assert!(activate(&space, &[]).is_err());
    assert!(activate(&space, &[CHILD]).is_err());
    // Two kinds never become one, whatever the operator gives up.
    let same: Vec<_> = kinds("owner", 9).into_iter().map(|own| KindRow { kind: CHILD, ..own }).collect();
    let same = Forms { digest: FORMS, kinds: &same, left: LEFT };
    let answer = policy::activate_people(&mut space.deployer(), &space.plan(&role, true), 1, &same, &row(), &[OWN, STARTED], nothing);
    assert!(matches!(answer, Err(policy::Unchanged::Refused(why)) if why.contains("the same number")));
    assert_eq!(space.one::<i64>("SELECT count(*) FROM $S.kinds"), 3);
    assert_eq!(activate(&space, &[OWN]), Ok(2));
    assert_eq!(service.write("alice", "one", "late", 2), None);
    assert!(!service.create("alice", "two"));
    assert_eq!(space.one::<i64>("SELECT count(*) FROM $S.records"), 1);
}

/// The row of a kind that is given up stays, and the database goes on refusing every change of its records:
/// with the rules of before, and with the ones that whoever reads the table finds there. When forms
/// have the kind again, all is as it was.
#[test]
fn nobody_changes_what_is_given_up() {
    let mut space = Space::new("owner", 5);
    for name in ["alice", "bob"] {
        space.add(name, name);
    }
    let mut service = space.service();
    assert!(service.create("alice", "one") && service.share("alice", "one", "bob", 2));
    let role = space.role();
    let activate = |space: &Space, epoch: i64, kinds: &[KindRow], leave: &[i64]| {
        let forms = Forms { digest: FORMS, kinds, left: LEFT };
        policy::activate_people(&mut space.deployer(), &space.plan(&role, true), epoch, &forms, &row(), leave, nothing)
    };
    let all = kinds("owner", 5);
    let (own, rest): (Vec<_>, Vec<_>) = all.iter().cloned().partition(|kind| kind.kind == OWN);
    let rest: Vec<_> = rest.into_iter().filter(|kind| kind.kind == STARTED).collect();
    assert_eq!(activate(&space, 1, &rest, &[OWN]), Ok(2));
    let there = "SELECT concat_ws(' ', parent, lowest, share, owned) FROM $S.kinds WHERE kind = 7";
    assert_eq!(space.one::<String>(there), Program { left: true, ..service.own.clone() }.rules(OWN));
    assert_eq!(space.one::<Vec<u8>>("SELECT said || sealed FROM $S.kinds WHERE kind = 7"), [LEFT, &own[0].sealed].concat());
    let inside = New { kind: OWN, above: vec!["one"], grant: Some(("one", "alice")), ..New::default() };
    let new = service.arrival("carol");
    for left in [false, true] {
        service.own.left = left;
        assert_eq!(Write::new("bob", "one", "late", 2).on(&mut service.db, &service.own), 0);
        assert_eq!(service.make("alice", "two", &New { kind: OWN, ..New::default() }), 0);
        assert_eq!(service.make("alice", "two", &inside), 0);
        assert_eq!(service.share_row(OWN, "alice", "one", ("carol", &number("carol")), 1, &hash("alice"), &new), Ok(0));
    }
    service.own.left = false;
    assert_eq!(service.write("alice", "one", "late", 2), None);
    // Once is enough, and a kind without records goes as before.
    assert_eq!(activate(&space, 2, &rest, &[]), Ok(3));
    assert_eq!(activate(&space, 3, &all, &[]), Ok(4));
    assert_eq!(service.write("bob", "one", "late", 2), Some(2));
    assert!(service.create("alice", "two"));
}

/// An operator gives no record of such a kind to anybody. Without its row nobody knows whom the records
/// are about, so the kind does not become active again.
#[test]
fn an_operator_does_nothing_with_what_is_given_up() {
    let mut space = Space::new("owner", 5);
    space.add("alice", "alice");
    let role = space.role();
    let give = |space: &Space| {
        let start = Start {
            entity: &hash("main"),
            kind: STARTED,
            record: &seal("record"),
            person: &space.person("alice"),
            grant: &seal("main alice"),
            history: &seal("history"),
            at: at(),
            role: 3,
            stands: Default::default(),
            seen: None,
            passed: None,
            keys: vec![],
        };
        policy::own_record(&mut space.deployer(), &space.plan(&role, true), &start)
    };
    assert_eq!(give(&space), Ok(true));
    let all = kinds("owner", 5);
    let activate = |space: &Space, epoch: i64, kinds: &[KindRow], leave: &[i64]| {
        let forms = Forms { digest: FORMS, kinds, left: LEFT };
        policy::activate_people(&mut space.deployer(), &space.plan(&role, true), epoch, &forms, &row(), leave, nothing)
    };
    assert_eq!(activate(&space, 1, &all[..2], &[STARTED]), Ok(2));
    assert_eq!(give(&space), Err("The forms of this project are not active. Run aivk grants first.".into()));
    space.run("DELETE FROM $S.kinds WHERE parent = kind");
    assert!(matches!(activate(&space, 2, &all, &[]), Err(policy::Unchanged::Unknown(STARTED, 1))));
    assert_eq!(space.one::<String>("SELECT concat_ws(' ', grant_epoch, (SELECT count(*) FROM $S.kinds)) FROM $S.contract"), "2 2");
}

/// What is about the owner of a record has the key of whoever owned it when the host looked. If that
/// is somebody else by now, nothing is stored and the host looks again. A record that stands for a
/// person brings one row of `keys` along, and no other sort of row.
#[test]
fn a_version_is_for_the_owner_of_now_and_a_record_can_stand_for_a_person() {
    let mut space = Space::new("owner", 5);
    for name in ["alice", "bob"] {
        space.add(name, name);
    }
    let mut service = space.service();
    let new = |owned, stands| New { kind: OWN, owned, stands, ..New::default() };
    assert_eq!(service.make("alice", "one", &new(vec![], standing(3, "one"))), 1);
    assert_eq!(space.one::<Vec<u8>>("SELECT holder FROM $S.keys WHERE substr(holder, 1, 1) = '\\x03'"), standing(3, "one")[0]);
    let write = |request, revision, owned| Write { owned, ..Write::new("alice", "one", request, revision) };
    assert_eq!(write("a", 2, vec![("one", "bob")]).on(&mut service.db, &service.own), 2);
    assert_eq!(write("a", 2, vec![("two", "alice")]).on(&mut service.db, &service.own), 2);
    assert_eq!(write("a", 2, vec![("one", "alice")]).on(&mut service.db, &service.own), 1);
    assert_eq!(service.make("alice", "two", &new(vec![("one", "bob")], Default::default())), 2);
    // The service cannot bring keys for itself, for a person or under another key number.
    for (at, stands) in [standing(1, "x"), standing(4, "y"), { let mut own = standing(3, "z"); own[1][0] ^= 1; own }].into_iter().enumerate() {
        let record = ["x", "y", "z"][at];
        let own = new(vec![], stands);
        let mut db = space.login("serve");
        db.batch_execute("SET statement_timeout = '4s'").unwrap();
        let program = service.own.clone();
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| create(&mut db, &program, "alice", record, &own))).is_err());
    }
    assert_eq!(space.one::<i64>("SELECT count(*) FROM $S.records"), 1);
    assert_eq!(space.one::<i64>("SELECT count(*) FROM $S.keys"), 4);

    // The operator gives a record to somebody else, with one version more. If a version has come in
    // between, nothing changes.
    let role = space.role();
    let give = |seen: i64, request: &str| {
        let start = Start {
            entity: &hash("main"),
            kind: STARTED,
            record: &seal("record"),
            person: &space.person("bob"),
            grant: &seal("main bob"),
            history: &seal("history"),
            at: at(),
            role: 3,
            stands: standing(3, "main"),
            seen: Some(seen),
            passed: (seen > 0).then(|| [hash(request), seal("frame")]),
            keys: vec![],
        };
        policy::own_record(&mut space.deployer(), &space.plan(&role, true), &start)
    };
    assert_eq!(give(0, ""), Ok(true));
    assert_eq!(service.written(Write { kind: STARTED, ..Write::new("bob", "main", "first", 1) }), Some(1));
    assert!(give(0, "").unwrap_err().contains("Somebody has changed this record at this moment"));
    assert_eq!(give(1, "passed"), Ok(false));
    assert_eq!(service.written(Write { kind: STARTED, ..Write::new("bob", "main", "next", 3) }), Some(3));
    drop(service);
    assert_eq!(space.one::<i64>("SELECT count(*) FROM $S.keys WHERE substr(holder, 1, 1) = '\\x03'"), 2);
}

/// The key of somebody seals a part of what is stored. If their row in `keys` is another one by now, because
/// they were closed, erased or renamed, nothing is stored and whoever asks looks again. Whoever erases
/// somebody waits for every call that has begun.
#[test]
fn a_part_rests_on_the_row_of_the_keys_that_sealed_it() {
    let mut space = Space::new("owner", 5);
    for name in ["alice", "bob"] {
        space.add(name, name);
    }
    let mut service = space.service();
    let row = |name: &str| named(name).sealed;
    let bobs = || vec![("alice", row("alice")), ("bob", row("bob"))];
    assert_eq!(service.make("alice", "one", &New { kind: OWN, keys: bobs(), ..New::default() }), 1);
    let write = |request, revision| Write { keys: bobs(), ..Write::new("alice", "one", request, revision) };
    assert_eq!(write("a", 2).on(&mut service.db, &service.own), 1);
    // The row of somebody else, and one of nobody.
    for keys in [vec![("bob", row("alice"))], vec![("bob", vec![])], vec![("carol", row("carol"))]] {
        assert_eq!(Write { keys, ..Write::new("alice", "one", "b", 3) }.on(&mut service.db, &service.own), 2);
    }

    // A write has begun. The operator closes Bob, whom it is about, and that waits for its end.
    let mut other = space.service();
    let mut open = service.db.transaction().unwrap();
    assert_eq!(write("c", 3).on(&mut open, &service.own), 1);
    let schema = service.own.schema.clone();
    let (mut db, old) = (space.deployer(), row("bob"));
    let closes = move || {
        let mut tx = db.transaction().unwrap();
        tx.batch_execute(&format!("LOCK TABLE {schema}.contract IN ACCESS EXCLUSIVE MODE")).unwrap();
        let done = tx.execute(&format!("UPDATE {schema}.keys SET sealed = $1 WHERE sealed = $2"), &[&seal("closed"), &old]).unwrap();
        tx.commit().unwrap();
        done
    };
    let done = thread::scope(|scope| {
        let operator = scope.spawn(closes);
        thread::sleep(Duration::from_millis(300));
        assert!(!operator.is_finished());
        open.commit().unwrap();
        operator.join().unwrap()
    });
    assert_eq!(done, 1);
    // Neither a version, a record nor a role goes in after that, and the operator gives nobody anything.
    assert_eq!(write("d", 4).on(&mut other.db, &other.own), 2);
    assert_eq!(other.make("alice", "two", &New { kind: OWN, keys: bobs(), ..New::default() }), 2);
    assert_eq!(other.share_row(OWN, "alice", "one", ("bob", &number("bob")), 1, &hash("alice"), &[row("bob"), vec![]]), Ok(2));
    let role = space.role();
    let person = Person { number: number("bob"), row: Known::There(row("bob")) };
    let token = Token { token: &hash_twice("more"), person: &person, sealed: &seal("more") };
    let why = policy::add_token(&mut space.deployer(), &space.plan(&role, true), &token).unwrap_err();
    assert!(why.contains("has just been closed, erased or renamed"), "{why}");
    let counts = "SELECT (SELECT count(*) FROM $S.ledger) * 100 + (SELECT count(*) FROM $S.grants) * 10 + (SELECT count(*) FROM $S.tokens)";
    assert_eq!(space.one::<i64>(counts), 312);
}
