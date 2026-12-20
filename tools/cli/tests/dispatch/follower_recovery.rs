//! Interrupt real PostgreSQL sessions on opposite sides of durable acceptance.
//! No mock transport, host fault switch or sleeps to order the participants.
use super::followers::{Followers, blocked, check_observations};
use super::*;

fn disconnect(tx: &mut postgres::Transaction<'_>, pid: i32, receiver: &str) {
    let stopped: bool = tx
        .query_one(
            "SELECT pg_terminate_backend(pid,5000) FROM pg_stat_activity
         WHERE pid=$1 AND usename=$2 AND datname=current_database()
         AND pg_backend_pid()=ANY(pg_blocking_pids(pid))",
            &[&pid, &receiver],
        )
        .unwrap()
        .get(0);
    assert!(stopped);
}

fn interrupt(fx: &Followers, after_commit: bool) {
    let f = &fx.f;
    let inbox = format!("aiv_followers_{}.inbox", f.ns);
    let waiter = |mode: &str| {
        format!(
            "relation='{inbox}'::regclass AND mode='{mode}' AND pg_backend_pid()=ANY(pg_blocking_pids(pid))"
        )
    };
    thread::scope(|scope| {
        let mut db = f.owner();
        let mut tx = db.transaction().unwrap();
        tx.batch_execute(&format!("LOCK TABLE {inbox} IN SHARE MODE"))
            .unwrap();
        let delivery = scope.spawn(|| f.exec(fx.command("deliver"), false));
        let writer = blocked(&mut tx, &waiter("RowExclusiveLock"));
        if after_commit {
            // Queue an exclusive lock behind the INSERT. The writer holds
            // AccessShare through COMMIT. Its subsequent read must wait.
            let gate = scope.spawn(|| {
                let mut db = f.owner();
                let mut gate = db.transaction().unwrap();
                gate.batch_execute(&format!(
                    "SET LOCAL lock_timeout='10s'; LOCK TABLE {inbox} IN ACCESS EXCLUSIVE MODE"
                ))
                .unwrap();
                let accepted: i64 = gate
                    .query_one(&format!("SELECT count(*) FROM {inbox}"), &[])
                    .unwrap()
                    .get(0);
                assert_eq!(accepted, 2);
                let reader = blocked(&mut gate, &waiter("AccessShareLock"));
                disconnect(&mut gate, reader, &f.sender);
                gate.commit().unwrap();
            });
            blocked(&mut tx, &waiter("AccessExclusiveLock"));
            tx.commit().unwrap();
            gate.join().unwrap();
        } else {
            disconnect(&mut tx, writer, &f.sender);
            tx.commit().unwrap();
        }
        let failure = delivery.join().unwrap();
        assert!(String::from_utf8_lossy(&failure.stderr).contains("Q502"));
    });
}

const RECOVERY: &str = r#"main r:json.Value =
  let retried = r@retry
  let pending = r@crash@pending(99) == 2 && r@crash@sent(99) == 0 && r@empty(99) == 0
  let accepted = r@before@delivered(False) && r@before@revision(99) == 2 && r@rows(99) == 2
  let closed = retried@sent(99) == 2 && retried@pending(99) == 0 && retried@inserted(99) == 0 && retried@withdrawn(99) == 0
  #{ok:pending && accepted && closed && r@same(False)}
"#;

#[test]
fn crash_then_lost_ack_and_rejoin_close_with_the_original_receipt() {
    let fx = Followers::new();
    let f = &fx.f;
    let schema = format!("aiv_followers_{}", f.ns);
    let count = || f.count(&format!("SELECT count(*) FROM {schema}.inbox"));
    fx.request("follow", "reader");
    fx.request("follow", "leaving");
    assert_eq!(fx.publish()["commit"], true);
    interrupt(&fx, false);
    let empty = count();
    let crash = fx.run("status");
    interrupt(&fx, true);
    let before = fx.request("receipt", "reader");
    // The operator can record a withdrawal while the receiver is offline.
    f.owner()
        .batch_execute(&format!("ALTER ROLE {} NOLOGIN", f.sender))
        .unwrap();
    assert_eq!(fx.request("unfollow", "reader")["changed"], true);
    assert_eq!(fx.request("unfollow", "leaving")["changed"], true);
    assert_eq!(fx.request("follow", "reader")["changed"], true);
    f.owner()
        .batch_execute(&format!("ALTER ROLE {} LOGIN", f.sender))
        .unwrap();
    let retry = fx.run("deliver");
    let after = fx.request("receipt", "reader");
    let left = fx.request("receipt", "leaving");
    check_observations(
        &fx,
        RECOVERY,
        json!({
            "empty":empty, "crash":crash, "before":before, "retry":retry, "rows":count(),
            "same":after==before && left==before
        }),
    );

    // A row with the right publication and the wrong signature cannot be
    // treated as successful delivery, even with an unchanged total.
    f.owner()
        .batch_execute(&format!("UPDATE {schema}.inbox SET proof=recipient"))
        .unwrap();
    f.exec(fx.command("deliver"), false);
    f.exec(fx.command("status"), false);
}

const WITHDRAWAL: &str = r#"main r:json.Value =
  let first = r@first
  let retry = r@retry
  let cancelled = first@withdrawn(99) == 1 && first@inserted(99) == 0 && first@sent(99) == 0
  let closed = retry@withdrawn(99) == 1 && retry@pending(99) == 0 && retry@sent(99) == 0
  #{ok:cancelled && closed && !(r@delivered(True))}
"#;

#[test]
fn a_leave_queued_before_acceptance_wins_even_after_rejoining() {
    let fx = Followers::new();
    let f = &fx.f;
    fx.request("follow", "reader");
    assert_eq!(fx.publish()["commit"], true);
    let mut db = f.owner();
    let first = thread::scope(|scope| {
        let mut tx = db.transaction().unwrap();
        tx.query_one(
            "SELECT pg_advisory_xact_lock(1095325210,hashtext($1))",
            &[&format!("aiv_followers_{}", f.ns)],
        )
        .unwrap();
        let wait = |mode: &str| {
            format!(
                "locktype='advisory' AND classid=1095325210 AND mode='{mode}' AND pg_backend_pid()=ANY(pg_blocking_pids(pid))"
            )
        };
        let leaving = scope.spawn(|| fx.request("unfollow", "reader"));
        blocked(&mut tx, &wait("ShareLock"));
        let sending = scope.spawn(|| fx.run("deliver"));
        blocked(&mut tx, &wait("ExclusiveLock"));
        tx.commit().unwrap();
        assert_eq!(leaving.join().unwrap()["changed"], true);
        sending.join().unwrap()
    });
    fx.request("follow", "reader");
    check_observations(
        &fx,
        WITHDRAWAL,
        json!({
            "first":first, "retry":fx.run("deliver"),
            "delivered":fx.request("receipt", "reader")["delivered"]
        }),
    );
}
