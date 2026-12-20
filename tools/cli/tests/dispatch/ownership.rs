//! A paused sender resumes after another sender has acquired the same job.
//! Observe the database effect separately from the worker's exit status.
use super::*;
use std::process::Child;
use std::sync::mpsc::{self, Receiver};

const TRANSFER: &str = r#"
run("old",Pool,S) ->
    [{Ticket,Owner}] = claim(Pool,S,1),
    pause("old"),
    late(Pool,S,Ticket,Owner),
    pause("still active"),
    late(Pool,S,Ticket,Owner);
run("new",Pool,S) ->
    [{Ticket,Owner}] = claim(Pool,S,1),
    pause("new"),
    {Pid,Ref} = spawn_monitor(fun() ->
        committed = deliver(Pool,S,Ticket,Owner),
        1 = erase(affected),
        exit(lost_ack)
    end),
    {worker_failed,confirmed} = settle(Pool,S,{Pid,Ref,Ticket,Owner}),
    pause("sent"),
    confirmed = deliver(Pool,S,Ticket,Owner),
    0 = erase(affected),
    pause("confirmed"),
    try deliver(Pool,S,Ticket,Owner) of
        _ -> error(accepted_inconsistent_receipt)
    catch exit:inconsistent_receipt -> ok end,
    0 = erase(affected).

pause(Stage) ->
    ok = io:put_chars([Stage,"\n"]),
    <<"go\n">> = iolist_to_binary(io:get_line("")).

%% A stale grant never confirms a receipt. A failed worker still counts
%% as a failure even though its release must affect zero rows.
late(Pool,S,Ticket,Owner) ->
    {Pid,Ref} = spawn_monitor(fun() ->
        no_authority = deliver(Pool,S,Ticket,Owner),
        0 = erase(affected),
        exit({delivery,no_authority})
    end),
    no_authority = settle(Pool,S,{Pid,Ref,Ticket,Owner}),
    {Failed,Monitor} = spawn_monitor(fun() -> exit(late_failure) end),
    {worker_failed,no_authority} = settle(Pool,S,{Failed,Monitor,Ticket,Owner}),
    0 = erase(affected).

pg_query(Conn,SQL,Params) ->
    {ok,Result} = 'Elixir.Postgrex':query(Conn,SQL,Params,[]),
    case maps:get(command,Result) of
        select -> ok;
        _ -> put(affected,maps:get(num_rows,Result))
    end,
    Result.
"#;

struct Actor {
    child: Child,
    lines: Receiver<String>,
}

impl Drop for Actor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Actor {
    fn start(mut cmd: Command, stage: &str) -> Self {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let pipe = child.stdout.take().unwrap();
        let (tx, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let actor = Self { child, lines };
        actor.expect(stage);
        actor
    }
    fn expect(&self, stage: &str) {
        assert_eq!(
            self.lines.recv_timeout(Duration::from_secs(20)).as_deref(),
            Ok(stage)
        );
    }
    fn resume(&mut self) {
        writeln!(self.child.stdin.as_mut().unwrap(), "go").unwrap();
    }
    fn finish(mut self) {
        self.resume();
        assert!(matches!(
            self.lines.recv_timeout(Duration::from_secs(20)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
        assert!(self.child.wait().unwrap().success());
    }
}

// Include leases, attempt timestamps and prior receipts in the comparison.
fn snapshot(db: &mut Client) -> Value {
    db.query_one(
        "SELECT jsonb_build_array(
        (SELECT jsonb_agg(j ORDER BY ticket) FROM jobs j),
        (SELECT jsonb_agg(o ORDER BY ticket,attempt) FROM ownership o),
        (SELECT jsonb_agg(i ORDER BY ticket) FROM inbox i))",
        &[],
    )
    .unwrap()
    .get(0)
}

#[test]
fn live_stale_owner_cannot_complete_or_release_a_transferred_lease() {
    let f = Fixture::new();
    f.install();
    f.publish(2);
    assert_eq!(f.dispatch(&["--limit", "1"])["sent"], 1);
    assert_eq!(f.dispatch(&["--stage-only"])["pending"], 1);

    // Both commands share the sender-only bootstrap and unchanged production
    // pool. Build the schedule before either process opens the script.
    let a = scheduler(&f, "old");
    let b = scheduler(&f, "new");
    let (bootstrap, _) = SCHEDULE.split_once("\nrun(").unwrap();
    let pool = include_str!("../../../../packages/server/dispatch_pool.hrl");
    fs::write(
        a.get_args().next().unwrap(),
        format!("{bootstrap}\n-compile(nowarn_unused_function).\n{TRANSFER}\n{pool}"),
    )
    .unwrap();
    let mut old = Actor::start(a, "old");
    let mut db = f.owner();
    // Move only the test deadlines so that checking the fence is independent
    // of BEAM startup and the wall time taken by the authenticated scans.
    assert_eq!(
        db.execute(
            "UPDATE jobs SET expires=clock_timestamp()-interval '1 second'
        WHERE state='active' AND attempt=1",
            &[]
        )
        .unwrap(),
        1
    );
    assert_eq!(f.dispatch(&["--status"])["expired"], 1);
    let mut fresh = Actor::start(b, "new");
    assert_eq!(
        db.execute(
            "UPDATE jobs SET expires=clock_timestamp()+interval '2 minutes'
        WHERE state='active' AND attempt=2",
            &[]
        )
        .unwrap(),
        1
    );
    let held = snapshot(&mut db);
    let active = f.dispatch(&["--status"]);
    assert_eq!(active["sent"], 1);
    assert_eq!(active["active"], 1);
    assert_eq!(active["expired"], 0);
    assert_eq!(active["retries"], 1);
    old.resume();
    old.expect("still active");
    assert!(snapshot(&mut db) == held);
    assert_eq!(f.dispatch(&["--status"]), active);

    fresh.resume();
    fresh.expect("sent");
    let committed = snapshot(&mut db);
    old.finish();
    fresh.resume();
    fresh.expect("confirmed");
    assert!(snapshot(&mut db) == committed);
    let done = f.dispatch(&["--status"]);
    assert_eq!(done["sent"], 2);
    assert_eq!(done["active"], 0);
    assert_eq!(done["retries"], 1);
    assert_eq!(
        f.count(
            "SELECT count(*) FROM inbox JOIN jobs USING(ticket,owner)
        JOIN ownership USING(ticket,owner,attempt) WHERE attempt=2 AND state='sent'"
        ),
        1
    );

    // A real historical owner satisfies the inbox foreign key. Counting the
    // rows or checking membership in the ownership history alone would pass.
    assert_eq!(
        db.execute(
            "UPDATE inbox i SET owner=o.owner FROM ownership o
        WHERE i.ticket=o.ticket AND o.attempt=1 AND i.owner<>o.owner",
            &[]
        )
        .unwrap(),
        1
    );
    assert_eq!(f.count("SELECT count(*) FROM inbox"), 2);
    assert_eq!(f.count("SELECT count(*) FROM jobs WHERE state='sent'"), 2);
    let corrupted = snapshot(&mut db);
    fresh.finish();
    for args in [&["--status"][..], &[]] {
        let refused = f.exec(f.run(args), false);
        assert!(String::from_utf8_lossy(&refused.stderr).contains("Q502"));
    }
    assert!(snapshot(&mut db) == corrupted);
}
