//! What a person gets to see, and what they can close. An answer in hand ends
//! on the record, in a review or in an error that names it. Whatever a review
//! or an installation names has a way out. The expectations use the provider's
//! log, the reports, the records and the exit codes, never the queue's tables.
use super::{
    served::{Served, grant, payment},
    *,
};
use std::collections::BTreeSet;

const ANSWER: &str = "Kind = element(1,Outcome),";
const PLACES: usize = 32;

fn pass(trial: &Trial, root: &Path) -> Value {
    let mut pass = trial.command("dispatch", root);
    pass.args(["--limit", "4096", "--workers", "4"]);
    trial.report(pass.spawn().unwrap())
}

fn rows(report: &Value) -> &Vec<Value> {
    report["review"].as_array().unwrap()
}

/// Close every ticket, four at a time.
fn close_all(trial: &Trial, root: &Path, tickets: &[String]) {
    for part in tickets.chunks(4) {
        let closing: Vec<_> = part
            .iter()
            .map(|ticket| {
                let mut close = trial.command("dispatch", root);
                close.args(["--cancel", ticket]).spawn().unwrap()
            })
            .collect();
        for close in closing {
            assert_eq!(trial.report(close)["cancelled"], true);
        }
    }
}

fn tickets(report: &Value) -> Vec<String> {
    let named: BTreeSet<_> = rows(report)
        .iter()
        .map(|r| r["ticket"].as_str().unwrap().to_owned())
        .collect();
    named.into_iter().collect()
}

/// `dead` calls that never left the host, after an outage of three passes.
fn outage(trial: &Trial, dead: usize) {
    if dead == 0 {
        return;
    }
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let (here, there) = (format!("port = {}", trial.port), format!("port = {port}"));
    let down = trial.variant("down", |text| text.replacen(&here, &there, 1));
    commits(trial, "d", "good", dead);
    for _ in 0..3 {
        pass(trial, &down);
    }
    let after = pass(trial, &down);
    assert_eq!(after["dead"], dead, "{after}");
}

fn commits(trial: &Trial, key: &str, case: &str, count: usize) {
    let names: Vec<_> = (0..count)
        .map(|n| (format!("{key}{n}"), format!("{case}-{key}{n}")))
        .collect();
    let names: Vec<_> = names
        .iter()
        .map(|(key, order)| (key.as_str(), order.as_str()))
        .collect();
    trial.commit(&names);
}

/// Money that may have left comes first, every row can be closed, and a limit
/// says what it leaves out. One pass and then a person who closes every row.
fn a_person_sees_every_charge(dead: usize, charged: usize) {
    let mut trial = Trial::new();
    let blind = trial.blind();
    outage(&trial, dead);
    commits(&trial, "x", "garbled", charged);
    let most = charged.div_ceil(PLACES) + 1;
    let mut seen = BTreeSet::new();
    for round in 1.. {
        assert!(round < 20, "The review never ends");
        let report = pass(&trial, &blind);
        let number = |name: &str| report[name].as_u64().unwrap_or(0) as usize;
        let entries = number("dead") + number("unknown") + number("escalated");
        assert_eq!(rows(&report).len(), entries.min(PLACES), "{report}");
        assert_eq!(number("more"), entries.saturating_sub(PLACES), "{report}");
        for row in rows(&report) {
            if let Some(body) = row["reply"]["body"].as_str() {
                let body: Value = serde_json::from_str(body).unwrap();
                seen.insert(body["note"].as_str().unwrap().to_owned());
            }
        }
        if round >= most {
            assert_eq!(seen.len(), charged, "{dead} dead, round {round}");
        }
        if entries == 0 {
            break;
        }
        close_all(&trial, &blind, &tickets(&report));
    }
    let next = trial.another_queue();
    trial.installs(&next, &["--include-history"]);
    assert_eq!(rows(&pass(&trial, &next)).len(), 0);
    let provider = trial.seen();
    for n in 0..charged {
        assert_eq!(provider[format!("attempts garbled-x{n}")], 1);
    }
    for n in 0..dead {
        assert_eq!(provider[format!("attempts good-d{n}")], Value::Null);
    }
    println!(
        "dead {dead}, charged {charged}: every charge shown in {most} rounds at most, all closed"
    );
}

#[test]
fn dead_calls_do_not_hide_a_charge() {
    a_person_sees_every_charge(33, 10);
}

#[test]
fn more_charges_than_places_are_shown_in_turn() {
    a_person_sees_every_charge(1, 40);
}

/// The whole table of the ruling. It takes some minutes.
#[test]
#[ignore = "closes some 1,400 deliveries one by one"]
fn every_charge_is_shown_behind_any_number_of_dead_calls() {
    for dead in [0, 31, 32, 33, 64, 200] {
        for charged in [1, 10, 40] {
            a_person_sees_every_charge(dead, charged);
        }
    }
}

/// The tickets that an installation names.
fn named(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.split_once(", ticket "))
        .map(|(_, ticket)| ticket.trim().to_owned())
        .collect()
}

/// An operator who only follows the message of Q504 gets through, and never
/// meets a ticket twice. What nobody has seen comes with the next queue, also
/// under a new dispatch key.
#[test]
fn whatever_an_installation_names_can_be_closed_for_good() {
    for renewed in [false, true] {
        let mut trial = Trial::new();
        let blind = trial.blind();
        outage(&trial, 2);
        commits(&trial, "x", "garbled", 40);
        // This report shows 32 of the 40 answers, and nobody closes one.
        let first = pass(&trial, &blind);
        assert_eq!(first["more"], 10, "{first}");
        let shown: BTreeSet<_> = tickets(&first).into_iter().collect();
        // It has no call for the tag that the dead ones have now.
        let next = trial.variant("renamed", |text| {
            text.replace("calls.charge]", "calls.pay]")
                .replace("gateway.charge\"", "gateway.pay\"")
                .replace("gateway.ChargeInput", "gateway.PayInput")
        });
        let former = trial.dispatch_key.clone();
        let later = random();
        let mut closed = BTreeSet::new();
        loop {
            // The new key is only for the installation. Closing needs the old one.
            if renewed {
                trial.dispatch_key = later.clone();
            }
            let mut install = trial.command("dispatch", &next);
            install
                .args(["--install", &trial.sender, "--include-history"])
                .env("AIV_ADMIN_DATABASE_URL", &trial.owner_url)
                .env("AIV_DISPATCH_PREVIOUS_KEY", &former);
            let out = trial.quiet(install.output().unwrap());
            if out.status.success() {
                break;
            }
            trial.dispatch_key = former.clone();
            let text = String::from_utf8(out.stderr).unwrap();
            assert!(text.starts_with("Q504 "), "{text}");
            let tickets = named(&text);
            assert!(!tickets.is_empty(), "{text}");
            for ticket in &tickets {
                assert!(closed.insert(ticket.clone()), "{ticket} is named again");
            }
            close_all(&trial, &blind, &tickets);
        }
        assert_eq!(closed.len(), 40);
        let report = pass(&trial, &next);
        assert_eq!(rows(&report).len(), 8, "{report}");
        for row in rows(&report) {
            assert_eq!(row["state"], "escalated");
            assert!(row["key"].as_str().unwrap().starts_with('x'), "{row}");
            let body = row["reply"]["body"].as_str().unwrap_or_default();
            assert!(body.contains("/call"), "{row}");
            assert!(!shown.contains(row["ticket"].as_str().unwrap()), "{row}");
        }
        close_all(&trial, &next, &tickets(&report));
        assert_eq!(rows(&pass(&trial, &next)).len(), 0);
        let provider = trial.seen();
        for n in 0..40 {
            assert_eq!(provider[format!("attempts garbled-x{n}")], 1);
        }
    }
}

/// A host that may be sending right now cannot be closed. The message says so,
/// and once its lease is over a person can.
#[test]
fn a_call_that_may_leave_now_is_closed_after_its_lease() {
    let trial = Trial::new();
    let blind = trial.blind();
    trial.commit(&[("p1", "good-1")]);
    let (path, pause) = trial.paused_host(ANSWER);
    let mut slow = trial.command("dispatch", &blind);
    let slow = slow.env("PATH", path).spawn().unwrap();
    pause.wait();
    let text = trial.forgets(&trial.another_queue(), &["--include-history"]);
    assert!(text.contains("\"p1\" is sending, ticket "), "{text}");
    assert!(text.contains("nobody can close it yet"), "{text}");
    let ticket = named(&text).remove(0);
    let close = || {
        let mut close = trial.command("dispatch", &blind);
        trial.report(close.args(["--cancel", &ticket]).spawn().unwrap())
    };
    assert_eq!(close()["cancelled"], false);
    trial.expire();
    assert_eq!(close()["cancelled"], true);
    // The host wakes with the answer. The decision still holds, so the record
    // gets it, and nothing is left for a person.
    pause.open();
    trial.report(slow);
    assert_eq!(trial.stages(&["p1"]), [row("Confirmed", "ch_good-1", "")]);
    assert_eq!(rows(&trial.dispatch(&blind)).len(), 0);
}

// ---- An answer in hand ----

/// What becomes of an answer whose host meets this between the answer and the
/// place where it is kept.
struct Fault {
    name: &'static str,
    begin: fn(&Served),
    end: fn(&Served),
    /// How long it lasts while the host goes on. None is until the host ends.
    lasts: Option<Duration>,
}

fn owner(served: &Served, sql: &str) {
    let mut db = Client::connect(&served.trial.owner_url, NoTls).unwrap();
    db.batch_execute(sql).unwrap();
}

/// Everybody who works for the queue loses the connection.
fn drop_connections(served: &Served) {
    let (service, sender) = (&served.trial.service, &served.trial.sender);
    owner(
        served,
        &format!(
            "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE usename IN ('{service}','{sender}')"
        ),
    );
}

fn logins(served: &Served, may: &str) {
    let (service, sender) = (&served.trial.service, &served.trial.sender);
    owner(
        served,
        &format!("ALTER ROLE {service} {may}; ALTER ROLE {sender} {may}"),
    );
}

fn answers(served: &Served, verb: &str, whom: &str) {
    let (ns, sender) = (&served.trial.ns, &served.trial.sender);
    owner(
        served,
        &format!(
            "{verb} INSERT(ticket,result,answer,definite,outcome,source,revision) ON aiv_events_{ns}.answers {whom} {sender}"
        ),
    );
}

const FAULTS: [Fault; 6] = [
    Fault {
        name: "the grants are disabled",
        begin: |s| grant(&s.trial, &s.app, &["--expect", "1", "--disable"]),
        end: |s| grant(&s.trial, &s.app, &["--expect", "2"]),
        lasts: None,
    },
    Fault {
        name: "the connections drop",
        begin: drop_connections,
        end: |_| {},
        lasts: Some(Duration::ZERO),
    },
    Fault {
        name: "the database is away for six seconds",
        begin: |s| {
            logins(s, "NOLOGIN");
            drop_connections(s);
        },
        end: |s| logins(s, "LOGIN"),
        lasts: Some(Duration::from_secs(6)),
    },
    Fault {
        name: "the database stays away",
        begin: |s| {
            logins(s, "NOLOGIN");
            drop_connections(s);
        },
        end: |s| logins(s, "LOGIN"),
        lasts: None,
    },
    Fault {
        name: "the queue takes no answer",
        begin: |s| answers(s, "REVOKE", "FROM"),
        end: |s| answers(s, "GRANT", "TO"),
        lasts: None,
    },
    Fault {
        name: "neither the ledger nor the queue takes it",
        begin: |s| {
            grant(&s.trial, &s.app, &["--expect", "1", "--disable"]);
            answers(s, "REVOKE", "FROM");
        },
        end: |s| {
            grant(&s.trial, &s.app, &["--expect", "2"]);
            answers(s, "GRANT", "TO");
        },
        lasts: None,
    },
];

/// Either the record or a later review has the answer, or the host fails and
/// its message has the ticket and the answer.
fn arrives(fault: &Fault, order: &str, proof: &str, withdrawn: bool) -> &'static str {
    let mut served = Served::start("checkout", "/payments", without_lookup, None);
    served.decide("p1", order);
    let (path, pause) = served.trial.paused_host(ANSWER);
    let mut host = served.trial.command("dispatch", &served.app);
    let host = host.env("PATH", path).spawn().unwrap();
    pause.wait();
    if withdrawn {
        assert_eq!(served.put("p1", 2, payment("Draft", order)).0, 200);
    }
    (fault.begin)(&served);
    pause.open();
    let out = match fault.lasts {
        Some(time) => {
            thread::sleep(time);
            (fault.end)(&served);
            host.wait_with_output().unwrap()
        }
        None => {
            let out = host.wait_with_output().unwrap();
            (fault.end)(&served);
            out
        }
    };
    let out = served.trial.quiet(out);
    let ticket = served.trial.seen_ticket(order);
    let said = String::from_utf8(out.stderr).unwrap();
    served.trial.expire();
    let later = served.pass();
    let record = served.get("p1")["value"].to_string();
    let what = format!("{} after {order}, withdrawn {withdrawn}", fault.name);
    let shown = later["review"].to_string().contains(proof);
    if record.contains(proof) {
        "on the record"
    } else if shown {
        "in the review"
    } else {
        assert!(
            !out.status.success(),
            "{what}: exit 0 and the answer is gone"
        );
        assert!(said.starts_with("Q505 "), "{what}: {said}");
        for part in ["received and not stored", ticket.as_str(), proof, "\"p1\""] {
            assert!(said.contains(part), "{what}: {said}");
        }
        "in the error"
    }
}

const ORDERS: [(&str, &str); 3] = [
    ("good-1", "ch_good-1"),
    ("garbled-1", "garbled-1/call"),
    ("declined-1", "card_declined"),
];

#[test]
fn an_answer_in_hand_never_goes_in_silence() {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let cases: Vec<_> = FAULTS
        .iter()
        .flat_map(|fault| ORDERS.iter().map(move |order| (fault, order)))
        .flat_map(|(fault, order)| [false, true].map(|withdrawn| (fault, order, withdrawn)))
        // A refusal of a decision that is over needs nobody.
        .filter(|(_, order, withdrawn)| !(order.0 == "declined-1" && *withdrawn))
        .collect();
    let found = std::sync::Mutex::new(BTreeMap::new());
    thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                while let Some((fault, (order, proof), withdrawn)) =
                    cases.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    let place = arrives(fault, order, proof, *withdrawn);
                    let case = (fault.name, *order, *withdrawn);
                    found.lock().unwrap().insert(case, place);
                }
            });
        }
    });
    let found = found.into_inner().unwrap();
    assert_eq!(found.len(), cases.len());
    for ((fault, order, withdrawn), place) in &found {
        println!("{fault} · {order} · withdrawn {withdrawn} · {place}");
    }
    // Only a database that takes nothing at all may end in the error.
    for ((fault, ..), place) in found {
        let hopeless = [
            "the database stays away",
            "neither the ledger nor the queue takes it",
        ];
        assert!(
            place != "in the error"
                || hopeless.contains(&fault)
                || fault == "the queue takes no answer",
            "{fault}"
        );
    }
}

/// An error in the middle of the conclusion, and nothing wrong with the
/// database.
#[test]
fn a_host_that_fails_while_it_concludes_keeps_the_answer() {
    for (order, proof) in ORDERS {
        let served = Served::start("checkout", "/payments", without_lookup, None);
        served.decide("p1", order);
        let line = "case delivery_conclude(State,Ticket,Kind,Key,Role,Outcome,Source) of";
        let path = std::env::var("PATH").unwrap();
        let path =
            served
                .trial
                .changed_host("raises", &path, line, &format!("error(injected), {line}"));
        let mut host = served.trial.command("dispatch", &served.app);
        let report = served.trial.report(host.env("PATH", path).spawn().unwrap());
        assert_eq!(
            counts(&report),
            BTreeMap::from([("claims", 1), ("worker_failures", 1), ("unknown", 1)])
        );
        assert!(report["review"].to_string().contains(proof), "{report}");
        // A host without that fault concludes from what the queue has kept. A
        // reply that nobody can read stays until a person closes it.
        let later = served.pass();
        let record = served.get("p1")["value"].to_string();
        if order == "garbled-1" {
            assert!(later["review"].to_string().contains(proof), "{later}");
            close_all(&served.trial, &served.app, &tickets(&later));
        } else {
            assert!(record.contains(proof), "{record}");
        }
        assert_eq!(rows(&served.pass()).len(), 0);
    }
}

/// Four hosts at work, four answers in hand, and no database. The first one to
/// give up must not take the others along.
#[test]
fn every_answer_of_a_pass_is_named_when_the_database_stays_away() {
    let mut served = Served::start("checkout", "/payments", without_lookup, None);
    let keys = ["p1", "p2", "p3", "p4"];
    for key in keys {
        served.decide(key, &format!("good-{key}"));
    }
    let (path, pause) = served.trial.paused_host(ANSWER);
    let mut host = served.trial.command("dispatch", &served.app);
    let host = host
        .args(["--workers", "4"])
        .env("PATH", path)
        .spawn()
        .unwrap();
    pause.wait();
    let start = Instant::now();
    while served.trial.seen()["POST /v1/charges"] != 4 {
        assert!(start.elapsed().as_secs() < 90, "Not all four were sent");
        thread::sleep(Duration::from_millis(20));
    }
    // The last reply needs a moment to get to its host.
    thread::sleep(Duration::from_secs(2));
    logins(&served, "NOLOGIN");
    drop_connections(&served);
    pause.open();
    let out = served.trial.quiet(host.wait_with_output().unwrap());
    logins(&served, "LOGIN");
    assert!(!out.status.success(), "{out:?}");
    let said = String::from_utf8(out.stderr).unwrap();
    for key in keys {
        assert!(said.contains(&format!("ch_good-{key}")), "{said}");
        let ticket = served.trial.seen_ticket(&format!("good-{key}"));
        assert!(said.contains(&ticket), "{said}");
    }
}

// ---- Two answers to one request ----

/// The call and a lookup answer the same request. The first one that arrives
/// settles the record, and the other one is still in the hand of its host.
fn two_answers(case: &str, call_first: bool) -> (Served, Value) {
    let served = Served::start("checkout", "/payments", |text| text, None);
    let order = format!("{case}-1");
    served.decide("p1", &order);
    let (path, call) = served.trial.paused_host_in("call", ANSWER);
    let mut first = served.trial.command("dispatch", &served.app);
    let first = first.env("PATH", path).spawn().unwrap();
    call.wait();
    served.trial.expire();
    if call_first {
        let line = "case delivery_conclude(State,Ticket,Kind,Key,Role,Outcome,Source) of";
        let (path, lookup) = served.trial.paused_host_in("lookup", line);
        let mut second = served.trial.command("dispatch", &served.app);
        let second = second.env("PATH", path).spawn().unwrap();
        lookup.wait();
        call.open();
        served.trial.report(first);
        lookup.open();
        served.trial.report(second);
    } else {
        served.pass();
        call.open();
        served.trial.report(first);
    }
    let report = served.pass();
    (served, report)
}

#[test]
fn two_charges_for_one_decision_stay_in_the_review() {
    for call_first in [false, true] {
        let (mut served, report) = two_answers("twin", call_first);
        // The call says ch_twin-1 and the lookup says ch_twin-1b.
        let charges = |report: &Value| -> BTreeSet<String> {
            rows(report)
                .iter()
                .map(|r| r["answer"]["reference"].as_str().unwrap().to_owned())
                .collect()
        };
        let both = BTreeSet::from(["ch_twin-1".to_owned(), "ch_twin-1b".to_owned()]);
        let kept = if call_first {
            "ch_twin-1"
        } else {
            "ch_twin-1b"
        };
        for report in [&report, &served.pass()] {
            assert_eq!(charges(report), both, "{report}");
            assert_eq!(review(report), [("p1", "escalated"); 2]);
            assert_eq!(report["escalated"], 1, "{report}");
        }
        assert_eq!(served.get("p1")["value"]["reference"], kept);
        // Another queue would lose the only place where both stand.
        let next = served.trial.copy("checkout", "next", retry);
        let text = served.trial.forgets(&next, &["--include-history"]);
        assert!(text.contains("\"p1\" is escalated, ticket "), "{text}");
        let ticket = tickets(&report);
        assert_eq!(ticket.len(), 1);
        close_all(&served.trial, &served.app, &ticket);
        let after = served.pass();
        assert_eq!((rows(&after).len(), &after["escalated"]), (0, &json!(0)));
        served.trial.installs(&next, &["--include-history"]);
        let after = served.trial.dispatch(&next);
        assert_eq!((rows(&after).len(), &after["escalated"]), (0, &json!(0)));
        assert_eq!(served.get("p1")["value"]["reference"], kept);
        assert_eq!(served.trial.seen()["attempts twin-1"], 1);
    }
}

/// The record has its charge, and another dispatch key took over the queue. The
/// new queue never knew that delivery and cannot read what the old host brings.
/// So the host prints it, and the review names the record.
#[test]
fn a_second_charge_under_a_new_key_is_printed_and_named() {
    let mut served = Served::start("checkout", "/payments", |text| text, None);
    served.decide("p1", "twin-1");
    let (path, pause) = served.trial.paused_host(ANSWER);
    let mut slow = served.trial.command("dispatch", &served.app);
    let slow = slow.env("PATH", path).spawn().unwrap();
    pause.wait();
    served.trial.expire();
    served.pass();
    assert_eq!(served.get("p1")["value"]["reference"], "ch_twin-1b");
    let former = std::mem::replace(&mut served.trial.dispatch_key, random());
    let next = served.trial.copy("checkout", "next", retry);
    served.trial.renews(&next, &former, &["--include-history"]);
    pause.open();
    let out = served.trial.quiet(slow.wait_with_output().unwrap());
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(!out.status.success() && said.starts_with("Q505 "), "{said}");
    let ticket = served.trial.seen_ticket("twin-1");
    for part in [ticket.as_str(), "ch_twin-1b\\\"", "ch_twin-1\\\"", "\"p1\""] {
        assert!(said.contains(part), "{part} is missing in {said}");
    }
    let report = served.trial.dispatch(&next);
    assert_eq!(review(&report), [("p1", "escalated"); 2], "{report}");
    assert_eq!(report["escalated"], 1, "{report}");
    close_all(&served.trial, &next, &tickets(&report));
    assert_eq!(rows(&served.trial.dispatch(&next)).len(), 0);
}

/// A host brings the second charge after its queue was replaced. The next queue
/// never knew that delivery. Both charges stay in the review through every
/// later installation, until a person closes them.
#[test]
fn an_answer_without_a_delivery_goes_through_every_installation() {
    // Whether a review showed them before, and what became of the dispatch key.
    for (reviewed, key) in [
        (false, "same"),
        (true, "same"),
        (true, "renewed"),
        (true, "lost"),
    ] {
        let mut served = Served::start("checkout", "/payments", |text| text, None);
        let renamed = |text: String| {
            text.replace("calls.charge]", "calls.pay]")
                .replace("gateway.charge\"", "gateway.pay\"")
                .replace("gateway.ChargeInput", "gateway.PayInput")
        };
        let second = served.trial.copy("checkout", "second", retry);
        let third = served.trial.copy("checkout", "third", renamed);
        served.decide("p1", "twin-1");
        let (path, pause) = served.trial.paused_host(ANSWER);
        let mut slow = served.trial.command("dispatch", &served.app);
        let slow = slow.env("PATH", path).spawn().unwrap();
        pause.wait();
        served.trial.expire();
        served.pass();
        served.trial.installs(&second, &["--include-history"]);
        pause.open();
        let out = served.trial.quiet(slow.wait_with_output().unwrap());
        assert!(out.stderr.starts_with(b"Q502 "), "{out:?}");
        if reviewed {
            assert_eq!(rows(&served.trial.dispatch(&second)).len(), 2);
        }
        let former = served.trial.dispatch_key.clone();
        match key {
            "same" => drop(served.trial.installs(&third, &["--include-history"])),
            "renewed" => {
                served.trial.dispatch_key = random();
                served.trial.renews(&third, &former, &["--include-history"]);
            }
            _ => {
                served.trial.dispatch_key = random();
                let text = served.trial.forgets(&third, &["--include-history"]);
                assert!(text.contains("\"p1\" is unread, ticket "), "{text}");
                served
                    .trial
                    .installs(&third, &["--include-history", "--unread-to-review"]);
            }
        }
        let report = served.trial.dispatch(&third);
        let text = report["review"].to_string();
        assert_eq!(rows(&report).len(), 2, "{reviewed} {key} {report}");
        assert_eq!(report["escalated"], 1, "{report}");
        assert!(rows(&report).iter().all(|r| r["key"] == "p1"), "{report}");
        let both = text.contains("\"ch_twin-1\"") && text.contains("\"ch_twin-1b\"");
        assert_eq!(both, key != "lost", "{report}");
        close_all(&served.trial, &third, &tickets(&report));
        let after = served.trial.dispatch(&third);
        assert_eq!((rows(&after).len(), &after["escalated"]), (0, &json!(0)));
        assert_eq!(served.trial.seen()["attempts twin-1"], 1);
    }
}

/// The same charge from two hosts is one answer.
#[test]
fn one_charge_told_twice_needs_nobody() {
    for call_first in [false, true] {
        let (mut served, report) = two_answers("good", call_first);
        assert_eq!(counts(&report), BTreeMap::from([("sent", 1)]));
        assert_eq!(rows(&report).len(), 0, "{report}");
        assert_eq!(served.get("p1")["value"]["reference"], "ch_good-1");
        assert_eq!(served.trial.seen()["attempts good-1"], 1);
    }
}

/// The call says that it was declined, and a lookup finds its charge. A
/// refusal adds nothing to a charge. A charge that the record calls declined is
/// money that nobody would look for.
#[test]
fn a_charge_behind_a_refusal_is_shown() {
    let (served, report) = two_answers("denied", false);
    assert_eq!(counts(&report), BTreeMap::from([("sent", 1)]), "{report}");
    assert_eq!(rows(&report).len(), 0, "{report}");
    assert_eq!(served.get("p1")["value"]["reference"], "ch_denied-1");
    let (served, report) = two_answers("denied", true);
    assert_eq!(served.get("p1")["value"]["reason"], "card_declined");
    assert_eq!(report["escalated"], 1, "{report}");
    let text = report["review"].to_string();
    assert!(
        text.contains("ch_denied-1") && text.contains("card_declined"),
        "{text}"
    );
}

/// The ledger refused the answer to the call, so the queue has it. Another host
/// already holds what a lookup said, and it settles the record first. If both
/// name one charge, nobody has to look. If not, both are in the review.
#[test]
fn a_kept_answer_is_compared_with_the_later_conclusion() {
    for (case, entries) in [("good", 0), ("twin", 2)] {
        let order = format!("{case}-1");
        let mut served = Served::start("checkout", "/payments", |text| text, None);
        served.decide("p1", &order);
        let pass = |served: &Served, name: &str, line: &str| {
            let (path, pause) = served.trial.paused_host_in(name, line);
            let mut host = served.trial.command("dispatch", &served.app);
            let host = host.env("PATH", path).spawn().unwrap();
            pause.wait();
            (host, pause)
        };
        let (call, first) = pass(&served, "call", ANSWER);
        served.trial.expire();
        let (lookup, second) = pass(&served, "lookup", "case delivery_retold(Tell) of");
        grant(&served.trial, &served.app, &["--expect", "1", "--disable"]);
        first.open();
        served.trial.quiet(call.wait_with_output().unwrap());
        grant(&served.trial, &served.app, &["--expect", "2"]);
        second.open();
        served.trial.report(lookup);
        for _ in 0..2 {
            let report = served.pass();
            assert_eq!(rows(&report).len(), entries, "{report}");
            assert_eq!(report["escalated"], u64::from(entries > 0), "{report}");
            let text = report["review"].to_string();
            let both = text.contains("\"ch_twin-1\"") && text.contains("\"ch_twin-1b\"");
            assert!(entries == 0 || both, "{report}");
        }
        let kept = if entries == 0 {
            "ch_good-1"
        } else {
            "ch_twin-1b"
        };
        assert_eq!(served.get("p1")["value"]["reference"], kept);
        assert_eq!(served.trial.seen()[format!("attempts {order}")], 1);
    }
}

// ---- Who wrote a revision ----

/// The id under which the queue would conclude this ticket.
fn conclusion(kind: &str, ticket: &str) -> String {
    let bytes: Vec<u8> = (0..32)
        .map(|i| u8::from_str_radix(&ticket[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    let name = [b"aiv/delivery/1\0", kind.as_bytes(), b"\0", &bytes].concat();
    Sha256::digest(name)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A new decision is always sent, whatever id it has. The id of a conclusion
/// means something only in a revision of the queue.
#[test]
fn a_decision_with_the_id_of_a_conclusion_is_a_decision() {
    for kind in ["random", "answered", "lookup", "refused", "unknown"] {
        let mut served = Served::start("checkout", "/payments", without_lookup, None);
        served.decide("p1", "lost-1");
        let ticket = tickets(&served.pass()).remove(0);
        close_all(&served.trial, &served.app, std::slice::from_ref(&ticket));
        let mut version = served.get("p1")["version"].as_u64().unwrap();
        for order in ["lost-1", "good-2"] {
            assert_eq!(served.put("p1", version, payment("Draft", order)).0, 200);
            version += 1;
        }
        let id = match kind {
            "random" => random(),
            _ => conclusion(kind, &ticket),
        };
        let (code, reply) = served.write("p1", &id, version, payment("Pending", "good-2"));
        if kind == "unknown" {
            // The queue has already used that id for its note.
            assert_eq!(code, 403, "{reply}");
            continue;
        }
        assert_eq!(code, 200, "{reply}");
        served.pass();
        served.pass();
        assert_eq!(served.trial.seen()["attempts good-2"], 1, "{kind}");
        assert_eq!(served.get("p1")["value"]["reference"], "ch_good-2");
        // An installation reads the same history.
        let next = served.trial.copy("checkout", "next", retry);
        served.trial.installs(&next, &["--include-history"]);
        served.trial.dispatch(&next);
        assert_eq!(served.trial.seen()["attempts good-2"], 1, "{kind}");
    }
}

/// The same for an installation that has only the history. A decision that
/// waits under such an id is named, and not taken for something finished.
#[test]
fn an_installation_sees_a_decision_with_the_id_of_a_conclusion() {
    let mut served = Served::start("checkout", "/payments", without_lookup, None);
    served.decide("p1", "lost-1");
    let ticket = tickets(&served.pass()).remove(0);
    close_all(&served.trial, &served.app, std::slice::from_ref(&ticket));
    let mut version = served.get("p1")["version"].as_u64().unwrap();
    for order in ["lost-1", "good-2"] {
        assert_eq!(served.put("p1", version, payment("Draft", order)).0, 200);
        version += 1;
    }
    let id = conclusion("answered", &ticket);
    let value = payment("Pending", "good-2");
    assert_eq!(served.write("p1", &id, version, value).0, 200);
    let next = served.trial.copy("checkout", "next", retry);
    let text = served.trial.forgets(&next, &[]);
    assert!(text.contains("\"p1\" is waiting"), "{text}");
    served.trial.installs(&next, &["--include-history"]);
    served.trial.dispatch(&next);
    assert_eq!(served.trial.seen()["attempts good-2"], 1);
}

/// Another queue, with the same call for a second tag.
fn retry(text: String) -> String {
    text.replacen(
        "deadline_seconds = 86400\n",
        "deadline_seconds = 86400\n\n[dispatch.also.Failed]\nsend = { call = \"gateway.charge\", key = \"key\", request = \"adapter.charge\", settle = \"adapter.charged\" }\n",
        1,
    )
}

/// The operator asks for the past, and the past contains a payment that was
/// declined. The new project has a call for that tag, so it is asked for again.
/// The book says so. Without the flag the installation names it and stops.
#[test]
fn the_history_includes_a_payment_that_the_queue_declined() {
    let mut served = Served::start("checkout", "/payments", |text| text, None);
    served.decide("p1", "declined-1");
    assert_eq!(
        counts(&served.pass()),
        BTreeMap::from([("claims", 1), ("refused", 1)])
    );
    let next = served.trial.copy("checkout", "next", retry);
    let text = served.trial.forgets(&next, &[]);
    assert!(text.contains("\"p1\" is waiting"), "{text}");
    assert_eq!(served.trial.seen()["attempts declined-1"], 1);
    served.trial.installs(&next, &["--include-history"]);
    served.trial.dispatch(&next);
    served.trial.dispatch(&next);
    assert_eq!(served.trial.seen()["attempts declined-1"], 2);
}

// ---- The credential in a reply ----

/// Replace every escape, again and again, until none is left.
fn plain(text: &str) -> String {
    let mut text = text.to_owned();
    while text.contains('\\') {
        let (mut next, mut rest) = (String::new(), text.as_str());
        while let Some((before, after)) = rest.split_once('\\') {
            next.push_str(before);
            let code = after.strip_prefix('u').and_then(|hex| hex.get(..4));
            match code.and_then(|hex| u32::from_str_radix(hex, 16).ok()) {
                Some(code) => {
                    next.push(char::from_u32(code).unwrap_or('?'));
                    rest = &after[5..];
                }
                None => {
                    let mut chars = after.chars();
                    next.extend(chars.next());
                    rest = chars.as_str();
                }
            }
        }
        next.push_str(rest);
        text = next;
    }
    text
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) % sides
    }

    /// The word with some of its characters as escapes, in either case.
    fn spell(&mut self, word: &str) -> String {
        let share = self.roll(4);
        word.chars()
            .map(|c| match (self.roll(3) < share, self.roll(5)) {
                (true, 0) => format!("\\u{:04x}", c as u32),
                (true, 1) => format!("\\u{:04X}", c as u32),
                (true, 2) => format!("\\\\u{:04x}", c as u32),
                (true, 3) => format!("\\u005cu{:04X}", c as u32),
                (true, _) if !c.is_ascii_alphanumeric() => format!("\\{c}"),
                _ => c.to_string(),
            })
            .collect()
    }

    fn body(&mut self, word: &str) -> String {
        let (one, two) = (self.spell(word), self.spell(word));
        match self.roll(8) {
            0 => format!("{{\"note\":\"x\",\"note\":\"{one}\"}}"),
            1 => format!("{{\"note\":\"x\"}}\n{{\"note\":\"{one}\"}}"),
            2 => format!("{{\"a\":[1,{{\"b\":{{\"c\":\"{one}\"}}}}]}}"),
            3 => format!("{{\"{one}\":true,\"id\":\"{two}\"}}"),
            4 => format!("{{\"note\":\"{one}\",\"more\":[\"ab"),
            5 => format!("Error: {one} was refused.\nTry {two}"),
            6 => format!("[\"{one}\",\"{two}\"]"),
            _ => format!("\"{one}"),
        }
    }
}

/// The real client judges the text of 6,000 made-up replies. This test decides
/// from the printed bytes alone, without reading them as JSON.
#[test]
fn no_printed_reply_spells_the_credential() {
    let mut dice = Dice(0x5EED);
    let letters: Vec<char> = ('!'..='~').filter(|c| *c != '"' && *c != '\\').collect();
    let secret: String = (0..24)
        .map(|_| letters[dice.roll(letters.len() as u64) as usize])
        .collect();
    // The same length and one other character, so nothing has to stay out.
    let harmless: String = secret
        .char_indices()
        .map(|(at, c)| {
            if at == 11 {
                if c == 'a' { 'b' } else { 'a' }
            } else {
                c
            }
        })
        .collect();
    let mut bodies = Vec::new();
    for _ in 0..3000 {
        bodies.push((true, dice.body(&secret)));
        bodies.push((false, dice.body(&harmless)));
    }
    let dir = tempdir().unwrap();
    let lines: String = bodies
        .iter()
        .map(|(_, body)| body.bytes().map(|b| format!("{b:02x}")).collect::<String>() + "\n")
        .collect();
    fs::write(dir.path().join("bodies"), lines).unwrap();
    let client = include_str!("../../../../packages/outbound/client.hrl");
    fs::write(
        dir.path().join("shown.escript"),
        format!(
            "#!/usr/bin/env escript\n%% generated\n-mode(compile).\n-compile(nowarn_unused_function).\n\
             main([File,Secret]) ->\n    {{ok,All}} = file:read_file(File),\n    \
             [io:format(\"~ts~n\",[case out_shown(binary:decode_hex(Hex),list_to_binary(Secret)) of\n        \
             hidden -> <<\"hidden\">>; Text -> json:encode(Text) end])\n     \
             || Hex <- binary:split(All,<<\"\\n\">>,[global,trim])].\n{client}\n"
        ),
    )
    .unwrap();
    let out = Command::new("escript")
        .arg(dir.path().join("shown.escript"))
        .arg(dir.path().join("bodies"))
        .arg(&secret)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let printed = String::from_utf8(out.stdout).unwrap();
    let printed: Vec<_> = printed.lines().collect();
    assert_eq!(printed.len(), bodies.len());
    let mut escaped = 0;
    for ((secretly, body), text) in bodies.iter().zip(printed) {
        assert!(
            !plain(text).contains(&secret),
            "{body}\nis printed as\n{text}"
        );
        // The other half shows that the check does not simply hide everything.
        assert!(*secretly || text != "hidden", "{body}");
        escaped += u32::from(*secretly && !body.contains(&secret));
    }
    assert!(escaped > 1000, "Only {escaped} bodies had an escape");
}

/// The two replies of the review, through the queue.
#[test]
fn an_escaped_credential_does_not_get_into_the_review() {
    let (first, rest) = TOKEN.split_at(1);
    let spelled = format!("\\u{:04x}{rest}", first.as_bytes()[0]);
    for body in [
        format!("{{\"note\":\"x\",\"note\":\"{spelled}\"}}"),
        format!("{{\"note\":\"x\"}}\n{{\"note\":\"{spelled}\"}}"),
    ] {
        let served = Served::start("checkout", "/payments", without_lookup, None);
        let hex: String = body.bytes().map(|b| format!("{b:02x}")).collect();
        served.decide("p1", &format!("raw-{hex}"));
        let report = served.pass();
        let reply = &rows(&report)[0]["reply"];
        assert_eq!(*reply, json!({"status":200,"bytes":body.len()}), "{report}");
        assert!(!plain(&report.to_string()).contains(TOKEN));
    }
}

// ---- What each guard is for ----

/// While a delivery is open its lookup is asked again, so only the last one is
/// worth keeping. Its reply stays, because nobody asks after it.
#[test]
fn the_last_lookup_before_the_deadline_is_kept() {
    let mut served = Served::start("checkout", "/payments", |text| text, None);
    served.decide("p1", "garbled-1");
    for _ in 0..3 {
        let report = served.pass();
        assert_eq!(counts(&report)["unknown"], 1);
        // The reply to the call, and none of the lookups.
        let text = report["review"].to_string();
        assert!(
            rows(&report).len() == 1 && text.contains("garbled-1/call"),
            "{text}"
        );
    }
    served
        .trial
        .queue()
        .batch_execute("UPDATE ownership SET started=started-interval '2 days'")
        .unwrap();
    let report = served.pass();
    assert_eq!(counts(&report), BTreeMap::from([("escalated", 1)]));
    let last = served.trial.seen()["looked garbled-1"].as_u64().unwrap();
    let text = report["review"].to_string();
    assert!(
        rows(&report).len() == 2 && text.contains("garbled-1/call"),
        "{text}"
    );
    assert!(text.contains(&format!("garbled-1/lookup-{last}")), "{text}");
}

/// Nobody knows what a reply said that was cut off. So a second one is not the
/// first one again, and closing the first does not cover it.
#[test]
fn two_replies_that_were_cut_off_are_two_answers() {
    let served = Served::start("checkout", "/payments", |text| text, None);
    let blind = served.trial.copy("checkout", "blind", without_lookup);
    served.decide("p1", "cut-1");
    let report = served.trial.dispatch(&blind);
    assert_eq!(rows(&report)[0]["reply"], json!({"status":200}), "{report}");
    let (path, pause) = served.trial.paused_host(
        "delivery_named(Key,fun() -> delivery_stray(Pool,S,Source,Ticket,Answers) end), none",
    );
    let mut slow = served.trial.command("dispatch", &served.app);
    let slow = slow.env("PATH", path).spawn().unwrap();
    pause.wait();
    close_all(&served.trial, &served.app, &tickets(&report));
    pause.open();
    let report = served.trial.report(slow);
    assert_eq!(review(&report), [("p1", "escalated")], "{report}");
    assert_eq!(rows(&report)[0]["reply"], json!({"status":200}), "{report}");
}

/// An operator installs another call while a pass sleeps before it reads the
/// ledger. The next queue is empty, so nothing in it looks strange. If the pass
/// put its own ticket there, the payment would leave twice.
#[test]
fn a_pass_of_a_former_queue_sends_nothing_from_the_next_one() {
    let mut served = Served::start("checkout", "/payments", |text| text, None);
    let renamed = served.trial.copy("checkout", "renamed", |text| {
        text.replace("calls.charge]", "calls.pay]")
            .replace("gateway.charge\"", "gateway.pay\"")
            .replace("gateway.ChargeInput", "gateway.PayInput")
    });
    served.decide("p1", "good-1");
    let line = "execute(Args,Reader,Ns,Seal,Selection,Writer,Schema)";
    let (path, pause) = served.trial.paused_host(line);
    let mut slow = served.trial.command("dispatch", &served.app);
    let slow = slow.env("PATH", path).spawn().unwrap();
    pause.wait();
    served.trial.installs(&renamed, &["--include-history"]);
    pause.open();
    let out = served.trial.quiet(slow.wait_with_output().unwrap());
    assert!(out.stderr.starts_with(b"Q502 "), "{out:?}");
    assert_eq!(served.trial.seen()["attempts good-1"], Value::Null);
    served.trial.dispatch(&renamed);
    assert_eq!(served.trial.seen()["attempts good-1"], 1);
}

/// The same between two pages. The next queue has the same ticket for the first
/// page, so only its mark tells that it is another queue.
#[test]
fn a_pass_does_not_take_the_next_page_to_another_queue() {
    let mut served = Served::start("feed", "/feeds", |text| text, None);
    let next = served.trial.copy("feed", "next", |text| {
        text.replacen(
            "deadline_seconds = 3600\n",
            "deadline_seconds = 3600\n\n[dispatch.also.Partial]\nsend = { call = \"library.page\", key = \"key\", request = \"reading.ask\", settle = \"reading.took\" }\n",
            1,
        )
    });
    for (version, stage) in [(0, "Idle"), (1, "Reading")] {
        let value = json!({"stage":stage,"source":"long-3","cursor":"first","titles":[]});
        assert_eq!(served.put("p1", version, value).0, 200);
    }
    let line = "More = delivery_stage(State,Selection,Pool,S,Next),";
    let (path, pause) = served.trial.paused_host(line);
    let mut slow = served.trial.command("dispatch", &served.app);
    let slow = slow.env("PATH", path).spawn().unwrap();
    pause.wait();
    served.trial.installs(&next, &["--include-history"]);
    pause.open();
    let out = served.trial.quiet(slow.wait_with_output().unwrap());
    assert!(out.stderr.starts_with(b"Q502 "), "{out:?}");
    assert_eq!(served.trial.seen()["pages long-3"], 1);
    served.trial.dispatch(&next);
    assert_eq!(served.trial.seen()["pages long-3"], 3);
    assert_eq!(served.get("p1")["value"]["stage"], "Complete");
}

/// The queue noted that the outcome is unknown, and a person wrote a remark
/// below it. That is still the closed decision, also for a project that has a
/// call for the tag of the note.
#[test]
fn a_remark_after_the_note_does_not_decide_again() {
    let mut served = Served::start("checkout", "/payments", without_lookup, None);
    let again = served.trial.copy("checkout", "again", |text| {
        retry(without_lookup(text)).replace("[dispatch.also.Failed]", "[dispatch.also.Unknown]")
    });
    served.decide("p1", "lost-1");
    let report = served.pass();
    let mut value = served.get("p1")["value"].clone();
    assert_eq!(value["stage"], "Unknown");
    value["reason"] = json!("We asked them by phone.");
    assert_eq!(served.put("p1", 3, value).0, 200);
    close_all(&served.trial, &served.app, &tickets(&report));
    served.trial.installs(&again, &["--include-history"]);
    let report = served.trial.dispatch(&again);
    assert_eq!(rows(&report).len(), 0, "{report}");
    assert_eq!(served.trial.seen()["attempts lost-1"], 1);
}

/// A limit that says so. The reference has more than 256 bytes.
#[test]
fn a_long_field_stays_out_of_the_review() {
    let served = Served::start("checkout", "/payments", without_lookup, None);
    let order = format!("good-{}", "9".repeat(300));
    served.decide("p1", &order);
    let (path, pause) = served.trial.paused_host(ANSWER);
    let mut slow = served.trial.command("dispatch", &served.app);
    let slow = slow.env("PATH", path).spawn().unwrap();
    pause.wait();
    assert_eq!(served.put("p1", 2, payment("Draft", &order)).0, 200);
    pause.open();
    let report = served.trial.report(slow);
    let row = &rows(&report)[0];
    assert_eq!(row["answer"], json!({"stage":"Confirmed"}), "{row}");
    assert_eq!(row["omitted"], json!(["reference"]), "{row}");
}

/// What a person closed stays in the queue for ever. The client takes 65,536
/// rows in one result, so a queue with more than that must not stop.
#[test]
fn seventy_thousand_closed_deliveries_do_not_stop_a_pass() {
    let mut trial = Trial::new();
    let blind = trial.blind();
    trial.commit(&[("p1", "garbled-1"), ("p2", "good-2")]);
    trial
        .queue()
        .batch_execute(
            "INSERT INTO closed(ticket,root,commit,source,revision)
             SELECT sha256(int4send(n)),sha256(int4send(n)),sha256(int4send(-n)),sha256(int4send(n)),1
             FROM generate_series(1,70000) n;
             INSERT INTO answers(ticket,result,answer,shown,closed,definite,source,revision)
             SELECT ticket,root,repeat('x',400)::bytea,true,true,true,source,revision FROM closed",
        )
        .unwrap();
    let report = trial.dispatch(&blind);
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 2), ("sent", 1), ("unknown", 1)])
    );
    assert_eq!(review(&report), [("p1", "unknown")]);
    trial.close(&blind, &report["review"][0]["ticket"]);
    assert_eq!(rows(&trial.dispatch(&blind)).len(), 0);
    assert_eq!(trial.seen()["attempts garbled-1"], 1);
}

// ---- A child that needs more than its five seconds ----

/// The processes of the program in one delivery, by what they compute. The
/// first is the check before the pass, `main` is the entry's vote.
const CHILDREN: [&str; 6] = ["check", "charge", "charged", "search", "found", "main"];

/// A PATH in which these processes take six seconds to start, on every try.
/// Each one has five, with its start. This is what a busy machine does, and no
/// test meets it on an idle one.
fn slowly(trial: &Trial, name: &str, slow: &[&str]) -> String {
    assert!(slow.iter().all(|child| CHILDREN.contains(child)));
    let path = std::env::var("PATH").unwrap();
    let erl = std::env::split_paths(&path)
        .map(|folder| folder.join("erl"))
        .find(|file| file.is_file())
        .unwrap();
    let home = trial.dir.path().join(name);
    fs::create_dir(&home).unwrap();
    for child in CHILDREN {
        let sleep = if slow.contains(&child) {
            "sleep 6\n"
        } else {
            ""
        };
        let file = home.join(child);
        fs::write(
            &file,
            format!("#!/bin/sh\n{sleep}exec '{}' \"$@\"\n", erl.display()),
        )
        .unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    trial.changed_host(
        &format!("{name}-host"),
        &path,
        "os:find_executable(\"erl\")",
        &format!(
            "lists:concat([{:?},\"/\",case binary_to_term(Question) of {{check,_}} -> check; {{_,Child,_}} -> Child end])",
            home
        ),
    )
}

fn slow_pass(trial: &Trial, root: &Path, name: &str, slow: &[&str]) -> Output {
    let path = slowly(trial, name, slow);
    let mut pass = trial.command("dispatch", root);
    trial.quiet(pass.env("PATH", path).output().unwrap())
}

fn slow_report(trial: &Trial, root: &Path, name: &str, slow: &[&str]) -> Value {
    let out = slow_pass(trial, root, name, slow);
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// The machine is too busy to build the request, four passes in a row. That
/// says nothing about the delivery, so it costs none of its three attempts.
#[test]
fn a_busy_machine_does_not_end_a_decision() {
    let mut trial = Trial::new();
    let blind = trial.blind();
    trial.commit(&[("p1", "good-1")]);
    for n in 0..4 {
        let report = slow_report(&trial, &blind, &format!("busy{n}"), &["charge"]);
        // The effect first: the fourth pass still has something to send.
        assert_eq!(
            (&report["pending"], &report["dead"]),
            (&json!(1), &json!(0)),
            "pass {n}"
        );
        assert_eq!(report["worker_failures"], 1, "{report}");
    }
    assert_eq!(trial.stages(&["p1"]), [row("Pending", "", "")]);
    assert_eq!(trial.seen()["attempts good-1"], Value::Null);
    let report = trial.dispatch(&blind);
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 1), ("sent", 1)])
    );
    assert_eq!(trial.seen()["attempts good-1"], 1);
}

/// The provider gave a clear answer, and the program got no time to read it or
/// its entry none to vote. The queue keeps what the answer was. The next pass
/// concludes from it. It asks nobody, and this project has no lookup.
#[test]
fn a_clear_answer_is_concluded_by_a_later_pass() {
    for (child, order, end) in [
        ("charged", "good-1", row("Confirmed", "ch_good-1", "")),
        ("main", "good-1", row("Confirmed", "ch_good-1", "")),
        ("charged", "declined-1", row("Failed", "", "card_declined")),
    ] {
        let mut trial = Trial::new();
        let blind = trial.blind();
        trial.commit(&[("p1", order)]);
        let report = slow_report(&trial, &blind, "busy", &[child]);
        assert_eq!(
            counts(&report),
            BTreeMap::from([("claims", 1), ("worker_failures", 1), ("unknown", 1)])
        );
        assert_eq!(rows(&report).len(), 1, "{report}");
        let report = trial.dispatch(&blind);
        assert_eq!(rows(&report).len(), 0, "{report}");
        assert_eq!(trial.stages(&["p1"]), [end]);
        assert_eq!(trial.seen()[format!("attempts {order}")], 1);
    }
}

/// The check of the modules gets no time. Nothing is claimed, and the next pass
/// begins again.
#[test]
fn a_pass_without_its_check_claims_nothing() {
    let mut trial = Trial::new();
    let blind = trial.blind();
    trial.commit(&[("p1", "good-1")]);
    let out = slow_pass(&trial, &blind, "busy", &["check"]);
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    assert!(out.stderr.starts_with(b"Q502 "), "{out:?}");
    let mut status = trial.command("dispatch", &blind);
    let status = trial.report(status.arg("--status").spawn().unwrap());
    assert_eq!(
        (&status["backlog"], &status["pending"]),
        (&json!(1), &json!(0))
    );
    assert_eq!(trial.seen()["attempts good-1"], Value::Null);
    let report = trial.dispatch(&blind);
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 1), ("sent", 1)])
    );
}

/// The story that matters most. The machine is busy for eight passes and past
/// the deadline: first it cannot build the request, then it cannot read the
/// answer. The deadline calls a person, with the answer. When there is time at
/// last, the delivery ends with what the provider said.
#[test]
fn a_host_that_was_busy_for_days_ends_with_the_answer() {
    let mut trial = Trial::new();
    let blind = trial.blind();
    trial.commit(&[("p1", "good-1")]);
    for n in 0..4 {
        let report = slow_report(&trial, &blind, &format!("before{n}"), &["charge"]);
        assert_eq!(report["pending"], 1, "{report}");
    }
    for n in 0..2 {
        let report = slow_report(&trial, &blind, &format!("after{n}"), &["charged"]);
        assert_eq!(report["unknown"], 1, "{report}");
    }
    trial
        .queue()
        .batch_execute("UPDATE ownership SET started=started-interval '2 days'")
        .unwrap();
    for n in 0..2 {
        let report = slow_report(&trial, &blind, &format!("late{n}"), &["charged"]);
        assert_eq!(counts(&report), BTreeMap::from([("escalated", 1)]));
        let text = report["review"].to_string();
        assert!(
            rows(&report).len() == 1 && text.contains("ch_good-1"),
            "{report}"
        );
    }
    let report = trial.dispatch(&blind);
    assert_eq!(counts(&report), BTreeMap::from([("sent", 1)]));
    assert_eq!(rows(&report).len(), 0, "{report}");
    assert_eq!(trial.stages(&["p1"]), [row("Confirmed", "ch_good-1", "")]);
    assert_eq!(trial.seen()["attempts good-1"], 1);
}
