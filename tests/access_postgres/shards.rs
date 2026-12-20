//! Observe placement using independent PostgreSQL ledgers, without predicting a hash.
use super::super::collaboration::Events;
use super::*;

#[path = "shard_drift.rs"]
mod drift;

struct Cluster {
    f: Fixture,
    west: Client,
    project: PathBuf,
    grants: Value,
    admin: Value,
    service: Value,
}

impl Drop for Cluster {
    fn drop(&mut self) {
        let result = self.west.batch_execute(&format!(
            "DROP SCHEMA IF EXISTS aiv_tx_{} CASCADE; DROP ROLE {};",
            self.f.ns, self.f.login
        ));
        if !thread::panicking() {
            result.unwrap();
        }
    }
}

fn visible_keys() -> Vec<String> {
    ["", "q"]
        .into_iter()
        .flat_map(|prefix| ('a'..='p').map(move |suffix| format!("{prefix}{suffix}")))
        .collect()
}

impl Cluster {
    fn undeployed() -> Self {
        let f = Fixture::new();
        let (project, policy) = prepare_with(&f, "documents", |config| config);
        let shared = json!({"owner":"alice","members":["reader"],"editors":["bob"],"revision":0,"approvals":[]});
        let mut grants = json!({
            "namespace":f.ns, "policy":policy["access"]["policy"],
            "tokens":{(digest(&f.owner)):"alice", (digest(&f.editor)):"bob", (digest(&f.member)):"reader"},
            "records":{"e-unused":shared,"z-unused":shared}
        });
        for key in visible_keys() {
            grants["records"][key] = shared.clone();
        }
        for key in ["c-private", "z-private"] {
            grants["records"][key] = json!({
                "owner":"alice","members":[],"editors":[],"revision":0,"approvals":[]
            });
        }
        f.replace_directory(&grants);

        // A separate server needs the same constrained role, with its own secret.
        let admin_url = std::env::var("AIV_TEST_SECOND_DATABASE_URL").unwrap();
        let (_, endpoint) = admin_url.split_once('@').unwrap();
        assert!(
            !endpoint.contains(['@', ',', '?', '#'])
                && matches!(endpoint.split(':').next(), Some("localhost" | "127.0.0.1"))
        );
        let mut west = Client::connect(&admin_url, NoTls).unwrap();
        let password = secret();
        let service_url = format!("postgresql://{}:{password}@{endpoint}", f.login);
        let service = json!([["east", f.db], ["west", service_url]]);
        let admin = json!([["east", f.admin_url], ["west", admin_url]]);
        west.batch_execute(&format!(
            "CREATE ROLE {} LOGIN NOINHERIT PASSWORD '{password}'",
            f.login
        ))
        .unwrap();
        Self {
            f,
            west,
            project,
            grants,
            admin,
            service,
        }
    }

    fn new() -> Self {
        let c = Self::undeployed();
        output(&mut c.cli("deploy"), true);
        c.activate(0);
        c
    }

    fn cli(&self, action: &str) -> Command {
        let mut cmd = self.f.cli(&self.project, action);
        cmd.env_remove("AIV_TEST_SECOND_DATABASE_URL")
            .env_remove("AIV_ADMIN_DATABASE_URL")
            .env_remove("AIV_DATABASE_URL")
            .env_remove("AIV_ADMIN_DATABASE_SHARDS")
            .env_remove("AIV_DATABASE_SHARDS")
            .env("AIV_TRACE", "0");
        if matches!(action, "deploy" | "grants" | "migrate") {
            cmd.env("AIV_ADMIN_DATABASE_SHARDS", self.admin.to_string());
        } else {
            cmd.env("AIV_DATABASE_SHARDS", self.service.to_string());
        }
        if matches!(action, "serve" | "grants" | "audit" | "run") {
            cmd.env("AIV_IDENTITY_FILE", self.f.root.path().join("directory"));
        }
        cmd
    }

    fn activate(&self, expected: u64) {
        let result = output(
            self.cli("grants").arg("--expect").arg(expected.to_string()),
            true,
        );
        assert_eq!(result["epoch"], expected + 1);
        assert_eq!(result["enabled"], true);
    }

    fn start(&self) -> Host {
        self.f.start_command(&mut self.cli("serve"))
    }

    fn reversed(&self) -> Host {
        let order = json!([self.service[1], self.service[0]]);
        self.f.start_command(
            self.cli("serve")
                .env("AIV_DATABASE_SHARDS", order.to_string()),
        )
    }

    fn counts(&mut self) -> [i64; 2] {
        let query = format!("SELECT count(*) FROM aiv_tx_{}.ledger", self.f.ns);
        [&mut self.f.admin, &mut self.west].map(|db| db.query_one(&query, &[]).unwrap().get(0))
    }

    fn seed(&mut self, url: &str) -> [String; 2] {
        let mut chosen = [None, None];
        let mut before = self.counts();
        for key in visible_keys() {
            init(&self.f, url, &key);
            let after = self.counts();
            let shard = match [after[0] - before[0], after[1] - before[1]] {
                [1, 0] => 0,
                [0, 1] => 1,
                _ => panic!("A project must create exactly one frame on a single server"),
            };
            chosen[shard].get_or_insert(key);
            before = after;
        }
        eprintln!("Projects per PostgreSQL server: {before:?}");
        chosen.map(|k| k.expect("Both servers must receive projects"))
    }
}

fn check_pages(urls: [&str; 2], member: &str, keys: &[String]) {
    let mut path = "/projects?limit=3".to_string();
    for (page, chunk) in keys.chunks(3).enumerate() {
        let items: Vec<_> = chunk.iter().map(|k| json!({"key":k,"version":1})).collect();
        let next = if (page + 1) * 3 < keys.len() {
            chunk.last()
        } else {
            None
        };
        assert_eq!(
            read(urls[page % 2], member, &path),
            json!({"items":items,"next":next})
        );
        if let Some(after) = next {
            path = format!("/projects?after={after}&limit=3");
        }
    }
}

fn check_pipe(c: &Cluster, keys: &[String; 2]) {
    let mut pipe = c
        .cli("run")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = pipe.stdin.take().unwrap();
    let mut expected = Vec::new();
    for key in keys {
        let body = json!({"key":key});
        writeln!(input, "{} {body}", c.f.member).unwrap();
        expected.push(json!({"key":key,"version":1,"value":{"title":"Harbour"}}));
    }
    let private = json!({"key":"c-private"});
    writeln!(input, "{} {private}", c.f.member).unwrap();
    expected.push(json!({"error":"denied"}));
    drop(input);
    let output = pipe.wait_with_output().unwrap();
    assert!(output.status.success());
    let replies = serde_json::Deserializer::from_slice(&output.stdout)
        .into_iter::<Value>()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(replies, expected);
}

#[test]
#[ignore = "Requires two disposable PostgreSQL servers"]
fn project_pages_merge_visible_keys_and_references_resolve_only_inside_the_project() {
    let mut c = Cluster::new();
    let left = c.start();
    let right = c.reversed();
    let (a, b) = (&left.address, &right.address);
    let keys = c.seed(a);
    for key in ["c-private", "z-private"] {
        init(&c.f, b, key);
        request(a, &c.f.member, "GET", &format!("/projects/{key}"), "", 403);
    }
    request(b, &secret(), "GET", "/projects?after=z", "", 403);
    check_pages([a, b], &c.f.member, &visible_keys());
    check_pipe(&c, &keys);
    assert_eq!(
        read(b, &c.f.owner, "/projects?limit=100")["items"]
            .as_array()
            .unwrap()
            .len(),
        34
    );

    // Reusing the root, node and request IDs must not bind a foreign sheet.
    let flows = keys.each_ref().map(|k| format!("/projects/{k}/flows/main"));
    let sheets = keys
        .each_ref()
        .map(|k| format!("/projects/{k}/sheets/captain"));
    let scenes = keys
        .each_ref()
        .map(|k| format!("/projects/{k}/scenes/port"));
    write(a, &c.f.editor, &sheets[0], &sheet("captain"), 200);
    for path in &flows {
        write(b, &c.f.editor, path, &flow("main"), 200);
    }
    let before = c.counts();
    write(b, &c.f.editor, &scenes[1], &port(), 403);
    assert_eq!(c.counts(), before);
    write(b, &c.f.editor, &sheets[1], &sheet("captain"), 200);
    for i in 0..2 {
        let before = c.counts();
        let saved = write(a, &c.f.editor, &scenes[i], &port(), 200);
        assert_eq!(saved["key"], keys[i]);
        assert_eq!(write(b, &c.f.editor, &scenes[i], &port(), 200), saved);
        let after = c.counts();
        // One scene, one catalog and two reference indexes on the same server.
        assert_eq!(after[i] - before[i], 4);
        assert_eq!(after[1 - i], before[1 - i]);
        let refs = read(b, &c.f.member, &format!("{}/references", sheets[i]));
        assert_eq!(refs["key"], keys[i]);
        assert_eq!(
            refs["items"],
            json!([
                {"document":"scenes","item":"port","collection":"pins","field":"sheet","id":"dock"}
            ])
        );
        let remove = json!({"id":"remove","version":1,"changes":[
            {"collection":"sheets","remove":"captain"}
        ]});
        write(b, &c.f.editor, &sheets[i], &remove, 403);
        write(
            a,
            &c.f.member,
            &flows[i],
            &edit("forbidden", 1, json!({"text":"No"})),
            403,
        );
        assert_eq!(c.counts(), after);
    }
    let audit = output(c.cli("audit").args(["--deep", "--active", "--json"]), true);
    assert_eq!(audit["history_rows"], c.counts().iter().sum::<i64>());
}

#[test]
#[ignore = "Requires two disposable PostgreSQL servers"]
fn same_room_ids_on_both_servers_isolate_streams_cursors_replays_and_revocation() {
    let mut c = Cluster::new();
    let left = c.start();
    let right = c.reversed();
    let (a, b) = (&left.address, &right.address);
    let keys = c.seed(b);
    let paths = keys.each_ref().map(|k| format!("/projects/{k}/flows/main"));
    let rooms = paths.each_ref().map(|path| format!("{path}/presence"));
    for (key, path) in keys.iter().zip(&paths) {
        write(
            a,
            &c.f.editor,
            &format!("/projects/{key}/sheets/captain"),
            &sheet("captain"),
            200,
        );
        write(b, &c.f.editor, path, &flow("main"), 200);
    }
    let mut streams = paths
        .each_ref()
        .map(|path| Events::open_at(a, &c.f.editor, &format!("{path}/events")));
    let mut views = rooms.each_ref().map(|room| read(a, &c.f.editor, room));
    assert_ne!(views[0]["self"], views[1]["self"]);
    let before = c.counts();
    for i in 0..2 {
        assert_eq!(views[i]["peers"], json!([]));
        streams[i].expect(&views[i]);
        let cursor = json!({"x":i+1,"y":12});
        let update = json!({"cursor":cursor,"session":"shared-tab"});
        let peer = request(b, &c.f.owner, "POST", &rooms[i], &update.to_string(), 200);
        assert_eq!(peer["key"], keys[i]);
        views[i]["peers"] = json!([{"peer":peer["peer"],"cursor":cursor}]);
        streams[i].expect(&views[i]);
    }
    assert_eq!(c.counts(), before);
    for i in 0..2 {
        assert_eq!(read(a, &c.f.editor, &rooms[i]), views[i]);
        // Two people edit distinct fields from the same base on different hosts.
        let change = edit("same", 1, json!({"text":keys[i]}));
        assert_eq!(write(b, &c.f.editor, &paths[i], &change, 200)["version"], 2);
        views[i]["version"] = json!(2);
        streams[i].expect(&views[i]);
        let link = edit("same", 1, json!({"speaker":"captain"}));
        assert_eq!(write(a, &c.f.owner, &paths[i], &link, 200)["version"], 3);
        views[i]["version"] = json!(3);
        streams[i].expect(&views[i]);
        assert_eq!(write(a, &c.f.editor, &paths[i], &change, 200)["version"], 2);
        c.grants["records"][&keys[i]]["editors"] = json!([]);
    }

    c.f.replace_directory(&c.grants);
    c.activate(1);
    for i in 0..2 {
        streams[i].expect_closed();
        request(a, &c.f.editor, "GET", &rooms[i], "", 403);
        request(b, &c.f.editor, "POST", &rooms[i], r#"{"cursor":null}"#, 403);
        let change = edit("same", 1, json!({"text":keys[i]}));
        write(b, &c.f.editor, &paths[i], &change, 403);
        assert_eq!(read(a, &c.f.member, &rooms[i])["peers"], json!([]));
    }
    drop(streams);
    drop(left);
    drop(right);

    let recovered = c.reversed();
    let url = &recovered.address;
    let before = c.counts();
    for i in 0..2 {
        let state = read(url, &c.f.member, &paths[i]);
        assert_eq!(state["version"], 3);
        assert_eq!(state["value"]["nodes"][0]["text"], keys[i]);
        assert_eq!(state["value"]["nodes"][0]["speaker"], "captain");
        let change = edit("same", 1, json!({"text":keys[i]}));
        write(url, &c.f.editor, &paths[i], &change, 403);
        let link = edit("same", 1, json!({"speaker":"captain"}));
        assert_eq!(write(url, &c.f.owner, &paths[i], &link, 200)["version"], 3);
    }
    let remaining: Vec<_> = visible_keys()
        .into_iter()
        .filter(|k| !keys.contains(k))
        .collect();
    check_pages([url, url], &c.f.editor, &remaining);
    assert_eq!(c.counts(), before);
}
