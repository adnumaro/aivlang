//! Exercise the opt-in collection through the real task listener and sealed ledger.
use super::*;

fn enable_collection(project: &Path) {
    let path = project.join("aiv.toml");
    let config = fs::read_to_string(&path)
        .unwrap()
        .replace("[web]", "[web]\ncollection = true");
    fs::write(path, config).unwrap();
}

fn check_inputs(url: &str, owner: &str) {
    for token in ["", secret().as_str(), digest(owner).as_str()] {
        request(url, token, "GET", "/tasks", "", 403);
    }
    request(url, owner, "POST", "/tasks", "", 405);
    request(url, owner, "GET", "/tasks/", "", 404);
    request(url, owner, "GET", "/tasks", "{}", 400);
    for query in [
        "",
        "limit=0",
        "limit=101",
        "limit=01",
        "limit=-1",
        "limit=+1",
        "limit=1.0",
        "limit=999999999999999999999",
        "limit=",
        "limit=1&limit=2",
        "after=",
        "after=.",
        "after=..",
        "after=%61",
        "after=a?limit=1",
        "after=a/b",
        "after=a&after=b",
        "after=a&",
        "key=a",
        "limit=1&fields=notes",
    ] {
        request(url, owner, "GET", &format!("/tasks?{query}"), "", 400);
    }
    let long = format!("/tasks?after={}", "x".repeat(129));
    request(url, owner, "GET", &long, "", 400);
}

#[test]
fn enabling_collection_requires_activation_and_preserves_the_pipe_boundary() {
    let f = Fixture::new();
    let (project, _) = tasks(&f);
    enable_collection(&project);
    let policy = output(
        Command::new(KIT).arg("inspect").arg(&project).arg("--json"),
        true,
    );
    // Both dot segments are valid identifiers on the authenticated pipe.
    // Neither has an addressable route on the web.
    let grant = json!({"owner":"alice","members":[],"editors":[],"revision":0,"approvals":[]});
    f.replace_directory(&json!({
        "namespace":f.ns, "policy":policy["access"]["policy"],
        "tokens":{(digest(&f.owner)):"alice"},
        "records":{".":grant, "..":grant, "list":grant}
    }));
    let host = f.start(&project);
    let list = |code| request(&host.address, &f.owner, "GET", "/tasks", "", code);
    list(403);
    f.activate(&project, 1);
    let mut pipe = f
        .cli(&project, "run")
        .env("AIV_IDENTITY_FILE", f.root.path().join("directory"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = pipe.stdin.take().unwrap();
    for key in [".", "..", "list"] {
        let body = json!({"key":key, "id":key, "version":0,
            "value":{"title":"Pipe","status":"Open","effort":1,"notes":PRIVATE}});
        writeln!(input, "{} {body}", f.owner).unwrap();
    }
    let attempt = json!({"collection":true,"limit":1});
    writeln!(input, "{} {attempt}", f.owner).unwrap();
    drop(input);
    let out = pipe.wait_with_output().unwrap();
    assert!(out.status.success());
    let replies = serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter::<Value>()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(replies.len(), 4);
    assert!(replies[..3].iter().all(|r| r["commit"] == true));
    assert_eq!(replies[3], json!({"error":"denied"}));
    assert_eq!(
        list(200),
        json!({"items":[{"key":"list","version":1}],"next":null})
    );
    output(
        f.grants(&project, 2)
            .arg("--disable")
            .env_remove("AIV_IDENTITY_FILE"),
        true,
    );
    list(403);
}

#[test]
fn pages_only_existing_authorized_revisions_and_rechecks_live_grants() {
    let mut f = Fixture::new();
    let (project, policy) = tasks_with(&f, enable_collection);
    let outsider = secret();
    let mut directory = json!({
        "namespace":f.ns, "policy":policy["access"]["policy"],
        "tokens":{(digest(&f.owner)):"alice", (digest(&f.editor)):"bob",
                  (digest(&f.member)):"reader", (digest(&outsider)):"outsider"},
        "records":{}
    });

    // The owner has 101 existing records. Hidden and uncreated keys sit
    // both between and beyond the reader's three existing records.
    let mut keys = ["A", "B-hidden", "a", "a:1"].map(String::from).to_vec();
    keys.extend((0..97).map(|i| format!("x-{i:02}")));
    for key in &keys {
        directory["records"][key] = json!({
            "owner":"alice", "members":[], "editors":[], "revision":0, "approvals":[]
        });
    }
    for key in ["A", "a", "a:1", "C", "a.0", "z"] {
        directory["records"][key] = json!({
            "owner":"alice", "members":["reader"], "editors":[], "revision":0, "approvals":[]
        });
    }
    directory["records"]["a"]["editors"] = json!(["bob"]);
    f.replace_directory(&directory);
    f.activate(&project, 1);
    let host = f.start(&project);
    let url = &host.address;
    let member = f.member.as_str();
    let list = |token, path| request(url, token, "GET", path, "", 200);
    let empty = json!({"items":[], "next":null});
    assert_eq!(list(&f.owner, "/tasks"), empty);
    check_inputs(url, &f.owner);

    let task = json!({"title":"Build shelves","status":"Open","effort":9,"notes":PRIVATE});
    for key in keys.iter().rev() {
        let path = format!("/tasks/{key}");
        let body = json!({"id":key,"version":0,"value":task}).to_string();
        assert_eq!(
            request(url, &f.owner, "PUT", &path, &body, 200)["version"],
            1
        );
    }
    let first = json!({"items":[{"key":"A","version":1}], "next":"A"});
    assert_eq!(list(member, "/tasks?limit=1"), first);
    let mut done = json!({"id":"finish","version":1,"value":task});
    done["value"]["status"] = json!("Done");
    assert_eq!(
        request(url, &f.owner, "PUT", TASK, &done.to_string(), 200)["version"],
        2
    );

    // Updating a key does not move it. Neither grants nor earlier ledger
    // versions supply the revision number. A cursor confers no authority.
    let a = json!({"key":"a","version":2});
    let last = json!({"key":"a:1","version":1});
    let tail = json!({"items":[a,last], "next":null});
    assert_eq!(list(member, "/tasks?after=A&limit=2"), tail);
    assert_eq!(list(member, "/tasks?limit=2&after=B-hidden"), tail);
    assert_eq!(list(member, "/tasks?after=B"), tail);
    assert_eq!(list(member, "/tasks?after=a:1"), empty);
    assert_eq!(list(&outsider, "/tasks"), empty);
    assert_eq!(list(&f.editor, "/tasks"), json!({"items":[a],"next":null}));
    request(url, member, "GET", "/tasks/B-hidden", "", 403);
    request(url, member, "GET", "/tasks/a.0", "", 404);

    let items = keys
        .iter()
        .map(|key| {
            let version = if key == "a" { 2 } else { 1 };
            json!({"key":key, "version":version})
        })
        .collect::<Vec<_>>();
    for (path, limit) in [("/tasks", 20), ("/tasks?limit=100", 100)] {
        assert_eq!(
            list(&f.owner, path),
            json!({"items":items[..limit],"next":keys[limit-1]})
        );
    }
    assert_eq!(
        list(&f.owner, "/tasks?after=x-95"),
        json!({"items":[items[100]],"next":null})
    );

    directory["records"]["a"]["members"] = json!([]);
    directory["records"].as_object_mut().unwrap().remove("x-96");
    directory["tokens"]
        .as_object_mut()
        .unwrap()
        .remove(&digest(&f.editor));
    let resume = "/tasks?after=A";
    replace_during_read(
        &f,
        || request(url, member, "GET", resume, "", 403),
        || f.replace_directory(&directory),
    );
    request(url, &f.owner, "GET", "/tasks", "", 403);
    request(url, &outsider, "GET", "/tasks", "", 403);
    f.activate(&project, 2);
    request(url, &f.editor, "GET", "/tasks", "", 403);
    request(url, member, "GET", TASK, "", 403);
    assert_eq!(list(member, resume), json!({"items":[last],"next":null}));
    assert_eq!(list(&f.owner, "/tasks?after=x-95"), empty);

    // Only the now-revoked task has a second revision. Corruption of this
    // frame must fail the owner's page even when it is only the lookahead.
    let sql = format!(
        "UPDATE aiv_tx_{}.ledger SET frame=set_byte(frame,0,get_byte(frame,0) # 1) WHERE revision=2",
        f.ns
    );
    assert_eq!(f.admin.execute(&sql, &[]).unwrap(), 1);
    request(url, &f.owner, "GET", "/tasks?limit=2", "", 403);
    request(url, &f.owner, "GET", "/tasks", "", 403);
    assert_eq!(
        list(member, "/tasks"),
        json!({"items":[{"key":"A","version":1},last],"next":null})
    );
}
