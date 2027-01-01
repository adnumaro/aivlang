//! Exercise both orders of the old-to-new policy transition. The two
//! namespaces share the same review rules, root key and editor tokens.
use super::*;

fn connect(f: &Fixture) -> Client {
    Client::connect(&f.admin_url, NoTls).unwrap()
}

fn activate(mut command: Command) {
    let result = output(&mut command, true);
    assert_eq!(result["epoch"], 2);
    assert_eq!(result["enabled"], true);
}

// Run the slower grant compiler before starting any service transaction.
// The operator waits on our namespace lock until both writers are in flight.
fn race(
    f: &Fixture,
    first: (&mut Listener, &str, &str),
    second: (&mut Listener, &str, &str),
    expected: &Value,
    transition: Option<Command>,
) -> Value {
    let (a, first_token, first_id) = first;
    let (b, second_token, second_id) = second;
    assert_ne!(a.host.child.id(), b.host.child.id());
    assert_ne!(a.host.address, b.host.address);
    let ns = &f.ns;
    let mut operator = connect(f);
    let mut observer = connect(f);
    thread::scope(|scope| {
        let mut ready = operator.transaction().unwrap();
        let change = transition.map(|command| {
            ready.query_one(
                "SELECT pg_advisory_xact_lock(1095325200,hashtext($1))", &[ns]
            ).unwrap();
            let operation = scope.spawn(move || activate(command));
            let pid = wait_for_lock(&mut ready,
                "locktype='advisory' AND classid=1095325200 AND pg_backend_pid()=ANY(pg_blocking_pids(pid))",
                Duration::from_secs(90));
            (pid,operation)
        });

        let mut hold = observer.transaction().unwrap();
        hold.batch_execute(&format!("LOCK TABLE aiv_tx_{ns}.ledger IN SHARE MODE"))
            .unwrap();
        let winner = scope.spawn(move || {
            a.send(
                first_token,
                &intent(first_id),
                &expected["publish"]["winner"],
            )
        });
        let writer = insert_waiter(&mut hold, ns);
        let loser = scope.spawn(move || {
            b.send(
                second_token,
                &intent(second_id),
                &expected["after"]["loser"],
            )
        });
        let contender = blocked(
            &mut hold,
            &format!(
                "locktype='advisory' AND classid=1095325202 AND {writer}=ANY(pg_blocking_pids(pid))"
            ),
        );
        assert_ne!(writer, contender);
        if let Some((operator_pid, _)) = &change {
            ready.commit().unwrap();
            blocked(
                &mut hold,
                &format!(
                    "pid={operator_pid} AND relation='aiv_tx_{ns}.contract'::regclass
                 AND mode='AccessExclusiveLock' AND {writer}=ANY(pg_blocking_pids(pid))
                 AND {contender}=ANY(pg_blocking_pids(pid))"
                ),
            );
        }
        assert!(!winner.is_finished() && !loser.is_finished());
        hold.commit().unwrap();
        let saved = winner.join().unwrap();
        loser.join().unwrap();
        if let Some((_, operation)) = change {
            operation.join().unwrap();
        }
        saved
    })
}

// Hold an operator ahead of an otherwise eligible request from the old host.
// On release the old host must see the new active directory before voting.
fn policy_first(f: &Fixture, project: &Path, old: &mut Listener, editor: &str, expected: &Value) {
    let command = f.grants(project, 1);
    let table = format!("aiv_tx_{}.contract", f.ns);
    let mut db = connect(f);
    thread::scope(|scope| {
        let mut hold = db.transaction().unwrap();
        hold.batch_execute(&format!("LOCK TABLE {table} IN ACCESS SHARE MODE"))
            .unwrap();
        let activation = scope.spawn(move || activate(command));
        let operator = wait_for_lock(
            &mut hold,
            &format!(
                "relation='{table}'::regclass AND mode='AccessExclusiveLock'
             AND pg_backend_pid()=ANY(pg_blocking_pids(pid))"
            ),
            Duration::from_secs(90),
        );
        let attempt =
            scope.spawn(|| old.send(editor, &intent("r17"), &expected["publish"]["inactive"]));
        blocked(
            &mut hold,
            &format!(
                "relation='{table}'::regclass AND mode='AccessShareLock'
             AND {operator}=ANY(pg_blocking_pids(pid))"
            ),
        );
        hold.commit().unwrap();
        activation.join().unwrap();
        attempt.join().unwrap();
    });
}

fn stage(f: &Fixture, editors: &Editors, old: &Path, two: &Value, three: &Value) -> Inbox {
    output(&mut f.cli(old, "deploy"), true);
    editors.directory(f, two, &["ana", "luis"]);
    f.activate(old, 0);
    let inbox = Inbox::install(f, old);
    fs::rename(f.root.path().join("directory"), f.root.path().join("old")).unwrap();
    editors.directory(f, three, &["ana", "luis"]);
    inbox
}

#[test]
fn two_editors_one_publication_per_project_across_overlapping_policies() {
    let mut east = Fixture::new();
    let editors = Editors::new();
    let (old, two) = east.generate(2);
    let (new, three) = east.generate(3);
    assert_eq!(two["history"], three["history"]);
    assert_ne!(two["access"]["policy"], three["access"]["policy"]);
    let harbour = oracle("Harbour", "r17");
    let coast = oracle("Coast", "r18");

    // The operator must wait for both old-policy writers. A new host already
    // running during the race may recover the committed old-policy receipt.
    let mut east_inbox = stage(&east, &editors, &old, &two, &three);
    let mut eva = Listener::start(&east, &old, "old");
    let mut sol = Listener::start(&east, &old, "old");
    let mut next = Listener::start(&east, &new, "directory");
    eva.seed(&east, &harbour);
    next.send(
        &editors.eva,
        &intent("r17"),
        &harbour["publish"]["inactive"],
    );
    let drafts = Ledger::capture(&mut east, &harbour, 7);
    let east_receipt = race(
        &east,
        (&mut eva, &editors.eva, "r17"),
        (&mut sol, &editors.sol, "r18"),
        &harbour,
        Some(east.grants(&new, 1)),
    );
    eva.send(
        &editors.eva,
        &intent("r17"),
        &harbour["publish"]["inactive"],
    );
    sol.send(
        &editors.sol,
        &intent("r18"),
        &harbour["publish"]["inactive"],
    );
    assert_eq!(
        next.send(&editors.eva, &intent("r17"), &harbour["after"]["recover"]),
        east_receipt
    );
    eva.stop();
    sol.stop();
    next.stop();
    let east_ledger = Ledger::capture(&mut east, &harbour, 8);
    east_ledger.appended(&drafts);
    east_ledger.audit(&east, &new, 2);
    recover(&east, &new, &editors, "r17", &harbour, &east_receipt);
    east_ledger.unchanged(&mut east, &harbour);
    east_inbox.drain(&east, &new, 8, 1);

    // P407 isolates the ledger login. Only the PostgreSQL role changes in
    // the service specification. Keep the root key and actors fixed.
    let mut west = Fixture::new();
    west.key = crate::projects::RootKey::of(&west.ns, &east.key);
    assert_ne!(east.ns, west.ns);
    assert_ne!(east.login, west.login);
    let east_project = new;
    let (old, west_two) = west.generate(2);
    let (new, west_three) = west.generate(3);
    assert_eq!(two["access"], west_two["access"]);
    assert_eq!(three["access"], west_three["access"]);
    assert_eq!(west_two["history"], west_three["history"]);
    let mut west_inbox = stage(&west, &editors, &old, &west_two, &west_three);
    let mut prior = Listener::start(&west, &old, "old");
    prior.seed(&west, &coast);
    let drafts = Ledger::capture(&mut west, &coast, 7);
    let mut eva = Listener::start(&west, &new, "directory");
    policy_first(&west, &new, &mut prior, &editors.eva, &coast);
    prior.stop();
    // Two valid reviews are insufficient now. Neither the matching command
    // nor its actor in the other project may supply a receipt here.
    eva.send(
        &editors.eva,
        &intent("r17"),
        &coast["publish"]["insufficient"],
    );
    drafts.unchanged(&mut west, &coast);
    west_inbox.pending(&west, &new, 7, 0);
    editors.directory(&west, &west_three, &["ana", "luis", "kim"]);
    west.activate(&new, 2);
    let mut sol = Listener::start(&west, &new, "directory");
    let saved = race(
        &west,
        (&mut sol, &editors.sol, "r18"),
        (&mut eva, &editors.eva, "r17"),
        &coast,
        None,
    );
    sol.stop();
    eva.stop();
    let west_ledger = Ledger::capture(&mut west, &coast, 8);
    west_ledger.appended(&drafts);
    west_ledger.audit(&west, &new, 3);
    recover(&west, &new, &editors, "r18", &coast, &saved);
    west_ledger.unchanged(&mut west, &coast);
    west_inbox.drain(&west, &new, 8, 1);
    west_ledger.unchanged(&mut west, &coast);
    // Both IDs now have a real receipt somewhere. Only r17 belongs here.
    recover(
        &east,
        &east_project,
        &editors,
        "r17",
        &harbour,
        &east_receipt,
    );
    east_ledger.unchanged(&mut east, &harbour);
    east_inbox.sent(&east, &east_project, 8, 1);
}
