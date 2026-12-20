//! A pool charges the weight of each stored load, independently of its position.
use super::*;
use std::sync::Barrier;

const LOADS: &str = "/pools/a/loads";

pub(super) fn pool(f: &Fixture) -> PathBuf {
    let project = f.root.path().join("pool");
    let src = project.join("src");
    fs::create_dir_all(&src).unwrap();
    let manifest = r#"edition = 4
entry = "pool"

[modules.pool]
exports = ["main", "create", "change"]
imports = ["domain"]

[modules.domain]
exports = []

[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_EDITORIAL_KEY"

[postgres]
role = "aiv_pool"

[access]
read = { quota = "editor" }

[web]
base = "/pools"

[web.records.loads]
create = "pool.create"
write = "editor"
capacity = "quota"
units = "weight"
test_clock = true

[web.records.loads.update]
change = "pool.change"
"#;
    fs::write(
        project.join("aiv.toml"),
        manifest.replace("aiv_pool", &f.login),
    )
    .unwrap();
    fs::write(
        src.join("domain.aivl"),
        "pub type Pool { Pool(quota: Int) }\n\
         pub type Load { Load(weight: Int) }\n\
         pub type Slot { Slot(position: Int) }\n\
         pub type Amount { Amount(amount: Int) }\n",
    )
    .unwrap();
    // Both handlers accept negative amounts. The host checks the resulting
    // weight, including when a negative item would keep the sum in range.
    fs::write(
        src.join("pool.aivl"),
        r#"main pool:domain.Pool = pool.quota >= 0

create slot:domain.Slot pool:domain.Pool input:domain.Amount =
  slot.position > 0 && pool.quota >= 0 -> Ok(domain.Load(input.amount))
  _ -> ~e(Nil)

change slot:domain.Slot pool:domain.Pool old:domain.Load input:domain.Amount =
  slot.position > 0 && pool.quota >= 0 && old.weight != input.amount -> Ok(domain.Load(input.amount))
  _ -> ~e(Nil)
"#,
    )
    .unwrap();
    deploy_records(f, project).0
}

#[test]
fn two_hosts_charge_only_the_final_weight_once_and_never_reuse_positions() {
    let f = Fixture::new();
    let project = pool(&f);
    let hosts = [launch(&f, &project, 101), launch(&f, &project, 102)];
    let [a, b] = hosts.each_ref().map(|h| h.address.as_str());
    let editor = f.editor.as_str();
    let quota = |version: i64, limit: i64, status| {
        let body = json!({"id":format!("quota_{version}_{limit}"),"version":version,
                          "value":{"quota":limit}});
        request(a, &f.owner, "PUT", "/pools/a", &body.to_string(), status);
    };
    let create = |id: &str, amount: i64| json!({"id":id,"input":{"amount":amount}}).to_string();
    let post =
        |host, path: &str, body: &str, status| request(host, editor, "POST", path, body, status);
    quota(0, 10, 200);
    let first = post(a, LOADS, &create("first", 4), 200);
    assert_eq!(first["position"], 1);
    assert_eq!(post(b, LOADS, &create("first", 4), 200), first);
    post(b, LOADS, &create("negative", -1), 403);
    let second = post(b, LOADS, &create("second", 6), 200);
    assert_eq!(second["position"], 2);
    post(a, LOADS, &create("overflow", 1), 403);
    quota(1, 9, 403);

    let x = first["key"].as_str().unwrap();
    let y = second["key"].as_str().unwrap();
    let batch = |id: &str, left: i64, right: i64| {
        json!({"id":id,"items":[
            {"key":x,"version":1,"input":{"amount":left}},
            {"key":y,"version":1,"input":{"amount":right}}
        ]})
        .to_string()
    };
    let change = format!("{LOADS}/change");
    post(a, &change, &batch("negative_item", -1, 9), 403);
    post(b, &change, &batch("too_heavy", 1, 10), 403);
    // The increase comes first. The temporary sum is 15, the final sum is 10.
    let transfer = batch("transfer", 9, 1);
    let moved = post(a, &change, &transfer, 200);
    assert_eq!(post(b, &change, &transfer, 200), moved);
    for (key, weight) in [(x, 9), (y, 1)] {
        let row = request(b, editor, "GET", &format!("{LOADS}/{key}"), "", 200);
        assert_eq!(row["value"]["weight"], weight);
        assert_eq!(row["version"], 2);
    }

    let edit = format!("{LOADS}/{x}/change");
    let update = |id: &str, version: i64, amount: i64| {
        json!({"id":id,"version":version,"input":{"amount":amount}}).to_string()
    };
    post(b, &edit, &update("over", 2, 10), 403);
    let release = update("release", 2, 0);
    let freed = post(a, &edit, &release, 200);
    assert_eq!(post(b, &edit, &release, 200), freed);
    post(b, &edit, &update("increase", 3, 2), 200);
    quota(1, 2, 403);
    post(a, &edit, &update("clear", 4, 0), 200);
    quota(1, 0, 403);
    quota(1, 1, 200);
    // Two rows use one unit. A zero-weight row still has its own position.
    assert_eq!(post(b, LOADS, &create("zero", 0), 200)["position"], 3);
    post(a, LOADS, &create("full", 1), 403);
    quota(2, 5, 200);

    let gate = Barrier::new(2);
    let bodies = [create("left", 4), create("right", 4)];
    let attempt = |host: &str, body: &str| {
        gate.wait();
        scale::request_status(host, editor, "POST", LOADS, body)
    };
    let replies = thread::scope(|s| {
        let other = s.spawn(|| attempt(b, &bodies[1]));
        [attempt(a, &bodies[0]), other.join().unwrap()]
    });
    let winner = match (replies[0].0, replies[1].0) {
        (200, 403) => 0,
        (403, 200) => 1,
        _ => panic!("expected exactly one winner: {replies:?}"),
    };
    assert_eq!(replies[winner].1["position"], 4);
    assert_eq!(replies[1 - winner].1, json!({"error":"denied"}));
    assert_eq!(
        post([b, a][winner], LOADS, &bodies[winner], 200),
        replies[winner].1
    );
    post(a, LOADS, &bodies[1 - winner], 403);
    assert_eq!(post(b, LOADS, &create("last", 0), 200)["position"], 5);
}
