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
use super::{served::Served, *};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

/// The places where a host may stop, and what it has in hand there.
const STOPS: [(&str, &str); 5] = [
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
        "delivery_finish(Pool,S,Ticket,Owner,Final,Answer),",
    ),
    (
        "with the answer to a lookup",
        "case delivery_told(State,Ticket,lookup,Key,Role,Outcome,Source) of",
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
        .replacen("Confirmed Failed }", "Confirmed Failed Parked }", 1)
        .replacen(
            "  domain.Confirmed -> False\n  domain.Failed -> False",
            "  domain.Confirmed -> drafted(next)\n  domain.Failed -> drafted(next)\n  domain.Parked -> False",
            1,
        );
    match name {
        "blind" => without_lookup(text),
        "stubborn" => without_lookup(text).replacen(
            "outbound.Unknown(_, _) -> domain.Payment(..p, stage: domain.Unknown)",
            "outbound.Unknown(_, _) -> domain.Payment(..p, reason: \"again\")",
            1,
        ),
        "idle" => text.replacen("on = \"stage=Pending\"", "on = \"stage=Parked\"", 1),
        "renamed" => text
            .replace("calls.charge]", "calls.pay]")
            .replace("gateway.charge\"", "gateway.pay\"")
            .replace("gateway.ChargeInput", "gateway.PayInput"),
        "retry" => text.replacen(
            "deadline_seconds = 86400\n",
            "deadline_seconds = 86400\n\n[dispatch.also.Unknown]\nsend = { call = \"gateway.charge\", key = \"key\", request = \"adapter.charge\", settle = \"adapter.charged\" }\n",
            1,
        ),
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
    /// An operator closed it, and whether the review had shown an answer by then.
    closed: bool,
    shown: bool,
    escalated: bool,
    /// A host finished after the closure and had its answer.
    owed: bool,
    /// Lookups that found its charge.
    found: u64,
    /// An installation could not read it and left it to a person.
    unread: bool,
}

impl Decision {
    fn case(&self) -> &str {
        self.order.split_once('-').unwrap().0
    }

    /// The provider was asked and nobody has settled or closed it. A refusal
    /// of a decision that is over needs nobody, if a host lived to read it.
    fn open(&self) -> bool {
        self.unread
            || self.attempts > 0
                && !self.settled
                && (!self.closed || self.owed)
                && (self.held || self.case() != "declined")
    }

    fn waits(&self) -> bool {
        self.held && self.attempts == 0 && !self.closed
    }
}

struct Sleeper {
    child: Child,
    pause: Pause,
    stop: usize,
    install: usize,
    holds: Vec<usize>,
}

struct World {
    served: Served,
    random: u64,
    /// Choices that later versions of this test added. Seeds up to 1000 do not
    /// make them, so they still tell the stories that they told at first.
    later: u64,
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
        let served = Served::start("checkout", "/payments", |text| project("app", text), None);
        for name in &PROJECTS[1..] {
            served
                .trial
                .copy("checkout", name, |text| project(name, text));
        }
        Self {
            served,
            random: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
            later: if seed > 1000 { seed } else { 0 },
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

    /// One time in `n`, and never in a story of the first version.
    fn also(&mut self, n: u64) -> bool {
        self.later = self.later.wrapping_mul(0x5851_F42D_4C95_7F2D);
        self.later != 0 && (self.later >> 33).is_multiple_of(n)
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
        let busy = |d: &Decision| d.held && !d.settled;
        let asked: Vec<_> = self
            .sleepers
            .iter()
            .flat_map(|s| s.holds.clone())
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
        if self.queue == "app" {
            program
        } else {
            self.queue
        }
    }

    fn pass(&mut self, project: &str) {
        if self.pick(4) != 0 {
            self.expire();
        }
        self.say(format!("a pass of {project}"));
        let out = self
            .served
            .trial
            .command("dispatch", &self.root(project))
            .output()
            .unwrap();
        let quiet = self.quiet();
        self.reported(out, true, quiet);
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
        self.stopped += 1;
        let name = format!("stop-{}", self.stopped);
        let before: Vec<_> = self
            .decisions
            .iter()
            .map(|d| (d.attempts, d.found))
            .collect();
        let (path, pause) = self.served.trial.paused_host_in(&name, STOPS[stop].1);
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
                return self.reported(out, true, false);
            }
            assert!(start.elapsed().as_secs() < 120, "The host did not stop");
            thread::sleep(Duration::from_millis(10));
        }
        self.say(format!("a pass of {project} stops {}", STOPS[stop].0));
        self.look();
        // Which accepted answer it has in hand, as the provider tells it.
        let has = |i: &usize| {
            let (now, then) = (&self.decisions[*i], before[*i]);
            stop == 2 && now.attempts > then.0 && now.case() == "good"
                || stop == 4 && now.found > then.1
        };
        let holds = (0..before.len()).filter(has).collect();
        self.sleepers.push(Sleeper {
            child,
            pause,
            stop,
            install: self.installs,
            holds,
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
        sleeper.pause.open();
        let out = sleeper.child.wait_with_output().unwrap();
        self.look();
        // It had an answer that nobody else has seen. If the record did not take
        // it, the review has to, whatever became of the delivery and the queue.
        let mut late = false;
        for at in &sleeper.holds {
            let decision = &mut self.decisions[*at];
            decision.owed |= decision.closed && !decision.settled && !decision.shown;
            late |= decision.owed;
        }
        self.count("an answer after the closure", late);
        // It may fail only if its queue is gone.
        self.reported(out, sleeper.install == self.installs, false);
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
        let done = done["cancelled"] == true;
        self.say(format!(
            "an operator closes {}: {done}",
            self.decisions[at].order
        ));
        if done {
            let decision = &mut self.decisions[at];
            decision.closed = true;
            decision.owed = false;
            decision.unread = false;
            decision.escalated = false;
            let asks = decision.held && self.records[&decision.key]["value"]["stage"] == "Pending";
            let asleep = self.sleepers.iter().any(|s| s.holds.contains(&at));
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
        let (renew, given) = if self.also(4) {
            (true, false)
        } else {
            (renew, given)
        };
        let review = self.also(2);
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
            foreign && (d.unread || d.closed || d.attempts > 0 && !d.settled || seen && d.waits())
        };
        let left: Vec<_> = (0..self.decisions.len())
            .filter(|i| unread(&self.decisions[*i]))
            .collect();
        let review = review && !left.is_empty();
        let lost = !left.is_empty()
            || self.decisions.iter().any(Decision::open)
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
            // The next queue has other tickets for what was never sent.
            for decision in self.decisions.iter_mut().filter(|d| d.waits()) {
                decision.ticket = None;
            }
            self.queue = project;
            self.installs += 1;
        } else {
            self.served.trial.dispatch_key = former;
            self.count("refused to install", true);
            let same = self.queue == project && !renew;
            // Nothing is refused without a reason.
            let unclear = !self.quiet()
                || self
                    .decisions
                    .iter()
                    .any(|d| d.escalated || (d.attempts > 0 && !d.settled && !d.closed));
            assert!(
                same || (lost || unclear) && !review,
                "An installation was refused for nothing"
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
        }
        self.count("left to a person unread", true);
    }

    // ---- What must hold ----

    /// Read a pass. Its review has to name every delivery that needs a person.
    fn reported(&mut self, out: Output, must: bool, complete: bool) {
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
                    r["key"].as_str().unwrap(),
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
        for entry in &review {
            let ticket = entry["ticket"].as_str().unwrap();
            let Some(decision) = self
                .decisions
                .iter_mut()
                .find(|d| d.ticket.as_deref() == Some(ticket))
            else {
                panic!("The review names a request that the provider never saw: {entry}");
            };
            assert_eq!(entry["key"], decision.key.as_str(), "{entry}");
            // Closed stays closed. Only an answer that nobody has seen brings it back.
            assert!(
                !decision.closed || decision.owed || decision.unread,
                "A closed delivery is back: {entry}"
            );
            decision.shown |= entry.get("answer").is_some();
            decision.escalated = entry["state"] == "escalated";
        }
        // Every answer arrives.
        if complete {
            for decision in self.decisions.iter().filter(|d| d.open()) {
                assert!(
                    review
                        .iter()
                        .any(|r| r["ticket"].as_str() == decision.ticket.as_deref()),
                    "Nobody hears of {decision:?}"
                );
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
            decision.found = count("found");
        }
        for (key, last) in self.records.clone() {
            let record = self.served.get(&key);
            if record == last {
                continue;
            }
            // Only an answer to the decision that a record holds changes it.
            let at = self.decisions.iter().rposition(|d| d.key == key && d.held);
            let decision = &mut self.decisions[at.expect("A record changed that asks for nothing")];
            let value = &record["value"];
            assert!(
                decision.attempts == 1 && value["order"] == decision.order.as_str(),
                "{record} {decision:?}"
            );
            match value["stage"].as_str().unwrap() {
                "Unknown" => assert!(!decision.settled, "{record}"),
                "Confirmed" => {
                    assert!(
                        decision.charged && value["reference"] == format!("ch_{}", decision.order),
                        "{record}"
                    );
                    decision.settled = true;
                }
                "Failed" => {
                    assert_eq!(decision.case(), "declined", "{record}");
                    decision.settled = true;
                }
                _ => panic!("The queue wrote {record}"),
            }
            self.records.insert(key, record);
        }
    }

    /// Choose among what can happen now. A choice by chance alone hardly ever
    /// closes something or changes the queue: 24 stories of it found nothing in
    /// a queue that broke two promises.
    fn step(&mut self) {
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
                .any(|i| !self.decisions[*i].settled && !self.decisions[*i].closed)
        });
        let busy = any(&|d| d.held && !d.settled);
        let choices: [(usize, fn(&mut Self)); 12] = [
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

    /// Everything wakes, a person closes what is open, and the first project
    /// comes back. Whatever still waits then has to be sent.
    fn end(&mut self) {
        self.say("the end");
        while !self.sleepers.is_empty() {
            self.wake();
        }
        for _ in 0..3 {
            self.deadline();
            let project = self.queue;
            self.pass(project);
            for at in 0..self.decisions.len() {
                if self.decisions[at].escalated && !self.decisions[at].closed
                    || self.decisions[at].owed
                    || self.decisions[at].unread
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
            if decision.held && !decision.closed && decision.case() != "unrecorded" {
                assert!(decision.settled, "Nobody settled {decision:?}");
            }
        }
    }
}

fn story(seed: u64, steps: usize) -> Result<BTreeMap<&'static str, usize>, String> {
    let mut world = World::new(seed);
    let run = catch_unwind(AssertUnwindSafe(|| {
        world.decide();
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

#[test]
fn the_queue_keeps_its_promises_in_any_order() {
    let seeds = std::env::var("AIV_PROMISES").unwrap_or("1..4,102,103,1001..1006".into());
    let steps = std::env::var("AIV_PROMISES_STEPS").map_or(20, |n| n.parse().unwrap());
    let seeds: Vec<u64> = seeds
        .split(',')
        .flat_map(|part| {
            let (first, last) = part.split_once("..").unwrap_or((part, part));
            first.parse().unwrap()..=last.parse().unwrap()
        })
        .collect();
    // The first broken promise is enough to read. Begin no story after it.
    let all = std::env::var_os("AIV_PROMISES_ALL").is_some();
    let (next, failed) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                while let Some(seed) = seeds.get(next.fetch_add(1, Ordering::Relaxed)) {
                    match story(*seed, steps) {
                        Ok(reached) => println!("seed {seed}: {reached:?}"),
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
}
