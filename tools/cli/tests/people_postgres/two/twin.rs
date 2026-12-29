//! A service on a copy of a database, what a browser and a program send to it, and its answers
//! without what is random in them.
use super::super::{rows::Space, service::{App, hex, token}};
use crate::projects;
use postgres::{Client, NoTls};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    process::{Child, Command, Stdio},
    time::Duration,
};
use tempfile::{TempDir, tempdir};

const PEOPLE: [&str; 5] = ["ada", "eve", "mia", "oto", "zoe"];

/// What the host makes anew for each answer, or seals: what stands before it, and how long it is.
pub(super) const RANDOM: [(&str, usize); 6] = [
    ("name=\"Once\" value=\"", 32),
    ("name=\"Offer\" value=\"", 43),
    ("aiv-session-PORT=", 64),
    ("aiv-said-PORT=", 0),
    ("\"next\":\"", 67),
    ("?after=", 67),
];

const BROWSER: &str = "User-Agent: Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/160.0.0.0 Safari/537.36\r\n\
    Accept: text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8\r\nAccept-Language: en-GB,en;q=0.9\r\n\
    Upgrade-Insecure-Requests: 1\r\nSec-Fetch-Site: same-origin\r\nSec-Fetch-Mode: navigate\r\nSec-Fetch-User: ?1\r\nSec-Fetch-Dest: document\r\n";

/// A service with a database of its own.
pub(super) struct Twin {
    host: Child,
    pub(super) address: String,
    pub(super) db: String,
    told: fs::File,
    /// What the browser of each person keeps: their session, and the words about an act.
    pub(super) cookies: BTreeMap<(String, &'static str), String>,
    /// The places in lists that it gave to this asker, in their order.
    pub(super) places: Vec<String>,
    /// What was taken out of its answers, by its length.
    pub(super) random: BTreeMap<usize, BTreeSet<String>>,
}

impl Drop for Twin {
    fn drop(&mut self) {
        let _ = self.host.kill();
        let _ = self.host.wait();
    }
}

impl Twin {
    fn port(&self) -> &str {
        self.address.rsplit(':').next().unwrap()
    }

    fn request(&self, line: &str, headers: &str, body: &str) -> String {
        let size = if body.is_empty() { String::new() } else { format!("Content-Length: {}\r\n", body.len()) };
        format!("{line} HTTP/1.1\r\nHost: {}\r\n{headers}{size}\r\n{body}", self.address)
    }

    /// As a program sends it, with the token of this person.
    pub(super) fn program(&self, who: &str, line: &str, body: &Value) -> String {
        let person = if who.is_empty() { String::new() } else { format!("Authorization: Bearer {}\r\n", token(who)) };
        let headers = format!("Connection: close\r\n{person}Content-Type: application/json\r\n");
        self.request(line, &headers, &if body.is_null() { String::new() } else { body.to_string() })
    }

    /// As a browser sends it, with what it keeps of this person.
    pub(super) fn browser(&self, who: &str, line: &str, more: &str, body: &str) -> String {
        let mut headers = format!("{BROWSER}{more}");
        let kept = |kind| self.cookies.get(&(who.to_owned(), kind)).map(|text| format!("aiv-{kind}-{}={text}", self.port()));
        let kept: Vec<_> = ["session", "said"].into_iter().filter_map(kept).collect();
        if !kept.is_empty() {
            headers += &format!("Cookie: {}\r\n", kept.join("; "));
        }
        if line.starts_with("POST") {
            headers += &format!("Origin: http://{}\r\nContent-Type: application/x-www-form-urlencoded\r\n", self.address);
        }
        self.request(line, &headers, body)
    }

    /// Keep what an answer sets, as the browser of this person does.
    pub(super) fn keep(&mut self, who: &str, answer: &str) {
        for kind in ["session", "said"] {
            let Some((_, rest)) = answer.split_once(&format!("Set-Cookie: aiv-{kind}-{}=", self.port())) else { continue };
            let text = rest.split(';').next().unwrap().to_owned();
            match text.is_empty() {
                true => self.cookies.remove(&(who.to_owned(), kind)),
                false => self.cookies.insert((who.to_owned(), kind), text),
            };
        }
    }

    pub(super) fn call(&self, who: &str, line: &str, body: &Value) -> (u16, Value) {
        let answer = read(sent(&self.address, &self.program(who, line, body)));
        (status(&answer), content(&answer))
    }

    /// The version of the record in this address, or 0.
    pub(super) fn version(&self, who: &str, path: &str) -> u64 {
        let record: Vec<_> = path.split('/').take(3).collect();
        self.call(who, &format!("GET {}", record.join("/")), &Value::Null).1["version"].as_u64().unwrap_or(0)
    }

    /// An answer without what is random in it. All the rest has to be the same everywhere.
    pub(super) fn plain(&mut self, answer: &str) -> String {
        let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((answer, ""));
        // People stand in the order of their numbers, which are random in each database.
        let mut all = content(answer);
        let people = all.get_mut("items").and_then(Value::as_array_mut).filter(|all| all.iter().any(|one| one.get("person").is_some()));
        let sorted = people.map(|all| all.sort_by_key(|one| one["person"].to_string())).map(|()| all.to_string());
        let body = sorted.as_deref().unwrap_or(body);
        // Random text has another size when it is packed. The same page came unpacked before, and with
        // its text there.
        let packed = head.contains("Content-Encoding: gzip");
        let skipped = |line: &&str| !line.starts_with("Date: ") && !(packed && line.starts_with("Content-Length: ")) && !((packed || body.is_empty()) && line.starts_with("ETag: "));
        let mut text = String::new();
        for line in head.lines().filter(skipped) {
            // The tag of a page is a digest of what the person gets, so it says nothing more.
            text += if line.strip_prefix("ETag: ").is_some_and(|tag| tags(body).iter().any(|own| own == tag)) { "ETag: of this text" } else { line };
            text += "\n";
        }
        text = format!("{text}\n{}", if packed { "" } else { body }).replace(&self.address, "HOST").replace(&format!("-{}=", self.port()), "-PORT=");
        for (before, size) in RANDOM {
            let mut parts = text.split(before);
            let mut done = parts.next().unwrap().to_owned();
            for part in parts {
                let (own, rest) = part.split_at(part.find(|c: char| !c.is_ascii_alphanumeric() && !"-_".contains(c)).unwrap_or(part.len()));
                done += before;
                if size > 0 && own.len() != size {
                    done += own;
                } else {
                    self.random.entry(size).or_default().insert(own.to_owned());
                    // A place in a list is the same text each time, so count which one it is.
                    done += &match (size, self.places.iter().position(|one| one == own)) {
                        (67, Some(at)) => format!("(place {at})"),
                        (67, None) => {
                            self.places.push(own.to_owned());
                            format!("(place {})", self.places.len() - 1)
                        }
                        _ => format!("({} letters)", own.len()),
                    };
                }
                done += rest;
            }
            text = done;
        }
        text
    }

    /// What the service told its operator since the last time, without how long it took.
    pub(super) fn lines(&mut self) -> Vec<String> {
        let mut text = String::new();
        self.told.read_to_string(&mut text).unwrap();
        let own = |line: &str| {
            let Ok(mut line) = serde_json::from_str::<Value>(line) else { return line.to_owned() };
            line.as_object_mut().unwrap().remove("duration_us");
            line.to_string()
        };
        text.lines().map(own).collect()
    }
}

pub(super) fn sent(address: &str, text: &str) -> TcpStream {
    let mut socket = TcpStream::connect(address).unwrap();
    socket.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    // A service can answer and close before it has read a request that is too long.
    let _ = socket.write_all(text.as_bytes());
    socket
}

/// One whole answer. The connection of a browser stays open after it.
pub(super) fn read(mut socket: TcpStream) -> String {
    let (mut all, mut part) = (Vec::new(), [0; 65536]);
    while let Ok(1..) = socket.read(&mut part).inspect(|size| all.extend(&part[..*size])) {
        let Some(end) = all.windows(4).position(|four| four == b"\r\n\r\n") else { continue };
        let head = String::from_utf8_lossy(&all[..end]);
        let size = head.lines().find_map(|line| line.strip_prefix("Content-Length: ")?.parse::<usize>().ok());
        if all.len() >= end + 4 + size.unwrap_or(0) {
            break;
        }
    }
    String::from_utf8_lossy(&all).into_owned()
}

pub(super) fn status(answer: &str) -> u16 {
    answer.split(' ').nth(1).and_then(|code| code.parse().ok()).unwrap_or(0)
}

pub(super) fn content(answer: &str) -> Value {
    answer.split_once("\r\n\r\n").and_then(|(_, body)| serde_json::from_str(body).ok()).unwrap_or_default()
}

/// The two tags that a page with this text can have (page_given in packages/http/pages.hrl). They
/// do not cover the script.
fn tags(body: &str) -> [String; 2] {
    let start = body.find("<script type=\"module\"").unwrap_or(body.len());
    let end = body[start..].find("</script>").map_or(start, |at| start + at + 9);
    ["true", "false"].map(|state| format!("W/\"{}\"", &hex([state, &body[..start], &body[end..]].concat().as_bytes())[..32]))
}

/// The forms of a page as a browser sends them, each with the words that name its act. A field
/// that nobody has filled gets `typed`. A form with several buttons is there once for each.
pub(super) fn forms(page: &str, typed: &str) -> Vec<(String, String)> {
    let part = |tag: &str, name: &str| {
        let text = tag.split_once(&format!(" {name}=\""))?.1.split('"').next()?;
        Some(text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&"))
    };
    let mut all = Vec::new();
    for form in page.split("<form").skip(1).map(|form| form.split("</form>").next().unwrap()) {
        let (mut fields, mut buttons, mut select) = (Vec::new(), Vec::new(), None);
        for tag in form.split('<') {
            let (name, value) = (part(tag, "name"), part(tag, "value").unwrap_or_default());
            let filled = |text: &str| if text.is_empty() { typed.to_owned() } else { text.to_owned() };
            match (tag.split([' ', '>']).next().unwrap(), name) {
                ("input", Some(_)) if tag.contains("type=\"checkbox\"") && !tag.contains(" checked") => {}
                ("input", Some(name)) if tag.contains("type=\"hidden\"") => fields.push((name, value)),
                ("input", Some(name)) => fields.push((name, filled(&value))),
                ("textarea", Some(name)) => fields.push((name, filled(tag.split_once('>').unwrap().1.trim_start()))),
                ("select", name) => select = name,
                ("option", _) if select.is_some() && (tag.contains(" selected") || !form.contains(" selected")) => fields.extend(select.take().map(|name| (name, value))),
                ("button", Some(name)) => buttons.push(Some((name, value))),
                _ => {}
            }
        }
        if buttons.is_empty() {
            buttons.push(None);
        }
        for button in &buttons {
            let Some((_, act)) = fields.iter().find(|(name, _)| name == "Act") else { continue };
            let pairs: Vec<_> = fields.iter().chain(button).map(|(name, text)| format!("{name}={}", quoted(text))).collect();
            all.push((button.iter().fold(act.clone(), |act, (_, value)| format!("{act} {value}")), pairs.join("&")));
        }
    }
    all
}

fn quoted(text: &str) -> String {
    let one = |byte| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' => (byte as char).to_string(),
        byte => format!("%{byte:02X}"),
    };
    text.bytes().map(one).collect()
}

/// A program, the database in which its people have done the first things, and the copies of it.
pub(super) struct World {
    pub(super) app: App,
    pub(super) plan: Value,
    /// What the Kit says about the program.
    pub(super) about: Value,
    folder: TempDir,
    pub(super) names: BTreeMap<String, String>,
    pub(super) dbs: Vec<String>,
    /// Who has a token and a role in each database, if a file of the operator says that.
    pub(super) files: BTreeMap<String, (u32, Value)>,
}

impl Drop for World {
    fn drop(&mut self) {
        // PostgreSQL keeps the counters of 5,000 statements, also of databases that are gone.
        let _ = self.app.space.admin.execute("SELECT pg_stat_statements_reset(0, oid, 0) FROM pg_database WHERE datname = ANY($1)", &[&self.dbs]);
        for db in self.dbs.iter().rev() {
            let _ = self.app.space.admin.batch_execute(&format!("DROP DATABASE IF EXISTS {db} WITH (FORCE)"));
        }
    }
}

impl World {
    pub(super) fn new(source: &str, plan: Value) -> Self {
        let url = std::env::var("AIV_TEST_DATABASE_URL").unwrap();
        let mut admin = Client::connect(&url, NoTls).unwrap();
        let id: String = admin.query_one("SELECT substr(md5(gen_random_uuid()::text), 1, 12)", &[]).unwrap().get(0);
        let base = format!("two_{id}");
        admin.batch_execute(&format!("CREATE DATABASE {base}")).unwrap();
        let mut app = App::on(Space::at(&format!("{}/{base}", url.rsplit_once('/').unwrap().0)), source);
        // PostgreSQL copies no database to which somebody is connected.
        app.space.admin = admin;
        // The pages of the tests with people in a file.
        if plan["acting"] == true {
            projects::acting(app.project());
        }
        for form in plan["forms"].as_array().into_iter().flatten() {
            let words: Vec<_> = form.as_array().unwrap().iter().map(|word| word.as_str().unwrap()).collect();
            projects::fill(app.project(), words[0], &words[1..]);
        }
        let mut world = Self { app, plan, about: Value::Null, folder: tempdir().unwrap(), names: BTreeMap::new(), dbs: vec![base.clone()], files: BTreeMap::new() };
        // Only what gives rows counts. Without the extension this is a setting that nobody reads.
        let quiet = format!("ALTER ROLE {} SET pg_stat_statements.track_utility = off", world.app.space.role());
        world.app.space.admin.batch_execute(&quiet).unwrap();
        let deploy = &mut world.kit(&base, &["deploy"]);
        world.app.ok(deploy, None);
        // A deployment writes into the forms who learns a field, and then they have another digest.
        let out = Command::new(env!("CARGO_BIN_EXE_aivk")).args(["inspect", "--json"]).arg(world.app.project()).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        world.about = serde_json::from_slice(&out.stdout).unwrap();
        if let Some(records) = world.plan.get("records") {
            let tokens: BTreeMap<_, _> = PEOPLE.iter().map(|name| (hex(token(name).as_bytes()), *name)).collect();
            let file = json!({"namespace":world.app.space.ns,"policy":world.about["access"]["policy"],"tokens":tokens,"records":records});
            world.files.insert(base.clone(), (0, file));
            // Such a record has the name that the file gives it.
            let kind = world.about["entry"].as_str().unwrap();
            let own = ["main", "other", "hidden"].map(|key| (format!("{kind}/{key}"), key.to_owned()));
            world.names.extend(own);
        }
        world.activate(&base);
        if world.files.is_empty() {
            let add = |world: &mut Self, name: &str| world.kit(&base, &["people", "add", name]);
            let all: Vec<_> = PEOPLE.iter().map(|name| begun(add(&mut world, name), &hex(token(name).as_bytes()))).collect();
            all.into_iter().for_each(ended);
        }
        for own in world.plan["starts"].clone().as_array().into_iter().flatten() {
            let (person, record) = (own[0].as_str().unwrap(), own[1].as_str().unwrap());
            ended(begun(world.kit(&base, &["people", "own", person, record]), ""));
            world.names.insert(record.replace('=', "/"), record.split_once('=').unwrap().1.into());
        }
        // The program is compiled once, and every copy of the database gets it.
        let mut twin = world.compiled("kept", &[]);
        let fill = world.plan["fill"].clone();
        world.does(&mut twin, "fill", &fill);
        world
    }

    fn kit(&mut self, db: &str, words: &[&str]) -> Command {
        let server = self.app.space.endpoint.split('/').next().unwrap().to_owned();
        self.app.space.endpoint = format!("{server}/{db}");
        let mut command = self.app.command(words);
        if self.files.contains_key(db) {
            command.env("AIV_IDENTITY_FILE", self.folder.path().canonicalize().unwrap().join(db));
        }
        command
    }

    /// The forms count from now on, or the file that says who may do what.
    pub(super) fn activate(&mut self, db: &str) {
        let mut expect = 0;
        if let Some((epoch, file)) = self.files.get_mut(db) {
            (expect, *epoch) = (*epoch, *epoch + 1);
            let next = self.folder.path().join("next");
            let mut open = fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(&next).unwrap();
            open.write_all(file.to_string().as_bytes()).unwrap();
            fs::rename(next, self.folder.path().join(db)).unwrap();
        }
        let mut grants = self.kit(db, &["grants"]);
        self.app.ok(grants.args(["--expect", &expect.to_string()]), None);
    }

    /// Start the program on the first database, with these lines of its host changed before it is
    /// compiled, and keep it under this name.
    pub(super) fn compiled(&mut self, name: &str, planted: &[(&str, &str)]) -> Twin {
        let base = self.dbs[0].clone();
        let mut serve = self.kit(&base, &["serve"]);
        if !planted.is_empty() {
            let path = std::env::var("PATH").unwrap();
            let escript = std::env::split_paths(&path).map(|folder| folder.join("escript")).find(|file| file.is_file()).unwrap();
            let bin = self.folder.path().join(format!("{name}-bin"));
            fs::create_dir(&bin).unwrap();
            let plain = |text: &str, special: &str| text.chars().fold(String::new(), |done, c| if special.contains(c) { done + "\\" } else { done } + &c.to_string());
            let edits: String = planted.iter().map(|(line, with)| {
                format!("sed -i.whole 's\u{1}{}\u{1}{}\u{1}' aiv_entry.erl; grep -qF -- '{with}' aiv_entry.erl || exit 9\n", plain(line, ".*[]^$\\"), plain(with, "&\\"))
            }).collect();
            let script = format!("#!/bin/sh\nif [ \"$1\" = compile.escript ]; then\n{edits}fi\nexec '{}' \"$@\"\n", escript.display());
            fs::write(bin.join("escript"), script).unwrap();
            fs::set_permissions(bin.join("escript"), fs::Permissions::from_mode(0o755)).unwrap();
            serve.env("PATH", format!("{}:{path}", bin.display()));
        }
        serve.args(["--port", "0"]);
        let twin = self.twins(vec![(serve, base)]).remove(0);
        let mut built = fs::read_dir(self.app.project().join("build")).unwrap().map(|file| file.unwrap().path());
        let program = built.find(|file| file.extension().is_some_and(|end| end == "escript")).unwrap();
        fs::copy(program, self.folder.path().join(name)).unwrap();
        twin
    }

    /// The same program on another database, as `aivk serve` starts it.
    pub(super) fn again(&mut self, name: &str, db: &str) -> Command {
        let mut command = Command::new("escript");
        for (name, value) in self.kit(db, &["serve"]).get_envs() {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }
        command.arg(self.folder.path().join(name)).args(["--postgres", &self.app.space.ns, "--port", "0"]);
        command.env("ERL_FLAGS", "+S 2:2 +A 1");
        command
    }

    /// Services that start side by side.
    pub(super) fn twins(&mut self, all: Vec<(Command, String)>) -> Vec<Twin> {
        let started: Vec<_> = all.into_iter().map(|(mut command, db)| {
            let told = self.folder.path().join(format!("{db}.told"));
            command.env("AIV_TRACE", "1").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(fs::File::create(&told).unwrap());
            (command.spawn().unwrap(), db, told)
        }).collect();
        started.into_iter().map(|(mut host, db, told)| {
            let mut line = String::new();
            BufReader::new(host.stdout.take().unwrap()).read_line(&mut line).unwrap();
            let Some((_, address)) = line.trim().split_once("://") else { panic!("{}", fs::read_to_string(told).unwrap()) };
            let address = address.trim_end_matches('/').to_owned();
            Twin { host, address, db, told: fs::File::open(told).unwrap(), cookies: BTreeMap::new(), places: Vec::new(), random: BTreeMap::new() }
        }).collect()
    }

    /// The names of records become their keys.
    pub(super) fn filled(&self, text: &str) -> String {
        self.names.iter().fold(text.to_owned(), |text, (name, key)| text.replace(&format!("{{{name}}}"), key))
    }

    /// What people do one after the other, and the operator.
    pub(super) fn does(&mut self, twin: &mut Twin, what: &str, steps: &Value) {
        let again = |step: &Value| {
            let text = step.to_string();
            (0..step[5].as_u64().unwrap_or(1)).map(move |n| serde_json::from_str(&text.replace("{n}", &n.to_string())).unwrap())
        };
        let steps: Vec<Value> = steps.as_array().into_iter().flatten().flat_map(again).collect();
        for (at, step) in steps.iter().enumerate() {
            let word = |at: usize| step[at].as_str().unwrap_or_default();
            let (who, path) = (word(0), self.filled(word(2)));
            if who == "operator" {
                self.operates(&twin.db, word(1), word(2), &step[3]);
                continue;
            }
            if word(1) == "SIGN IN" {
                if self.about["pages"].is_null() {
                    continue;
                }
                let answer = read(sent(&twin.address, &twin.browser(who, "POST /aiv/session", "", &format!("token={}", token(who)))));
                assert_eq!(status(&answer), 303, "{answer}");
                twin.keep(who, &answer);
                continue;
            }
            let mut body: Value = serde_json::from_str(&self.filled(&step[3].to_string())).unwrap();
            if body.get("person").is_none() {
                body["id"] = json!(step[4].as_str().map_or_else(|| format!("{what}-{at}"), |name| name.replace('/', "-")));
                if path.matches('/').count() > 1 {
                    body["version"] = json!(twin.version(who, &path));
                }
            }
            let (code, answer) = twin.call(who, &format!("{} {path}", word(1)), &body);
            assert_eq!(code, 200, "{step} {answer} {:?}", twin.lines());
            if let Some(name) = step[4].as_str() {
                self.names.insert(name.into(), answer["key"].as_str().unwrap().into());
            }
        }
    }

    fn operates(&mut self, db: &str, act: &str, name: &str, grant: &Value) {
        let digest = hex(token(name).as_bytes());
        let Some((_, file)) = self.files.get_mut(db) else {
            return ended(begun(self.kit(db, &["people", act, name]), if act == "add" { &digest } else { "" }));
        };
        match act {
            "add" => file["tokens"][&digest] = json!(name),
            "remove" => drop(file["tokens"].as_object_mut().unwrap().remove(&digest)),
            _ => file["records"][name] = grant.clone(),
        }
        self.activate(db);
    }
}

fn begun(mut command: Command, input: &str) -> Child {
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    child
}

fn ended(child: Child) {
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

