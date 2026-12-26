//! One queue, several approved calls. A record waits for one of them at a time.
use super::*;

/// The state that asks for a shipment, as the form of the queue lists it.
pub const SHIPS: [&str; 4] = [
    "Shipping.send=warehouse.place",
    "Shipping.key=key",
    "Shipping.request=adapter.ship",
    "Shipping.settle=adapter.shipped",
];

/// The payments example with a second destination that ships what was paid.
fn shop(text: String) -> String {
    text.swap("Stage = Pending | Unknown | Confirmed | Failed", "Stage = Pending | Unknown | Confirmed | Failed | Shipping | Shipped | Lost")
    // The entry: a paid order may ask for its shipment, once.
    .swap("follows old next =\n", "follows old next = case old\n  Confirmed -> next == Shipping\n  Shipping -> next == Shipped || next == Lost\n  Shipped -> False\n  Lost -> False\n  _ -> pays(old,next)\n\npays old next =\n")
    .swap("search key _p Payment", "ship key p Payment = PlaceInput(key: Key(key),order: Slip(p.order),units: 1)\n\nshipped p result Outcome(Parcel,Nil) = case result\n  Answered(reply: Parcel(id, ..), ..) -> Payment(..p, stage: Shipped, reason: id)\n  Refused(..) -> Payment(..p, stage: Lost)\n  Unsent(_) -> Payment(..p, stage: Lost)\n  outbound.Unknown(..) -> Payment(..p, stage: Lost)\n\nsearch key _p Payment")
    .swap("exports=charge, charged, found, search\nimports=aiv/outbound/gateway, domain\n", "exports=charge, charged, found, search, ship, shipped\nimports=aiv/outbound/gateway, aiv/outbound/warehouse, domain\n")
    .swap("Pending.settle=adapter.charged\n", &format!("Pending.settle=adapter.charged\n{}\n", SHIPS.join("\n")))
}

/// The second destination, at the port of the first.
fn warehouse(trial: &Trial, root: &Path) {
    let types = "Key(String)\nSlip(String)\nPlaceInput(key Key, order Slip, units Int)\nParcel(id String, units Int)\n";
    fs::write(root.join("contracts/outbound/warehouse.aivl"), types).unwrap();
    let port = format!("port={}", trial.port);
    let form = [
        "host=localhost",
        &port,
        "timeout_ms=20000",
        "max_bytes=4096",
        "secret_env=WAREHOUSE_KEY",
        "test_loopback=true",
        "body=json",
        "fixed=none",
        "error=none",
        "place.method=POST",
        "place.path=/v1/orders",
        "place.reply=Parcel",
        "place.accept=200",
        "place.refuse=none",
        "PlaceInput.key=header idempotency-key",
    ];
    projects::fill(root, "outbound/warehouse", &form);
}

struct Shop {
    trial: Trial,
    app: PathBuf,
}

impl Shop {
    fn new() -> Self {
        let trial = Trial::empty();
        let app = trial.variant("app", shop);
        warehouse(&trial, &app);
        trial.operator("deploy", &app, &[]);
        assert_eq!(trial.install(&[])["skipped"], 0);
        let built = trial.quiet(Command::new(KIT).arg("build").arg(&app).output().unwrap());
        assert!(built.status.success(), "{built:?}");
        Self { trial, app }
    }

    fn pass(&self) -> Value {
        let mut command = self.trial.command("dispatch", &self.app);
        let out = self.trial.quiet(command.output().unwrap());
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    }

    /// The trusted client asks for the shipment of a paid order.
    fn ship(&self, key: &str, order: &str) {
        let reply = self.trial.ask(&[json!({"id":format!("ship-{key}"),"key":key,"version":2,"value":{
            "stage":"Shipping","order":order,"amount":1200,"currency":"eur","reference":format!("ch_{order}"),"reason":""}})]);
        assert_eq!(reply[0]["commit"], true, "{reply:?}");
    }
}

/// Two destinations in one queue. Each request goes to its own provider with
/// its own key. `contract_files_deliver_what_their_seal_approves` shows that
/// it carries its own credential, which a table of aiv.toml never gets.
#[test]
fn two_destinations_share_one_queue() {
    let mut shop = Shop::new();
    shop.trial.commit(&[("p1", "good-1"), ("p2", "good-2")]);
    assert_eq!(
        counts(&shop.pass()),
        BTreeMap::from([("claims", 2), ("sent", 2)])
    );
    shop.ship("p1", "good-1");
    shop.trial.commit(&[("p3", "good-3")]);
    assert_eq!(
        counts(&shop.pass()),
        BTreeMap::from([("claims", 2), ("sent", 4)])
    );
    let seen = shop.trial.seen();
    assert_eq!(seen["POST /v1/orders"], 1, "{seen}");
    for call in ["bearer /v1/orders", "bearer /v1/charges"] {
        assert_eq!(seen[call], format!("Bearer {HELD}"));
    }
    let ticket = seen["key /v1/orders"].as_str().unwrap();
    assert_eq!(ticket.len(), 64);
    let stages = shop.trial.stages(&["p1", "p2", "p3"]);
    assert_eq!(
        stages,
        [
            row("Shipped", "ch_good-1", &format!("ord-{ticket}")),
            row("Confirmed", "ch_good-2", ""),
            row("Confirmed", "ch_good-3", "")
        ]
    );
    assert_eq!(counts(&shop.pass()), BTreeMap::from([("sent", 4)]));
    assert_eq!(shop.trial.seen()["POST /v1/orders"], 1);
}

/// A route is part of what a queue is. Changing the call of a tag, or adding
/// one, does not turn old commits into new requests behind the operator's back.
#[test]
fn another_call_under_a_tag_needs_another_queue() {
    let shop = Shop::new();
    shop.trial.commit(&[("p1", "good-1")]);
    shop.pass();
    let path = shop.app.join("contracts/queue/payment.aivf");
    let whole = fs::read(&path).unwrap();
    let text = projects::listing(&shop.app, "queue/payment");
    let single: String = text
        .lines()
        .filter(|line| !line.starts_with("Shipping."))
        .map(|line| format!("{line}\n"))
        .collect();
    let same = text
        .replace("=warehouse.place\n", "=gateway.charge\n")
        .replace("=adapter.ship\n", "=adapter.charge\n")
        .replace("=adapter.shipped\n", "=adapter.charged\n");
    // The program without that route, and with the first call under both tags.
    for other in [single.clone(), same] {
        projects::refill(&shop.app, "queue/payment", &other);
        let mut command = shop.trial.command("dispatch", &shop.app);
        command.env("WAREHOUSE_KEY", SECOND);
        let out = shop.trial.quiet(command.output().unwrap());
        assert!(!out.status.success());
        assert!(out.stderr.starts_with(b"Q502 "), "{out:?}");
    }
    fs::write(&path, &whole).unwrap();
    assert_eq!(counts(&shop.pass()), BTreeMap::from([("sent", 1)]));
    // A decision for the call that goes away. No later queue would send it.
    shop.ship("p1", "good-1");
    projects::refill(&shop.app, "queue/payment", &single);
    let refused = shop.trial.forgets(&shop.app, &["--include-history"]);
    assert!(refused.contains("\"p1\" is removed\n"), "{refused}");
    fs::write(&path, &whole).unwrap();
    assert_eq!(counts(&shop.pass())["claims"], 1);
    projects::refill(&shop.app, "queue/payment", &single);
    assert_eq!(shop.trial.installs(&shop.app, &[])["skipped"], 1);
    assert_eq!(counts(&shop.pass()), BTreeMap::from([("cancelled", 1)]));
}

/// The second provider is down. Its deliveries fail alone, and the program
/// learns after the last attempt that nothing was sent.
#[test]
fn one_provider_that_is_down_does_not_hold_the_other() {
    let mut shop = Shop::new();
    shop.trial.commit(&[("p1", "good-1")]);
    shop.pass();
    shop.ship("p1", "good-1");
    projects::fill(&shop.app, "outbound/warehouse", &["port=1"]);
    for (i, order) in ["good-2", "good-3", "good-4"].into_iter().enumerate() {
        let key = format!("p{}", i + 2);
        shop.trial.commit(&[(&key, order)]);
        let report = shop.pass();
        assert_eq!(report["sent"], i + 2, "{report}");
    }
    let report = shop.pass();
    assert_eq!(report["dead"], 1, "{report}");
    assert_eq!(shop.trial.stages(&["p1"])[0].0, "Lost");
    assert_eq!(shop.trial.seen()["POST /v1/orders"], Value::Null);
}

/// A record with two fields that both hold a waiting tag. The queue asks
/// through one field. The other one starts nothing, not even when the answer
/// to the first call commits a revision in which it still waits.
#[test]
fn a_second_field_that_waits_asks_for_nothing() {
    let mut trial = Trial::empty();
    let app = trial.variant("app", |text| {
        shop(text).swap(
            "Payment(stage Stage, ",
            "Payment(stage Stage, parcel Stage, ",
        )
    });
    warehouse(&trial, &app);
    trial.operator("deploy", &app, &[]);
    trial.install(&[]);
    let built = trial.quiet(Command::new(KIT).arg("build").arg(&app).output().unwrap());
    assert!(built.status.success(), "{built:?}");
    // Both tags have an approved call when they stand in stage.
    for (key, parcel) in [("p1", "Shipping"), ("p2", "Pending")] {
        let reply = trial.ask(&[
            json!({"id":format!("open-{key}"),"key":key,"version":0,"value":{
            "stage":"Pending","parcel":parcel,"order":format!("good-{key}"),"amount":1200,
            "currency":"eur","reference":"","reason":""}}),
        ]);
        assert_eq!(reply[0]["commit"], true, "{reply:?}");
    }
    let shop = Shop { trial, app };
    assert_eq!(
        counts(&shop.pass()),
        BTreeMap::from([("claims", 2), ("sent", 2)])
    );
    assert_eq!(counts(&shop.pass()), BTreeMap::from([("sent", 2)]));
    trial = shop.trial;
    let seen = trial.seen();
    assert_eq!(seen["POST /v1/charges"], 2, "{seen}");
    assert_eq!(seen["POST /v1/orders"], Value::Null, "{seen}");
    for (key, parcel) in [("p1", "Shipping"), ("p2", "Pending")] {
        let record = &trial.ask(&[json!({"key":key})])[0]["value"];
        assert_eq!(record["stage"], "Confirmed", "{record}");
        assert_eq!(record["parcel"], parcel, "{record}");
    }
}
