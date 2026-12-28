//! Services that run one program on databases which are copies of each other but for one datum.
//! Whoever may not read that datum sends all of them the same requests, and every answer has to be
//! the same. `aivk walk` finds what a program gives away. This finds what the host does.
//!
//! What happens in a program stands in two/NAME.json. `fill` is what its people do at first. Each of
//! `data` has what they do in `one` database, what in the `other`, which askers may read the
//! difference, and where somebody sees it. `then` comes after that everywhere, and `asks` are the
//! changes that everybody tries. A step has the person, the method, the address, the body, a name
//! for the key of the new record, and how often it happens, with {n} for the number of the time.
mod twin;

use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, thread,
    time::{Duration, Instant},
};
use twin::{Twin, World, content, forms, read, sent, status};

/// Nobody, somebody whose token is no good, the owner of another record, a member and an editor.
/// Whoever may see more comes later, because they could show it to the others.
const ASKERS: [&str; 5] = ["", "tim", "oto", "mia", "eve"];
const MISSING: &str = "00000000000000000000000000000000";

/// The differences that the host has today: the datum, the plan in which each one shows, and what
/// differs. Whoever closes one takes its line away.
type Known = (&'static str, &'static str, fn(&[String; 2]) -> bool);
const KNOWN: [Known; 4] = [
    // Every change counts, so whoever reads one field of a record sees that another one changed, and
    // an editor with the number from before is refused.
    ("one more change of a field that only", "desk", |answers| same(answers, "\"version\":", &[',', '}']) || answers.each_ref().map(|one| status(one)) == [200, 403]),
    // Whoever still has the cookie of a session learns that somebody took its token away. To a form
    // on a page for everybody the answer is that it is out of date, and not that they have to sign in.
    ("whether a token was good once", "shop", |answers| [[401, 409], [401, 404]].contains(&answers.each_ref().map(|one| status(one)))),
    // The answer is the same, and the log of the operator has one more line.
    ("whether a token was good once", "desk", |answers| same(answers, "\n{\"event\":\"transaction\"", &['\n'])),
    // The guide says so (trust-and-known-limits.md): two records in the same one have two names.
    ("a name that is taken or free", "diary", |answers| answers.each_ref().map(|one| status(one)) == [200, 403]),
];

/// Whether two answers differ only in what stands between these words and the end of it.
fn same(answers: &[String; 2], words: &str, end: &[char]) -> bool {
    let [one, other] = answers.each_ref().map(|text| {
        let mut parts = text.split(words);
        let first = parts.next().unwrap().to_owned();
        parts.fold(first, |done, part| done + part.find(end).map_or("", |at| &part[at..]))
    });
    one == other
}

/// One difference: the datum, who asked for what, and the two answers.
struct Found {
    what: String,
    who: &'static str,
    asked: String,
    answers: [String; 2],
}

impl std::fmt::Display for Found {
    /// The first place in which the answers differ, with a little around it.
    fn fmt(&self, to: &mut std::fmt::Formatter) -> std::fmt::Result {
        let [one, other] = &self.answers;
        let from = one.bytes().zip(other.bytes()).take_while(|(a, b)| a == b).count();
        let near = |text: &String| {
            let bytes = &text.as_bytes()[from.saturating_sub(60)..(from + 100).min(text.len())];
            String::from_utf8_lossy(bytes).replace('\n', " ⏎ ")
        };
        let asked: String = self.asked.chars().take(200).collect();
        write!(to, "{} · {} · {asked}\n   one    {}\n   other  {}", self.what, named(self.who), near(one), near(other))
    }
}

fn named(who: &str) -> &str {
    if who.is_empty() { "nobody" } else { who }
}

/// What differs in one service from the first one, and who may read that.
struct Datum {
    what: String,
    seen_by: Vec<String>,
    /// Something was stored in one of both alone, so from there on they are two other services.
    apart: bool,
}

/// How often PostgreSQL got each statement, and how many rows it gave.
type Spent = BTreeMap<i64, [i64; 2]>;

/// The copies of a world, one for each datum, and what the askers found out.
struct Trial {
    world: World,
    twins: Vec<Twin>,
    data: Vec<Datum>,
    found: Vec<Found>,
    count: usize,
    /// How often each asker got each status from the first service.
    heard: BTreeMap<(&'static str, u16), usize>,
    spent: Vec<Spent>,
    /// Where the statements differ: the datum, the asker, the statement and the numbers in both,
    /// with how often that was and the first request.
    logged: BTreeMap<(String, &'static str, i64, [[i64; 2]; 2]), (usize, String)>,
}

impl Trial {
    /// `only` leaves out every other datum. `program` is the name of a compiled host.
    fn new(mut world: World, program: &str, only: Option<&str>) -> Self {
        let mut data = vec![json!({"what":"nothing"})];
        data.extend(world.plan["data"].as_array().unwrap().iter().cloned());
        data.push(json!({"what":"whether a person exists","other":[["operator","add","pia"]]}));
        data.push(json!({"what":"whether a token was good once","other":[["operator","add","tim"],["tim","SIGN IN"],["operator","remove","tim"]]}));
        data.retain(|datum| only.is_none_or(|only| datum["what"] == only));
        let base = world.dbs[0].clone();
        let services = (0..=data.len()).map(|at| {
            let db = format!("{base}_{program}{at}");
            world.app.space.admin.batch_execute(&format!("CREATE DATABASE {db} TEMPLATE {base}")).unwrap();
            world.dbs.push(db.clone());
            if let Some(file) = world.files.get(&base).cloned() {
                world.files.insert(db.clone(), file);
                world.activate(&db);
            }
            (world.again(program, &db), db)
        }).collect();
        let mut twins = world.twins(services);
        for (at, twin) in twins.iter_mut().enumerate() {
            for (n, datum) in data.iter().enumerate() {
                world.does(twin, &format!("d{n}"), &datum[if at == n + 1 { "other" } else { "one" }]);
            }
            let then = world.plan["then"].clone();
            world.does(twin, "then", &then);
        }
        for (at, datum) in data.iter().enumerate().filter(|(_, datum)| datum.get("seen").is_some()) {
            // A later step can take the difference away again, and then nobody would find it.
            let line = format!("GET {}", world.filled(datum["seen"][1].as_str().unwrap()));
            let [one, other] = [0, at + 1].map(|at| twins[at].call(datum["seen"][0].as_str().unwrap(), &line, &Value::Null));
            assert!(one != other && other.0 == 200, "{} · {line} · {one:?} {other:?}", datum["what"]);
        }
        // Whoever kept the cookie of a session that is over sends it to all of them.
        let old = twins.iter().find_map(|twin| twin.cookies.get(&("tim".into(), "session")).cloned());
        for twin in &mut twins {
            twin.cookies.extend(old.clone().map(|old| (("tim".into(), "session"), old)));
        }
        let data = data.iter().map(|datum| Datum {
            what: datum["what"].as_str().unwrap().into(),
            seen_by: datum["seen_by"].as_array().into_iter().flatten().map(|name| name.as_str().unwrap().into()).collect(),
            apart: false,
        }).collect();
        let spent = vec![Spent::new(); twins.len()];
        let mut trial = Self { world, twins, data, found: Vec::new(), count: 0, heard: BTreeMap::new(), spent, logged: BTreeMap::new() };
        trial.statements();
        trial
    }

    /// Send the same request to every service, `times` at once, and compare what comes back.
    fn ask(&mut self, who: &'static str, asked: &str, times: usize, text: impl Fn(usize, &Twin) -> String) -> Vec<String> {
        self.count += 1;
        for twin in &mut self.twins {
            twin.lines();
        }
        let open: Vec<Vec<_>> = self.twins.iter().enumerate().map(|(at, twin)| {
            let text = text(at, twin);
            (0..times).map(|_| sent(&twin.address, &text)).collect()
        }).collect();
        let answers: Vec<Vec<_>> = open.into_iter().map(|all| all.into_iter().map(read).collect()).collect();
        // Only a request that the listener refuses has no line.
        let (mut lines, end) = (vec![Vec::new(); self.twins.len()], Instant::now() + Duration::from_millis(100));
        while {
            lines.iter_mut().zip(&mut self.twins).for_each(|(own, twin)| own.extend(twin.lines()));
            let ended = |own: &Vec<String>| own.iter().filter(|line| line.contains("\"event\":\"http\"")).count() >= times;
            !lines.iter().all(ended) && Instant::now() < end
        } {
            thread::sleep(Duration::from_millis(1));
        }
        let plain: Vec<_> = answers.iter().zip(&mut lines).zip(&mut self.twins).map(|((answers, lines), twin)| {
            let mut all: Vec<_> = answers.iter().map(|answer| twin.plain(answer)).collect();
            // Of two at once either can be the first.
            all.sort();
            lines.sort();
            format!("{}\n{}", all.join("\n\n"), lines.join("\n"))
        }).collect();
        let spent = self.statements();
        for (at, datum) in self.data.iter_mut().enumerate() {
            if datum.apart || datum.seen_by.iter().any(|name| name == who) {
                continue;
            }
            for id in spent[0].keys().chain(spent[at + 1].keys()).collect::<BTreeSet<_>>() {
                let both = [0, at + 1].map(|at| spent[at].get(id).copied().unwrap_or_default());
                if both[0] != both[1] {
                    self.logged.entry((datum.what.clone(), who, *id, both)).or_insert_with(|| (0, asked.to_owned())).0 += 1;
                }
            }
            if plain[0] != plain[at + 1] {
                let stored = [0, at + 1].map(|at| [200, 303].contains(&status(&plain[at])));
                datum.apart = stored[0] != stored[1] && !asked.contains("GET");
                let answers = [plain[0].clone(), plain[at + 1].clone()];
                self.found.push(Found { what: datum.what.clone(), who, asked: asked.to_owned(), answers });
            }
        }
        for answer in &answers[0] {
            *self.heard.entry((who, status(answer))).or_default() += 1;
        }
        answers.into_iter().map(|mut all| all.swap_remove(0)).collect()
    }

    /// What each database did since the last time. Without the extension it says nothing.
    fn statements(&mut self) -> Vec<Spent> {
        let sql = "SELECT d.datname::text, s.queryid, s.calls, s.rows FROM pg_stat_statements(false) AS s JOIN pg_database AS d ON d.oid = s.dbid WHERE s.userid = $1::text::regrole";
        let role = self.world.app.space.role();
        let mut now = vec![Spent::new(); self.twins.len()];
        for row in self.world.app.space.admin.query(sql, &[&role]).unwrap_or_default() {
            let db: String = row.get(0);
            if let Some(at) = self.twins.iter().position(|twin| twin.db == db) {
                now[at].insert(row.get(1), [row.get(2), row.get(3)]);
            }
        }
        let before = std::mem::replace(&mut self.spent, now);
        let since = |(now, before): (&Spent, Spent)| {
            let own = now.iter().map(|(id, [calls, rows])| (*id, before.get(id).map_or([*calls, *rows], |[a, b]| [calls - a, rows - b])));
            own.filter(|(_, own)| *own != [0, 0]).collect()
        };
        self.spent.iter().zip(before).map(since).collect()
    }

    fn json(&mut self, who: &'static str, line: &str, times: usize, body: &Value) -> Vec<String> {
        let asked = if body.is_null() { line.to_owned() } else { format!("{line} {body}") };
        self.ask(who, &asked, times, |_, twin| twin.program(who, line, body))
    }

    fn page(&mut self, who: &'static str, line: &str, times: usize, more: &str, form: &str) -> Vec<String> {
        let asked = format!("page {line} {}{form}", more.replace("\r\n", " "));
        self.ask(who, &asked, times, |_, twin| twin.browser(who, line, more, form))
    }

    /// A list to its end, one part after the other. It gives the first part.
    fn list(&mut self, who: &'static str, path: &str, browser: bool) -> Vec<String> {
        let (mut first, mut next) = (None, vec![String::new(); self.twins.len()]);
        for _ in 0..40 {
            let asked = format!("{}GET {path}{}", if browser { "page " } else { "" }, if first.is_some() { " (next)" } else { "" });
            let got = self.ask(who, &asked, 1, |at, twin| {
                let line = format!("GET {path}{}", next[at]);
                if browser { twin.browser(who, &line, "", "") } else { twin.program(who, &line, &Value::Null) }
            });
            next = got.iter().map(|answer| {
                let place = match browser {
                    true => answer.split("<a href=\"").skip(1).find_map(|link| Some(link.split('"').next()?.split_once("?after=")?.1.to_owned())),
                    false => content(answer)["next"].as_str().map(str::to_owned),
                };
                place.map_or(String::new(), |place| format!("{}after={place}", if path.contains('?') { '&' } else { '?' }))
            }).collect();
            let first = first.get_or_insert(got);
            if next[0].is_empty() {
                return std::mem::take(first);
            }
        }
        panic!("{path} never ends");
    }

    /// Each kind of record with its address and the kind in which it lies.
    fn kinds(&self) -> Vec<[String; 3]> {
        let about = &self.world.about;
        let one = || vec![json!({"address":about["web"]["base"],"kind":about["entry"]})];
        let all = about["records"]["kinds"].as_array().cloned().unwrap_or_else(one);
        all.iter().map(|kind| [&kind["kind"], &kind["address"], &kind["within"]["kind"]].map(|word| word.as_str().unwrap_or_default().to_owned())).collect()
    }

    /// The keys that the test knows of this kind, or of all, and one that no record has.
    fn keys(&self, kind: &str) -> Vec<String> {
        let own = self.world.names.iter().filter(|(name, _)| name.starts_with(kind));
        own.map(|(_, key)| key.clone()).chain([MISSING.to_owned()]).collect()
    }

    fn everything(&mut self, who: &'static str) {
        for twin in &mut self.twins {
            // Nobody compares a place with one that somebody else has got.
            twin.places.clear();
        }
        self.enters(who);
        let kinds = self.kinds();
        for [kind, base, above] in &kinds {
            let mut places = vec![String::new()];
            if !above.is_empty() {
                places.extend(self.keys(&format!("{above}/")).iter().map(|key| format!("within={key}&")));
            }
            for place in &places {
                for more in ["", "limit=1", "limit=1&public=true"] {
                    self.list(who, format!("{base}?{place}{more}").trim_end_matches(['?', '&']), false);
                }
            }
            for key in self.keys(&format!("{kind}/")) {
                for line in ["GET", "HEAD", "DELETE"] {
                    self.json(who, &format!("{line} {base}/{key}"), 1, &Value::Null);
                }
                self.json(who, &format!("GET {base}/{key}/nothing"), 1, &Value::Null);
                for (person, role) in [("pia", "member"), ("pia", "none"), ("pia", "editor"), ("zoe", "member")] {
                    self.json(who, &format!("POST {base}/{key}/people"), 1, &json!({"person":person,"role":role}));
                }
                self.json(who, &format!("GET {base}/{key}/people"), 1, &Value::Null);
            }
        }
        for ask in self.world.plan["asks"].as_array().unwrap().clone() {
            let mut all = vec![self.world.filled(&format!("{} {}\n{}", ask[0].as_str().unwrap(), ask[1].as_str().unwrap(), ask[2]))];
            for [kind, ..] in &kinds {
                let (mark, keys) = (format!("{{{kind}}}"), self.keys(&format!("{kind}/")));
                if all[0].contains(&mark) {
                    all = all.iter().flat_map(|text| keys.iter().map(|key| text.replace(&mark, key))).collect();
                }
            }
            for text in all {
                let (line, body) = text.split_once('\n').unwrap();
                self.changes(who, line, &serde_json::from_str(body).unwrap());
            }
        }
        self.pages(who);
        self.refused(who, &kinds[0][1]);
        // The second time the cookie is one of a session that has ended.
        for _ in 0..2 {
            self.page(who, "POST /aiv/session/end", 1, "", "Back=/");
        }
    }

    /// A change with another version than the one that is there, then a good one, the same once
    /// more, and another one twice at once. Whatever has no value and no input is sent twice.
    fn changes(&mut self, who: &'static str, line: &str, body: &Value) {
        if body.get("value").is_none() && body.get("input").is_none() {
            for _ in 0..2 {
                self.json(who, line, 1, body);
            }
            return;
        }
        let path = line.split(' ').nth(1).unwrap();
        let record = path.matches('/').count() > 1;
        let own = |me: &mut Self, more: u64| {
            let mut body = body.clone();
            body.as_object_mut().unwrap().retain(|_, value| !value.is_null());
            body["id"] = json!(format!("r{}", me.count));
            if record {
                body["version"] = json!(me.twins[0].version(who, path) + more);
                // Only the first service was asked, so nobody compares that.
                me.statements();
            }
            body
        };
        if record {
            let wrong = own(self, 7);
            self.json(who, line, 1, &wrong);
        }
        let good = own(self, 0);
        for _ in 0..2 {
            self.json(who, line, 1, &good);
        }
        let both = own(self, 0);
        self.json(who, line, 2, &both);
    }

    /// Give the token, as the form to sign in does.
    fn enters(&mut self, who: &'static str) {
        let got = self.page(who, "POST /aiv/session", 1, "", &format!("token={}", super::service::token(who)));
        self.keep(who, &got);
    }

    fn keep(&mut self, who: &'static str, got: &[String]) {
        for (twin, answer) in self.twins.iter_mut().zip(got) {
            twin.keep(who, answer);
        }
    }

    /// Each address of a page with every key and name that the test knows, and everything that
    /// stands on it.
    fn pages(&mut self, who: &'static str) {
        for page in self.world.about["pages"]["pages"].as_array().cloned().unwrap_or_default() {
            let address = page["address"].as_str().unwrap().split('?').next().unwrap();
            let mut all = vec![address.to_owned()];
            if let Some((before, rest)) = address.split_once('{') {
                let (field, after) = rest.split_once('}').unwrap();
                let names = self.world.plan["names"].as_array().into_iter().flatten().map(|name| name.as_str().unwrap().to_owned());
                let values: Vec<_> = if field == "key" { self.keys("") } else { names.collect() };
                all = values.iter().map(|value| format!("{before}{value}{after}")).collect();
            }
            for (at, path) in all.iter().enumerate() {
                self.shown(who, path);
                if at == 0 {
                    self.page(who, &format!("GET {path}"), 1, "Accept-Encoding: gzip, deflate, br, zstd\r\n", "");
                    self.page(who, &format!("HEAD {path}"), 1, "Connection: close\r\n", "");
                    self.page(who, &format!("GET {path}?after=nothing"), 1, "", "");
                }
            }
        }
    }

    /// The next parts of a list on a page, whether it has changed, and its forms.
    fn shown(&mut self, who: &'static str, path: &str) {
        let line = &format!("GET {path}");
        let got = self.list(who, path, true);
        let tag = |at: usize| got[at].lines().find_map(|line| line.strip_prefix("ETag: ")).unwrap_or("none");
        self.ask(who, &format!("page {line} again"), 1, |at, twin| twin.browser(who, line, &format!("If-None-Match: {}\r\n", tag(at)), ""));
        // Whoever does not get a form sends the one of the owner. All services have the same key, so
        // the form of one is good in the others, and a new record has the same key everywhere.
        let theirs: BTreeMap<_, _> = self.twins.iter().rev().flat_map(|twin| forms(&read(sent(&twin.address, &twin.browser("ada", line, "", ""))), "7")).collect();
        self.statements();
        let own: Vec<_> = forms(&got[0], "").into_iter().map(|(act, _)| act).collect();
        for (_, form) in theirs.iter().filter(|(act, _)| !own.contains(act)) {
            self.page(who, &format!("POST {path}"), 1, "", form);
        }
        for act in &own {
            let typed = self.count.to_string();
            for (what, times) in [("with another version", 1), ("as it is", 1), ("filled", 1), ("twice at once", 2)] {
                let page = self.page(who, line, 1, "", "").swap_remove(0);
                let form = forms(&page, if what == "as it is" { "" } else { &typed }).into_iter().find(|(name, _)| name == act);
                // After the first time a page can offer something else.
                let Some((_, form)) = form else { break };
                let form = if what == "with another version" { form.replace("Version=", "Version=7") } else { form };
                let post = |me: &mut Self| me.page(who, &format!("POST {path}"), times, "", &form);
                let got = post(self);
                if what == "filled" {
                    post(self);
                }
                // The page after it says what happened, once.
                self.keep(who, &got);
                if let Some(place) = got[0].lines().find_map(|line| line.strip_prefix("Location: ").map(str::to_owned)) {
                    let after = self.page(who, &format!("GET {place}"), 1, "", "");
                    self.keep(who, &after);
                }
            }
        }
    }

    /// Requests that are wrong whatever is there.
    fn refused(&mut self, who: &'static str, base: &str) {
        let long = "a".repeat(9000);
        for path in ["/nothing".into(), "/nothing/7/".into(), format!("{base}/bad%20key"), format!("{base}?limit=0"), format!("{base}?after=nothing"), format!("{base}/{long}")] {
            self.json(who, &format!("GET {path}"), 1, &Value::Null);
            self.page(who, &format!("GET {path}"), 1, "", "");
        }
        let many: String = (0..40).map(|at| format!("X-{at}: 1\r\n")).collect();
        for more in [&format!("X-Long: {long}\r\n"), &many, "Content-Length: 9999999\r\n", "Transfer-Encoding: chunked\r\n"] {
            self.page(who, &format!("GET {base}"), 1, more, "");
        }
        self.json(who, &format!("PUT {base}/{MISSING}"), 1, &json!("no record"));
        self.ask(who, "a link on another site", 1, |_, twin| twin.browser(who, &format!("GET {base}"), "", "").replace("same-origin", "cross-site"));
    }
}

fn plan(name: &str) -> Value {
    let text = fs::read_to_string(format!("tests/people_postgres/two/{name}.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// Everybody asks everything, and nobody hears about a datum that they may not read.
fn compared(name: &str, source: &str, plan: Value) {
    let start = Instant::now();
    let mut trial = Trial::new(World::new(source, plan), "kept", None);
    let ready = start.elapsed();
    trial.enters("ada");
    for who in ASKERS {
        trial.everything(who);
    }
    println!("{name}: {} services, {} requests to each. Ready after {ready:.1?}, done after {:.1?}\n{:?}", trial.twins.len(), trial.count, start.elapsed(), trial.heard);
    // What was taken out counts nothing: each of its letters takes many values. The first two of a
    // sealed value have the number of its key.
    for (_, size) in twin::RANDOM {
        let all: BTreeSet<_> = trial.twins.iter().filter_map(|twin| twin.random.get(&size)).flatten().collect();
        for at in 2..if all.len() < 20 { 0 } else { size } {
            let values: BTreeSet<_> = all.iter().map(|text| text.as_bytes()[at]).collect();
            assert!(values.len() > 5, "letter {at} of {size} has only {values:?}");
        }
    }
    let mut known = [0; KNOWN.len()];
    let (old, new): (Vec<_>, Vec<_>) = trial.found.iter().partition(|found| {
        let own = KNOWN.iter().position(|(datum, _, differs)| found.what.starts_with(datum) && differs(&found.answers));
        own.inspect(|at| known[*at] += 1).is_some()
    });
    println!("{known:?} differences are known{}", old.first().map_or(String::new(), |found| format!(", such as {found}")));
    new.iter().for_each(|found| println!("{found}"));
    // What a copy of the log of PostgreSQL would say. Nobody who asks gets that, so it has no verdict.
    for ((what, who, id, [one, other]), (times, asked)) in &trial.logged {
        let sql = "SELECT regexp_replace(query, '\\s+', ' ', 'g') FROM pg_stat_statements WHERE queryid = $1 AND userid = $2::text::regrole LIMIT 1";
        let space = &mut trial.world.app.space;
        let role = space.role();
        let text: String = space.admin.query_one(sql, &[id, &role]).unwrap().get(0);
        let text = text.replace(&format!("aiv_tx_{}.", space.ns), "");
        println!("PostgreSQL · {what} · {} · {times} times, as {asked:.200}\n   calls and rows {one:?} and {other:?} of … {}", named(who), &text[text.len().saturating_sub(150)..]);
    }
    assert!(new.is_empty(), "{} differences", new.len());
    for ((datum, plan, _), times) in KNOWN.iter().zip(known) {
        assert!(*plan != name || times > 0, "Take this line away: {datum}");
    }
}

/// Leaks that somebody could build into the host: the datum that gives each away, who sees it, the
/// words that show it, and the lines of the source with what stands in their place.
type Leak = (&'static str, &'static str, &'static str, &'static [(&'static str, &'static str)]);
const LEAKS: [Leak; 4] = [
    // Another word for a refusal, if there is something to refuse.
    ("an order that is there or not", "oto", "forbidden", &[
        ("#{Name := Record} -> gate_require(people_reads(Record)), Record;", "#{Name := Record} -> people_reads(Record) orelse throw(aiv_hidden), Record;"),
        ("throw:aiv_invalid -> gate_refusal(State,invalid);", "throw:aiv_hidden -> {403,#{<<\"error\">> => <<\"forbidden\">>},State,denied}; throw:aiv_invalid -> gate_refusal(State,invalid);"),
    ]),
    // A count in a header.
    ("how many orders lie between two others", "oto", "X-Rows: ", &[
        ("{Page, Next} = people_page(Rows, Limit, fun([Own, Seq | _])", "put(rows, case Rows of [[_, nil | _] | _] -> 0; [[_, Passed | _] | _] -> Passed end), {Page, Next} = people_page(Rows, Limit, fun([Own, Seq | _])"),
        ("[<<\"Cache-Control: no-store\\r\\n\">>, Extra]", "[<<\"Cache-Control: no-store\\r\\nX-Rows: \">>, integer_to_binary(case get(rows) of undefined -> 0; N -> N end), <<\"\\r\\n\">>, Extra]"),
    ]),
    // A `next` that says how many hidden rows were passed.
    ("how many orders lie between two others", "oto", "\"next\":\"", &[
        ("base64:encode(seal_same(Seal, <<\"position\">>, Bound, Bytes), #{mode => urlsafe, padding => false}).",
         "<<(base64:encode(seal_same(Seal, <<\"position\">>, Bound, Bytes), #{mode => urlsafe, padding => false}))/binary, \"-\", (integer_to_binary(binary:last(Bytes)))/binary>>."),
    ]),
    // M2 of docs/research/escapes.md: a list with nothing in it and more behind it.
    ("how many orders lie between two others", "mia", "\"items\":[],\"next\":\"", &[
        ("<<In/binary, \" AND h.has\">>", "<<In/binary, \" AND (h.has OR true)\">>"),
    ]),
];

/// The comparison finds a leak in the host, and not only a host without one good.
#[test]
#[ignore = "just two-check runs it"]
fn a_leak_in_the_host_is_found() {
    let mut world = World::new("shop", plan("shop"));
    for (at, (what, who, words, lines)) in LEAKS.into_iter().enumerate() {
        let name = format!("leak{at}");
        drop(world.compiled(&name, lines));
        let mut trial = Trial::new(world, &name, Some(what));
        trial.everything(who);
        let mut shown = trial.found.iter().filter(|found| found.answers.iter().any(|answer| answer.contains(words)));
        println!("{}", shown.next().unwrap_or_else(|| panic!("nobody saw {words}")));
        world = trial.world;
    }
}

#[test]
#[ignore = "just two-check runs it"]
fn desk() {
    compared("desk", "desk", plan("desk"));
}

#[test]
#[ignore = "just two-check runs it"]
fn shop() {
    compared("shop", "shop", plan("shop"));
}

#[test]
#[ignore = "just two-check runs it"]
fn wiki() {
    compared("wiki", "wiki", plan("wiki"));
}

/// Visitors see what is published, and nothing of a draft.
#[test]
#[ignore = "just two-check runs it"]
fn blog() {
    compared("blog", "blog", plan("blog"));
}

/// A wiki in which everybody writes pages that nobody else reads.
#[test]
#[ignore = "just two-check runs it"]
fn diary() {
    compared("diary", "wiki", plan("diary"));
}

/// Its people stand in a file of the operator, and it has no pages.
#[test]
#[ignore = "just two-check runs it"]
fn feed() {
    compared("feed", "feed", plan("feed"));
}

/// The same for programs that are no examples: AIV_TEST_PLAN names a file with what happens in
/// them, and AIV_TEST_PROGRAMS their folders, with a colon between them.
#[test]
#[ignore = "just two-check runs it"]
fn others() {
    let Ok(programs) = std::env::var("AIV_TEST_PROGRAMS") else { return };
    let plan: Value = serde_json::from_str(&fs::read_to_string(std::env::var("AIV_TEST_PLAN").unwrap()).unwrap()).unwrap();
    for program in programs.split(':') {
        compared(program, program, plan.clone());
    }
}

/// How long an answer takes with the one datum and with the other. It says numbers and judges
/// nothing, and beside other work they mean little. `nothing` says how much is chance.
#[test]
#[ignore = "just two-bench runs it, on a quiet machine"]
fn times() {
    let mut long = plan("wiki");
    long["data"][0]["other"][0][3]["value"]["text"] = "word ".repeat(60_000).into();
    let share = |role: &str| json!({"person":"pia","role":role});
    let shop = [
        ("nothing", "mia", "GET /orders/{order/zoe}", Value::Null),
        ("an order that is there or not", "mia", "GET /orders/{order/zoe}", Value::Null),
        ("an order that is there or not", "mia", "POST /orders/{order/zoe}/people", share("none")),
        ("an order that is there or not", "mia", "page /order/{order/zoe}/", Value::Null),
        ("a cart that is there or not", "mia", "POST /orders", json!({"id":"time","input":{"cart":"{cart/ada}"}})),
        ("how many orders lie between two others", "oto", "GET /orders?limit=1", Value::Null),
        ("a field that only the staff reads", "mia", "GET /products/{product/green}", Value::Null),
        ("a role of somebody else", "mia", "GET /shops/main", Value::Null),
        ("an old version", "mia", "GET /products/{product/red}", Value::Null),
        ("whether a person exists", "oto", "POST /shops/other/people", share("member")),
        ("whether a token was good once", "tim", "GET /shops/main", Value::Null),
        ("whether a token was good once", "tim", "page /cart/", Value::Null),
        ("nothing", "mia", "GET /shops/main", Value::Null),
    ];
    let wiki = ["nothing", "the text of a record of others"].map(|what| (what, "oto", "GET /articles/{article/salary}", Value::Null));
    let mut seed = 7_u64;
    for (source, plan, asks) in [("shop", plan("shop"), &shop[..]), ("wiki", long, &wiki[..])] {
        let mut trial = Trial::new(World::new(source, plan), "kept", None);
        trial.enters("mia");
        // One question after the other, so both services get as many requests and are as warm.
        for (what, who, line, body) in asks {
            let (line, body) = (trial.world.filled(line), serde_json::from_str(&trial.world.filled(&body.to_string())).unwrap());
            let other = 1 + trial.data.iter().position(|datum| datum.what == *what).unwrap();
            let mut took = [Vec::new(), Vec::new()];
            for _ in 0..3000 {
                // xorshift says which of the two is first.
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let first = (seed >> 9) as usize & 1;
                for side in [first, 1 - first] {
                    let twin = &trial.twins[side * other];
                    let text = match line.strip_prefix("page") {
                        Some(path) => twin.browser(who, &format!("GET{path}"), "", ""),
                        None => twin.program(who, &line, &body),
                    };
                    let start = Instant::now();
                    read(sent(&twin.address, &text));
                    took[side].push(start.elapsed().as_nanos() as f64 / 1000.0);
                }
            }
            let middle = |all: &[f64]| {
                let mut all = all.to_vec();
                all.sort_by(f64::total_cmp);
                all[all.len() / 2]
            };
            let [one, other] = [&took[0], &took[1]];
            let mut parts: Vec<_> = one.chunks(150).zip(other.chunks(150)).map(|(one, other)| middle(other) - middle(one)).collect();
            parts.sort_by(f64::total_cmp);
            println!("{what} · {who} · {line}\n   {:.0} and {:.0} µs, {:+.0} µs, and in 18 of 20 parts from {:+.0} to {:+.0}", middle(one), middle(other), middle(other) - middle(one), parts[1], parts[18]);
        }
    }
}
