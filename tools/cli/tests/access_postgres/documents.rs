//! Real HTTP requests against independently versioned documents in one guarded project.
use super::*;

#[path = "document_races.rs"]
mod races;

const MAIN: &str = "/projects/a/flows/main";
const SIDE: &str = "/projects/a/flows/side";
const CAPTAIN: &str = "/projects/a/sheets/captain";
const PORT: &str = "/projects/a/scenes/port";
const FLOWS: &str = "/projects/a/flows";
const MAIN_USES: &str = "/projects/a/flows/main/references";

fn documents(f: &Fixture) -> (PathBuf, Value) {
    documents_with(f, |config| config)
}

fn documents_with(f: &Fixture, configure: impl FnOnce(String) -> String) -> (PathBuf, Value) {
    let (project, policy) = deploy_with(f, "documents", configure);
    activate_narrative(f, project, policy)
}

fn parent() -> Value {
    json!({"id":"start","version":0,"value":{"title":"Harbour"}})
}

fn init(f: &Fixture, url: &str, key: &str) {
    assert_eq!(
        request(
            url,
            &f.owner,
            "PUT",
            &format!("/projects/{key}"),
            &parent().to_string(),
            200
        ),
        json!({"key":key,"id":"start","version":1,"commit":true})
    );
}

fn write(url: &str, token: &str, path: &str, body: &Value, status: u16) -> Value {
    request(
        url,
        token,
        "POST",
        &format!("{path}/changes"),
        &body.to_string(),
        status,
    )
}

fn read(url: &str, token: &str, path: &str) -> Value {
    request(url, token, "GET", path, "", 200)
}

fn flow(id: &str) -> Value {
    json!({"id":"create","version":0,"changes":[
        {"collection":"flows","put":{"id":id,"name":"Crossing"}},
        {"collection":"nodes","put":{"id":"a","flow":id,"speaker":null,"text":"Welcome"}}
    ]})
}

fn sheet(id: &str) -> Value {
    json!({"id":"create","version":0,"changes":[
        {"collection":"sheets","put":{"id":id,"name":"Captain"}}
    ]})
}

fn edit(id: &str, version: i64, fields: Value) -> Value {
    json!({"id":id,"version":version,"changes":[
        {"collection":"nodes","edit":"a","set":fields}
    ]})
}

fn port() -> Value {
    // A pin resolves two other documents and a local layer in the same commit.
    json!({"id":"create","version":0,"changes":[
        {"collection":"pins","put":{"id":"dock","scene":"port","layer":"ground","sheet":"captain","flow":"main"}},
        {"collection":"scenes","put":{"id":"port","name":"Port"}},
        {"collection":"layers","put":{"id":"ground","scene":"port"}}
    ]})
}

#[test]
fn independent_versions_links_and_rebased_receipts_survive_key_rotation() {
    let mut f = Fixture::new();
    let (project, mut grants) = documents(&f);
    let host = f.start(&project);
    let url = &host.address;
    init(&f, url, "a");

    // Both flows contain node a. The same create ID is independent in every
    // document. The same edit ID is also independent for different actors.
    for (path, body) in [
        (SIDE, flow("side")),
        (MAIN, flow("main")),
        (CAPTAIN, sheet("captain")),
    ] {
        assert_eq!(
            write(url, &f.editor, path, &body, 200),
            json!({"key":"a","id":"create","version":1,"commit":true})
        );
    }
    let text = edit("same", 1, json!({"text":"Morning"}));
    let speaker = edit("same", 1, json!({"speaker":"captain"}));
    assert_eq!(write(url, &f.editor, MAIN, &text, 200)["version"], 2);
    let saved = write(url, &f.owner, MAIN, &speaker, 200);
    assert_eq!(
        saved,
        json!({"key":"a","id":"same","version":3,"commit":true})
    );
    let conflict = edit("draft", 1, json!({"text":"Evening"}));
    assert_eq!(
        write(url, &f.editor, MAIN, &conflict, 409),
        json!({"error":"conflict","version":3})
    );
    // Missing edit targets are conflicts at both current and older bases.
    // A denied writer must never learn the current revision from a conflict.
    for base in [3, 2] {
        let mut missing = edit("missing", base, json!({"text":"Evening"}));
        missing["changes"][0]["edit"] = json!("absent");
        assert_eq!(
            write(url, &f.member, MAIN, &missing, 403),
            json!({"error":"denied"})
        );
        assert_eq!(
            write(url, &f.editor, MAIN, &missing, 409),
            json!({"error":"conflict","version":3})
        );
    }
    write(url, &f.editor, PORT, &port(), 200);
    let view = |url: &str, path: &str| read(url, &f.member, path);
    let snapshot = view(url, MAIN);
    assert_eq!(
        snapshot,
        json!({"key":"a","version":3,"value":{
            "flows":[{"id":"main","name":"Crossing"}],
            "nodes":[{"id":"a","flow":"main","speaker":"captain","text":"Morning"}],
            "connections":[]
        }})
    );
    assert_eq!(view(url, SIDE)["value"]["nodes"][0]["text"], "Welcome");
    assert_eq!(view(url, CAPTAIN)["version"], 1);
    assert_eq!(view(url, ROOT)["version"], 1);
    assert_eq!(view(url, ROOT)["value"], json!({"title":"Harbour"}));
    assert_eq!(
        view(url, "/projects"),
        json!({"items":[{"key":"a","version":1}],"next":null})
    );
    assert_eq!(
        view(url, "/projects/a/flows?limit=1"),
        json!({"items":[{"id":"main","version":3}],"next":"main"})
    );
    assert_eq!(
        view(url, "/projects/a/flows?after=main&limit=1"),
        json!({"items":[{"id":"side","version":1}],"next":null})
    );

    let node =
        json!({"document":"flows","item":"main","collection":"nodes","field":"speaker","id":"a"});
    let pin =
        json!({"document":"scenes","item":"port","collection":"pins","field":"sheet","id":"dock"});
    let links = view(url, CAPTAIN_USES);
    assert_eq!(links["items"], json!([node, pin]));
    assert_eq!(
        view(url, MAIN_USES)["items"],
        json!([
            {"document":"scenes","item":"port","collection":"pins","field":"flow","id":"dock"}
        ])
    );
    let first = view(url, &format!("{CAPTAIN_USES}?limit=1"));
    assert_eq!(first["items"], json!([node]));
    assert_eq!(first["version"], links["version"]);
    let next = first["next"].as_str().unwrap();
    assert!(!next.is_empty());
    assert_eq!(
        view(url, &format!("{CAPTAIN_USES}?after={next}&limit=1")),
        json!({"key":"a","version":links["version"],"items":[pin],"next":null})
    );
    for query in ["after=..", "after=%61", "after=YQ", "limit=1&limit=2"] {
        request(
            url,
            &f.member,
            "GET",
            &format!("{CAPTAIN_USES}?{query}"),
            "",
            400,
        );
    }
    // A later edit to an unrelated field must not recreate links or invalidate
    // the reference cursor. The old receipt must continue to name revision 3.
    let rename = json!({"id":"rename","version":3,"changes":[
        {"collection":"flows","edit":"main","set":{"name":"Sailing"}}
    ]});
    assert_eq!(write(url, &f.editor, MAIN, &rename, 200)["version"], 4);
    assert_eq!(view(url, CAPTAIN_USES), links);
    drop(host);

    let rows = history_rows(&mut f);
    f.rotate_and_audit(&project, rows);
    let recovered = f.start(&project);
    let url = &recovered.address;
    assert_eq!(write(url, &f.owner, MAIN, &speaker, 200), saved);
    write(
        url,
        &f.owner,
        MAIN,
        &edit("same", 3, json!({"speaker":"captain"})),
        403,
    );
    write(
        url,
        &f.owner,
        MAIN,
        &edit("same", 1, json!({"speaker":null})),
        403,
    );
    assert_eq!(read(url, &f.member, MAIN)["version"], 4);
    assert_eq!(read(url, &f.member, CAPTAIN_USES), links);
    assert_eq!(
        read(url, &f.member, FLOWS)["items"],
        json!([
            {"id":"main","version":4},{"id":"side","version":1}
        ])
    );
    assert_eq!(history_rows(&mut f), rows);
    drop(recovered);

    // Even after key rotation, the same Aiv record cannot be reopened as
    // a single aggregate by changing the manifest and approving new grants.
    let manifest = project.join("aiv.toml");
    let config = fs::read_to_string(&manifest).unwrap();
    let aggregate = config
        .lines()
        .filter(|line| !line.starts_with("documents =") && !line.starts_with("within ="))
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(manifest, aggregate).unwrap();
    let report = output(
        Command::new(KIT).arg("inspect").arg(&project).arg("--json"),
        true,
    );
    assert!(report["web"].get("documents").is_none());
    grants["policy"] = report["access"]["policy"].clone();
    f.replace_directory(&grants);
    output(&mut f.grants(&project, 1), false);
    output(f.cli(&project, "audit").arg("--json"), false);
    assert_eq!(history_rows(&mut f), rows);
}

fn history_rows(f: &mut Fixture) -> i64 {
    f.admin
        .query_one(&format!("SELECT count(*) FROM aiv_tx_{}.ledger", f.ns), &[])
        .unwrap()
        .get(0)
}

#[test]
fn deletion_checks_incoming_links_and_releases_only_the_active_slot() {
    let f = Fixture::new();
    let (project, _) = documents_with(&f, |config| {
        config.replace(
            "[web.collections.flows]\nlimit = 64",
            "[web.collections.flows]\nlimit = 2",
        )
    });
    let host = f.start(&project);
    let url = &host.address;
    init(&f, url, "a");
    let save = |path: &str, body: &Value, status| write(url, &f.editor, path, body, status);
    let read_as_member = |path: &str| read(url, &f.member, path);
    save(CAPTAIN, &sheet("captain"), 200);
    let mut opening = flow("main");
    opening["changes"][1]["put"]["speaker"] = json!("captain");
    save(MAIN, &opening, 200);
    save(SIDE, &flow("side"), 200);
    save(PORT, &port(), 200);
    let more = "/projects/a/flows/third";
    save(more, &flow("third"), 403);
    let remove_sheet = json!({"id":"delete","version":1,"changes":[
        {"collection":"sheets","remove":"captain"}
    ]});
    let remove_flow = json!({"id":"delete","version":1,"changes":[
        {"collection":"flows","remove":"main"},{"collection":"nodes","remove":"a"}
    ]});
    let old = read_as_member(CAPTAIN_USES);
    save(CAPTAIN, &remove_sheet, 403);
    save(MAIN, &remove_flow, 403);
    assert_eq!(read_as_member(CAPTAIN_USES), old);
    assert_eq!(read_as_member(MAIN)["version"], 1);
    save(more, &flow("third"), 403);

    let unpin = json!({"id":"unpin","version":1,"changes":[
        {"collection":"pins","remove":"dock"}
    ]});
    save(PORT, &unpin, 200);
    assert_eq!(read_as_member(MAIN_USES)["items"], json!([]));
    assert_eq!(
        read_as_member(CAPTAIN_USES)["items"],
        json!([old["items"][0]])
    );
    save(CAPTAIN, &remove_sheet, 403);
    let orphan = json!({"id":"orphan","version":1,"changes":[
        {"collection":"flows","remove":"main"}
    ]});
    save(MAIN, &orphan, 403);
    assert_eq!(save(MAIN, &remove_flow, 200)["version"], 2);
    assert_eq!(read_as_member(CAPTAIN_USES)["items"], json!([]));
    assert_eq!(save(CAPTAIN, &remove_sheet, 200)["version"], 2);
    for path in [MAIN, MAIN_USES, CAPTAIN, CAPTAIN_USES] {
        request(url, &f.member, "GET", path, "", 404);
    }
    let mut reuse = flow("main");
    reuse["id"] = json!("reuse");
    save(MAIN, &reuse, 409);
    save(more, &flow("third"), 200);
    assert_eq!(
        read_as_member(FLOWS),
        json!({"items":[
            {"id":"side","version":1},{"id":"third","version":1}
        ],"next":null})
    );
}

#[test]
fn grants_filter_documents_and_reverse_indexes_before_pagination_and_replay() {
    let f = Fixture::new();
    let (project, mut grants) = documents_with(&f, |mut config| {
        for field in ["scenes", "layers", "pins"] {
            config = config.replace(
                &format!(r#"{field} = "member""#),
                &format!(r#"{field} = "editor""#),
            );
        }
        config
    });
    regroup(
        &project,
        json!({
            "member": ["title", "sheets", "flows", "nodes", "connections"],
            "editor": ["scenes", "layers", "pins"],
            "owner": ["notes"]
        }),
    );
    let host = f.start(&project);
    let url = &host.address;
    init(&f, url, "a");
    let note = json!({"id":"create","version":0,"changes":[
        {"collection":"notes","put":{"id":"memo","text":PRIVATE}}
    ]});
    let memo = "/projects/a/notes/memo";
    write(url, &f.owner, memo, &note, 200);
    assert_eq!(
        read(url, &f.owner, memo)["value"]["notes"][0]["text"],
        PRIVATE
    );
    for token in [&f.editor, &f.member] {
        assert!(read(url, token, ROOT)["value"].get("notes").is_none());
        for path in [
            "/projects/a/notes",
            memo,
            "/projects/a/notes/absent",
            "/projects/a/notes/memo/references",
        ] {
            request(url, token, "GET", path, "", 403);
        }
        write(url, token, memo, &note, 403);
    }

    let mut opening = flow("main");
    opening["changes"][1]["put"]["speaker"] = json!("captain");
    write(url, &f.editor, CAPTAIN, &sheet("captain"), 200);
    write(url, &f.editor, MAIN, &opening, 200);
    let path = format!("{CAPTAIN_USES}?limit=1");
    let visible = read(url, &f.member, &path);
    assert_eq!(visible["items"].as_array().unwrap().len(), 1);
    assert_eq!(visible["next"], Value::Null);
    let before = read(url, &f.member, MAIN_USES);
    write(url, &f.editor, PORT, &port(), 200);
    // Neither the continuation nor the visible index revision can reveal
    // that a hidden scene added a pin to an otherwise readable document.
    assert_eq!(read(url, &f.member, &path), visible);
    assert_eq!(read(url, &f.member, MAIN_USES), before);
    let page = read(url, &f.editor, &path);
    let after = format!("{path}&after={}", page["next"].as_str().unwrap());
    assert_eq!(read(url, &f.editor, &after)["items"][0]["item"], "port");
    for path in [
        "/projects/a/scenes",
        PORT,
        "/projects/a/scenes/missing",
        "/projects/a/scenes/port/references",
    ] {
        request(url, &f.member, "GET", path, "", 403);
    }
    write(url, &f.member, MAIN, &opening, 403);
    request(url, "", "GET", MAIN, "", 403);
    grants["records"]["a"]["editors"] = json!([]);
    f.replace_directory(&grants);
    f.activate(&project, 1);
    for path in [FLOWS, MAIN, CAPTAIN_USES, &after] {
        request(url, &f.editor, "GET", path, "", 403);
    }
    write(url, &f.editor, MAIN, &opening, 403);
    assert_eq!(
        read(url, &f.editor, "/projects"),
        json!({"items":[],"next":null})
    );
    assert_eq!(read(url, &f.member, &path), visible);
}

#[test]
fn project_and_document_boundaries_block_cross_scope_writes_and_broken_batches() {
    let f = Fixture::new();
    let (project, _) = documents(&f);
    let host = f.start(&project);
    let url = &host.address;
    write(url, &f.owner, MAIN, &flow("main"), 403);
    request(url, &f.owner, "GET", FLOWS, "", 404);
    let preload = json!({"id":"seed","version":0,"value":seed()});
    request(url, &f.owner, "PUT", ROOT, &preload.to_string(), 403);
    init(&f, url, "a");
    init(&f, url, "b");
    let mut overwrite = parent();
    overwrite["id"] = json!("replace");
    overwrite["version"] = json!(1);
    overwrite["value"]["title"] = json!("Changed");
    request(url, &f.owner, "PUT", ROOT, &overwrite.to_string(), 403);
    change(url, &f.owner, &graph(), 404);
    for path in [
        "/projects/a/nodes",
        "/projects/a/nodes/a",
        "/projects/a/flows/main/nodes",
        "/projects/a/dialogue",
    ] {
        request(url, &f.owner, "GET", path, "", 404);
    }
    for path in [
        "/projects/a/flows?limit=0",
        "/projects/a/flows?limit=101",
        "/projects/a/flows?after=..",
        "/projects/a/flows?flow=other",
    ] {
        request(url, &f.owner, "GET", path, "", 400);
    }

    let other = "/projects/b/flows/main";
    write(url, &f.owner, other, &flow("main"), 200);
    write(
        url,
        &f.owner,
        "/projects/b/sheets/captain",
        &sheet("captain"),
        200,
    );
    for path in [
        "/projects/b/flows",
        other,
        "/projects/b/flows/main/references",
    ] {
        request(url, &f.editor, "GET", path, "", 403);
    }
    write(url, &f.editor, other, &flow("main"), 403);
    write(url, &f.owner, MAIN, &flow("side"), 403);
    write(url, &f.owner, MAIN, &flow("main"), 200);
    let mut side = flow("side");
    side["changes"][1]["put"]["id"] = json!("elsewhere");
    write(url, &f.owner, SIDE, &side, 200);
    let original = read(url, &f.member, MAIN);
    // The catalog and the link to the existing flow must roll back if
    // the pin's sheet exists only in another project.
    write(url, &f.owner, PORT, &port(), 403);
    assert_eq!(
        read(url, &f.member, "/projects/a/scenes")["items"],
        json!([])
    );
    assert_eq!(read(url, &f.member, MAIN_USES)["items"], json!([]));
    for invalid in [
        json!({"collection":"nodes","edit":"a","set":{"flow":"side"}}),
        json!({"collection":"nodes","edit":"a","set":{"speaker":"captain"}}),
        json!({"collection":"nodes","edit":"a","set":{"text":""}}),
        json!({"collection":"nodes","edit":"a","set":{"text":3}}),
        json!({"collection":"notes","put":{"id":"secret","text":PRIVATE}}),
        edge("missing", "elsewhere", "out", "in"),
        edge("loop", "a", "out", "in"),
    ] {
        let body = json!({"id":"check","version":1,"changes":[
            {"collection":"flows","edit":"main","set":{"name":"Rejected"}}, invalid
        ]});
        write(url, &f.owner, MAIN, &body, 403);
        assert_eq!(read(url, &f.member, MAIN), original);
    }
    assert_eq!(
        read(url, &f.owner, "/projects/b/sheets/captain/references")["items"],
        json!([])
    );
    // The failed requests reserved neither a revision nor a receipt.
    let valid = json!({"id":"check","version":1,"changes":[
        edge("local","elsewhere","out","in"),
        {"collection":"nodes","put":{"id":"elsewhere","flow":"main","speaker":null,"text":"Next"}}
    ]});
    assert_eq!(write(url, &f.owner, MAIN, &valid, 200)["version"], 2);
    // Both endpoints exist. Empty ports and duplicate directed connections
    // are business rules that remain in Aiv after removing redundant joins.
    for rejected in [
        edge("empty", "elsewhere", "", "in"),
        edge("repeat", "elsewhere", "out", "in"),
    ] {
        let body = json!({"id":"edge","version":2,"changes":[rejected]});
        write(url, &f.editor, MAIN, &body, 403);
    }
    assert_eq!(read(url, &f.member, MAIN)["version"], 2);
    // The local layer check must hold with no corresponding loop in Aiv.
    write(url, &f.owner, CAPTAIN, &sheet("captain"), 200);
    let another = json!({"id":"create","version":0,"changes":[
        {"collection":"scenes","put":{"id":"ship","name":"Ship"}},
        {"collection":"layers","put":{"id":"deck","scene":"ship"}}
    ]});
    write(url, &f.editor, "/projects/a/scenes/ship", &another, 200);
    let mut broken = port();
    broken["changes"][0]["put"]["layer"] = json!("deck");
    write(url, &f.editor, PORT, &broken, 403);
    request(url, &f.member, "GET", PORT, "", 404);
    assert_eq!(read(url, &f.member, MAIN_USES)["items"], json!([]));
    write(url, &f.editor, PORT, &port(), 200);
    assert_eq!(
        read(url, &f.owner, other),
        json!({"key":"b","version":1,"value":original["value"]})
    );
}

#[test]
fn total_project_content_can_exceed_one_frame_without_rewriting_siblings() {
    let mut f = Fixture::new();
    let (project, _) = documents(&f);
    let host = f.start(&project);
    let url = &host.address;
    init(&f, url, "a");
    let size = 300 * 1024;
    for id in ["main", "side", "third", "fourth"] {
        let mut batch = flow(id);
        batch["changes"][1]["put"]["text"] = json!("x".repeat(size));
        write(url, &f.editor, &format!("{FLOWS}/{id}"), &batch, 200);
    }
    // Verify the storage boundary independently of the public revision numbers.
    let sql = format!(
        "SELECT count(*), count(DISTINCT entity_key) FROM aiv_tx_{}.ledger WHERE octet_length(frame) >= {size}",
        f.ns
    );
    let large = f.admin.query_one(&sql, &[]).unwrap();
    assert_eq!(large.get::<_, i64>(0), 4);
    assert_eq!(large.get::<_, i64>(1), 4);
    let rows = history_rows(&mut f);
    write(
        url,
        &f.editor,
        MAIN,
        &edit("shorten", 1, json!({"text":"Short"})),
        200,
    );
    assert_eq!(history_rows(&mut f), rows + 1);
    assert_eq!(f.admin.query_one(&sql, &[]).unwrap().get::<_, i64>(0), 4);
    assert_eq!(
        read(url, &f.member, MAIN)["value"]["nodes"][0]["text"],
        "Short"
    );
    assert_eq!(
        read(url, &f.member, SIDE)["value"]["nodes"][0]["text"]
            .as_str()
            .unwrap()
            .len(),
        size
    );
    assert_eq!(
        read(url, &f.member, FLOWS)["items"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn document_pages_check_the_header_and_lookahead_but_do_not_open_large_bodies() {
    let mut f = Fixture::new();
    let (project, _) = documents(&f);
    let host = f.start(&project);
    let url = &host.address;
    let table = format!("aiv_tx_{}.ledger", f.ns);
    let first = "/projects/a/flows?limit=1";
    let list = |path, status| request(url, &f.member, "GET", path, "", status);
    let set_frame = |db: &mut Client, id: &[u8], bytes: &[u8]| {
        let query = format!("UPDATE {table} SET frame=$1 WHERE request_id=$2");
        assert_eq!(db.execute(&query, &[&bytes, &id]).unwrap(), 1);
    };
    let mut metadata = parent();
    metadata["value"]["title"] = json!("p".repeat(256 * 1024));
    request(url, &f.owner, "PUT", ROOT, &metadata.to_string(), 200);
    let largest = |db: &mut Client| {
        let query = format!(
            "SELECT request_id, frame FROM {table} ORDER BY octet_length(frame) DESC LIMIT 1"
        );
        let row = db.query_one(&query, &[]).unwrap();
        let frame: Vec<u8> = row.get(1);
        assert!(frame.starts_with(b"AIVDOC01"));
        (row.get::<_, Vec<u8>>(0), frame)
    };
    let (parent_id, parent_frame) = largest(&mut f.admin);
    write(url, &f.editor, MAIN, &flow("main"), 200);
    let mut side = flow("side");
    side["changes"][1]["put"]["text"] = json!("x".repeat(300 * 1024));
    write(url, &f.editor, SIDE, &side, 200);
    let (id, frame) = largest(&mut f.admin);
    assert!(frame.len() > 300 * 1024);
    let page = json!({"items":[{"id":"main","version":1}],"next":"main"});
    let projects = json!({"items":[{"key":"a","version":1}],"next":null});
    assert_eq!(list(first, 200), page);

    // A one-byte change in any part of the prefix or in the bound frame
    // length must prevent disclosure, even for an item beyond the page.
    for pos in [0, 8, 40, 52] {
        let mut damaged = frame.clone();
        damaged[pos] ^= 1;
        set_frame(&mut f.admin, &id, &damaged);
        list(first, 403);
        list(SIDE, 403);
        if pos == 8 {
            output(f.cli(&project, "audit").args(["--deep", "--json"]), false);
        }
    }
    // Neither a valid header for another entity nor stripping the header
    // to select the original encoding can authenticate the wrong body.
    let mut swapped = frame.clone();
    swapped[..68].copy_from_slice(&parent_frame[..68]);
    for changed in [&swapped[..], &frame[..frame.len() - 1], &frame[40..]] {
        set_frame(&mut f.admin, &id, changed);
        list(first, 403);
        list(SIDE, 403);
    }
    set_frame(&mut f.admin, &id, &frame);
    for field in ["request_id", "entity_key", "revision"] {
        let change = if field == "revision" {
            "revision = 3 - revision".to_owned()
        } else {
            format!("{field}=set_byte({field},0,get_byte({field},0) # 1)")
        };
        let query = format!("UPDATE {table} SET {change} WHERE frame=$1");
        assert_eq!(f.admin.execute(&query, &[&frame]).unwrap(), 1);
        list(first, 403);
        assert_eq!(f.admin.execute(&query, &[&frame]).unwrap(), 1);
        assert_eq!(list(first, 200), page);
    }
    let mut broken = parent_frame.clone();
    broken[8] ^= 1;
    set_frame(&mut f.admin, &parent_id, &broken);
    list("/projects", 403);
    list(FLOWS, 403);

    // Deliberately damage only the ciphertext. Revision reads still work.
    // Reading the value or auditing the entire history must reject it.
    for (request_id, original, path) in [(&parent_id, &parent_frame, ROOT), (&id, &frame, SIDE)] {
        let mut damaged = original.clone();
        damaged[68] ^= 1;
        set_frame(&mut f.admin, request_id, &damaged);
        assert_eq!(list("/projects", 200), projects);
        assert_eq!(list(first, 200), page);
        assert_eq!(list(FLOWS, 200)["items"][1]["id"], "side");
        list(path, 403);
        if path == SIDE {
            output(f.cli(&project, "audit").args(["--deep", "--json"]), false);
        }
        set_frame(&mut f.admin, request_id, original);
    }
    assert_eq!(list(SIDE, 200)["version"], 1);
}

#[test]
fn document_pages_keep_the_full_command_budget_and_authenticate_legacy_rows() {
    let mut f = Fixture::new();
    let (project, _) = documents(&f);
    let host = f.start(&project);
    let url = &host.address;
    init(&f, url, "a");
    // Two equal-length IDs give equal command overhead. Size the second
    // command to fill the original 1 MiB budget down to its last byte.
    let table = format!("aiv_tx_{}.ledger", f.ns);
    let sample_size = 8192;
    let mut sample = flow("main");
    sample["changes"][1]["put"]["text"] = json!("x".repeat(sample_size));
    write(url, &f.editor, MAIN, &sample, 200);
    let encoded: i32 = f
        .admin
        .query_one(
            &format!("SELECT max(octet_length(frame)) FROM {table}"),
            &[],
        )
        .unwrap()
        .get(0);
    let size = 1_048_576 - (encoded as usize - 68 - sample_size);
    let mut full = flow("side");
    full["changes"][1]["put"]["text"] = json!("x".repeat(size));
    write(url, &f.editor, SIDE, &full, 200);
    let row = f
        .admin
        .query_one(
            &format!("SELECT frame FROM {table} WHERE octet_length(frame)=1048604"),
            &[],
        )
        .unwrap();
    let frame: Vec<u8> = row.get(0);
    assert!(!frame.starts_with(b"AIVDOC01"));
    let expected =
        json!({"items":[{"id":"main","version":1},{"id":"side","version":1}],"next":null});
    assert_eq!(read(url, &f.member, FLOWS), expected);
    let flip = format!(
        "UPDATE {table} SET frame=set_byte(frame,100,get_byte(frame,100) # 1)
         WHERE octet_length(frame)=1048604"
    );
    assert_eq!(f.admin.execute(&flip, &[]).unwrap(), 1);
    request(url, &f.member, "GET", "/projects/a/flows?limit=1", "", 403);
    assert_eq!(f.admin.execute(&flip, &[]).unwrap(), 1);
    drop(host);
    let rows = history_rows(&mut f);
    f.rotate_and_audit(&project, rows);
    let host = f.start(&project);
    assert_eq!(read(&host.address, &f.member, FLOWS), expected);
    assert_eq!(
        write(&host.address, &f.editor, SIDE, &full, 200)["version"],
        1
    );
}

#[test]
#[ignore = "requires AIV_TEST_LEGACY_KIT pointing to a trusted dev.27 aivk"]
fn document_pages_read_a_real_dev27_history_through_upgrade_and_rotation() {
    let mut f = Fixture::new();
    f.kit = std::env::var_os("AIV_TEST_LEGACY_KIT").unwrap().into();
    let version = Command::new(&f.kit).arg("--version").output().unwrap();
    assert!(version.status.success());
    assert_eq!(version.stdout, b"aivk 0.2.0-dev.27\n");
    let (project, _) = documents(&f);
    let old = f.start(&project);
    init(&f, &old.address, "a");
    let receipt = write(&old.address, &f.editor, MAIN, &flow("main"), 200);
    write(&old.address, &f.editor, SIDE, &flow("side"), 200);
    drop(old);
    let rows = history_rows(&mut f);
    let indexed = |f: &mut Fixture| {
        let sql = format!(
            "SELECT count(*) FROM aiv_tx_{}.ledger WHERE substr(frame,1,8)='AIVDOC01'::bytea",
            f.ns
        );
        f.admin.query_one(&sql, &[]).unwrap().get::<_, i64>(0)
    };
    assert_eq!(indexed(&mut f), 0);

    f.kit = KIT.into();
    let upgraded = f.start(&project);
    let url = &upgraded.address;
    assert_eq!(read(url, &f.member, "/projects")["items"][0]["key"], "a");
    assert_eq!(read(url, &f.member, FLOWS)["items"][0]["version"], 1);
    assert_eq!(write(url, &f.editor, MAIN, &flow("main"), 200), receipt);
    let change = edit("after", 1, json!({"text":"After upgrade"}));
    assert_eq!(write(url, &f.editor, MAIN, &change, 200)["version"], 2);
    let expected =
        json!({"items":[{"id":"main","version":2},{"id":"side","version":1}],"next":null});
    assert_eq!(read(url, &f.member, FLOWS), expected);
    assert_eq!(indexed(&mut f), 1);
    drop(upgraded);

    f.rotate_and_audit(&project, rows + 1);
    assert_eq!(indexed(&mut f), rows + 1);
    let recovered = f.start(&project);
    let url = &recovered.address;
    assert_eq!(read(url, &f.member, FLOWS), expected);
    assert_eq!(write(url, &f.editor, MAIN, &flow("main"), 200), receipt);
    assert_eq!(
        read(url, &f.member, MAIN)["value"]["nodes"][0]["text"],
        "After upgrade"
    );
}

#[test]
fn the_number_of_changed_targets_is_bounded_even_for_one_batch_of_small_items() {
    let mut f = Fixture::new();
    let (project, _) = documents(&f);
    let host = f.start(&project);
    let url = &host.address;
    init(&f, url, "a");
    let mut scene = port();
    let changes = scene["changes"].as_array_mut().unwrap();
    let pin = changes.remove(0);
    for i in 0..33 {
        let id = format!("dest{i}");
        for (root, body) in [("flows", flow(&id)), ("sheets", sheet(&id))] {
            write(
                url,
                &f.editor,
                &format!("/projects/a/{root}/{id}"),
                &body,
                200,
            );
        }
        let mut next = pin.clone();
        next["put"]["id"] = json!(id);
        next["put"]["sheet"] = json!(id);
        next["put"]["flow"] = json!(id);
        changes.push(next);
    }
    let before = history_rows(&mut f);
    write(url, &f.editor, PORT, &scene, 403);
    assert_eq!(history_rows(&mut f), before);
    scene["changes"].as_array_mut().unwrap().pop();
    write(url, &f.editor, PORT, &scene, 200);
    assert_eq!(
        read(url, &f.member, "/projects/a/flows/dest31/references")["items"][0]["id"],
        "dest31"
    );
    assert_eq!(
        read(url, &f.member, "/projects/a/flows/dest32/references")["items"],
        json!([])
    );
}

#[test]
fn the_guarded_pipe_cannot_replace_documents_with_a_project_payload() {
    let f = Fixture::new();
    let (project, _) = documents(&f);
    let mut pipe = f
        .cli(&project, "run")
        .env("AIV_IDENTITY_FILE", f.root.path().join("directory"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = pipe.stdin.take().unwrap();
    let mut start = parent();
    start["key"] = json!("a");
    let mut injected = start.clone();
    injected["value"]["flows"] = json!([{"id":"main","name":"Smuggled"}]);
    let mut replace = start.clone();
    replace["version"] = json!(1);
    replace["id"] = json!("replace");
    for command in [injected, start, replace, json!({"key":"a"})] {
        writeln!(input, "{} {command}", f.owner).unwrap();
    }
    drop(input);
    let result = pipe.wait_with_output().unwrap();
    assert!(result.status.success());
    let replies = serde_json::Deserializer::from_slice(&result.stdout)
        .into_iter::<Value>()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(
        json!(replies),
        json!([
            {"error":"denied"}, {"id":"start","key":"a","version":1,"commit":true},
            {"error":"denied"}, {"key":"a","version":1,"value":{"title":"Harbour"}}
        ])
    );
    let host = f.start(&project);
    assert_eq!(
        read(&host.address, &f.member, FLOWS),
        json!({"items":[],"next":null})
    );
    write(&host.address, &f.editor, MAIN, &flow("main"), 200);
    init(&f, &host.address, "a");
    assert_eq!(read(&host.address, &f.member, MAIN)["version"], 1);
}
