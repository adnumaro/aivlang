//! A single ordered edit crosses two full read windows and one partial window.
use super::*;

#[test]
fn permuted_edits_preserve_latest_versions_and_order_across_windows() {
    let f = Fixture::new();
    let project = super::units::pool(&f);
    let host = launch(&f, &project, 103);
    let url = &host.address;
    let quota = |pool: &str, version: i64, limit: i64, status| {
        let body = json!({"id":format!("quota_{pool}_{version}_{limit}"),
            "version":version,"value":{"quota":limit}});
        request(
            url,
            &f.owner,
            "PUT",
            &format!("/pools/{pool}"),
            &body.to_string(),
            status,
        );
    };
    let post = |path: &str, body: &Value, status| {
        request(url, &f.editor, "POST", path, &body.to_string(), status)
    };
    quota("a", 0, 513, 200);
    quota("b", 0, 5, 200);
    let other = post(
        "/pools/b/loads",
        &json!({"id":"other","input":{"amount":5}}),
        200,
    );
    let loads = "/pools/a/loads";
    let seed = (1..=18).map(|p| json!({"amount":p})).collect::<Vec<_>>();
    let created = post(loads, &json!({"id":"seed","items":seed}), 200);
    let key = |p: usize| created["items"][p - 1]["key"].as_str().unwrap();

    // The last requested row holds revision 2. Its release is needed to
    // pay for increases in both earlier windows (509 units before, 513 after).
    post(
        &format!("{loads}/{}/change", key(12)),
        &json!({"id":"reserve","version":1,"input":{"amount":350}}),
        200,
    );
    let order = [
        1, 8, 15, 4, 11, 18, 7, 14, 3, 10, 17, 6, 13, 2, 9, 16, 5, 12,
    ];
    let version = |p: usize| if p == 12 { 2 } else { 1 };
    let changes = order
        .iter()
        .enumerate()
        .map(|(i, &p)| json!({"key":key(p),"version":version(p),"input":{"amount":20+i}}))
        .collect::<Vec<_>>();
    let batch = json!({"id":"rebalance","items":changes});
    let path = format!("{loads}/change");
    // Keep this attempt within quota even if a buggy lookup returns the
    // historical weight of 12 instead of the current 350.
    let mut stale = batch.clone();
    for (i, &p) in order.iter().enumerate() {
        stale["items"][i]["input"]["amount"] = json!(p - 1);
    }
    stale["items"][17]["version"] = json!(1);
    post(&path, &stale, 403);
    let mut foreign = batch.clone();
    foreign["items"][16]["key"] = other["key"].clone();
    post(&path, &foreign, 403);

    let read = |pool: &str, id: &str| {
        request(
            url,
            &f.owner,
            "GET",
            &format!("/pools/{pool}/loads/{id}"),
            "",
            200,
        )
    };
    for p in 1..=18 {
        let row = read("a", key(p));
        assert_eq!(row["version"], version(p));
        assert_eq!(row["value"]["weight"], if p == 12 { 350 } else { p });
    }
    let untouched = read("b", other["key"].as_str().unwrap());
    assert_eq!(untouched["version"], 1);
    assert_eq!(untouched["value"]["weight"], 5);

    // Both failed attempts left the same request ID available.
    let receipt = post(&path, &batch, 200);
    assert_eq!(post(&path, &batch, 200), receipt);
    assert_eq!(receipt["items"].as_array().unwrap().len(), order.len());
    let mut total = 0;
    for (i, p) in order.into_iter().enumerate() {
        let mut expected = json!({"key":key(p),"position":p,"version":version(p)+1,"created":103});
        assert_eq!(receipt["items"][i], expected);
        expected["value"] = json!({"weight":20+i});
        let row = read("a", key(p));
        assert_eq!(row, expected);
        total += row["value"]["weight"].as_i64().unwrap();
    }
    assert_eq!(total, 513);
    quota("a", 1, total - 1, 403);
    quota("a", 1, total, 200);
}
