//! Exercise related collections through the narrative listener and a disposable ledger.
use super::*;

#[path = "collaboration.rs"]
mod collaboration;
#[path = "documents.rs"]
mod documents;
#[path = "repartition.rs"]
mod repartition;

const ROOT: &str = "/projects/a";
const COLLABORATE: &str = r#"collaborate = ["flows", "scenes"]"#;
const CHANGES: &str = "/projects/a/changes";
const CAPTAIN_USES: &str = "/projects/a/sheets/captain/references";
const NODE_USES: &str = "/projects/a/nodes/a/references";

fn deploy_narrative(f: &Fixture, private: bool) -> (PathBuf, Value) {
    deploy_with(f, "narrative", |config| {
        if private {
            config
                .replace(COLLABORATE, "")
                .replace("[web]", "[web]\nowned = 1")
                .replace("write = \"editor\"", "write = \"owner\"")
        } else {
            config
        }
    })
}

fn deploy_with(
    f: &Fixture,
    example: &str,
    configure: impl FnOnce(String) -> String,
) -> (PathBuf, Value) {
    let source = Path::new("../../examples").join(example);
    let project = f.root.path().join(example);
    fs::create_dir_all(project.join("src")).unwrap();
    for file in ["src/domain.aivl", "src/project.aivl"] {
        fs::copy(source.join(file), project.join(file)).unwrap();
    }
    let config = fs::read_to_string(source.join("aiv.toml"))
        .unwrap()
        .replace(&format!("aiv_{example}"), &f.login)
        .replace(
            &format!("AIV_{}_KEY", example.to_ascii_uppercase()),
            "AIV_EDITORIAL_KEY",
        );
    fs::write(project.join("aiv.toml"), configure(config)).unwrap();
    let policy = output(
        Command::new(KIT).arg("inspect").arg(&project).arg("--json"),
        true,
    );
    assert_eq!(policy["access"]["sql_plaintext"], json!([]));
    output(&mut f.cli(&project, "deploy"), true);
    (project, policy)
}

fn narrative(f: &Fixture) -> (PathBuf, Value) {
    let (project, policy) = deploy_narrative(f, false);
    activate_narrative(f, project, policy)
}

// Keep the directory and database deployed from the flat contract. Serve
// the same grants from independently specified lists without reactivation.
fn regroup(project: &Path, lists: Value) {
    let path = project.join("aiv.toml");
    let mut config: Value = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert!(config["access"]["read"].is_object());
    config["access"] = lists;
    fs::write(path, toml::to_string(&config).unwrap()).unwrap();
}

fn activate_narrative(f: &Fixture, project: PathBuf, policy: Value) -> (PathBuf, Value) {
    let grants = json!({
        "namespace":f.ns, "policy":policy["access"]["policy"],
        "tokens":{(digest(&f.owner)):"alice", (digest(&f.editor)):"bob", (digest(&f.member)):"reader"},
        "records":{
            "a":{"owner":"alice","members":["reader"],"editors":["bob"],"revision":0,"approvals":[]},
            "b":{"owner":"alice","members":[],"editors":[],"revision":0,"approvals":[]}
        }
    });
    f.replace_directory(&grants);
    f.activate(&project, 0);
    (project, grants)
}

fn seed() -> Value {
    json!({"title":"Harbour","sheets":[],"flows":[],"nodes":[],"connections":[],"scenes":[],
           "layers":[], "pins":[], "notes":[{"id":"memo","text":PRIVATE}]})
}

fn change(url: &str, token: &str, batch: &Value, status: u16) -> Value {
    request(url, token, "POST", CHANGES, &batch.to_string(), status)
}

fn edge(id: &str, target: &str, source_port: &str, target_port: &str) -> Value {
    json!({"collection":"connections","put":{
        "id":id,"flow":"main","source":"a","source_port":source_port,
        "target":target,"target_port":target_port
    }})
}

fn graph() -> Value {
    // The edge and pin precede their targets. The two interleaved flows make
    // both the result and the cursor depend on filtering before pagination.
    json!({"id":"graph","version":1,"changes":[
        edge("edge","c","go","entry"),
        {"collection":"pins","put":{"id":"dock","scene":"port","layer":"ground","sheet":"captain","flow":"main"}},
        {"collection":"nodes","put":{"id":"d","flow":"side","speaker":null,"text":"Wait"}},
        {"collection":"nodes","put":{"id":"c","flow":"main","speaker":null,"text":"Departure"}},
        {"collection":"nodes","put":{"id":"b","flow":"side","speaker":null,"text":"Stay"}},
        {"collection":"nodes","put":{"id":"a","flow":"main","speaker":"captain","text":"Welcome"}},
        {"collection":"scenes","put":{"id":"port","name":"Port"}},
        {"collection":"sheets","put":{"id":"captain","name":"Captain"}},
        {"collection":"flows","put":{"id":"side","name":"Shore"}},
        {"collection":"flows","put":{"id":"main","name":"Crossing"}},
        {"collection":"layers","put":{"id":"ground","scene":"port"}},
        {"collection":"scenes","put":{"id":"ship","name":"Ship"}},
        {"collection":"layers","put":{"id":"deck","scene":"ship"}}
    ]})
}

fn check_reads(f: &Fixture, url: &str) {
    let read = |path| request(url, &f.member, "GET", path, "", 200);
    let changes = graph();
    let a = &changes["changes"][5]["put"];
    let c = &changes["changes"][3]["put"];
    assert_eq!(
        read("/projects/a/nodes/a"),
        json!({"key":"a","version":2,"value":a})
    );
    assert_eq!(
        read("/projects/a/nodes?limit=1&flow=main"),
        json!({"key":"a","version":2,"items":[a],"next":"a"})
    );
    assert_eq!(
        read("/projects/a/nodes?flow=main&after=a&limit=1"),
        json!({"key":"a","version":2,"items":[c],"next":null})
    );
    assert_eq!(
        read("/projects/a/nodes?speaker=captain")["items"],
        json!([a])
    );
    assert_eq!(
        read("/projects/a/pins?sheet=captain")["items"],
        json!([changes["changes"][1]["put"]])
    );
    assert_eq!(
        read("/projects/a/pins?layer=ground")["items"],
        json!([changes["changes"][1]["put"]])
    );
    assert_eq!(
        read("/projects/a/connections?target=c")["items"],
        json!([changes["changes"][0]["put"]])
    );
    assert_eq!(
        read("/projects/a/nodes?flow=unknown"),
        json!({"key":"a","version":2,"items":[],"next":null})
    );
    // The Aiv projection follows the story order, independent of the order
    // used to page by ID. It resolves a sheet name and a nullable speaker.
    let lines = request(
        url,
        &f.member,
        "POST",
        "/projects/a/dialogue",
        r#"{"flow":"main"}"#,
        200,
    );
    assert_eq!(
        lines,
        json!({"key":"a","version":2,"value":{"lines":[
            {"id":"c","speaker":null,"text":"Departure"},
            {"id":"a","speaker":"Captain","text":"Welcome"}
        ]}})
    );
    request(url, &f.member, "GET", "/projects/a/nodes/missing", "", 404);
    for query in [
        "limit=0",
        "limit=101",
        "after=..",
        "flow=",
        "flow=%61",
        "text=Stay",
        "flow=side&flow=main",
        "flow=main&speaker=captain",
    ] {
        request(
            url,
            &f.member,
            "GET",
            &format!("/projects/a/nodes?{query}"),
            "",
            400,
        );
    }
    for token in [&f.editor, &f.member] {
        let root = request(url, token, "GET", ROOT, "", 200);
        assert!(root["value"].get("notes").is_none());
        for path in [
            "/projects/a/notes",
            "/projects/a/notes/memo",
            "/projects/a/notes/absent",
            "/projects/a/notes/memo/references",
            "/projects/a/notes/absent/references",
            "/projects/b/sheets",
            "/projects/b/sheets/guest",
            "/projects/b/sheets/guest/references",
        ] {
            request(url, token, "GET", path, "", 403);
        }
    }
    assert_eq!(
        request(url, &f.owner, "GET", "/projects/a/notes/memo", "", 200),
        json!({"key":"a","version":2,"value":{"id":"memo","text":PRIVATE}})
    );
}

fn check_references(url: &str, member: &str) {
    let read = |path: &str| request(url, member, "GET", path, "", 200);
    let speaker = json!({"collection":"nodes","field":"speaker","id":"a"});
    let pin = json!({"collection":"pins","field":"sheet","id":"dock"});
    assert_eq!(
        read(CAPTAIN_USES),
        json!({"key":"a","version":2,"items":[speaker,pin],"next":null})
    );
    let page = read(&format!("{CAPTAIN_USES}?limit=1"));
    assert_eq!(
        page,
        json!({"key":"a","version":2,"items":[speaker],"next":"nodes.speaker.a"})
    );
    let cursor = page["next"].as_str().unwrap();
    assert_eq!(
        read(&format!("{CAPTAIN_USES}?after={cursor}&limit=1")),
        json!({"key":"a","version":2,"items":[pin],"next":null})
    );
    assert_eq!(
        read(NODE_USES)["items"],
        json!([{"collection":"connections","field":"source","id":"edge"}])
    );
    request(
        url,
        member,
        "GET",
        "/projects/a/sheets/missing/references",
        "",
        404,
    );
}

#[test]
fn connected_edits_are_atomic_local_to_one_project_and_recoverable() {
    let f = Fixture::new();
    let (project, _) = narrative(&f);
    regroup(
        &project,
        json!({
            "member": ["title", "sheets", "flows", "nodes", "connections", "scenes", "layers", "pins"],
            "owner": ["notes"]
        }),
    );
    let host = f.start(&project);
    let url = &host.address;
    let create = json!({"id":"start","version":0,"value":seed()});
    request(url, &f.owner, "PUT", ROOT, &create.to_string(), 200);
    let mut other = json!({"id":"other","version":0,"value":seed()});
    other["value"]["sheets"] = json!([{"id":"guest","name":"Guest"}]);
    request(url, &f.owner, "PUT", "/projects/b", &other.to_string(), 200);
    let batch = graph();
    for token in ["", &secret(), &f.member] {
        change(url, token, &batch, 403);
    }
    request(
        url,
        &f.editor,
        "POST",
        "/projects/b/changes",
        &batch.to_string(),
        403,
    );
    let saved = change(url, &f.editor, &batch, 200);
    assert_eq!(
        saved,
        json!({"id":"graph","key":"a","version":2,"commit":true})
    );
    change(url, &f.owner, &batch, 403);
    let mut altered = batch.clone();
    altered["changes"][5]["put"]["text"] = json!("Another greeting");
    change(url, &f.editor, &altered, 403);
    check_reads(&f, url);
    check_references(url, &f.member);

    let root = || request(url, &f.owner, "GET", ROOT, "", 200);
    let before = root();
    let extra = json!({"collection":"scenes","put":{"id":"extra","name":"Beach"}});
    let reused = json!({"id":"graph","version":2,"changes":[extra]});
    change(url, &f.editor, &reused, 403);
    for invalid in [
        json!({"collection":"sheets","remove":"captain"}),
        json!({"collection":"scenes","remove":"port"}),
        json!({"collection":"layers","remove":"ground"}),
        json!({"collection":"layers","put":{"id":"ground","scene":"ship"}}),
        json!({"collection":"pins","put":{"id":"dock","scene":"port","layer":"deck","sheet":"captain","flow":"main"}}),
        json!({"collection":"nodes","remove":"c"}),
        json!({"collection":"nodes","put":{"id":"x","flow":"main","speaker":"guest","text":"Other project"}}),
        json!({"collection":"nodes","put":{"id":"x","flow":"main","text":"Missing speaker"}}),
        json!({"collection":"nodes","put":{"id":"x","flow":"main","speaker":null,"text":""}}),
        json!({"collection":"sheets","put":{"id":"..","name":"Bad identifier"}}),
        json!({"collection":"sheets","put":{"id":"y","name":"New"},"remove":"y"}),
        // All endpoints exist. The Aiv vote must still reject each edge.
        edge("edge", "b", "go", "entry"),
        edge("edge", "a", "go", "entry"),
        edge("edge", "c", "", "entry"),
        edge("edge", "c", "go", ""),
        edge("copy", "c", "go", "entry"),
        // Moving a node must also revalidate the untouched connection.
        json!({"collection":"nodes","put":{"id":"c","flow":"side","speaker":null,"text":"Departure"}}),
        json!({"collection":"notes","remove":"memo"}),
        json!({"collection":"unknown","remove":"memo"}),
        json!({"collection":"scenes","remove":"extra"}),
        extra.clone(),
    ] {
        let bad = json!({"id":"reject","version":2,"changes":[extra, invalid]});
        change(url, &f.editor, &bad, 403);
    }
    // A reference cannot cross projects even when the owner can read both.
    // The full replacement path must also enforce the vote and ID uniqueness.
    let mut nodes = before["value"]["nodes"].clone();
    nodes[0]["speaker"] = json!("guest");
    for (field, value) in [
        ("nodes", nodes),
        ("title", json!("")),
        (
            "scenes",
            json!([{"id":"port","name":"A"},{"id":"port","name":"B"},{"id":"ship","name":"Ship"}]),
        ),
    ] {
        let mut replace = json!({"id":"replace","version":2,"value":before["value"]});
        replace["value"][field] = value;
        request(url, &f.owner, "PUT", ROOT, &replace.to_string(), 403);
    }
    assert_eq!(root(), before);

    let revised = json!({"id":"a","flow":"main","speaker":null,"text":"Welcome back"});
    let mut remove = json!({"id":"remove","version":1,"changes":[
        {"collection":"nodes","remove":"c"},{"collection":"connections","remove":"edge"},
        {"collection":"nodes","put":revised}
    ]});
    change(url, &f.editor, &remove, 403);
    remove["version"] = json!(2);
    assert_eq!(change(url, &f.editor, &remove, 200)["version"], 3);
    drop(host);
    let restarted = f.start(&project);
    let url = &restarted.address;
    assert_eq!(change(url, &f.editor, &batch, 200), saved);
    assert_eq!(
        request(url, &f.member, "GET", "/projects/a/nodes/a", "", 200),
        json!({"key":"a","version":3,"value":revised})
    );
    request(url, &f.member, "GET", "/projects/a/nodes/c", "", 404);
    request(
        url,
        &f.member,
        "GET",
        "/projects/a/nodes/c/references",
        "",
        404,
    );
    assert_eq!(
        request(url, &f.member, "GET", CAPTAIN_USES, "", 200),
        json!({"key":"a","version":3,"items":[{"collection":"pins","field":"sheet","id":"dock"}],"next":null})
    );
    assert_eq!(
        request(url, &f.member, "GET", NODE_USES, "", 200),
        json!({"key":"a","version":3,"items":[],"next":null})
    );
    assert_eq!(
        request(url, &f.member, "GET", "/projects/a/connections", "", 200),
        json!({"key":"a","version":3,"items":[],"next":null})
    );
    // Restore the removed node. These edges have identical endpoints but
    // distinct output ports, so both can coexist.
    let pairs = json!({"id":"ports","version":3,"changes":[
        batch["changes"][3], edge("edge","c","go","entry"), edge("other","c","wait","entry")
    ]});
    assert_eq!(change(url, &f.editor, &pairs, 200)["version"], 4);
    assert_eq!(
        request(url, &f.member, "GET", "/projects/a/connections", "", 200)["items"],
        json!([pairs["changes"][1]["put"], pairs["changes"][2]["put"]])
    );
    assert_eq!(
        output(f.cli(&project, "audit").args(["--deep", "--json"]), true)["history_rows"],
        5
    );
}

// Both hosts observe one project. Hold the winner at INSERT until the
// second host is waiting on its transaction, without relying on sleeps.
fn compete(
    f: &Fixture,
    left: &str,
    right: &str,
    batch: &Value,
    rival: &Value,
    rival_status: u16,
) -> (Value, Value) {
    let mut blocker = Client::connect(&f.admin_url, NoTls).unwrap();
    let mut lock = blocker.transaction().unwrap();
    let table = format!("aiv_tx_{}.ledger", f.ns);
    lock.batch_execute(&format!("LOCK TABLE {table} IN SHARE MODE"))
        .unwrap();
    let (editor, owner) = (f.editor.as_str(), f.owner.as_str());
    thread::scope(|scope| {
        let winner = scope.spawn(|| change(left, editor, batch, 200));
        let pid = blocked(
            &mut lock,
            &format!("relation='{table}'::regclass AND mode='RowExclusiveLock'"),
        );
        let contender = scope.spawn(|| change(right, owner, rival, rival_status));
        blocked(&mut lock, &format!("{pid}=ANY(pg_blocking_pids(pid))"));
        lock.commit().unwrap();
        (winner.join().unwrap(), contender.join().unwrap())
    })
}

#[test]
fn bounds_concurrent_edits_and_rechecks_grants_even_for_retries() {
    let f = Fixture::new();
    let (project, mut grants) = narrative(&f);
    let first = f.start(&project);
    let second = f.start(&project);
    let (url, peer) = (&first.address, &second.address);
    let create = json!({"id":"start","version":0,"value":seed()});
    request(url, &f.owner, "PUT", ROOT, &create.to_string(), 200);
    let ops: Vec<_> = (0..65)
        .map(|i| {
            json!({
                "collection":"sheets","put":{"id":format!("s{i:02}"),"name":"Passenger"}
            })
        })
        .collect();
    for invalid in [
        json!({"id":"bad","version":1,"changes":[]}),
        json!({"id":"bad","version":1,"changes":ops}),
        json!({"id":"bad","version":0,"changes":[ops[0]]}),
        json!({"id":"bad","version":1,"key":"b","changes":[ops[0]]}),
        json!({"id":"bad","version":1,"changes":ops[0]}),
    ] {
        change(url, &f.owner, &invalid, 400);
    }
    let batch = json!({"id":"passengers","version":1,"changes":ops[..64]});
    let rival = json!({"id":"rival","version":1,"changes":[
        {"collection":"notes","remove":"memo"}
    ]});
    let (receipt, _) = compete(&f, url, peer, &batch, &rival, 403);
    assert_eq!(
        receipt,
        json!({"id":"passengers","key":"a","version":2,"commit":true})
    );
    let extra = json!({"id":"extra","version":2,"changes":[ops[64]]});
    change(peer, &f.editor, &extra, 403);
    let current = request(peer, &f.owner, "GET", ROOT, "", 200);
    assert_eq!(current["value"]["sheets"].as_array().unwrap().len(), 64);
    assert_eq!(current["value"]["notes"], seed()["notes"]);
    assert_eq!(change(peer, &f.editor, &batch, 200), receipt);

    // Keep the bearer valid. Downgrade the editor to a reader while a
    // request is in flight, then revoke the reader's access to this project.
    let editor = f.editor.as_str();
    grants["records"]["a"]["editors"] = json!([]);
    grants["records"]["a"]["members"] = json!(["reader", "bob"]);
    replace_during_read(
        &f,
        || change(peer, editor, &batch, 403),
        || f.replace_directory(&grants),
    );
    f.activate(&project, 1);
    change(url, editor, &batch, 403);
    let remove =
        json!({"id":"leave","version":2,"changes":[{"collection":"sheets","remove":"s00"}]});
    change(url, editor, &remove, 403);
    let page = "/projects/a/sheets?limit=1&after=s00";
    assert_eq!(request(url, editor, "GET", page, "", 200)["next"], "s01");
    grants["records"]["a"]["members"] = json!(["reader"]);
    replace_during_read(
        &f,
        || request(url, editor, "GET", page, "", 403),
        || f.replace_directory(&grants),
    );
    f.activate(&project, 2);
    request(peer, editor, "GET", page, "", 403);
    assert_eq!(request(peer, &f.owner, "GET", ROOT, "", 200), current);

    // The owner can still remove a private note. A complete replacement
    // yielding the same state is a different request, even for this actor.
    let leave =
        json!({"id":"private","version":2,"changes":[{"collection":"notes","remove":"memo"}]});
    assert_eq!(change(peer, &f.owner, &leave, 200)["version"], 3);
    let mut replace = json!({"id":"private","version":2,"value":current["value"]});
    replace["value"]["notes"] = json!([]);
    request(url, &f.owner, "PUT", ROOT, &replace.to_string(), 403);
    request(url, &f.owner, "GET", "/projects/a/notes/memo", "", 404);
    assert_eq!(
        output(f.cli(&project, "audit").args(["--deep", "--json"]), true)["history_rows"],
        3
    );
}

#[test]
fn private_projects_isolate_identical_batch_ids_and_validate_creation() {
    let f = Fixture::new();
    let (project, policy) = deploy_narrative(&f, true);
    f.replace_directory(&owned::directory(&f, &policy));
    f.activate(&project, 0);
    let host = f.start(&project);
    let url = &host.address;
    let create = json!({"id":"start","value":seed()});
    let mut broken = create.clone();
    broken["value"]["nodes"] = json!([{"id":"a","flow":"absent","speaker":null,"text":"Hello"}]);
    request(url, &f.owner, "POST", "/projects", &broken.to_string(), 403);
    let [a, b] = [&f.owner, &f.editor].map(|token| {
        let saved = request(url, token, "POST", "/projects", &create.to_string(), 200);
        saved["key"].as_str().unwrap().to_owned()
    });
    assert_ne!(a, b);
    let body = graph().to_string();
    for (token, key, other) in [(&f.owner, &a, &b), (&f.editor, &b, &a)] {
        let path = format!("/projects/{key}/changes");
        let denied = format!("/projects/{other}/changes");
        request(url, token, "POST", &denied, &body, 403);
        let receipt = request(url, token, "POST", &path, &body, 200);
        assert_eq!(
            receipt,
            json!({"id":"graph","key":key,"version":2,"commit":true})
        );
        assert_eq!(request(url, token, "POST", &path, &body, 200), receipt);
        request(
            url,
            token,
            "GET",
            &format!("/projects/{other}/nodes"),
            "",
            403,
        );
        assert_eq!(
            request(url, token, "GET", "/projects", "", 200),
            json!({"items":[{"key":key,"version":2}],"next":null})
        );
    }
}

#[test]
fn shared_project_receipts_follow_the_subject_and_project_across_both_write_routes() {
    let f = Fixture::new();
    let (project, _) = narrative(&f);
    let host = f.start(&project);
    let url = &host.address;
    let seed_request = json!({"id":"start","version":0,"value":seed()}).to_string();
    let create = |path| request(url, &f.owner, "PUT", path, &seed_request, 200);
    let a = create(ROOT);
    let b = create("/projects/b");
    assert_eq!(a, json!({"id":"start","key":"a","version":1,"commit":true}));
    assert_eq!(b, json!({"id":"start","key":"b","version":1,"commit":true}));

    let owner = json!({"id":"shared","version":1,"changes":[
        {"collection":"scenes","put":{"id":"port","name":"Port"}}
    ]});
    let editor = json!({"id":"shared","version":2,"changes":[
        {"collection":"scenes","put":{"id":"port","name":"Harbour"}}
    ]});
    let other_project = || {
        request(
            url,
            &f.owner,
            "POST",
            "/projects/b/changes",
            &owner.to_string(),
            200,
        )
    };

    // Check route collisions at a current version, so stale writes cannot
    // account for either refusal.
    let mut collision = owner.clone();
    collision["id"] = json!("start");
    change(url, &f.owner, &collision, 403);
    let first = change(url, &f.owner, &owner, 200);
    let second = other_project();
    let third = change(url, &f.editor, &editor, 200);
    assert_eq!(
        first,
        json!({"id":"shared","key":"a","version":2,"commit":true})
    );
    assert_eq!(
        second,
        json!({"id":"shared","key":"b","version":2,"commit":true})
    );
    assert_eq!(
        third,
        json!({"id":"shared","key":"a","version":3,"commit":true})
    );
    let replace = json!({"id":"shared","version":3,"value":seed()});
    request(url, &f.owner, "PUT", ROOT, &replace.to_string(), 403);

    change(url, &f.editor, &owner, 403);
    change(url, &f.owner, &editor, 403);
    assert_eq!(change(url, &f.editor, &editor, 200), third);
    assert_eq!(change(url, &f.owner, &owner, 200), first);
    assert_eq!(other_project(), second);
    assert_eq!(create(ROOT), a);
    assert_eq!(create("/projects/b"), b);
    assert_eq!(
        request(url, &f.owner, "GET", "/projects/a/scenes/port", "", 200)["value"]["name"],
        "Harbour"
    );
    assert_eq!(
        request(url, &f.owner, "GET", "/projects/b/scenes/port", "", 200)["value"]["name"],
        "Port"
    );
}

#[test]
fn structural_binding_survives_rotation_and_private_uses_never_affect_cursors() {
    let mut f = Fixture::new();
    let (project, mut grants) = narrative(&f);
    let host = f.start(&project);
    let url = &host.address;
    let start = json!({"id":"start","version":0,"value":seed()});
    request(url, &f.owner, "PUT", ROOT, &start.to_string(), 200);
    let mut batch = graph();
    batch["changes"][5]["put"]["id"] = json!("a.dot");
    batch["changes"][0]["put"]["source"] = json!("a.dot");
    let receipt = change(url, &f.editor, &batch, 200);
    drop(host);

    f.rotate_and_audit(&project, 2);
    let host = f.start(&project);
    let url = &host.address;
    assert_eq!(change(url, &f.editor, &batch, 200), receipt);
    let path = project.join("aiv.toml");
    let config = fs::read_to_string(&path).unwrap();
    // Swapping targets or removing collections must not reopen an existing ledger.
    for incompatible in [
        config.replace("speaker = \"sheets\"", "speaker = \"scenes\""),
        config
            .split("[web.collections.")
            .next()
            .unwrap()
            .replace(COLLABORATE, ""),
    ] {
        fs::write(&path, incompatible).unwrap();
        let other = output(
            Command::new(KIT).arg("inspect").arg(&project).arg("--json"),
            true,
        );
        grants["policy"] = other["access"]["policy"].clone();
        f.replace_directory(&grants);
        output(&mut f.grants(&project, 1), false);
        output(f.cli(&project, "audit").arg("--json"), false);
    }

    // Restrict read and write roles without changing the structural contract.
    let restricted = config
        .replace("pins = \"member\"", "pins = \"editor\"")
        .replace("write = \"editor\"", "write = \"owner\"");
    fs::write(&path, restricted).unwrap();
    let other = output(
        Command::new(KIT).arg("inspect").arg(&project).arg("--json"),
        true,
    );
    grants["policy"] = other["access"]["policy"].clone();
    f.replace_directory(&grants);
    f.activate(&project, 1);
    change(url, &f.editor, &batch, 403);
    drop(host);
    let current = f.start(&project);
    let url = &current.address;
    change(url, &f.editor, &batch, 403);
    let page = format!("{CAPTAIN_USES}?limit=1");
    assert_eq!(
        request(url, &f.member, "GET", &page, "", 200),
        json!({"key":"a","version":2,"items":[{"collection":"nodes","field":"speaker","id":"a.dot"}],"next":null})
    );
    let cursor = "nodes.speaker.a.dot";
    assert_eq!(
        request(url, &f.editor, "GET", &page, "", 200)["next"],
        cursor
    );
    let next = format!("{page}&after={cursor}");
    assert_eq!(
        request(url, &f.member, "GET", &next, "", 200)["items"],
        json!([])
    );
    assert_eq!(
        request(url, &f.editor, "GET", &next, "", 200)["items"],
        json!([{"collection":"pins","field":"sheet","id":"dock"}])
    );
    for query in [
        "after=..",
        "after=nodes.speaker...",
        "after=nodes.speaker.%61",
        "after=nodes.speaker",
        "limit=2&limit=2",
        "speaker=captain",
    ] {
        request(
            url,
            &f.member,
            "GET",
            &format!("{CAPTAIN_USES}?{query}"),
            "",
            400,
        );
    }
    assert_eq!(
        output(f.cli(&project, "audit").args(["--deep", "--json"]), true)["history_rows"],
        2
    );
}

#[test]
fn editor_capacity_is_independent_of_owner_only_fields() {
    let f = Fixture::new();
    let (project, _) = narrative(&f);
    let host = f.start(&project);
    let url = &host.address;
    let mut start = json!({"id":"start","version":0,"value":seed()});
    start["value"]["notes"][0]["text"] = json!("p".repeat(511 * 1024));
    request(url, &f.owner, "PUT", ROOT, &start.to_string(), 403);
    start["value"]["notes"][0]["text"] = json!("p".repeat(510 * 1024));
    request(url, &f.owner, "PUT", ROOT, &start.to_string(), 200);
    let mut batch = json!({"id":"add","version":1,"changes":[
        {"collection":"sheets","put":{"id":"guest","name":"s".repeat(511 * 1024)}}
    ]});
    change(url, &f.editor, &batch, 403);
    batch["changes"][0]["put"]["name"] = json!("s".repeat(510 * 1024));
    change(url, &f.editor, &batch, 200);
    assert_eq!(
        request(url, &f.owner, "GET", "/projects/a/notes/memo", "", 200)["value"],
        start["value"]["notes"][0]
    );
}

#[test]
fn authenticated_pipe_checks_root_references_and_rejects_batch_and_storage_fields() {
    let f = Fixture::new();
    let (project, _) = narrative(&f);
    let mut pipe = f
        .cli(&project, "run")
        .env("AIV_IDENTITY_FILE", f.root.path().join("directory"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = pipe.stdin.take().unwrap();
    let start = json!({"key":"a","id":"start","version":0,"value":seed()});
    let mut broken = start.clone();
    broken["value"]["layers"] = json!([{"id":"ground","scene":"missing"}]);
    let mut batch = graph();
    batch["key"] = json!("a");
    let forged = json!({"key":"a","id":"replace","version":1,"value":seed(),"patch":secret()});
    for command in [broken, start, batch, forged, json!({"key":"a"})] {
        writeln!(input, "{} {command}", f.owner).unwrap();
    }
    drop(input);
    let out = pipe.wait_with_output().unwrap();
    assert!(out.status.success());
    let replies = serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter::<Value>()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let denied = json!({"error":"denied"});
    let receipt = json!({"id":"start","key":"a","version":1,"commit":true});
    let state = json!({"key":"a","version":1,"value":seed()});
    assert_eq!(
        replies,
        vec![denied.clone(), receipt, denied.clone(), denied, state]
    );
}
