//! One queue, several approved calls. A record waits for one of them at a time.
use super::*;

const SECOND: &str = "synthetic-warehouse-token-81d4";

/// The payments example with a second destination that ships what was paid.
fn shop(text: String) -> String {
    text.replacen(
        "Stage { Pending Unknown Confirmed Failed }",
        "Stage { Pending Unknown Confirmed Failed Shipping Shipped Lost }",
        1,
    )
    // The entry: a paid order may ask for its shipment, once.
    .replacen(
        "follows old:domain.Stage next:domain.Stage =\n",
        "follows old:domain.Stage next:domain.Stage = case old\n  domain.Confirmed -> next == domain.Shipping\n  domain.Shipping -> next == domain.Shipped || next == domain.Lost\n  domain.Shipped -> False\n  domain.Lost -> False\n  _ -> pays(old,next)\n\npays old:domain.Stage next:domain.Stage =\n",
        1,
    )
    .replacen(
        "search key _p:domain.Payment",
        "ship key p:domain.Payment = warehouse.PlaceInput(key,p.order,1)\n\nshipped p:domain.Payment result:outbound.Outcome(warehouse.Order,Nil) = case result\n  outbound.Answered(warehouse.Order(id, _), _) -> domain.Payment(..p, stage: domain.Shipped, reason: id)\n  outbound.Refused(_, _, _) -> domain.Payment(..p, stage: domain.Lost)\n  outbound.Unsent(_) -> domain.Payment(..p, stage: domain.Lost)\n  outbound.Unknown(_, _) -> domain.Payment(..p, stage: domain.Lost)\n\nsearch key _p:domain.Payment",
        1,
    )
    .replacen(
        "imports = [\"aiv/outbound/gateway\", \"domain\"]\nexports = [\"charge\",",
        "imports = [\"aiv/outbound/gateway\", \"aiv/outbound/warehouse\", \"domain\"]\nexports = [\"ship\", \"shipped\", \"charge\",",
        1,
    )
    .replacen(
        "deadline_seconds = 86400\n",
        "deadline_seconds = 86400\n\n[dispatch.also.Shipping]\nsend = { call = \"warehouse.place\", key = \"key\", request = \"adapter.ship\", settle = \"adapter.shipped\" }\n",
        1,
    )
}

/// The second destination, at the port of the first.
fn warehouse(trial: &Trial, root: &Path) {
    let path = root.join("aiv.toml");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(
        path,
        format!(
            "{text}\n[outbound.warehouse]\nhost = \"localhost\"\nport = {}\ntimeout_ms = 20000\nmax_bytes = 4096\nsecret_env = \"WAREHOUSE_KEY\"\ntest_loopback = true\n\n[outbound.warehouse.types]\nOrder = [\"id:String\", \"units:Int\"]\n\n[outbound.warehouse.calls.place]\nmethod = \"POST\"\npath = \"/v1/orders\"\nheaders = {{ idempotency-key = \"key\" }}\ninputs = [\"key:String\", \"order:String\", \"units:Int\"]\nreply = \"Order\"\n",
            trial.port
        ),
    )
    .unwrap();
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
        command.env("WAREHOUSE_KEY", SECOND);
        let out = self.trial.quiet(command.output().unwrap());
        assert!(!String::from_utf8_lossy(&out.stdout).contains(SECOND));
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
/// its own credential and its own key.
#[test]
fn two_destinations_share_one_queue_and_no_credential() {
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
    assert_eq!(seen["bearer /v1/orders"], format!("Bearer {SECOND}"));
    assert_eq!(seen["bearer /v1/charges"], format!("Bearer {TOKEN}"));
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
    let path = shop.app.join("aiv.toml");
    let text = fs::read_to_string(&path).unwrap();
    let route = text.find("[dispatch.also.Shipping]").unwrap();
    let end = route + text[route..].find("\n\n").unwrap();
    let mut single = text.clone();
    single.replace_range(route..end, "");
    // The program without that route, and with the first call under both tags.
    for other in [
        single.clone(),
        text.replacen(
            "send = { call = \"warehouse.place\", key = \"key\", request = \"adapter.ship\", settle = \"adapter.shipped\" }",
            "send = { call = \"gateway.charge\", key = \"key\", request = \"adapter.charge\", settle = \"adapter.charged\" }",
            1,
        ),
    ] {
        fs::write(&path, other).unwrap();
        let mut command = shop.trial.command("dispatch", &shop.app);
        command.env("WAREHOUSE_KEY", SECOND);
        let out = shop.trial.quiet(command.output().unwrap());
        assert!(!out.status.success());
        assert!(out.stderr.starts_with(b"Q502 "), "{out:?}");
    }
    fs::write(&path, &text).unwrap();
    assert_eq!(counts(&shop.pass()), BTreeMap::from([("sent", 1)]));
    // A decision for the call that goes away. No later queue would send it.
    shop.ship("p1", "good-1");
    fs::write(&path, &single).unwrap();
    let refused = shop.trial.forgets(&shop.app, &["--include-history"]);
    assert!(refused.contains("\"p1\" is removed\n"), "{refused}");
    fs::write(&path, &text).unwrap();
    assert_eq!(counts(&shop.pass())["claims"], 1);
    fs::write(&path, &single).unwrap();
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
    let path = shop.app.join("aiv.toml");
    let text = fs::read_to_string(&path).unwrap();
    let at = text.find("[outbound.warehouse]").unwrap();
    let down = text[at..].replacen(&format!("port = {}", shop.trial.port), "port = 1", 1);
    fs::write(&path, format!("{}{down}", &text[..at])).unwrap();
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
        shop(text).replacen(
            "Payment(stage: Stage, ",
            "Payment(stage: Stage, parcel: Stage, ",
            1,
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
