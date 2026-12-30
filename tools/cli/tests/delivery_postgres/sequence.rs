//! The answer to one call decides that another is needed. The queue follows
//! it to the end without a client, and never past the approved number.
use super::{served::Served, *};

fn feed(edit: impl Fn(String) -> String) -> Served {
    Served::start("feed", "/feeds", edit)
}

fn read(served: &Served, key: &str, source: &str) {
    for (version, stage) in [(0, "Idle"), (1, "Reading")] {
        let value = json!({"stage":stage,"source":source,"cursor":"first","titles":[]});
        let (code, reply) = served.put(key, version, value);
        assert_eq!(code, 200, "{reply}");
    }
}

fn titles(source: &str, pages: usize) -> Vec<String> {
    (1..=2 * pages).map(|i| format!("{source}/{i}")).collect()
}

/// One decision, one pass, the whole list. Every page is a revision of its
/// own, so a reader sees the list grow and nothing is lost in between.
#[test]
fn one_decision_reads_a_list_to_its_end() {
    let mut served = feed(|text| text);
    read(&served, "p1", "long-4");
    let report = served.pass();
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 4), ("sent", 4)])
    );
    let feed = served.get("p1");
    assert_eq!(feed["value"]["stage"], "Complete");
    assert_eq!(feed["value"]["titles"], json!(titles("long-4", 4)));
    assert_eq!(feed["version"], 6);
    assert_eq!(served.trial.seen()["pages long-4"], 4);
    assert_eq!(counts(&served.pass()), BTreeMap::from([("sent", 4)]));
    assert_eq!(served.trial.seen()["pages long-4"], 4);
}

/// A provider that always has another page. The approved number ends it, the
/// program learns why, and it keeps the pages that it read. A new decision by
/// a person starts a new count.
#[test]
fn an_endless_list_stops_at_the_approved_number() {
    let mut served = feed(|text| text);
    read(&served, "p1", "endless");
    assert_eq!(
        counts(&served.pass()),
        BTreeMap::from([("claims", 5), ("sent", 5)])
    );
    let feed = served.get("p1");
    assert_eq!(feed["value"]["stage"], "Partial");
    assert_eq!(feed["value"]["titles"], json!(titles("endless", 5)));
    assert_eq!(served.trial.seen()["pages endless"], 5);
    assert_eq!(counts(&served.pass()), BTreeMap::from([("sent", 5)]));
    assert_eq!(served.trial.seen()["pages endless"], 5);
    let version = feed["version"].as_u64().unwrap();
    for (more, stage) in ["Idle", "Reading"].into_iter().enumerate() {
        let value = json!({"stage":stage,"source":"endless","cursor":"first","titles":[]});
        assert_eq!(served.put("p1", version + more as u64, value).0, 200);
    }
    assert_eq!(served.pass()["claims"], 5);
    assert_eq!(served.trial.seen()["pages endless"], 10);
}

/// The reply with the second page is lost. The page stays unknown until the
/// lookup reads it, and the sequence goes on from there in the same pass.
#[test]
fn a_lost_page_is_looked_up_and_the_sequence_goes_on() {
    let mut served = feed(|text| text);
    read(&served, "p1", "lost-3");
    let report = served.pass();
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 3), ("sent", 3)])
    );
    let feed = served.get("p1");
    assert_eq!(feed["value"]["stage"], "Complete");
    assert_eq!(feed["value"]["titles"], json!(titles("lost-3", 3)));
    let seen = served.trial.seen();
    assert_eq!(
        (
            &seen["page lost-3 1"],
            &seen["page lost-3 2"],
            &seen["page lost-3 3"]
        ),
        (&json!(1), &json!(2), &json!(1))
    );
}

/// Every process of a pass dies in the middle of a sequence. The next pass
/// goes on, and the number still counts from the decision.
#[test]
fn a_killed_pass_does_not_start_the_count_again() {
    let mut served = feed(|text| text);
    read(&served, "p1", "endless");
    let mut child = served
        .trial
        .command("dispatch", &served.app)
        .process_group(0)
        .spawn()
        .unwrap();
    let start = Instant::now();
    while served.trial.seen()["pages endless"].as_u64().unwrap_or(0) < 2 {
        assert!(start.elapsed().as_secs() < 90, "No second page");
        thread::sleep(Duration::from_millis(5));
    }
    Command::new("kill")
        .args(["-9", &format!("-{}", child.id())])
        .status()
        .unwrap();
    child.wait().unwrap();
    // Whatever was in flight is unknown now. Do not wait for its lease.
    served
        .trial
        .queue()
        .batch_execute("UPDATE jobs SET expires=clock_timestamp()-interval '1 second' WHERE state IN ('active','sending')")
        .unwrap();
    let report = served.pass();
    assert_eq!(report["sent"], 5, "{report}");
    let feed = served.get("p1");
    assert_eq!(feed["value"]["stage"], "Partial");
    assert_eq!(feed["value"]["titles"], json!(titles("endless", 5)));
    // One page may have been asked for twice, by the lookup.
    let pages = served.trial.seen()["pages endless"].as_u64().unwrap();
    assert!((5..=6).contains(&pages), "{pages}");
}

/// The limit of a pass counts decisions. A sequence takes one place.
#[test]
fn a_sequence_takes_one_place_in_the_limit_of_a_pass() {
    let served = feed(|text| text);
    read(&served, "p1", "long-3");
    read(&served, "p2", "long-2");
    let limited = |rounds: &str| {
        let mut command = served.trial.command("dispatch", &served.app);
        command.args(["--limit", rounds, "--workers", "1"]);
        served.trial.report(command.spawn().unwrap())
    };
    let first = limited("1");
    let second = limited("1");
    let claims = [&first, &second].map(|r| r["claims"].as_u64().unwrap());
    assert!(claims == [3, 2] || claims == [2, 3], "{first} {second}");
    assert_eq!(second["sent"], 5);
    for key in ["p1", "p2"] {
        assert_eq!(served.get(key)["value"]["stage"], "Complete");
    }
}

/// Three programs that are wrong about the sequence. Each delivery ends with a
/// person, and none of them sends more than it may.
#[test]
fn a_program_cannot_stretch_a_sequence() {
    let unstated = |text: String| text.swap("page.sequence=5", "page.sequence=1");
    // It asks again after it was told that no call is left.
    let stubborn = |text: String| {
        text.swap(
            "Unsent(Exhausted) -> Feed(..f, stage: Partial)",
            "Unsent(Exhausted) -> Feed(..f, stage: Reading, cursor: \"first\")",
        )
    };
    // It asks for a page after a reply that nobody saw.
    let hasty = |text: String| {
        text.swap(
            "outbound.Unknown(..) -> Feed(..f, stage: domain.Unknown)",
            "outbound.Unknown(..) -> Feed(..f, stage: Reading, cursor: \"3\")",
        )
    };
    let cases: [(&str, &dyn Fn(String) -> String, &str, u64); 3] = [
        ("unstated", &unstated, "endless", 1),
        ("stubborn", &stubborn, "endless", 5),
        ("hasty", &hasty, "lost-3", 2),
    ];
    for (name, edit, source, pages) in cases {
        let mut served = feed(edit);
        read(&served, "p1", source);
        let report = served.pass();
        assert_eq!(report["escalated"], 1, "{name} {report}");
        assert_eq!(review(&report), [("p1", "escalated")], "{name}");
        assert_eq!(
            served.trial.seen()[format!("pages {source}")],
            pages,
            "{name}"
        );
        assert_eq!(served.pass()["claims"], 0, "{name}");
        assert_eq!(
            served.trial.seen()[format!("pages {source}")],
            pages,
            "{name}"
        );
    }
}

/// The provider answered and the program returned the record as it was. That
/// used to count as sent, while the record waited for ever.
#[test]
fn an_answer_that_the_program_ignores_is_not_finished() {
    let served = feed(|text| {
        text.swap("Answered(reply: Page(entries, next: Error(Nil)), ..) -> Feed(..f, stage: Complete, titles: [..f.titles, ..entries])", "Answered(reply: Page(next: Error(Nil), ..), ..) -> f")
    });
    read(&served, "p1", "long-1");
    let report = served.pass();
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 1), ("escalated", 1)])
    );
    assert_eq!(review(&report), [("p1", "escalated")]);
}

/// A page that only the lookup could read is still a page of the sequence.
#[test]
fn a_looked_up_page_counts_like_the_others() {
    let mut served = feed(|text| text);
    read(&served, "p1", "lost-9");
    let report = served.pass();
    assert_eq!(report["sent"], 5, "{report}");
    let feed = served.get("p1");
    assert_eq!(feed["value"]["stage"], "Partial");
    assert_eq!(feed["value"]["titles"], json!(titles("lost-9", 5)));
    // Five pages, and one of them asked for twice.
    assert_eq!(served.trial.seen()["pages lost-9"], 6);
}

/// A request that cannot leave is tried once in a pass, however often the pass
/// goes round for somebody else's sequence.
#[test]
fn a_long_sequence_does_not_use_up_the_attempts_of_another_record() {
    let served = feed(|text| text);
    read(&served, "p1", "long-4");
    // Too long for a place in the path, so the client refuses to send it.
    read(&served, "p2", &"x".repeat(300));
    let report = served.pass();
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 5), ("sent", 4), ("pending", 1)])
    );
    let row = served
        .trial
        .queue()
        .query_one("SELECT attempt FROM jobs WHERE state='pending'", &[])
        .unwrap();
    assert_eq!(row.get::<_, i16>(0), 1);
}

/// A list that does not fit in one record. The program is told with a type of
/// its own, every page that fitted stays, and a person learns about it.
#[test]
fn a_list_longer_than_a_record_keeps_the_pages_it_read() {
    let mut served = feed(|text| text.swap("sequence=5", "sequence=100"));
    // 60 KB in a page, and 2500 entries in a page.
    for (key, source, count) in [("p1", "huge-90", 2), ("p2", "dense-90", 2500)] {
        read(&served, key, source);
        let report = served.pass();
        assert_eq!(report["escalated"], 1, "{report}");
        assert_eq!(review(&report), [(key, "escalated")]);
        let ticket = report["review"][0]["ticket"].as_str().unwrap().to_owned();
        let feed = served.get(key);
        assert_eq!(feed["value"]["stage"], "Partial", "{source}");
        let kept = feed["value"]["titles"].as_array().unwrap();
        // The last page was read and did not fit. Those before it are whole.
        let pages = served.trial.seen()[format!("pages {source}")]
            .as_u64()
            .unwrap();
        assert_eq!(kept.len() as u64, count * (pages - 1), "{source}");
        assert!(feed["value"].to_string().len() > 900_000, "{source}");
        let last = format!("{source}/{}", kept.len());
        assert!(kept[kept.len() - 1].as_str().unwrap().starts_with(&last));
        assert_eq!(served.pass()["claims"], 0);
        let mut close = served.trial.command("dispatch", &served.app);
        close.args(["--cancel", &ticket]);
        let closed = served.trial.report(close.spawn().unwrap());
        assert_eq!(closed["cancelled"], true);
    }
}

/// Some services repeat the request in their reply. A field that nobody
/// declared vanishes. A declared text that contains the credential makes the
/// whole reply unexpected, and a header that contains it is left out.
#[test]
fn a_reply_that_repeats_the_credential_leaves_no_copy() {
    let keeps = |text: String| {
        text.swap("keep=none", "keep=x-echo")
            .swap("Answered(reply: Page(entries, next: Error(Nil)), ..) -> Feed(..f, stage: Complete, titles: [..f.titles, ..entries])", "Answered(reply: Page(entries, next: Error(Nil)), kept) -> Feed(..f, stage: Complete, titles: [..entries, ..seen(outbound.header(kept,\"x-echo\"))])")
            .swap("took f result ", "seen header = case header\n  Ok(text) -> [text]\n  Error(Nil) -> [\"no header\"]\n\ntook f result ")
    };
    let served = feed(keeps);
    read(&served, "p1", "echo-apart");
    read(&served, "p2", "echo-whole");
    let report = served.pass();
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 2), ("sent", 1), ("unknown", 1)])
    );
    assert_eq!(
        served.get("p1")["value"]["titles"],
        json!(["fine", "no header"])
    );
    let unknown = served.get("p2");
    assert_eq!(unknown["value"]["stage"], "Unknown");
    assert_eq!(unknown["value"]["titles"], json!([]));
    // Every row of the ledger and the queue, as text and as bytes.
    let mut db = served.trial.queue();
    let hex: String = HELD.bytes().map(|b| format!("{b:02x}")).collect();
    let tables = db
        .query(
            "SELECT format('%I.%I',schemaname,tablename) FROM pg_tables WHERE strpos(schemaname,$1)>0",
            &[&served.trial.ns],
        )
        .unwrap();
    assert!(tables.len() >= 6, "{}", tables.len());
    for table in tables {
        let rows = format!("SELECT t::text FROM {} t", table.get::<_, String>(0));
        for row in db.query(&rows, &[]).unwrap() {
            let text: String = row.get(0);
            assert!(!text.contains(HELD) && !text.contains(&hex));
        }
    }
}

/// A pass stages the next page itself. Another pass may be reading the ledger at
/// that moment, and would take a job that its snapshot does not explain for a
/// foreign one. So the next page waits for the lock of that scan.
#[test]
fn the_next_page_waits_for_the_scan_of_another_pass() {
    let mut served = feed(|text| text.swap("sequence=5", "sequence=100"));
    read(&served, "p1", "long-12");
    // The host uses pg_try_advisory_xact_lock, so PostgreSQL never lists it
    // as a waiter. Count its actual retries while leaving the retry loop intact.
    let retries = served.trial.dir.path().join("scan-retries");
    let retry = "timer:sleep(200), lock(Queue,S)";
    let path = served.trial.changed_host(
        "retry",
        &std::env::var("PATH").unwrap(),
        retry,
        &format!("ok = file:write_file({retries:?},<<1>>,[append]), {retry}"),
    );
    let child = served
        .trial
        .command("dispatch", &served.app)
        .env("PATH", path)
        .spawn()
        .unwrap();
    let pages = |served: &mut Served| served.trial.seen()["pages long-12"].as_u64().unwrap_or(0);
    let start = Instant::now();
    while pages(&mut served) < 1 {
        assert!(start.elapsed().as_secs() < 90, "No first page");
        thread::sleep(Duration::from_millis(5));
    }
    let mut db = served.trial.queue();
    let mut scan = db.transaction().unwrap();
    let name = format!("aiv_events_{}", served.trial.ns);
    scan.execute(
        "SELECT pg_advisory_xact_lock(1095325204,hashtext($1))",
        &[&name],
    )
    .unwrap();
    // One page may already be staged. After it nothing moves.
    let wait = |attempt| {
        let start = Instant::now();
        while fs::metadata(&retries).map_or(0, |info| info.len()) < attempt {
            assert!(start.elapsed().as_secs() < 10, "No scan retry {attempt}");
            thread::sleep(Duration::from_millis(10));
        }
    };
    wait(1);
    let held = pages(&mut served);
    assert!(held < 12, "The pass ended before the lock");
    wait(2);
    assert_eq!(pages(&mut served), held);
    scan.commit().unwrap();
    let report = served.trial.report(child);
    assert_eq!(report["sent"], 12, "{report}");
    assert_eq!(pages(&mut served), 12);
}

/// A person takes the decision back and decides again while the first page is on
/// its way, and three passes overlap. On 6d9c985 two passes sent 40 requests
/// for `sequence = 5` and were still running. The two chains took turns on the
/// record, and each one started the count of the other again.
#[test]
fn a_new_decision_does_not_lengthen_the_old_sequence() {
    // A call that gives up at the gate brings a lookup, which asks for the same
    // page. This test counts pages, so no call may give up on a slow machine.
    let mut served = feed(|text| text.swap("timeout_ms=20000", "timeout_ms=60000"));
    read(&served, "p1", "gated-9");
    let pass = |served: &Served| {
        served
            .trial
            .command("dispatch", &served.app)
            .spawn()
            .unwrap()
    };
    let first = pass(&served);
    let start = Instant::now();
    while served.trial.seen()["pages gated-9"] != 1 {
        assert!(start.elapsed().as_secs() < 90, "No first request");
        thread::sleep(Duration::from_millis(5));
    }
    for (version, stage) in [(2, "Idle"), (3, "Reading")] {
        let value = json!({"stage":stage,"source":"gated-9","cursor":"first","titles":[]});
        assert_eq!(served.put("p1", version, value).0, 200);
    }
    let passes = [first, pass(&served), pass(&served)];
    let start = Instant::now();
    while served.trial.seen()["pages gated-9"].as_u64().unwrap() < 2 {
        assert!(start.elapsed().as_secs() < 90, "No second request");
        thread::sleep(Duration::from_millis(5));
    }
    served.trial.open();
    for child in passes {
        served.trial.report(child);
    }
    let report = served.pass();
    // One request for the decision that was taken back, five for the other.
    let seen = served.trial.seen();
    assert_eq!(seen["pages gated-9"], 6, "{seen}");
    let feed = served.get("p1");
    assert_eq!(feed["value"]["stage"], "Partial");
    assert_eq!(feed["value"]["titles"], json!(titles("gated-9", 5)));
    assert_eq!(
        counts(&report),
        BTreeMap::from([("sent", 5), ("escalated", 1)])
    );
    assert_eq!(review(&report), [("p1", "escalated")]);
}

/// A dispatcher has its answer and stops for longer than its lease. A second
/// one looks the page up and goes on. Then the first wakes. On 6d9c985 both
/// answers counted, and `sequence = 8` sent 118 requests.
#[test]
fn a_late_answer_does_not_start_a_second_chain() {
    let mut served = feed(|text| text.swap("sequence=5", "sequence=8"));
    read(&served, "p1", "endless");
    let (path, pause) = served.trial.paused_host("Kind = element(1,Outcome),");
    let first = served
        .trial
        .command("dispatch", &served.app)
        .env("PATH", path)
        .spawn()
        .unwrap();
    pause.wait();
    served
        .trial
        .queue()
        .batch_execute(
            "UPDATE jobs SET expires=clock_timestamp()-interval '1 second' WHERE state='sending'",
        )
        .unwrap();
    let second = served
        .trial
        .command("dispatch", &served.app)
        .spawn()
        .unwrap();
    let start = Instant::now();
    while served.trial.seen()["pages endless"].as_u64().unwrap_or(0) < 4 {
        assert!(start.elapsed().as_secs() < 90, "The second pass stopped");
        thread::sleep(Duration::from_millis(5));
    }
    pause.open();
    for child in [first, second] {
        served.trial.report(child);
    }
    let report = served.pass();
    assert_eq!(counts(&report), BTreeMap::from([("sent", 8)]));
    // Eight pages, and the first one asked for twice, by the lookup.
    assert_eq!(served.trial.seen()["pages endless"], 9);
    let feed = served.get("p1");
    assert_eq!(feed["value"]["stage"], "Partial");
    assert_eq!(feed["value"]["titles"], json!(titles("endless", 8)));
}

/// The same pause, with an answer that asks for nothing more and an entry that
/// would take it again. The lookup has settled the ticket, so the late answer
/// adds nothing.
#[test]
fn a_ticket_is_concluded_once() {
    let served = feed(|text| {
        text.swap(
            "  _ -> started(next)\n",
            "  Complete -> next.stage == Complete\n  _ -> started(next)\n",
        )
    });
    read(&served, "p1", "long-1");
    let (path, pause) = served.trial.paused_host("Kind = element(1,Outcome),");
    let mut first = served.trial.command("dispatch", &served.app);
    let first = first.env("PATH", path).spawn().unwrap();
    pause.wait();
    served
        .trial
        .queue()
        .batch_execute(
            "UPDATE jobs SET expires=clock_timestamp()-interval '1 second' WHERE state='sending'",
        )
        .unwrap();
    assert_eq!(served.pass()["sent"], 1);
    let settled = served.get("p1");
    assert_eq!(settled["value"]["titles"], json!(titles("long-1", 1)));
    pause.open();
    let report = served.trial.report(first);
    assert_eq!(report["sent"], 1, "{report}");
    assert_eq!(served.get("p1"), settled);
}

/// A person closes a page while its sender still has the answer. The page goes
/// on the record that asked for it, and no other page is asked for: not by that
/// pass, not by the next one and not by a queue under another key.
#[test]
fn closing_a_page_ends_its_sequence() {
    let mut served = feed(|text| text);
    let blind = served.trial.copy("feed", "blind", without_lookup);
    read(&served, "p1", "long-3");
    let (path, pause) = served.trial.paused_host("Kind = element(1,Outcome),");
    let mut slow = served.trial.command("dispatch", &served.app);
    let slow = slow.env("PATH", path).spawn().unwrap();
    pause.wait();
    served.trial.expire();
    let report = served.trial.dispatch(&blind);
    assert_eq!(review(&report), [("p1", "unknown")]);
    served
        .trial
        .close(&served.app, &report["review"][0]["ticket"]);
    pause.open();
    served.trial.report(slow);
    assert_eq!(
        served.get("p1")["value"]["titles"],
        json!(titles("long-3", 1))
    );
    served.pass();
    let former = std::mem::replace(&mut served.trial.dispatch_key, random());
    let app = served.app.clone();
    served.trial.renews(&app, &former, &["--include-history"]);
    served.pass();
    assert_eq!(served.trial.seen()["pages long-3"], 1);
}

/// The second page waits in the queue when a person closes the first one.
#[test]
fn closing_a_page_closes_the_one_that_waits() {
    let mut served = feed(|text| text);
    let blind = served.trial.copy("feed", "blind", without_lookup);
    read(&served, "p1", "long-3");
    let line = "delivery_named(Key,fun() -> delivery_finish(Pool,S,Source,Ticket,Owner,Final,Answer) end),";
    let (path, pause) = served.trial.paused_host(line);
    let mut slow = served.trial.command("dispatch", &served.app);
    let mut slow = slow.env("PATH", path).process_group(0).spawn().unwrap();
    pause.wait();
    Command::new("kill")
        .args(["-9", &format!("-{}", slow.id())])
        .status()
        .unwrap();
    slow.wait().unwrap();
    // The first answer is in the ledger and the queue does not know it yet.
    let mut stage = served.trial.command("dispatch", &blind);
    let staged = served
        .trial
        .report(stage.arg("--stage-only").spawn().unwrap());
    assert_eq!(
        counts(&staged),
        BTreeMap::from([("pending", 1), ("sending", 1)])
    );
    served
        .trial
        .queue()
        .batch_execute("UPDATE jobs SET state='unknown',expires=NULL WHERE state='sending'")
        .unwrap();
    let first: String = served
        .trial
        .queue()
        .query_one(
            "SELECT encode(ticket,'hex') FROM jobs WHERE state='unknown'",
            &[],
        )
        .unwrap()
        .get(0);
    served.trial.close(&served.app, &json!(first));
    assert_eq!(counts(&served.pass()), BTreeMap::from([("cancelled", 2)]));
    assert_eq!(served.trial.seen()["pages long-3"], 1);
}

/// A pass sleeps between two pages while its queue is replaced. It wakes up in
/// front of another one. On 946d301 it staged its page there, and one decision
/// asked for that page twice.
#[test]
fn a_pass_that_sleeps_through_an_installation_stages_nothing() {
    let mut served = feed(|text| text);
    read(&served, "p1", "long-3");
    let line = "More = delivery_stage(State,Selection,Pool,S,Next),";
    let (path, pause) = served.trial.paused_host(line);
    let mut slow = served.trial.command("dispatch", &served.app);
    let slow = slow.env("PATH", path).spawn().unwrap();
    pause.wait();
    let former = std::mem::replace(&mut served.trial.dispatch_key, random());
    let app = served.app.clone();
    served.trial.renews(&app, &former, &["--include-history"]);
    pause.open();
    let out = served.trial.quiet(slow.wait_with_output().unwrap());
    assert!(out.stderr.starts_with(b"Q502 "), "{out:?}");
    assert_eq!(served.pass()["sent"], 2);
    assert_eq!(served.trial.seen()["pages long-3"], 3);
    assert_eq!(served.get("p1")["value"]["stage"], "Complete");
}

/// Time the pages of a sequence behind a long history. Run with
/// `AIV_HISTORY=10000 cargo test … -- --ignored --exact sequence::sequence_cost --nocapture`.
/// Half of the history are decisions that an earlier queue may have sent.
#[test]
#[ignore = "timing only, AIV_HISTORY sets the number of records"]
fn sequence_cost() {
    let rows: u64 = std::env::var("AIV_HISTORY").map_or(1000, |n| n.parse().unwrap());
    let served = feed(|text| text.swap("sequence=5", "sequence=100"));
    let start = Instant::now();
    thread::scope(|scope| {
        for key in ["p1", "p2", "p3", "p4"] {
            let served = &served;
            scope.spawn(move || {
                for version in 0..=rows / 4 {
                    let stage = ["Idle", "Reading"][version as usize % 2];
                    let value = json!({"stage":stage,"source":"old","cursor":"first","titles":[]});
                    assert_eq!(served.put(key, version, value).0, 200);
                }
            });
        }
    });
    println!("history={rows} written in {}s", start.elapsed().as_secs());
    let mut db = served.trial.queue();
    db.batch_execute(&format!(
        "DROP SCHEMA aiv_events_{} CASCADE",
        served.trial.ns
    ))
    .unwrap();
    assert_eq!(served.trial.install(&[])["skipped"], rows / 2);
    let sources = std::env::var("AIV_SOURCES").unwrap_or("long-1 long-5 long-50".into());
    for (key, source) in ["p5", "p6", "p7", "p8", "p9"]
        .into_iter()
        .zip(sources.split(' '))
    {
        read(&served, key, source);
        let log = served.trial.dir.path().join("time");
        let pass = served.trial.command("dispatch", &served.app);
        // Wall time says little on a busy machine. Count the processor time of
        // the pass and of every process that it started.
        let mut timed = Command::new("/usr/bin/time");
        timed.args(["-p", "-o"]).arg(&log).arg(pass.get_program());
        timed
            .args(pass.get_args())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (name, value) in pass.get_envs() {
            match value {
                Some(value) => timed.env(name, value),
                None => timed.env_remove(name),
            };
        }
        let report = served.trial.report(timed.spawn().unwrap());
        let time: BTreeMap<_, f64> = fs::read_to_string(&log)
            .unwrap()
            .lines()
            .filter_map(|line| {
                line.split_once(' ')
                    .map(|(k, v)| (k.to_owned(), v.trim().parse().unwrap()))
            })
            .collect();
        let pages = report["claims"].as_u64().unwrap();
        println!(
            "history={rows} source={source} pages={pages} stage={} wall={:.1}s cpu={:.1}s cpu/page={:.0}ms",
            served.get(key)["value"]["stage"],
            time["real"],
            time["user"] + time["sys"],
            1000.0 * (time["user"] + time["sys"]) / pages as f64,
        );
    }
}
