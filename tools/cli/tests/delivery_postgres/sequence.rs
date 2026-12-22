//! The answer to one call decides that another is needed. The queue follows
//! it to the end without a client, and never past the approved number.
use super::{served::Served, *};

fn feed(edit: impl Fn(String) -> String) -> Served {
    Served::start("feed", "/feeds", edit, None)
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
    let unstated = |text: String| text.replacen("sequence = 5\n", "", 1);
    // It asks again after it was told that no call is left.
    let stubborn = |text: String| {
        text.replacen(
            "outbound.Unsent(outbound.Exhausted) -> domain.Feed(..f, stage: domain.Partial)",
            "outbound.Unsent(outbound.Exhausted) -> domain.Feed(..f, stage: domain.Reading, cursor: \"first\")",
            1,
        )
    };
    // It asks for a page after a reply that nobody saw.
    let hasty = |text: String| {
        text.replacen(
            "outbound.Unknown(_, _) -> domain.Feed(..f, stage: domain.Unknown)",
            "outbound.Unknown(_, _) -> domain.Feed(..f, stage: domain.Reading, cursor: \"3\")",
            1,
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
        text.replacen(
            "outbound.Answered(library.Page(entries, Error(Nil)), _) -> domain.Feed(..f, stage: domain.Complete, titles: joined(f.titles,entries))",
            "outbound.Answered(library.Page(_, Error(Nil)), _) -> f",
            1,
        )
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

/// Time the pages of a sequence. Run with
/// `-- --ignored --exact sequence::sequence_cost --nocapture`.
#[test]
#[ignore]
fn sequence_cost() {
    let served = feed(|text| text.replacen("sequence = 5", "sequence = 100", 1));
    for (key, source) in [("p1", "long-1"), ("p2", "long-40")] {
        read(&served, key, source);
        let start = Instant::now();
        let report = served.pass();
        println!(
            "source={source} claims={} pass={}ms",
            report["claims"],
            start.elapsed().as_millis()
        );
    }
}
