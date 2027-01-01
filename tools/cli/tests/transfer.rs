#![cfg(feature = "server")]
//! Fault injection on two disposable primaries. Only the test administrator
//! can change old rows. All edits, retries and moves use the real service.
#![cfg(unix)]
#[path = "shards/support.rs"]
mod support;

use serde_json::{Value, json};
use std::fs;
use support::{Cluster, Web, checked};

fn edit(web: &Web, key: &str, version: u64, text: &str) {
    let id = format!("line{version}");
    let body = json!({"id":id,"version":version,"changes":[
        {"collection":"nodes","edit":"a","set":{"text":text}}
    ]});
    assert_eq!(
        web.call("POST", &format!("/projects/{key}/flows/main/changes"), body),
        (
            200,
            json!({"key":key,"id":id,"version":version+1,"commit":true})
        )
    );
}

fn read(web: &Web, key: &str, version: u64, text: &str) {
    let (status, body) = web.call("GET", &format!("/projects/{key}/flows/main"), Value::Null);
    assert_eq!(status, 200);
    assert_eq!(body["version"], version);
    assert_eq!(body["value"]["nodes"][0]["text"], text);
}

fn refuses(cluster: &Cluster) {
    let result = cluster.command("rebalance").output().unwrap();
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    let message = String::from_utf8_lossy(&result.stderr);
    assert!(message.contains("Rebalance incomplete"));
    assert!(!message.contains("postgresql://"));
    assert!(!message.contains(&*cluster.key));
}

#[test]
#[ignore = "alters old receipts on temporary PostgreSQL primaries"]
fn corrupt_or_missing_old_receipt_blocks_the_copy_but_not_other_writes() {
    let cluster = Cluster::movable();
    let web = cluster.start_web();
    web.seed();
    let [east, west] = cluster.primaries.as_slice() else {
        unreachable!()
    };
    // Cross a cursor batch boundary. Revision two is no longer the head.
    for v in 1..=17 {
        edit(&web, "a", v, &format!("text{v}"));
    }
    let table = format!("aiv_tx_{}.ledger", cluster.ns);
    let mut db = east.db();
    db.batch_execute(&format!(
        "CREATE TEMP TABLE receipt AS SELECT * FROM {table} WHERE revision=2"
    ))
    .unwrap();
    // Change the body while preserving the authenticated revision header.
    assert_eq!(
        db.execute(
            &format!(
                "UPDATE {table} SET frame=set_byte(frame,octet_length(frame)-1,
         get_byte(frame,octet_length(frame)-1) # 1) WHERE revision=2"
            ),
            &[]
        )
        .unwrap(),
        1
    );
    refuses(&cluster);
    assert_eq!(west.count(), 0);
    read(&web, "a", 18, "text17");
    edit(&web, "h", 1, "still available");
    assert_eq!(
        db.execute(
            &format!("DELETE FROM {table} WHERE request_id IN (SELECT request_id FROM receipt)"),
            &[]
        )
        .unwrap(),
        1
    );
    refuses(&cluster);
    assert_eq!(west.count(), 0);
    read(&web, "h", 2, "still available");
    edit(&web, "a", 18, "during recovery");
    db.batch_execute(&format!("INSERT INTO {table} SELECT * FROM receipt"))
        .unwrap();
    let result = checked(&mut cluster.command("rebalance"));
    assert_eq!(result["resumed"], 1);
    edit(&web, "a", 1, "text1");
    read(&web, "a", 19, "during recovery");
}

#[test]
#[ignore = "simulates a damaged archive on two temporary PostgreSQL primaries"]
fn return_requires_contiguous_markers_and_an_exact_subset_of_the_current_history() {
    let cluster = Cluster::movable();
    let web = cluster.start_web();
    web.seed();
    edit(&web, "a", 1, "shared prefix");
    edit(&web, "a", 2, "original tail");
    let result = checked(&mut cluster.command("rebalance"));
    assert_eq!(result["moved"], 4);
    let [east, west] = cluster.primaries.as_slice() else {
        unreachable!()
    };
    // The four remaining grants live on west. The next pass returns a and b.
    let path = cluster.root.path().join("directory");
    let mut directory: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    directory["records"]
        .as_object_mut()
        .unwrap()
        .retain(|key, _| key.as_str() <= "d");
    fs::write(&path, serde_json::to_vec(&directory).unwrap()).unwrap();
    for db in &cluster.primaries {
        checked(cluster.node("grants", db).args(["--expect", "1"]));
    }

    let table = format!("aiv_tx_{}.ledger", cluster.ns);
    let mut archive = east.db();
    let mut current = west.db();
    // At this point only a's document has reached revision three. Save
    // the exact receipt ID before the return adds another control frame.
    let tail: Vec<u8> = current
        .query_one(
            &format!("SELECT request_id FROM {table} WHERE revision=3"),
            &[],
        )
        .unwrap()
        .get(0);
    // Only the four release markers have exactly two revisions on east.
    // Remove their old prepare records but keep the latest redirect intact.
    archive
        .batch_execute(&format!(
            "CREATE TEMP TABLE markers AS SELECT * FROM {table} WHERE revision=1 AND
         entity_key IN (SELECT entity_key FROM {table} GROUP BY entity_key HAVING max(revision)=2)"
        ))
        .unwrap();
    assert_eq!(
        archive
            .execute(
                &format!(
                    "DELETE FROM {table} WHERE request_id IN (SELECT request_id FROM markers)"
                ),
                &[]
            )
            .unwrap(),
        4
    );
    refuses(&cluster);
    read(&web, "a", 3, "original tail");
    edit(&web, "d", 1, "unaffected");
    archive
        .batch_execute(&format!("INSERT INTO {table} SELECT * FROM markers"))
        .unwrap();

    // Simulate a stale restore on west. Every remaining frame verifies but
    // the archived third revision on east is absent from the source.
    assert_eq!(
        current
            .execute(
                &format!("DELETE FROM {table} WHERE request_id=$1"),
                &[&tail]
            )
            .unwrap(),
        1
    );
    refuses(&cluster);
    read(&web, "a", 2, "shared prefix");

    // A valid new command under the same request ID and version still
    // conflicts with the archived bytes. No handoff may conceal the fork.
    edit(&web, "a", 2, "different tail");
    refuses(&cluster);
    read(&web, "a", 3, "different tail");
    read(&web, "d", 2, "unaffected");
    assert_eq!(
        archive
            .execute(&format!("DELETE FROM {table} WHERE revision=3"), &[])
            .unwrap(),
        1
    );
    let result = checked(&mut cluster.command("rebalance"));
    assert_eq!(result["resumed"], 1);
    edit(&web, "a", 2, "different tail");
    read(&web, "a", 3, "different tail");
}
