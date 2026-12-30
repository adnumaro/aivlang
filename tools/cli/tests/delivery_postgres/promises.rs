//! Hold the queue to what docs/research/outbound.md promises, in orders of
//! events that nobody chose. People decide, take back and remark. Operators
//! pass, close and install. Hosts stop, wake and die, and time goes by. After
//! each step every promise is checked against what the provider received.
//!
//! The expectations below come from the promises. They only use what somebody
//! outside can see: the records, the reports and the provider's own log. The
//! test touches the queue's tables only to let time pass.
//!
//! `AIV_PROMISES=1..200` or `=3,11` runs those seeds and stops at the first
//! failure, unless `AIV_PROMISES_ALL` is set. A failure prints its story.
use super::{
    served::{Served, grant},
    *,
};
use std::{
    collections::BTreeSet,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

/// The places where a host may stop, and what it has in hand there.
const STOPS: [(&str, &str); 7] = [
    (
        "before it reads the ledger",
        "execute(Args,Reader,Ns,Seal,Selection,Writer,Schema)",
    ),
    (
        "before it sends",
        "{Key,Value} = delivery_load(State,Source),",
    ),
    ("with the answer", "Kind = element(1,Outcome),"),
    (
        "before it tells the queue",
        "delivery_named(Key,fun() -> delivery_finish(Pool,S,Source,Ticket,Owner,Final,Answer) end),",
    ),
    (
        "with the answer to a lookup",
        "case delivery_retold(Tell) of",
    ),
    ("before it reports", "Shown = case Destination of"),
    (
        "with a lookup that nobody can read",
        "delivery_named(Key,fun() -> delivery_stray(Pool,S,Source,Ticket,Answers) end), none",
    ),
];

/// Projects over the same ledger. The first three have the same calls, so they
/// share a queue. `stubborn` leaves the waiting tag after an unknown outcome,
/// and `idle` has no call for that tag.
const PROJECTS: [&str; 6] = ["app", "blind", "stubborn", "idle", "renamed", "retry"];

/// How the provider behaves for an order, and whether it charges.
const CASES: [&str; 6] = ["good", "good", "lost", "lost", "declined", "unrecorded"];

fn project(name: &str, text: String) -> String {
    // A record can be used again after its outcome, and one tag that nobody writes.
    let text = text
        .swap("Confirmed | Failed", "Confirmed | Failed | Parked")
        .swap(
            "  Confirmed -> False\n  Failed -> False",
            "  Confirmed -> drafted(next)\n  Failed -> drafted(next)\n  Parked -> False",
        );
    match name {
        "blind" => without_lookup(text),
        "stubborn" => without_lookup(text).swap("outbound.Unknown(..) -> Payment(..p, stage: domain.Unknown)", "outbound.Unknown(..) -> Payment(..p, reason: \"again\")"),
        "idle" => waiting(text, "Parked"),
        "renamed" => renamed(text),
        "retry" => also(text, "Pending", "Unknown"),
        _ => text,
    }
}

fn queue_of(project: &str) -> &str {
    if ["blind", "stubborn"].contains(&project) {
        "app"
    } else {
        project
    }
}

/// What a person decided, and what became of it as far as anybody can see.
#[derive(Debug, Default)]
struct Decision {
    key: String,
    order: String,
    ticket: Option<String>,
    attempts: u64,
    charged: bool,
    /// Nobody has taken it back.
    held: bool,
    /// Its record has said its outcome.
    settled: bool,
    closed: bool,
    escalated: bool,
    /// The last review that somebody read named it.
    listed: bool,
    /// Its record says that nothing was sent, after three tries in an outage.
    over: bool,
    /// The installed queue still has that call in its review.
    dead: bool,
    /// The charge that its record names.
    kept: Option<String>,
    /// Charges that the queue was told of and the record did not take. They stay
    /// in the review until a person closes them.
    due: BTreeSet<String>,
    /// A host that had such a lookup died before its report. Whether the queue
    /// kept it depends on a deadline that nobody saw.
    perhaps: BTreeSet<String>,
    /// Those that a review has shown, and those that a closure covers.
    shown: BTreeSet<String>,
    covered: BTreeSet<String>,
    /// Lookups that found its charge, and those with a reply that nobody can read.
    found: u64,
    looked: u64,
    /// An installation could not read it and left it to a person.
    unread: bool,
}

impl Decision {
    fn case(&self) -> &str {
        self.order.split_once('-').unwrap().0
    }

    /// The provider was asked and nobody has settled or closed it. A refusal
    /// of a decision that is over needs nobody, if a host lived to read it.
    fn asked(&self) -> bool {
        self.attempts > 0
            && !self.settled
            && !self.closed
            && (self.held || self.case() != "declined")
    }

    /// Something is left for a person to look at.
    fn open(&self) -> bool {
        self.unread || self.dead || !self.due.is_empty() || self.asked()
    }

    /// Another queue would lose it. An answer to a closed delivery goes along,
    /// and a call that never left is on the record.
    fn blocks(&self) -> bool {
        self.unread || self.asked() || !self.closed && self.settled && !self.due.is_empty()
    }

    /// The charge that the provider names in the reply to the call, or to a
    /// lookup. Only `twin` gives two different ones. What `garbled` replies is
    /// nothing that the program can read, and never the same twice.
    fn charge(&self, lookup: bool) -> String {
        if self.case() == "garbled" {
            return match lookup {
                true => format!("{}/lookup-{}", self.order, self.looked),
                false => format!("{}/call", self.order),
            };
        }
        let other = lookup && self.case() == "twin";
        format!("ch_{}{}", self.order, if other { "b" } else { "" })
    }

    /// The queue is told of a charge. What the record took is no news, and what
    /// a person has seen and closed is none either. A second charge beside the
    /// one on the record is: a person has to see both. A reply that nobody can
    /// read names none.
    fn hears(&mut self, charge: String) -> bool {
        if self.covered.contains(&charge) {
            return false;
        }
        if self.settled {
            if self.kept.as_ref() == Some(&charge) || charge.contains('/') {
                return false;
            }
            let kept = self
                .kept
                .clone()
                .filter(|kept| !self.covered.contains(kept));
            self.due.extend(kept);
        }
        self.due.insert(charge)
    }

    /// The record has an outcome now. The same answer in the queue is no news.
    fn settles(&mut self, kept: Option<String>) {
        self.settled = true;
        self.kept.clone_from(&kept);
        self.due
            .retain(|charge| !charge.contains('/') && Some(charge) != kept.as_ref());
        self.perhaps
            .retain(|charge| !charge.contains('/') && Some(charge) != kept.as_ref());
        if !self.due.is_empty() {
            self.due
                .extend(kept.filter(|kept| !self.covered.contains(kept)));
        }
    }

    fn waits(&self) -> bool {
        self.held && self.attempts == 0 && !self.closed && !self.over
    }
}

/// What a report can tell. One that was made before its host slept is old news.
/// Only a pass that nobody disturbs has to name everything.
#[derive(Clone, Copy, PartialEq)]
enum Read {
    Before,
    Now,
    All,
}

struct Sleeper {
    child: Child,
    pause: Pause,
    stop: usize,
    install: usize,
    /// The dispatch key that it began with.
    key: String,
    holds: Vec<(usize, String)>,
    unread: Option<(usize, String)>,
}

struct World {
    served: Served,
    random: u64,
    /// Choices that later versions of this test added, one stream for each. Seeds
    /// up to 1000 make none of them, those up to 2000 only the first, and so on,
    /// so an old seed still tells its old story.
    later: [u64; 4],
    /// A PATH in which the review has two places, for the newest stories.
    path: Option<String>,
    /// The number that the next change of the grants has to name.
    grants: u64,
    outages: usize,
    /// The story begins with two charges for one decision: this case, and a host
    /// that stops with the answer to its call.
    twins: bool,
    story: Vec<String>,
    decisions: Vec<Decision>,
    records: BTreeMap<String, Value>,
    queue: &'static str,
    installs: usize,
    sleepers: Vec<Sleeper>,
    /// A lease of a host that died may still run.
    leases: bool,
    stopped: usize,
    /// How often a story got into the places that matter.
    reached: BTreeMap<&'static str, usize>,
}

impl Drop for World {
    fn drop(&mut self) {
        for mut sleeper in self.sleepers.drain(..) {
            kill(&mut sleeper.child);
        }
    }
}

fn kill(child: &mut Child) {
    Command::new("kill")
        .args(["-9", &format!("-{}", child.id())])
        .status()
        .unwrap();
    child.wait().unwrap();
}

impl World {
    fn new(seed: u64) -> Self {
        let served = Served::start("checkout", "/payments", |text| project("app", text));
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (here, there) = (
            served.trial.port.clone(),
            closed.local_addr().unwrap().port(),
        );
        drop(closed);
        served.trial.copy("checkout", "down", |text| {
            project("app", text).swap(&format!("port={here}"), &format!("port={there}"))
        });
        let path = (seed > 4000).then(|| {
            let path = std::env::var("PATH").unwrap();
            let line = "ticket,a.result LIMIT 32";
            let small = "ticket,a.result LIMIT 2";
            assert!(include_str!("../../../../packages/server/delivery.hrl").contains(line));
            served.trial.changed_host("small", &path, line, small)
        });
        for name in &PROJECTS[1..] {
            served
                .trial
                .copy("checkout", name, |text| project(name, text));
        }
        // The first draws of neighbouring seeds are alike, so mix the newest
        // stream. The older ones have to keep their stories.
        let mut mixed = (seed ^ (seed << 21)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        mixed ^= mixed >> 29;
        let mut later = [1000, 2000, 3000, 4000].map(|from| if seed > from { seed } else { 0 });
        if seed > 4000 {
            later[3] = mixed | 1;
        }
        Self {
            served,
            random: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
            later,
            path,
            grants: 1,
            outages: 0,
            twins: false,
            story: vec![format!("seed {seed}")],
            decisions: Vec::new(),
            records: BTreeMap::new(),
            queue: "app",
            installs: 0,
            sleepers: Vec::new(),
            leases: false,
            stopped: 0,
            reached: BTreeMap::new(),
        }
    }

    fn pick(&mut self, n: usize) -> usize {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 20) as usize % n
    }

    /// One time in `n`, and never in a story that is older than the choice.
    fn also(&mut self, version: usize, n: u64) -> bool {
        let later = &mut self.later[version];
        *later = later.wrapping_mul(0x5851_F42D_4C95_7F2D);
        *later != 0 && (*later >> 33).is_multiple_of(n)
    }

    fn count(&mut self, what: &'static str, when: bool) {
        *self.reached.entry(what).or_default() += usize::from(when);
    }

    fn say(&mut self, text: impl Into<String>) {
        self.story.push(text.into());
    }

    fn root(&self, project: &str) -> PathBuf {
        self.served.trial.dir.path().join(project)
    }

    /// No host sleeps and no lease runs, so a pass can finish everything.
    fn quiet(&self) -> bool {
        self.sleepers.is_empty() && !self.leases
    }

    /// A host sleeps with an answer that a review has shown and a person closed.
    fn told(&self) -> bool {
        let mut holds = self.sleepers.iter().flat_map(|s| &s.holds);
        holds.any(|(at, charge)| self.decisions[*at].covered.contains(charge))
    }

    fn current(&self, key: &str) -> Option<usize> {
        self.decisions.iter().rposition(|d| d.key == key && d.held)
    }

    fn write(&mut self, key: &str, value: Value) {
        let version = self
            .records
            .get(key)
            .map_or(0, |r| r["version"].as_u64().unwrap());
        let (code, reply) = self.served.put(key, version, value.clone());
        assert_eq!(code, 200, "{key} {value} {reply}");
        let record = self.served.get(key);
        assert_eq!(record["value"], value);
        self.records.insert(key.into(), record);
    }

    // ---- What happens ----

    fn decide(&mut self) {
        let key = format!("p{}", 1 + self.pick(3));
        let stage = self
            .records
            .get(&key)
            .map_or("Draft", |r| r["value"]["stage"].as_str().unwrap());
        if stage == "Pending" || stage == "Unknown" {
            return self.withdraw(&key);
        }
        let case = CASES[self.pick(CASES.len())];
        let case = if self.also(1, 5) || self.also(3, 4) {
            "twin"
        } else {
            case
        };
        let case = if self.also(2, 3) { "garbled" } else { case };
        let case = if self.twins { "twin" } else { case };
        let order = format!("{case}-{}", self.decisions.len() + 1);
        self.say(format!("a person decides {order} on {key}"));
        for decision in self.decisions.iter_mut().filter(|d| d.key == key) {
            decision.held = false;
        }
        let pay = |stage: &str| json!({"stage":stage,"order":order,"amount":1200,"currency":"eur","reference":"","reason":""});
        self.write(&key, pay("Draft"));
        self.write(&key, pay("Pending"));
        self.decisions.push(Decision {
            key,
            order,
            held: true,
            ..Default::default()
        });
    }

    /// Mostly the decision whose answer a sleeping host has.
    fn take_back(&mut self) {
        let busy = |d: &Decision| d.held && !d.settled && !d.over;
        let asked: Vec<_> = self
            .sleepers
            .iter()
            .flat_map(|s| s.holds.iter().map(|h| h.0))
            .filter(|i| busy(&self.decisions[*i]))
            .collect();
        let any: Vec<_> = (0..self.decisions.len())
            .filter(|i| busy(&self.decisions[*i]))
            .collect();
        let from = if asked.is_empty() || self.pick(4) == 0 {
            any
        } else {
            asked
        };
        if from.is_empty() {
            return self.decide();
        }
        let at = from[self.pick(from.len())];
        let key = self.decisions[at].key.clone();
        self.withdraw(&key);
    }

    fn withdraw(&mut self, key: &str) {
        let mut value = self.records[key]["value"].clone();
        self.say(format!("a person takes {} back on {key}", value["order"]));
        value["stage"] = "Draft".into();
        self.write(key, value);
        let at = self.current(key).unwrap();
        self.decisions[at].held = false;
    }

    /// Leave the tag of an unknown outcome alone. It is still the same decision.
    fn remark(&mut self) {
        let unknown: Vec<_> = self
            .records
            .iter()
            .filter(|(_, r)| r["value"]["stage"] == "Unknown")
            .map(|(key, r)| (key.clone(), r["value"].clone()))
            .collect();
        if unknown.is_empty() {
            return self.decide();
        }
        let (key, mut value) = unknown[self.pick(unknown.len())].clone();
        self.say(format!("a person adds a remark to {key}"));
        value["reason"] = format!("{}.", value["reason"].as_str().unwrap()).into();
        self.write(&key, value);
    }

    fn runner(&mut self) -> &'static str {
        let program = PROJECTS[self.pick(3)];
        // Only the first one can find by a lookup what a sleeping host knows.
        let holds = self.sleepers.iter().any(|s| !s.holds.is_empty());
        let program = if holds && !self.also(2, 4) && self.later[2] != 0 {
            "app"
        } else {
            program
        };
        if self.queue == "app" {
            program
        } else {
            self.queue
        }
    }

    /// A pass of this project. Its review may have less places than usual.
    fn dispatch(&self, project: &str) -> Command {
        let mut command = self.served.trial.command("dispatch", &self.root(project));
        if let Some(path) = &self.path {
            command.env("PATH", path);
        }
        command
    }

    /// Nobody answers at the provider's address, for three passes.
    fn outage(&mut self) {
        self.outages += 1;
        for _ in 0..3 {
            self.expire();
            self.say("a pass in an outage");
            let out = self.dispatch("down").output().unwrap();
            let quiet = self.quiet();
            self.reported(out, true, if quiet { Read::All } else { Read::Now });
        }
    }

    fn pass(&mut self, project: &str) {
        if self.pick(4) != 0 {
            self.expire();
        }
        self.say(format!("a pass of {project}"));
        let out = self.dispatch(project).output().unwrap();
        let quiet = self.quiet();
        self.reported(out, true, if quiet { Read::All } else { Read::Now });
    }

    /// A pass of a project that has no queue here changes nothing.
    fn stray(&mut self) {
        let others: Vec<_> = PROJECTS
            .into_iter()
            .filter(|p| queue_of(p) != self.queue)
            .collect();
        let project = others[self.pick(others.len())];
        self.say(format!("a pass of {project}, which has no queue"));
        let before = self.served.trial.seen()["POST /v1/charges"].clone();
        let out = self
            .served
            .trial
            .command("dispatch", &self.root(project))
            .output()
            .unwrap();
        assert!(self.served.trial.quiet(out).stderr.starts_with(b"Q502 "));
        assert_eq!(self.served.trial.seen()["POST /v1/charges"], before);
    }

    fn sleep(&mut self) {
        if self.sleepers.len() == 2 {
            return self.wake();
        }
        let (project, stop) = (self.runner(), [0, 0, 1, 2, 2, 2, 3, 4, 4][self.pick(9)]);
        let stop = if self.also(1, 5) { 5 } else { stop };
        let stop = if self.also(2, 4) { 6 } else { stop };
        let stop = if self.twins { 2 } else { stop };
        self.stopped += 1;
        let name = format!("stop-{}", self.stopped);
        let before: Vec<_> = self
            .decisions
            .iter()
            .map(|d| (d.attempts, d.found, d.looked))
            .collect();
        let base = self
            .path
            .clone()
            .unwrap_or_else(|| std::env::var("PATH").unwrap());
        let (path, pause) = self
            .served
            .trial
            .paused_host_on(&name, &base, STOPS[stop].1);
        let mut child = self
            .served
            .trial
            .command("dispatch", &self.root(project))
            .args(["--workers", "1"])
            .env("PATH", path)
            .process_group(0)
            .spawn()
            .unwrap();
        let start = Instant::now();
        while !pause.reached.exists() {
            if child.try_wait().unwrap().is_some() {
                self.say(format!(
                    "a pass of {project} that never got {}",
                    STOPS[stop].0
                ));
                let out = child.wait_with_output().unwrap();
                return self.reported(out, true, Read::Now);
            }
            assert!(start.elapsed().as_secs() < 120, "The host did not stop");
            thread::sleep(Duration::from_millis(10));
        }
        self.say(format!("a pass of {project} stops {}", STOPS[stop].0));
        self.look();
        // What the provider told it, and whether the queue knows that already. A
        // host stops the first time it gets to a place, and it makes every call
        // before its first lookup. So one that stops before it tells the queue has
        // the answer to its only call, and later the queue has all of them.
        let (mut holds, mut told, mut looked) = (Vec::new(), Vec::new(), Vec::new());
        for (i, then) in before.iter().enumerate() {
            let now = &self.decisions[i];
            if now.attempts > then.0 && ["good", "twin", "garbled"].contains(&now.case()) {
                if stop <= 3 { &mut holds } else { &mut told }.push((i, now.charge(false)));
            }
            if now.found > then.1 {
                if stop == 4 { &mut holds } else { &mut told }.push((i, now.charge(true)));
            }
            if now.looked > then.2 {
                looked.push((i, now.charge(true)));
            }
        }
        for (at, charge) in told {
            self.decisions[at].hears(charge);
        }
        // A lookup that nobody can read counts only once nobody will ask again.
        let unread = if stop == 6 && looked.len() == 1 {
            looked.pop()
        } else {
            None
        };
        for (at, charge) in looked {
            self.decisions[at].perhaps.insert(charge);
        }
        self.sleepers.push(Sleeper {
            child,
            pause,
            stop,
            install: self.installs,
            key: self.served.trial.dispatch_key.clone(),
            holds,
            unread,
        });
    }

    fn wake(&mut self) {
        if self.sleepers.is_empty() {
            return self.sleep();
        }
        let at = self.pick(self.sleepers.len());
        let sleeper = self.sleepers.remove(at);
        self.say(format!(
            "the host that stopped {} goes on",
            STOPS[sleeper.stop].0
        ));
        // It matters most while the host has an answer in hand.
        let often = if sleeper.holds.is_empty() { 1 } else { 3 };
        let refused = self.later[3] != 0 && self.pick(4) < often;
        let refused = refused.then(|| self.pick(4));
        if let Some(how) = refused {
            self.refuse(how);
        }
        sleeper.pause.open();
        let out = sleeper.child.wait_with_output().unwrap();
        if let Some(how) = refused {
            self.accept(how);
        }
        self.look();
        // It had an answer in hand. If the record did not take it and nobody has
        // closed the same one, the review has to show it, whatever became of the
        // delivery and the queue. Only a host that found no place for it may tell
        // the operator instead, and then it fails and names it. One whose queue
        // has another key by now has to do both, because the review shows `null`.
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        let foreign = sleeper.key != self.served.trial.dispatch_key;
        let stored = !matches!(refused, Some(2 | 3));
        let told = |charge: &str| {
            let lost = said.starts_with("Q505 ") && said.contains(charge);
            let may = refused.is_some() || foreign;
            assert!(!lost || may && !out.status.success(), "{said}");
            lost
        };
        let (mut late, mut named, mut two) = (false, false, false);
        let unread = sleeper.unread.filter(|(at, _)| self.decisions[*at].closed);
        for (at, charge) in sleeper.holds.into_iter().chain(unread) {
            let printed = told(&charge);
            named |= printed;
            if printed && !stored {
                continue;
            }
            let decision = &mut self.decisions[at];
            let news = decision.hears(charge.clone());
            assert!(
                !(foreign && news) || printed,
                "Nobody can read {charge}: {said}"
            );
            late |= news && decision.closed;
            two |= news && decision.settled;
        }
        self.count("an answer after the closure", late);
        self.count("an answer that only an error names", named);
        self.count("a second charge", two);
        self.count("a database that refused an answer", refused.is_some());
        // It may fail only if its queue is gone or the database refused something.
        let must = sleeper.install == self.installs && refused.is_none();
        self.reported(
            out,
            must,
            if sleeper.stop == 5 {
                Read::Before
            } else {
                Read::Now
            },
        );
    }

    /// The database says no between two steps of a host that lives.
    fn refuse(&mut self, how: usize) {
        self.say(match how {
            0 => "and its connections drop",
            1 => "while the ledger takes nothing",
            2 => "while the queue takes no answer",
            _ => "while neither the ledger nor the queue takes anything",
        });
        if how == 0 {
            let (service, sender) = (&self.served.trial.service, &self.served.trial.sender);
            self.owner(&format!(
                "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE usename IN ('{service}','{sender}')"
            ));
        }
        if how == 1 || how == 3 {
            let grants = self.grants.to_string();
            grant(
                &self.served.trial,
                &self.served.app,
                &["--expect", &grants, "--disable"],
            );
            self.grants += 1;
        }
        if how >= 2 {
            self.answers("REVOKE", "FROM");
        }
    }

    fn accept(&mut self, how: usize) {
        if how == 1 || how == 3 {
            let grants = self.grants.to_string();
            grant(&self.served.trial, &self.served.app, &["--expect", &grants]);
            self.grants += 1;
        }
        if how >= 2 {
            self.answers("GRANT", "TO");
        }
    }

    fn owner(&self, sql: &str) {
        let mut db = Client::connect(&self.served.trial.owner_url, NoTls).unwrap();
        db.batch_execute(sql).unwrap();
    }

    fn answers(&self, verb: &str, whom: &str) {
        let (ns, sender) = (&self.served.trial.ns, &self.served.trial.sender);
        self.owner(&format!(
            "{verb} INSERT(ticket,result,answer,definite,outcome,source,revision) ON aiv_events_{ns}.answers {whom} {sender}"
        ));
    }

    fn die(&mut self) {
        if self.sleepers.is_empty() {
            return self.sleep();
        }
        let at = self.pick(self.sleepers.len());
        let mut sleeper = self.sleepers.remove(at);
        self.say(format!(
            "the host that stopped {} dies",
            STOPS[sleeper.stop].0
        ));
        kill(&mut sleeper.child);
        self.leases = true;
    }

    fn expire(&mut self) {
        self.say("the leases end");
        self.served.trial.queue()
            .batch_execute("UPDATE jobs SET expires=clock_timestamp()-interval '1 second' WHERE state IN ('active','sending')")
            .unwrap();
        self.leases = false;
    }

    fn deadline(&mut self) {
        self.say("two days go by");
        self.served
            .trial
            .queue()
            .batch_execute("UPDATE ownership SET started=started-interval '2 days'")
            .unwrap();
        self.expire();
    }

    fn close(&mut self) {
        // Mostly one that is not finished, and sometimes any other.
        let named = |d: &Decision| d.ticket.is_some();
        let mut known: Vec<_> = (0..self.decisions.len())
            .filter(|i| named(&self.decisions[*i]))
            .collect();
        if known.is_empty() {
            return self.stage();
        }
        if self.pick(4) != 0 {
            let open: Vec<_> = known
                .iter()
                .copied()
                .filter(|i| self.decisions[*i].open() || self.decisions[*i].waits())
                .collect();
            if !open.is_empty() {
                known = open;
            }
        }
        let at = known[self.pick(known.len())];
        self.cancel(at);
    }

    fn cancel(&mut self, at: usize) -> bool {
        let project = self.queue;
        let ticket = self.decisions[at].ticket.clone().unwrap();
        let mut close = self.served.trial.command("dispatch", &self.root(project));
        let done = self
            .served
            .trial
            .report(close.args(["--cancel", &ticket]).spawn().unwrap());
        let unseen = done["unseen"].as_u64().unwrap_or(0) as usize;
        let done = done["cancelled"] == true;
        self.say(format!(
            "an operator closes {}: {done}",
            self.decisions[at].order
        ));
        if done {
            let decision = &mut self.decisions[at];
            decision.closed = true;
            decision.covered.append(&mut decision.shown.clone());
            decision
                .due
                .retain(|charge| !decision.covered.contains(charge));
            decision
                .perhaps
                .retain(|charge| !decision.covered.contains(charge));
            // It says how many answers stay for the next review.
            assert!(
                unseen == decision.due.len() || !decision.perhaps.is_empty(),
                "{unseen} answers are left: {decision:?}"
            );
            decision.unread = false;
            decision.dead = false;
            decision.escalated = false;
            decision.listed = false;
            let asks = decision.held && self.records[&decision.key]["value"]["stage"] == "Pending";
            let asleep = self
                .sleepers
                .iter()
                .any(|s| s.holds.iter().any(|h| h.0 == at));
            self.count("closed", true);
            self.count("closed while the record still asks", asks);
            self.count("closed while a host has the answer", asleep);
        }
        done
    }

    /// Stage without sending. If one ticket is new, it belongs to the one decision
    /// that has none yet.
    fn stage(&mut self) {
        let project = self.queue;
        self.say(format!("{project} stages and sends nothing"));
        let mut stage = self.served.trial.command("dispatch", &self.root(project));
        let report = self
            .served
            .trial
            .report(stage.arg("--stage-only").spawn().unwrap());
        let known: Vec<_> = self
            .decisions
            .iter()
            .filter_map(|d| d.ticket.clone())
            .collect();
        let new: Vec<_> = report["tickets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t.as_str().unwrap().to_owned())
            .filter(|t| !known.contains(t))
            .collect();
        let waits: Vec<_> = (0..self.decisions.len())
            .filter(|i| self.decisions[*i].waits() && self.decisions[*i].ticket.is_none())
            .collect();
        if let ([at], [ticket]) = (&waits[..], &new[..]) {
            self.decisions[*at].ticket = Some(ticket.clone());
        }
    }

    fn install(&mut self) {
        let project = ["app", "idle", "renamed", "retry"][self.pick(4)];
        let (history, renew, given) = (self.pick(3) != 0, self.pick(3) == 0, self.pick(4) != 0);
        // The former key is lost more often than chance alone would have it.
        let (renew, given) = if self.also(0, 4) {
            (true, false)
        } else {
            (renew, given)
        };
        let review = self.also(0, 2);
        self.installs(project, history, renew, given, review);
    }

    fn installs(
        &mut self,
        project: &'static str,
        history: bool,
        renew: bool,
        given: bool,
        review: bool,
    ) -> bool {
        let former = self.served.trial.dispatch_key.clone();
        if renew {
            self.served.trial.dispatch_key = random();
        }
        let mut install = self.served.trial.command("dispatch", &self.root(project));
        install
            .args(["--install", &self.served.trial.sender])
            .env("AIV_ADMIN_DATABASE_URL", &self.served.trial.owner_url);
        if history {
            install.arg("--include-history");
        }
        if given {
            install.env("AIV_DISPATCH_PREVIOUS_KEY", &former);
        }
        if review {
            install.arg("--unread-to-review");
        }
        let out = self.served.trial.quiet(install.output().unwrap());
        let done = out.status.success();
        self.say(format!(
            "an operator installs {project}{}{}: {}",
            if history { " with history" } else { "" },
            match (renew, given) {
                (true, true) => " under a new key",
                (true, false) if review =>
                    " under a new key and leaves what it cannot read to a person",
                (true, false) => " under a new key and does not give the former one",
                _ => "",
            },
            if done {
                "done".into()
            } else {
                String::from_utf8_lossy(&out.stderr)
                    .lines()
                    .take(2)
                    .collect::<Vec<_>>()
                    .join(" / ")
            },
        ));
        let calls = |project: &str| project != "idle";
        // A queue knows of a decision that waits if one of the two has a call for it.
        let seen = calls(self.queue) || calls(project);
        let waits = self.decisions.iter().any(Decision::waits);
        // Without its key nobody can verify what the installed queue says. What
        // the records do not show themselves is unread.
        let foreign = renew && !given;
        let unread = |d: &Decision| {
            foreign
                && (d.unread
                    || d.closed
                    || d.attempts > 0 && !d.settled
                    || d.blocks()
                    || seen && d.waits())
        };
        let left: Vec<_> = (0..self.decisions.len())
            .filter(|i| unread(&self.decisions[*i]))
            .collect();
        let review = review && !left.is_empty();
        let lost = !left.is_empty()
            || self.decisions.iter().any(Decision::blocks)
            || waits && calls(self.queue) && !calls(project)
            || waits && calls(project) && !history;
        if done {
            // Nothing is forgotten.
            assert!(!lost || review, "The new queue forgot something");
            if review {
                self.leave(&out.stdout, &left);
            }
            let asks = self
                .decisions
                .iter()
                .any(|d| d.closed && d.held && self.records[&d.key]["value"]["stage"] == "Pending");
            let asleep = !self.sleepers.is_empty();
            self.count("installed", true);
            self.count("installed over a closed decision that asks", asks);
            self.count("installed while a host sleeps", asleep);
            let told = self.told();
            self.count(
                "a new key after an answer was closed and before it is late",
                told && renew && given,
            );
            // The next queue has other tickets for what was never sent.
            for decision in self.decisions.iter_mut().filter(|d| d.waits()) {
                decision.ticket = None;
            }
            // It took over nothing that the ledger or a person had finished.
            for decision in &mut self.decisions {
                decision.escalated &= decision.unread;
                decision.dead = false;
            }
            self.queue = project;
            self.installs += 1;
        } else {
            self.served.trial.dispatch_key = former;
            self.count("refused to install", true);
            let same = self.queue == project && !renew;
            // Nothing is refused without a reason.
            let unclear = !self.quiet()
                || self.decisions.iter().any(|d| {
                    d.escalated && !d.closed || (d.attempts > 0 && !d.settled && !d.closed)
                });
            assert!(
                same || (lost || unclear) && !review,
                "An installation was refused for nothing: {out:?}"
            );
            let code: &[u8] = if same { b"Q502 " } else { b"Q504 " };
            assert!(out.stderr.starts_with(code), "{out:?}");
        }
        done
    }

    /// The installation has named each delivery that it could not read. None of
    /// them is sent any more, and each one stays until a person closes it.
    fn leave(&mut self, report: &[u8], left: &[usize]) {
        let report: Value = serde_json::from_slice(report).unwrap();
        let mut named = report["review"].as_array().unwrap().clone();
        assert_eq!(report["unread"], left.len(), "{report}");
        for at in left {
            let decision = &mut self.decisions[*at];
            let mine = |entry: &Value| match &decision.ticket {
                Some(ticket) if decision.attempts > 0 || decision.closed => {
                    entry["ticket"].as_str() == Some(ticket)
                }
                _ => entry["key"].as_str() == Some(&decision.key),
            };
            let place = named.iter().position(mine);
            let entry = named.remove(place.unwrap_or_else(|| panic!("{report} {decision:?}")));
            assert_eq!(entry["key"], decision.key.as_str(), "{entry}");
            assert_eq!(entry["state"], "unread", "{entry}");
            decision.ticket = entry["ticket"].as_str().map(str::to_owned);
            (decision.closed, decision.unread) = (true, true);
            // Nobody can verify what a person had closed there.
            decision.due.append(&mut decision.shown);
            decision.due.append(&mut decision.covered);
        }
        self.count("left to a person unread", true);
    }

    // ---- What must hold ----

    /// Read a pass. Its review has to name every delivery that needs a person.
    fn reported(&mut self, out: Output, must: bool, read: Read) {
        let out = self.served.trial.quiet(out);
        self.look();
        if !out.status.success() {
            assert!(!must, "A pass of the installed queue failed: {out:?}");
            return;
        }
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        let review = report["review"].as_array().unwrap().clone();
        self.say(format!(
            "  its review: {}",
            review
                .iter()
                .map(|r| format!(
                    "{} {}{}",
                    r["key"].as_str().unwrap_or("nobody"),
                    r["state"].as_str().unwrap(),
                    if r["answer"].is_object() {
                        " with an answer"
                    } else {
                        ""
                    }
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        let more = report["more"].as_u64().unwrap_or(0) as usize;
        self.count("a review that left entries out", more > 0);
        for entry in &review {
            let ticket = entry["ticket"].as_str().unwrap();
            let dead = entry["state"] == "dead";
            // The provider never saw a call that did not leave its host.
            let known = |d: &Decision| d.ticket.as_deref() == Some(ticket);
            let new = |d: &Decision| dead && d.dead && d.ticket.is_none() && entry["key"] == *d.key;
            let at = (self.decisions.iter().position(known))
                .or_else(|| self.decisions.iter().position(new));
            let Some(at) = at else {
                panic!("The review names a request that the provider never saw: {entry}");
            };
            let decision = &mut self.decisions[at];
            if dead {
                assert!(
                    decision.attempts == 0 && (decision.dead || read == Read::Before),
                    "{entry} {decision:?}"
                );
                decision.ticket = Some(ticket.to_owned());
                continue;
            }
            assert_eq!(entry["key"], decision.key.as_str(), "{entry}");
            let note = |body: &str| -> Option<String> {
                let body: Value = serde_json::from_str(body).ok()?;
                Some(body["note"].as_str()?.to_owned())
            };
            let reply = entry["reply"]["body"].as_str().and_then(note);
            let charge = entry["answer"]["reference"]
                .as_str()
                .map(str::to_owned)
                .or(reply);
            // Closed stays closed, and so does each answer that a person has seen.
            // Only another one brings a delivery back.
            assert!(
                read == Read::Before
                    || decision.unread
                    || !decision.closed
                    || match &charge {
                        Some(charge) => {
                            decision.due.contains(charge) || decision.perhaps.contains(charge)
                        }
                        None => !(decision.due.is_empty() && decision.perhaps.is_empty()),
                    },
                "A closed answer is back: {entry} {decision:?}"
            );
            match charge {
                Some(charge) => {
                    if !decision.covered.contains(&charge) {
                        decision.due.insert(charge.clone());
                    }
                    decision.shown.insert(charge);
                }
                // An answer that the present key cannot open is shown all the same.
                None if entry.get("answer") == Some(&Value::Null) => {
                    decision.shown.extend(decision.due.iter().cloned());
                }
                None => {}
            }
            decision.escalated = entry["state"] == "escalated";
            decision.listed = true;
        }
        // Every answer arrives.
        if read == Read::All {
            // One entry for each answer that nobody has closed, and one for a
            // delivery without any. What has no place is counted, and an answer
            // never waits behind an entry without one.
            let entries: usize = (self.decisions.iter().filter(|d| d.open()))
                .map(|d| d.due.len().max(1))
                .sum();
            let sure = self.decisions.iter().all(|d| d.perhaps.is_empty());
            assert!(
                review.len() + more == entries || !sure,
                "The review has {} entries and {more} more, not {entries}",
                review.len()
            );
            let said = |r: &Value| r.get("answer").is_some() || r.get("reply").is_some();
            let bare = review.iter().any(|r| !said(r));
            for decision in self.decisions.iter().filter(|d| d.open()) {
                if more > 0 && !(bare && !decision.due.is_empty()) {
                    continue;
                }
                let named: Vec<_> = review
                    .iter()
                    .filter(|r| r["ticket"].as_str() == decision.ticket.as_deref())
                    .collect();
                assert!(!named.is_empty(), "Nobody hears of {decision:?}");
                for charge in &decision.due {
                    let shows = |r: &&&Value| {
                        r.get("answer") == Some(&Value::Null)
                            || r["answer"]["reference"] == charge.as_str()
                            || r["reply"]["body"]
                                .as_str()
                                .is_some_and(|b| b.contains(charge.as_str()))
                    };
                    assert!(
                        named.iter().any(|r| shows(&r)),
                        "Nobody hears of {charge}: {decision:?}"
                    );
                }
            }
        }
    }

    /// Compare the provider's log and the records with what may be there.
    fn look(&mut self) {
        let seen = self.served.trial.seen();
        for decision in &mut self.decisions {
            let count = |what: &str| {
                seen[format!("{what} {}", decision.order)]
                    .as_u64()
                    .unwrap_or(0)
            };
            let (attempts, charged) = (count("attempts"), count("charged"));
            // One request, only for the decision that holds, and none once closed.
            assert!(
                attempts <= 1 && charged <= 1,
                "Sent {attempts} times: {decision:?}"
            );
            if attempts > decision.attempts {
                assert!(decision.held, "Sent after it was taken back: {decision:?}");
                assert!(!decision.closed, "Sent after it was closed: {decision:?}");
                decision.ticket = seen[format!("ticket {}", decision.order)]
                    .as_str()
                    .map(str::to_owned);
            }
            decision.attempts = attempts;
            decision.charged = charged > 0;
            decision.looked = count("looked");
            decision.found = count("found") - decision.looked;
        }
        let mut dead = 0;
        for (key, last) in self.records.clone() {
            let record = self.served.get(&key);
            if record == last {
                continue;
            }
            // Only an answer to the decision that a record holds changes it.
            let at = self.decisions.iter().rposition(|d| d.key == key && d.held);
            let decision = &mut self.decisions[at.expect("A record changed that asks for nothing")];
            let value = &record["value"];
            let never = value["reason"] == "not_sent" && self.outages > 0;
            assert!(
                decision.attempts == u64::from(!never) && value["order"] == decision.order.as_str(),
                "{record} {decision:?}"
            );
            match value["stage"].as_str().unwrap() {
                "Unknown" => assert!(!decision.settled, "{record}"),
                "Confirmed" => {
                    assert!(
                        decision.charged
                            && [false, true]
                                .iter()
                                .any(|lookup| value["reference"] == decision.charge(*lookup)),
                        "{record}"
                    );
                    decision.settles(value["reference"].as_str().map(str::to_owned));
                }
                "Failed" if never => {
                    (decision.over, decision.dead) = (true, true);
                    dead += 1;
                }
                "Failed" => {
                    assert_eq!(decision.case(), "declined", "{record}");
                    decision.settles(None);
                }
                _ => panic!("The queue wrote {record}"),
            }
            self.records.insert(key, record);
        }
        for _ in 0..dead {
            self.count("a call that never left", true);
        }
    }

    /// Choose among what can happen now. A choice by chance alone hardly ever
    /// closes something or changes the queue: 24 stories of it found nothing in
    /// a queue that broke two promises.
    fn step(&mut self) {
        if self.later[2] != 0 && !self.also(2, 4) && self.chase() {
            return self.look();
        }
        let any = |test: &dyn Fn(&Decision) -> bool| self.decisions.iter().any(test);
        let (open, waits) = (any(&Decision::open), any(&Decision::waits));
        let closable = open || any(&|d| d.waits() && d.ticket.is_some());
        let unknown = self
            .records
            .values()
            .any(|r| r["value"]["stage"] == "Unknown");
        let asleep = self.sleepers.len();
        // A host with an answer in hand is worth keeping asleep for a while.
        let holds = self.sleepers.iter().any(|s| {
            s.holds
                .iter()
                .any(|h| !self.decisions[h.0].settled && !self.decisions[h.0].closed)
        });
        let busy = any(&|d| d.held && !d.settled && !d.over);
        let down = self.later[3] != 0 && waits && self.queue == "app";
        let choices: [(usize, fn(&mut Self)); 13] = [
            (if holds { 1 } else { 4 }, Self::decide),
            (if holds { 5 } else { usize::from(busy) }, Self::take_back),
            (if unknown { 2 } else { 0 }, Self::remark),
            (if holds { 6 } else { 4 }, |w| {
                let project = w.runner();
                w.pass(project)
            }),
            (usize::from(!holds), Self::stray),
            (
                if asleep < 2 && (waits || open) { 4 } else { 0 },
                Self::sleep,
            ),
            (if holds { 1 } else { 4 * asleep }, Self::wake),
            (asleep, Self::die),
            (if open { 2 } else { 0 }, Self::deadline),
            (if closable { 6 } else { 1 }, Self::close),
            (if waits { 3 } else { 0 }, Self::stage),
            (if open { 2 } else { 6 }, Self::install),
            (if down { 4 } else { 0 }, Self::outage),
        ];
        let mut at = self.pick(choices.iter().map(|c| c.0).sum());
        for (weight, happen) in choices {
            if at < weight {
                happen(self);
                break;
            }
            at -= weight;
        }
        self.look();
    }

    /// Go after the answer that a sleeping host has. The person takes the decision
    /// back, another pass calls it unknown or finds the charge, somebody closes
    /// it, perhaps the key changes, and only then the host wakes. By chance alone
    /// one story of forty got that far.
    fn chase(&mut self) -> bool {
        let holds = self
            .sleepers
            .iter()
            .flat_map(|s| s.holds.iter().chain(&s.unread));
        let Some(at) = holds.map(|h| h.0).find(|at| !self.decisions[*at].settled) else {
            return false;
        };
        let decision = &self.decisions[at];
        let (closed, held, listed) = (decision.closed, decision.held, decision.listed);
        let (key, twin) = (decision.key.clone(), decision.case() == "twin");
        let twin = twin && held && !closed && self.queue == "app";
        if twin && self.later[3] != 0 && self.pick(4) != 0 {
            // The lookup finds another charge than the one that the host was told of.
            self.expire();
            self.pass("app");
            return true;
        }
        if closed {
            // Another open delivery would stop the installation. Close it first.
            let told = self.told();
            self.count("an answer was closed and a host still has it", told);
            let other = (0..self.decisions.len()).find(|i| told && self.decisions[*i].listed);
            if let Some(other) = other {
                self.decisions[other].listed = false;
                self.cancel(other);
            } else if told && !self.also(2, 4) {
                let project = if self.queue == "app" {
                    "renamed"
                } else {
                    "app"
                };
                self.installs(project, true, true, true, false);
            } else {
                self.wake();
            }
        } else if held {
            self.withdraw(&key);
        } else if listed {
            self.decisions[at].listed = false;
            self.cancel(at);
        } else {
            self.expire();
            let project = self.queue;
            self.pass(project);
        }
        true
    }

    /// Everything wakes, a person closes what is open, and the first project
    /// comes back. Whatever still waits then has to be sent.
    fn end(&mut self) {
        self.say("the end");
        while !self.sleepers.is_empty() {
            self.wake();
        }
        for round in 0.. {
            assert!(round < 40, "The review never ends");
            if round > 2 && !self.decisions.iter().any(Decision::open) {
                break;
            }
            self.deadline();
            let project = self.queue;
            self.pass(project);
            for at in 0..self.decisions.len() {
                // A person closes what the review shows. With few places it
                // takes more rounds.
                let decision = &self.decisions[at];
                let shown = !decision.shown.is_empty() || decision.due.is_empty();
                if (decision.escalated && !decision.closed
                    || !decision.due.is_empty()
                    || decision.dead && decision.ticket.is_some()
                    || decision.unread)
                    && shown
                {
                    assert!(
                        self.cancel(at),
                        "A person cannot close {:?}",
                        self.decisions[at]
                    );
                }
            }
        }
        if self.queue != "app" {
            assert!(
                self.installs("app", true, false, false, false),
                "The first project cannot come back"
            );
        }
        for _ in 0..2 {
            self.expire();
            self.pass("app");
        }
        for decision in &self.decisions {
            assert!(!decision.waits(), "Nobody sent {decision:?}");
            let read = !["unrecorded", "garbled"].contains(&decision.case());
            if decision.held && !decision.closed && !decision.over && read {
                assert!(decision.settled, "Nobody settled {decision:?}");
            }
        }
    }
}

fn story(seed: u64, steps: usize) -> Result<BTreeMap<&'static str, usize>, String> {
    let mut world = World::new(seed);
    let run = catch_unwind(AssertUnwindSafe(|| {
        world.twins = world.also(3, 3);
        world.decide();
        if world.twins {
            world.sleep();
            world.twins = false;
        }
        for _ in 0..steps {
            world.step();
        }
        world.end();
    }));
    match run {
        Ok(()) => {
            world.reached.insert("decisions", world.decisions.len());
            Ok(std::mem::take(&mut world.reached))
        }
        Err(why) => {
            let why = why
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| why.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_default();
            Err(format!("{}\n=> {why}\n", world.story.join("\n")))
        }
    }
}

const DEFAULT_SEEDS: &str = "1..2,102,103,1001..1002,2001..2002,3002,3010,3020,3021,4001..4006";

fn seeds(spec: &str) -> Vec<u64> {
    spec.split(',')
        .flat_map(|part| {
            let (first, last) = part.split_once("..").unwrap_or((part, part));
            let first = first.parse::<u64>().expect("Invalid AIV_PROMISES seed");
            let last = last.parse::<u64>().expect("Invalid AIV_PROMISES seed");
            assert!(first <= last, "Descending AIV_PROMISES range: {part}");
            first..=last
        })
        .collect()
}

#[test]
fn promise_workers_are_bounded_without_truncating_the_seed_list() {
    assert_eq!(seeds(DEFAULT_SEEDS).len(), 18);
    assert_eq!(seeds("5,10..12"), [5, 10, 11, 12]);
    assert_eq!(pool_size(8, 16, None, None), 8);
    assert_eq!(pool_size(8, 16, Some(2), None), 2);
    assert_eq!(pool_size(8, 16, Some(2), Some("1")), 1);
    assert_eq!(pool_size(8, 16, None, Some("16")), 8);
    assert_eq!(pool_size(8, 3, None, Some("8")), 3);
    assert_eq!(pool_size(6, 1, Some(2), None), 1);
}

#[test]
#[should_panic(expected = "Descending AIV_PROMISES range")]
fn descending_seed_ranges_cannot_silently_skip_a_story() {
    seeds("5,8..6");
}

#[test]
#[should_panic(expected = "AIV_PROMISES_JOBS must be positive")]
fn zero_workers_cannot_silently_skip_all_stories() {
    pool_size(8, 8, None, Some("0"));
}

#[test]
fn the_queue_keeps_its_promises_in_any_order() {
    let seeds = seeds(
        std::env::var("AIV_PROMISES")
            .as_deref()
            .unwrap_or(DEFAULT_SEEDS),
    );
    let steps = std::env::var("AIV_PROMISES_STEPS").map_or(20, |n| n.parse().unwrap());
    assert!(steps > 0, "AIV_PROMISES_STEPS must be positive");
    let workers = story_workers(8, std::env::var("AIV_PROMISES_JOBS").as_deref().ok());
    // The first broken promise is enough to read. Begin no story after it.
    let all = std::env::var_os("AIV_PROMISES_ALL").is_some();
    let (next, failed) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    let completed = AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..workers.min(seeds.len()) {
            scope.spawn(|| {
                while let Some(seed) = seeds.get(next.fetch_add(1, Ordering::Relaxed)) {
                    match story(*seed, steps) {
                        Ok(reached) => {
                            completed.fetch_add(1, Ordering::Relaxed);
                            println!("seed {seed}: {reached:?}");
                        }
                        Err(text) => {
                            if !all {
                                next.store(seeds.len(), Ordering::Relaxed);
                            }
                            failed.lock().unwrap().push(text);
                        }
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap();
    assert!(
        failed.is_empty(),
        "A promise is broken\n\n{}",
        failed.join("\n")
    );
    assert_eq!(completed.into_inner(), seeds.len(), "Missing stories");
}
