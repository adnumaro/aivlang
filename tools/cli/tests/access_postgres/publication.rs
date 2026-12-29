//! PUB-02 on real HTTP listeners and a disposable PostgreSQL primary.
//! The application, review contract and response oracle are independent of
//! the transport faults, lock observations and SQL checks below.
use super::*;
#[path = "publication/inbox.rs"]
mod inbox;
#[path = "publication/loss.rs"]
mod loss;
#[path = "publication/observations.rs"]
mod observations;
#[path = "publication/race.rs"]
mod race;
#[path = "publication/revision.rs"]
mod revision;

use inbox::Inbox;
use observations::{Ledger, Listener, oracle};

struct Editors {
    eva: String,
    sol: String,
    renewed: String,
}

impl Editors {
    fn new() -> Self {
        Self {
            eva: secret(),
            sol: secret(),
            renewed: secret(),
        }
    }

    fn directory(&self, f: &Fixture, policy: &Value, reviews: &[&str]) {
        f.replace_directory(&json!({
            "namespace": f.ns, "policy":policy["access"]["policy"],
            "tokens":{(digest(&f.owner)):"author", (digest(&f.member)):"reader",
                      (digest(&self.eva)):"eva", (digest(&self.renewed)):"eva",
                      (digest(&self.sol)):"sol"},
            "records":{"42":{"owner":"author","members":["reader"],
                "editors":["eva","sol","ana","luis","kim"], "revision":7,"approvals":reviews}}
        }));
    }
}

fn intent(id: &str) -> Value {
    json!({"id":id,"key":"42","version":7,"publish":true})
}

fn insert_waiter(lock: &mut postgres::Transaction<'_>, ns: &str) -> i32 {
    blocked(
        lock,
        &format!(
            "relation='aiv_tx_{ns}.ledger'::regclass AND mode='RowExclusiveLock'
         AND pg_backend_pid()=ANY(pg_blocking_pids(pid))"
        ),
    )
}

// The service is stopped after the vote but before the INSERT can finish.
// Do not assume closing a client socket cancels an in-flight transaction.
fn cut_before_commit(f: &mut Fixture, host: Listener, token: &str, body: &Value) {
    let mut hold = f.admin.transaction().unwrap();
    hold.batch_execute(&format!("LOCK TABLE aiv_tx_{}.ledger IN SHARE MODE", f.ns))
        .unwrap();
    let address = &host.host.address;
    let mut client = TcpStream::connect(address).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    client
        .write_all(loss::request(address, token, body).as_bytes())
        .unwrap();
    let pid = insert_waiter(&mut hold, &f.ns);
    host.stop();
    match client.read(&mut [0]) {
        Ok(0) => (),
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => (),
        _ => panic!("expected a closed connection with no response bytes"),
    }
    // A disconnected backend can remain asleep in the lock queue. Fence
    // only this waiter before releasing the table lock.
    let stopped = hold
        .query_opt(
            "SELECT pg_terminate_backend(pid,5000) FROM pg_locks
        WHERE pid=$1 AND NOT granted AND pg_backend_pid()=ANY(pg_blocking_pids(pid))",
            &[&pid],
        )
        .unwrap();
    if let Some(row) = stopped {
        assert!(row.get::<_, bool>(0));
    }
    hold.commit().unwrap();
}

fn recover(
    f: &Fixture,
    project: &Path,
    editors: &Editors,
    won: &str,
    expected: &Value,
    saved: &Value,
) {
    let mut host = Listener::start(f, project, "directory");
    let (winner, other, other_id) = if won == "r17" {
        (&editors.eva, &editors.sol, "r18")
    } else {
        (&editors.sol, &editors.eva, "r17")
    };
    let command = intent(won);
    let read = json!({"key":"42"});
    host.send(&f.owner, &read, &expected["owner"]);
    host.send(&f.member, &read, &expected["member"]);
    let after = &expected["after"];
    assert_eq!(host.send(winner, &command, &after["recover"]), *saved);
    if won == "r17" {
        assert_eq!(
            host.send(&editors.renewed, &command, &after["recover"]),
            *saved
        );
    }
    host.send(other, &command, &after["other_actor"]);
    host.send(other, &intent(other_id), &after["loser"]);
    let mut changed = command.clone();
    changed["version"] = json!(6);
    host.send(winner, &changed, &after["changed"]);
    // A changed request cannot displace the real receipt.
    assert_eq!(host.send(winner, &command, &after["recover"]), *saved);
    host.stop();
}

#[test]
fn uncertain_publication_survives_cuts_before_and_after_commit() {
    let expected = oracle("Breakwater", "r17");
    let mut f = Fixture::new();
    let editors = Editors::new();
    let (project, policy) = f.generate(2);
    output(&mut f.cli(&project, "deploy"), true);
    editors.directory(&f, &policy, &["ana", "luis"]);
    f.activate(&project, 0);
    let mut inbox = Inbox::install(&f, &project);
    let mut first = Listener::start(&f, &project, "directory");
    first.seed(&f, &expected);
    let drafts = Ledger::capture(&mut f, &expected, 7);
    let command = intent("r17");

    cut_before_commit(&mut f, first, &editors.eva, &command);
    drafts.unchanged(&mut f, &expected);
    drafts.audit(&f, &project, 1);
    inbox.pending(&f, &project, 7, 0);

    let mut second = Listener::start(&f, &project, "directory");
    second.send(&f.owner, &json!({"key":"42"}), &expected["draft"]);
    let discarded = loss::after_commit(&second.host.address, &editors.eva, &command);
    second.expect(&expected["publish"]["winner"]);
    assert_eq!(discarded, expected["publish"]["winner"]["body"]);
    second.stop();

    let committed = Ledger::capture(&mut f, &expected, 8);
    committed.appended(&drafts);
    committed.audit(&f, &project, 1);
    inbox.pending(&f, &project, 8, 1);
    recover(&f, &project, &editors, "r17", &expected, &discarded);
    committed.unchanged(&mut f, &expected);
    inbox.drain(&f, &project, 8, 1);
    committed.unchanged(&mut f, &expected);
}
