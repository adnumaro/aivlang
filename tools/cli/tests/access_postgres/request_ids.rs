//! What one person or one row may stand in for in a service with roles.
use super::*;

const NEW: &str = r#"{"title":"Build shelves","status":"Open","effort":9,"notes":"Mine"}"#;

fn create(id: &str) -> String {
    format!(r#"{{"id":"{id}","version":0,"value":{NEW}}}"#)
}

/// Alice owns `a` and `c`, and Bob owns `b`. Neither can read what the other has.
fn two_owners(f: &Fixture) -> Host {
    let (project, policy) = tasks(f);
    let grant =
        |owner: &str| json!({"owner":owner,"members":[],"editors":[],"revision":0,"approvals":[]});
    f.replace_directory(&json!({
        "namespace":f.ns, "policy":policy["access"]["policy"],
        "tokens":{(digest(&f.owner)):"alice", (digest(&f.editor)):"bob"},
        "records":{"a":grant("alice"), "b":grant("bob"), "c":grant("alice")}
    }));
    f.activate(&project, 1);
    f.start(&project)
}

/// Nobody can know which ids other people have used. So an id counts for one
/// person on one record, and there it still brings back its first receipt.
#[test]
fn a_request_id_of_one_person_does_not_block_another() {
    let f = Fixture::new();
    let host = two_owners(&f);
    let put = |token: &str, path: &str, body: &str| {
        let reply = request(&host.address, token, "PUT", path, body, 200);
        assert_eq!(reply["commit"], true);
    };
    let finish = |id: &str| {
        create(id)
            .replace(r#""version":0"#, r#""version":1"#)
            .replace("Open", "Done")
    };
    put(&f.owner, "/tasks/a", &create("create"));
    put(&f.editor, "/tasks/b", &create("mine"));
    put(&f.editor, "/tasks/b", &finish("create"));
    // Alice may use her own id again on another record of hers.
    put(&f.owner, "/tasks/c", &create("create"));
    // On the same record it is a retry, and another change cannot take it.
    let first = request(
        &host.address,
        &f.owner,
        "PUT",
        "/tasks/a",
        &create("create"),
        200,
    );
    assert_eq!(
        (&first["id"], &first["version"]),
        (&json!("create"), &json!(1))
    );
    request(
        &host.address,
        &f.owner,
        "PUT",
        "/tasks/a",
        &finish("create"),
        403,
    );
}

/// Each stored version is bound to its row. Somebody who can write to the
/// tables cannot show the contents of one record, or of an old version, as
/// another one.
#[test]
fn a_stored_version_cannot_stand_in_for_another() {
    let mut f = Fixture::new();
    let host = two_owners(&f);
    let url = host.address.clone();
    let (alice, bob) = (f.owner.clone(), f.editor.clone());
    let table = format!("aiv_tx_{}.ledger", f.ns);
    request(&url, &alice, "PUT", "/tasks/a", &create("a1"), 200);
    let done = create("a2")
        .replace(r#""version":0"#, r#""version":1"#)
        .replace("Open", "Done");
    request(&url, &alice, "PUT", "/tasks/a", &done, 200);
    request(&url, &bob, "PUT", "/tasks/b", &create("b1"), 200);

    let rows = f
        .admin
        .query(
            &format!(
                "SELECT request_id, frame, revision, count(*) OVER (PARTITION BY entity_key)
                 FROM {table} ORDER BY 4 DESC, 3"
            ),
            &[],
        )
        .unwrap();
    let row = |i: usize| (rows[i].get::<_, Vec<u8>>(0), rows[i].get::<_, Vec<u8>>(1));
    let (old, new, other) = (row(0), row(1), row(2));
    let mut set = |id: &[u8], frame: &[u8]| {
        let sql = format!("UPDATE {table} SET frame=$1 WHERE request_id=$2");
        assert_eq!(f.admin.execute(&sql, &[&frame, &id]).unwrap(), 1);
    };
    let read = |token: &str, path: &str, code| request(&url, token, "GET", path, "", code);
    // Bob's row with Alice's record, then her last version with the one before.
    for (target, source, token, path) in [
        (&other, &new, &bob, "/tasks/b"),
        (&new, &old, &alice, "/tasks/a"),
        (&new, &other, &alice, "/tasks/a"),
    ] {
        set(&target.0, &source.1);
        read(token, path, 403);
        set(&target.0, &target.1);
        read(token, path, 200);
    }
    assert_eq!(read(&alice, "/tasks/a", 200)["value"]["status"], "Done");
}
