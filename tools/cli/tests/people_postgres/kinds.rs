//! Services with several kinds of record: the shop, the wiki and the blog of the examples. Who
//! gets what through JSON and on the pages, and what two people do at once.
use super::keys::{WAIT, another_root, between, renew};
use super::pages::{get, send};
use super::service::{App, Host};
use crate::projects::{self, header, sending};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path, thread, time::{Duration, Instant}};

const NONE: Value = Value::Null;

pub(super) struct Site {
    pub(super) app: App,
    pub(super) host: Host,
}

impl Site {
    /// This example with a record `main` that the operator has started for `owner`, who has
    /// given it a value and lets these two in.
    pub(super) fn new(example: &str, first: Value, people: &[&str], change: impl FnOnce(&Path)) -> Self {
        let kind = example;
        let all = [&["owner", "editor", "member"], people].concat();
        let app = App::of(example, &all, change);
        let own = &mut app.command(&["people", "own", "owner", &format!("{kind}=main")]);
        assert_eq!(app.ok(own, None)["ok"], true);
        let host = app.serve();
        let site = Self { app, host };
        let main = format!("/{kind}s/main");
        site.done("owner", "PUT", &main, json!({"id":"first","version":0,"value":first}));
        for role in ["editor", "member"] {
            site.share(&main, role, role);
        }
        site
    }

    fn share(&self, record: &str, person: &str, role: &str) {
        let body = json!({"person":person,"role":role});
        let (code, answer) = self.host.to("owner", "POST", &format!("{record}/people"), &body);
        assert_eq!((code, &answer["role"]), (200, &json!(role)), "{answer}");
    }

    pub(super) fn ask(&self, name: &str, method: &str, path: &str, body: &Value) -> (u16, Value) {
        self.host.to(name, method, path, body)
    }

    /// A change that the service makes, and the key of its record.
    #[track_caller]
    pub(super) fn done(&self, name: &str, method: &str, path: &str, body: Value) -> String {
        let (code, answer) = self.ask(name, method, path, &body);
        assert_eq!(code, 200, "{name} {method} {path} {body} {answer}");
        answer["key"].as_str().unwrap().to_owned()
    }

    #[track_caller]
    pub(super) fn denied(&self, name: &str, method: &str, path: &str, body: Value) {
        let answer = self.ask(name, method, path, &body);
        assert_eq!(answer, (403, json!({"error":"denied"})), "{name} {method} {path} {body}");
    }

    /// What a person reads of a record in JSON, if they get it.
    pub(super) fn read(&self, name: &str, path: &str) -> Option<Value> {
        let (code, answer) = self.ask(name, "GET", path, &NONE);
        match code {
            200 => Some(answer["value"].clone()),
            _ => {
                assert_eq!((code, answer), (403, json!({"error":"denied"})));
                None
            }
        }
    }

    /// The key of the record with this text in a field, as the staff finds it in the list.
    fn key(&self, list: &str, field: &str, text: &str) -> String {
        let items = self.ask("editor", "GET", &format!("{list}?within=main"), &NONE).1["items"].clone();
        let mut keys = items.as_array().unwrap().iter().map(|one| one["key"].as_str().unwrap().to_owned());
        keys.find(|key| self.read("editor", &format!("{list}/{key}")).unwrap()[field] == text).expect(text)
    }

    #[track_caller]
    pub(super) fn page(&self, name: &str, path: &str) -> String {
        let (code, main) = get(self.host.address(), name, path);
        assert_eq!(code, 200, "{name} {path} {main}");
        main
    }

    fn lost(&self, name: &str, path: &str) -> bool {
        let code = get(self.host.address(), name, path).0;
        assert!([200, 401, 404].contains(&code), "{name} {path} {code}");
        code != 200
    }

    /// Fill in the form for this act on a page and send it: the status, and the next address or
    /// the page that says why not.
    #[track_caller]
    pub(super) fn act(&self, name: &str, path: &str, act: &str, typed: &[(&str, &str)]) -> (u16, String) {
        self.send(name, path, &sending(&self.page(name, path), act, typed))
    }

    fn send(&self, name: &str, path: &str, form: &str) -> (u16, String) {
        let (code, head, main) = send(self.host.address(), name, path, form);
        match code {
            303 => (code, header(&head, "Location").to_owned()),
            _ => (code, main),
        }
    }
}

impl Site {
    /// What `opened.escript` says of this namespace, with the functions of the service itself.
    pub(super) fn opened(&self, what: &[&str]) -> String {
        let build = self.app.project().join("build");
        let mut kit = std::process::Command::new(env!("CARGO_BIN_EXE_aivk"));
        kit.arg("build").arg(self.app.project()).env("ERL_FLAGS", "+S 1:1 +A 1 -env ERL_COMPILER_OPTIONS [debug_info]");
        let built = kit.output().unwrap();
        assert!(built.status.success(), "{built:?}");
        let program = std::fs::read_dir(build).unwrap().map(|file| file.unwrap().path());
        let program = program.into_iter().find(|path| path.extension().is_some_and(|end| end == "escript")).unwrap();
        let mut open = aivlang::beam_command("escript", &["AIV_TASKS_KEY", "AIV_ADMIN_DATABASE_URL"]);
        open.arg("tests/fixtures/opened.escript").arg(program).arg(&self.app.space.ns).args(what);
        open.env("AIV_TASKS_KEY", &self.app.key).env("AIV_ADMIN_DATABASE_URL", self.app.space.url("deploy"));
        let out = open.output().unwrap();
        assert!(out.status.success(), "{what:?} {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }
}

/// Whether a page has a form for this act.
fn offers(main: &str, act: &str) -> bool {
    main.contains(&format!("name=\"Act\" value=\"{act} "))
}

fn tea(name: &str, price: i64, sale: &str) -> Value {
    json!({"shop":"main","name":name,"price":price,"cost":1,"sale":sale})
}

fn shop(people: &[&str], change: impl FnOnce(&Path)) -> Site {
    Site::new("shop", json!({"name":"Tea","open":true}), people, change)
}

impl Site {
    fn product(&self, id: &str, price: i64) -> String {
        self.done("editor", "POST", "/products", json!({"id":id,"value":tea(id, price, "Selling")}))
    }

    /// A cart of this person with two of each of these products.
    fn cart(&self, name: &str, products: &[&str]) -> String {
        let cart = self.done(name, "POST", "/carts", json!({"id":"cart","input":{"shop":"main"}}));
        for (at, product) in products.iter().enumerate() {
            let put = json!({"id":format!("put{at}"),"version":at + 1,"input":{"product":product,"count":2}});
            self.done(name, "POST", &format!("/carts/{cart}/put"), put);
        }
        cart
    }
}

/// Visitors see the products, a cart is for its customer alone, an order takes the prices that
/// the service has, and the staff are the editors of the shop.
#[test]
fn a_shop_has_products_carts_orders_and_staff() {
    let site = shop(&["ana", "ben"], |_| {});
    // The staff adds two products on a page, and everybody finds them.
    assert!(!offers(&site.page("member", "/desk/"), "stock") && offers(&site.page("editor", "/desk/"), "stock"));
    let add = |name: &str, price: &str| {
        let (code, place) = site.act("editor", "/desk/", "stock", &[("name", name), ("price", price), ("cost", "1")]);
        assert_eq!(code, 303, "{place}");
        place
    };
    let (green, black) = (add("Green", "5"), add("Black", "7"));
    let main = site.page("", "/");
    assert!(main.contains(">Green<") && main.contains(">Black<"), "{main}");
    let main = site.page("", &green);
    assert!(main.contains("5 cents") && main.contains("Sign in to buy this.") && !offers(&main, "start"), "{main}");
    // Only the staff changes a price.
    assert!(offers(&site.page("editor", &green), "reprice") && !offers(&site.page("ana", &green), "reprice"));

    // A customer opens a cart, puts two products into it and orders.
    assert_eq!(site.act("ana", &green, "start", &[]).0, 303);
    assert_eq!(site.act("ana", &green, "pick", &[("count", "2")]), (303, "/cart/".into()));
    assert_eq!(site.act("ana", &black, "pick", &[("count", "1")]), (303, "/cart/".into()));
    let main = site.page("ana", "/cart/");
    assert!(main.contains("2 × ") && main.contains("Green") && main.contains("Black"), "{main}");
    assert!(site.page("ben", "/cart/").contains("You have no cart yet."));
    // Each line has a button that takes it out again.
    assert_eq!(site.act("ana", &black, "pick", &[("count", "9")]).0, 303);
    let form = sending(&site.page("ana", "/cart/"), "drop", &[]);
    assert_eq!(site.send("ana", "/cart/", &form).0, 303);
    let main = site.page("ana", "/cart/");
    assert!(main.contains("Green") && !main.contains("Black"), "{main}");
    assert_eq!(site.act("ana", &black, "pick", &[("count", "1")]).0, 303);
    let main = site.page("ana", "/cart/");
    let form = sending(&main, "buy", &[]);
    let (code, order) = site.send("ana", "/cart/", &form);
    assert_eq!(code, 303, "{order}");
    // A second press finds the same order.
    assert_eq!(site.send("ana", "/cart/", &form), (303, order.clone()));
    let main = site.page("ana", &order);
    assert!(main.contains("17 cents, placed") && offers(&main, "cancel") && !offers(&main, "send"), "{main}");
    // The staff finds the order and sends it. Nobody else learns that it is there.
    assert!(site.page("editor", "/desk/orders/").contains(&order));
    assert!(!site.page("ben", "/mine/").contains(&order) && site.lost("ben", &order) && site.lost("member", &order) && site.lost("", &order));
    assert_eq!(site.act("editor", &order, "send", &[]).0, 303);
    let main = site.page("ana", &order);
    assert!(main.contains("17 cents, sent") && !offers(&main, "cancel"), "{main}");
    // The price changes afterwards, and the order keeps its own.
    let price = sending(&site.page("editor", &green), "reprice", &[("price", "50")]);
    assert_eq!(site.send("editor", &green, &format!("{price}&sale=selling")).0, 303);
    assert!(site.page("ana", &order).contains("17 cents, sent"));

    // What is sold out goes into no cart, and the page says why.
    let old = site.done("editor", "POST", "/products", json!({"id":"old","value":tea("Old", 9, "SoldOut")}));
    let (code, main) = site.act("ana", &green.replace(&green[5..37], &old), "pick", &[("count", "1")]);
    assert!(code == 422 && main.contains("Something of this is sold out."), "{code} {main}");
    // An order is never what somebody writes into it.
    let forged = json!({"id":"forged","value":{"shop":"main","lines":[],"total":0,"stage":"Placed"}});
    assert_eq!(site.ask("ana", "POST", "/orders", &forged).0, 400);
}

/// Forty lines name forty products, and the host reads all of them in one statement.
#[test]
fn a_page_reads_what_a_record_names_at_once() {
    let site = shop(&["ana"], |_| {});
    let products: Vec<_> = (0..40).map(|at| site.product(&format!("Tea{at}"), 5)).collect();
    let products: Vec<_> = products.iter().map(String::as_str).collect();
    site.cart("ana", &products);
    // One page may ask 32 times.
    let main = site.page("ana", "/cart/");
    assert!((0..40).all(|at| main.contains(&format!(">Tea{at}<")) || main.contains(&format!("Tea{at}"))), "{main}");
}

const PEOPLE: [&str; 6] = ["nobody", "ana", "ben", "member", "editor", "owner"];

/// Every person and every kind of the shop: what they read in JSON, and what they change.
/// Whoever may not do it hears the same as for a record that is not there.
#[test]
fn each_person_has_the_rights_of_their_roles() {
    let first = json!({"name":"Tea","open":true,"safe":"under the desk"});
    let site = Site::new("shop", first.clone(), &["ana", "ben"], |root| {
        // A field for the owner of the shop alone. In what lies in the shop they are an editor.
        projects::edit(root, "src/domain.aivl", "Shop(name String, open Bool)", "Shop(name String, open Bool, safe String)");
        projects::fill(root, "access/shop", &["safe=owner"]);
    });
    let green = site.product("Green", 5);
    let cart = site.cart("ana", &[&green]);
    let order = |id: &str| site.done("ana", "POST", "/orders", json!({"id":id,"input":{"cart":cart}}));
    let (one, two) = (order("one"), order("two"));
    let all = "lines shop stage total";
    let read = [
        ("/shops/", "main", ["", "name open", "name open", "name open", "name open", "name open safe"]),
        ("/products/", &*green, ["", "name price sale shop", "name price sale shop", "name price sale shop", "cost name price sale shop", "cost name price sale shop"]),
        ("/carts/", &*cart, ["", "lines shop", "", "", "", ""]),
        ("/orders/", &*one, ["", all, "", "", all, all]),
    ];
    for (base, key, fields) in read {
        for (name, fields) in PEOPLE.iter().zip(fields) {
            let value = site.read(name, &format!("{base}{key}"));
            let own: Vec<_> = value.iter().flat_map(|value| value.as_object().unwrap().keys()).cloned().collect();
            assert_eq!(own.join(" "), fields, "{name} {base}");
            assert_eq!(site.read(name, &format!("{base}{}", "0".repeat(32))), None);
        }
    }

    // Each of them tries each change, and the version is always the next one.
    let version = |path: &str| {
        let own = PEOPLE.iter().find_map(|name| {
            let (code, answer) = site.ask(name, "GET", path, &NONE);
            (code == 200).then(|| answer["version"].clone())
        });
        own.unwrap()
    };
    let change = |path: &str, form: &str, more: Value, wanted: [u16; 6]| {
        for (name, wanted) in PEOPLE.iter().zip(wanted) {
            let mut body = more.clone();
            body["id"] = json!(format!("{name}-{}", path.len()));
            let method = if form.is_empty() { "PUT" } else { "POST" };
            let record = |key: &str| {
                let (base, _) = path.rsplit_once('/').unwrap();
                format!("{base}/{key}{form}")
            };
            body["version"] = version(path);
            let own = record(path.rsplit_once('/').unwrap().1);
            assert_eq!(site.ask(name, method, &own, &body).0, wanted, "{name} {own}");
            site.denied(name, method, &record(&"0".repeat(32)), body);
        }
    };
    let product = json!({"value":tea("Green", 6, "Selling")});
    change("/shops/main", "", json!({"value":first}), [403, 403, 403, 403, 403, 200]);
    change(&format!("/products/{green}"), "", product, [403, 403, 403, 403, 200, 200]);
    let put = json!({"input":{"product":green,"count":1}});
    change(&format!("/carts/{cart}"), "/put", put, [403, 200, 403, 403, 403, 403]);
    // The operation itself refuses the customer.
    let send = json!({"id":"send","version":1});
    for name in ["nobody", "ana", "ben", "member"] {
        site.denied(name, "POST", &format!("/orders/{one}/send"), send.clone());
    }
    site.done("editor", "POST", &format!("/orders/{one}/send"), send.clone());
    site.done("owner", "POST", &format!("/orders/{two}/send"), send);

    // A product comes from the staff, and each person has one cart.
    for (name, wanted) in PEOPLE.iter().zip([403, 403, 403, 403, 200, 200]) {
        let body = json!({"id":format!("{name}-new"),"value":tea("New", 5, "Selling")});
        assert_eq!(site.ask(name, "POST", "/products", &body).0, wanted, "{name}");
    }
    for (name, wanted) in PEOPLE.iter().zip([403, 403, 200, 200, 200, 200]) {
        let body = json!({"id":format!("{name}-cart"),"input":{"shop":"main"}});
        assert_eq!(site.ask(name, "POST", "/carts", &body).0, wanted, "{name}");
    }
    // Nobody orders what is in the cart of somebody else.
    for name in ["nobody", "ben", "member", "editor", "owner"] {
        site.denied(name, "POST", "/orders", json!({"id":"theirs","input":{"cart":cart}}));
    }
    // Only the owner of the shop lets somebody in, and a product has no people of its own.
    for (name, wanted) in PEOPLE.iter().zip([403, 403, 403, 403, 403, 200]) {
        let body = json!({"person":"ben","role":"member"});
        assert_eq!(site.ask(name, "POST", "/shops/main/people", &body).0, wanted, "{name}");
        site.denied(name, "POST", &format!("/products/{green}/people"), body);
    }

    // The lists follow the same roles.
    let list = |name: &str, path: &str| site.ask(name, "GET", path, &NONE).1["items"].as_array().map(Vec::len);
    for (path, wanted) in [
        ("/products?within=main", [None, Some(0), Some(3), Some(3), Some(3), Some(3)]),
        ("/orders?within=main", [None, Some(2), Some(0), Some(0), Some(2), Some(2)]),
        ("/orders", [None, Some(2), Some(0), Some(0), Some(0), Some(0)]),
        ("/shops", [None, Some(0), Some(1), Some(1), Some(1), Some(1)]),
    ] {
        assert_eq!(PEOPLE.map(|name| list(name, path)), wanted, "{path}");
    }

    // Without the role in the shop only what everybody reads is left, and what somebody owns.
    site.share("/shops/main", "editor", "none");
    assert_eq!(site.read("editor", &format!("/products/{green}")), site.read("", &format!("/products/{green}")));
    assert_eq!(site.read("editor", &format!("/orders/{one}")), None);
    assert_eq!(list("editor", "/orders?within=main"), Some(0));
    assert_eq!(list("editor", "/carts"), Some(1));
}

/// An editor writes the shop here, and never learns or replaces what is in the safe.
#[test]
fn nobody_changes_a_field_that_they_do_not_read() {
    let first = json!({"name":"Tea","open":true,"safe":"under the desk"});
    let site = Site::new("shop", first, &[], |root| {
        projects::edit(root, "src/domain.aivl", "Shop(name String, open Bool)", "Shop(name String, open Bool, safe String)");
        projects::fill(root, "access/shop", &["safe=owner", "write.by=editor"]);
    });
    let (code, record) = site.ask("editor", "GET", "/shops/main", &NONE);
    assert_eq!(code, 200);
    let editor = record["version"].as_u64().unwrap();
    assert_eq!(editor, 500_000_001);
    let put = |name: &str, version: u64, value: Value| {
        site.ask(name, "PUT", "/shops/main", &json!({"id":format!("{name}{version}"),"version":version,"value":value})).0
    };
    // Use the current version so it is the hidden field that rules out both guesses.
    for safe in ["under the desk", "on the roof"] {
        assert_eq!(put("editor", editor, json!({"name":"Tea","open":true,"safe":safe})), 403);
    }
    assert_eq!(put("editor", 1, json!({"name":"Coffee","open":true})), 403);
    assert_eq!(put("editor", editor, json!({"name":"Coffee","open":true})), 200);
    assert_eq!(site.act("editor", "/desk/", "rename", &[("name", "Both")]).0, 303);
    let all = json!({"name":"Both","open":true,"safe":"under the desk"});
    assert_eq!(site.read("owner", "/shops/main"), Some(all.clone()));
    // The owner sends the whole value.
    assert_ne!(put("owner", 3, json!({"name":"Tea","open":true})), 200);
    assert_eq!(put("owner", 3, all), 200);
}

/// Whoever sees a record on its page gets the same fields of it in JSON, and nobody else does. A
/// visitor asks without a token, and a token that nobody has gets nothing.
#[test]
fn a_page_and_its_address_in_json_say_the_same() {
    let site = Site::new("blog", json!({"name":"Notes"}), &["ana"], |_| {});
    let post = |status: &str| json!({"blog":"main","slug":"one","title":"One","body":"","status":status});
    let one = site.done("editor", "POST", "/posts", json!({"id":"one","value":post("Published")}));
    let said = site.done("ana", "POST", "/comments", json!({"id":"say","value":{"post":one,"text":"Nice"}}));
    let places = [("/post/one/".to_owned(), format!("/posts/{one}")), (format!("/comment/{said}/"), format!("/comments/{said}"))];
    let see = |wanted: [[bool; 5]; 2]| {
        for ((page, json), wanted) in places.iter().zip(wanted) {
            for (name, wanted) in ["", "ana", "member", "editor", "owner"].iter().zip(wanted) {
                assert_eq!((!site.lost(name, page), site.read(name, json).is_some()), (wanted, wanted), "{name:?} {json}");
            }
            assert_eq!(site.read("nobody", json), None);
        }
    };
    see([[true; 5]; 2]);
    let list = |name: &str, path: &str| site.ask(name, "GET", path, &NONE);
    let open = "/posts?within=main&public=true";
    for name in ["", "ana", "owner"] {
        assert_eq!(list(name, open), (200, json!({"items":[{"key":one,"version":1}],"next":null})), "{name}");
    }
    for (name, path) in [("nobody", open), ("", "/posts?within=main"), ("", "/comments")] {
        assert_eq!(list(name, path).0, 403, "{name} {path}");
    }
    site.done("editor", "PUT", &format!("/posts/{one}"), json!({"id":"two","version":1,"value":post("Draft")}));
    // Whoever wrote the comment still reads it.
    see([[false, false, true, true, true], [false, true, true, true, true]]);
    assert_eq!(list("", open), (200, json!({"items":[],"next":null})));
    // Nobody without a role changes anything or asks who has one.
    for (method, path) in [("PUT", format!("/posts/{one}")), ("GET", "/blogs/main/people".into()), ("POST", "/posts".into())] {
        let body = if method == "GET" { NONE } else { json!({"id":"x","version":2,"value":post("Draft")}) };
        assert_ne!(site.ask("", method, &path, &body).0, 200, "{method} {path}");
    }
    drop(site);
    // Every field of a wiki is for its people, so there is nothing for a visitor.
    let site = Site::new("wiki", json!({"name":"Notes"}), &["ana"], |_| {});
    for path in ["/wikis/main", "/articles?within=main&public=true"] {
        assert_ne!(site.ask("", "GET", path, &NONE).0, 200, "{path}");
        assert_ne!(site.ask("ana", "GET", path, &NONE).0, 200, "{path}");
    }
}

/// The next page of a list is a place in it, so it would say that there is more.
#[test]
fn a_list_does_not_say_how_much_is_there_for_others() {
    let site = shop(&["ana", "ben"], |_| {});
    let green = site.product("Green", 5);
    let cart = site.cart("ana", &[&green]);
    for at in 0..22 {
        site.done("ana", "POST", "/orders", json!({"id":format!("o{at}"),"input":{"cart":cart}}));
    }
    let nothing = json!({"items":[],"next":null});
    let list = |name: &str, path: &str| site.ask(name, "GET", path, &NONE).1;
    // A member reads no order, and an owner of the shop no cart.
    for (name, path) in [("member", "/orders?within=main"), ("ben", "/orders?within=main"), ("owner", "/carts?within=main"), ("editor", "/carts?within=main")] {
        assert_eq!(list(name, path), nothing, "{name} {path}");
    }
    assert!(list("editor", "/orders?within=main")["next"].is_string() && list("ana", "/orders?within=main")["next"].is_string());
    drop(site);

    // The comments on a post that nobody sees any more.
    let site = Site::new("blog", json!({"name":"Notes"}), &["ana"], |_| {});
    let post = |status: &str| json!({"blog":"main","slug":"one","title":"One","body":"","status":status});
    let one = site.done("editor", "POST", "/posts", json!({"id":"one","value":post("Published")}));
    for at in 0..22 {
        site.done("ana", "POST", "/comments", json!({"id":format!("c{at}"),"value":{"post":one,"text":"Nice"}}));
    }
    let public = |key: &str| site.ask("", "GET", &format!("/comments?within={key}&public=true"), &NONE);
    assert!(public(&one).1["next"].is_string());
    site.done("editor", "PUT", &format!("/posts/{one}"), json!({"id":"two","version":1,"value":post("Draft")}));
    assert_eq!(public(&one), (200, nothing));
    assert_eq!(public(&one), public(&"0".repeat(32)));
}

/// There are 2,000 orders in another shop, and somebody has a role on each. Nothing that they do
/// in this shop reads a row of those.
#[test]
fn a_list_passes_no_row_that_it_does_not_have() {
    let mut site = shop(&["ana"], |_| {});
    let green = site.product("Green", 5);
    let cart = site.cart("ana", &[&green]);
    let [one, _] = ["one", "two"].map(|id| site.done("ana", "POST", "/orders", json!({"id":id,"input":{"cart":cart}})));
    site.app.space.run(
        "INSERT INTO $S.records SELECT sha256(convert_to(r.entity_key::text || n, 'UTF8')), r.kind, sha256('elsewhere'), ARRAY[sha256('elsewhere')], 100000 + n, false, '', r.sealed
         FROM (SELECT * FROM $S.records WHERE kind = (SELECT kind FROM $S.kinds WHERE owned = 100000) LIMIT 1) r, generate_series(1, 2000) n;
         INSERT INTO $S.grants SELECT sha256(convert_to(g.entity_key::text || n, 'UTF8')), g.person, g.kind, sha256('elsewhere'), 1, 100000 + n, g.sealed
         FROM (SELECT * FROM $S.grants WHERE kind = (SELECT kind FROM $S.kinds WHERE owned = 100000) LIMIT 1) g, generate_series(1, 2000) n",
    );
    // PostgreSQL adds up what each connection has read, about once a second.
    let read = |site: &mut Site| {
        site.app.space.one::<i64>(
            "SELECT ((SELECT sum(coalesce(seq_tup_read, 0)) FROM pg_stat_user_tables WHERE schemaname = '$S' AND relname IN ('grants', 'records'))
                + (SELECT sum(idx_tup_read) FROM pg_stat_user_indexes WHERE schemaname = '$S' AND relname IN ('grants', 'records')))::bigint",
        )
    };
    thread::sleep(Duration::from_millis(1200));
    site.ask("ana", "GET", "/orders", &NONE);
    let before = read(&mut site);
    for path in ["/orders?within=main", "/orders"] {
        for _ in 0..20 {
            assert_eq!(site.ask("ana", "GET", path, &NONE).1["items"].as_array().unwrap().len(), 2, "{path}");
            assert!(site.read("ana", &format!("/orders/{one}")).is_some());
        }
    }
    assert_eq!(site.ask("editor", "GET", "/orders?within=main", &NONE).1["items"].as_array().unwrap().len(), 2);
    site.done("ana", "POST", "/orders", json!({"id":"three","input":{"cart":cart}}));
    let start = Instant::now();
    let all = loop {
        thread::sleep(Duration::from_millis(1100));
        site.ask("ana", "GET", "/orders", &NONE);
        let all = read(&mut site) - before;
        if all >= 80 || start.elapsed() > WAIT {
            break all;
        }
    };
    // Two orders and the role on each of them, 40 times, and what the other requests need. One
    // that passes the others reads 2,000.
    assert!((80..1500).contains(&all), "{all}");
}

/// A blog with a post that everybody sees, a draft and a comment on each.
fn blog_with_a_draft() -> (Site, [String; 4]) {
    let site = Site::new("blog", json!({"name":"Notes"}), &["ana"], |_| {});
    let post = |slug: &str, status: &str| {
        let value = json!({"blog":"main","slug":slug,"title":slug,"body":"Hello","status":status});
        site.done("editor", "POST", "/posts", json!({"id":slug,"value":value}))
    };
    let (open, draft) = (post("open", "Published"), post("draft", "Draft"));
    let say = |name: &str, post: &str| site.done(name, "POST", "/comments", json!({"id":post,"value":{"post":post,"text":"Nice"}}));
    let (public, hidden) = (say("ana", &open), say("member", &draft));
    let all = [open, draft, public, hidden];
    (site, all)
}

impl Site {
    /// Whether these four get this record in JSON: a visitor, ana, a member and an editor.
    fn seen(&self, path: &str) -> [bool; 4] {
        ["", "ana", "member", "editor"].map(|name| self.read(name, path).is_some())
    }

    /// The rows that the audit names, without the words behind them.
    fn named(&self) -> Vec<String> {
        let (ok, _, err) = self.app.told(self.app.kit("audit").arg("--deep"), None);
        let rows: Vec<_> = err.lines().filter_map(|line| line.trim().strip_prefix("| ")).map(|row| row.split(" · ").next().unwrap().to_owned()).collect();
        assert_eq!(ok, rows.is_empty(), "{err}");
        rows
    }
}

/// Somebody who writes the tables changes a column by which PostgreSQL chooses rows. Each time
/// the service gives nothing for that row, and the audit names it.
#[test]
fn a_changed_column_that_chooses_rows_gives_nothing_and_is_named() {
    let (mut site, [open, draft, public, hidden]) = blog_with_a_draft();
    let told = site.app.project().join("told.txt");
    site.app.told = Some(told.clone());
    site.host = site.app.serve();
    let path = |list: &str, key: &str| format!("/{list}/{key}");
    let keys = |site: &Site, name: &str, path: &str| -> Vec<String> {
        let (code, answer) = site.ask(name, "GET", path, &NONE);
        assert_eq!(code, 200, "{name} {path} {answer}");
        answer["items"].as_array().unwrap().iter().map(|one| one["key"].as_str().unwrap().to_owned()).collect()
    };
    site.app.space.run("CREATE TABLE public.kept_r_$S AS SELECT * FROM $S.records; CREATE TABLE public.kept_g_$S AS SELECT * FROM $S.grants");
    let back = "UPDATE $S.records r SET shown = k.shown, name = '' FROM public.kept_r_$S k WHERE k.entity_key = r.entity_key;
        UPDATE $S.records r SET name = k.name FROM public.kept_r_$S k WHERE k.entity_key = r.entity_key;
        UPDATE $S.grants g SET kind = k.kind, parent = k.parent FROM public.kept_g_$S k WHERE k.entity_key = g.entity_key AND k.person = g.person";
    let post = "(SELECT entity_key FROM $S.records WHERE octet_length(name) = 32 AND";
    let of_ana = "entity_key = (SELECT r.entity_key FROM $S.records r JOIN $S.records p ON p.entity_key = r.parent WHERE p.shown AND cardinality(r.above) = 2)";
    assert_eq!([&public, &hidden].map(|key| site.seen(&path("comments", key))), [[true; 4], [false, false, true, true]]);
    assert!(site.named().is_empty());

    // `records.shown` of the draft: a visitor still gets no comment on it, alone or in a list.
    site.app.space.run(&format!("UPDATE $S.records SET shown = true WHERE entity_key = {post} NOT shown)"));
    assert_eq!(site.seen(&path("comments", &hidden)), [false, false, true, true]);
    assert_eq!(keys(&site, "", &format!("/comments?within={draft}&public=true")), Vec::<String>::new());
    assert_eq!(site.seen(&path("posts", &draft)), [false; 4]);
    let named = site.named();
    assert!(named.len() == 1 && named[0].starts_with("records WHERE entity_key="), "{named:?}");
    site.app.space.run(back);
    // The other way round hides a post, and what lies in it.
    site.app.space.run(&format!("UPDATE $S.records SET shown = false WHERE entity_key = {post} shown)"));
    assert_eq!(site.seen(&path("posts", &open)), [false; 4]);
    assert_eq!(site.seen(&path("comments", &public)), [false, true, true, true]);
    assert_eq!(site.named().len(), 1);
    site.app.space.run(back);

    // `records.name`: the draft gets the name of the open post, which has none now. Its page does
    // not show the draft, and nobody hears that the name is taken.
    assert!(!site.lost("editor", "/post/open/"));
    site.app.space.run(&format!(
        "CREATE TABLE public.name_$S AS SELECT name FROM $S.records WHERE entity_key = {post} shown);
         UPDATE $S.records SET name = '' WHERE entity_key = {post} shown);
         UPDATE $S.records SET name = (SELECT name FROM public.name_$S) WHERE entity_key = {post} NOT shown);
         DROP TABLE public.name_$S"
    ));
    for name in ["", "editor"] {
        assert!(site.lost(name, "/post/open/"), "{name}");
    }
    let new = json!({"id":"new","value":{"blog":"main","slug":"open","title":"New","body":"Hello","status":"Draft"}});
    assert_eq!(site.ask("editor", "POST", "/posts", &new).0, 403);
    let said = std::fs::read_to_string(&told).unwrap();
    assert!(said.contains("\"event\":\"changed_row\"") && said.contains("records WHERE entity_key="), "{said}");
    assert_eq!(site.named().len(), 2);
    site.app.space.run(back);

    // `grants.kind` and `grants.parent` of the comment that ana owns: the row gives them no role,
    // and no list has the comment, neither the one that it left nor the one that it came into.
    for change in ["kind = (SELECT kind FROM $S.kinds WHERE owned = 0 AND parent <> 0)", "parent = sha256('elsewhere')", &format!("parent = {post} NOT shown)")] {
        assert_eq!(keys(&site, "ana", "/comments"), [public.as_str()]);
        site.app.space.run(&format!("UPDATE $S.grants SET {change} WHERE {of_ana}"));
        for path in ["/comments", "/posts?within=main", &format!("/comments?within={open}"), &format!("/comments?within={draft}")] {
            assert_eq!(keys(&site, "ana", path), Vec::<String>::new(), "{change} {path}");
        }
        let change = json!({"id":"late","version":1,"value":{"post":open,"text":"Late"}});
        assert_eq!(site.ask("ana", "PUT", &path("comments", &public), &change).0, 403);
        let named = site.named();
        assert!(named.len() == 1 && named[0].starts_with("grants WHERE entity_key="), "{change} {named:?}");
        site.app.space.run(back);
    }
    assert!(site.named().is_empty());
    assert_eq!(site.seen(&path("comments", &public)), [true; 4]);
    site.app.space.run("DROP TABLE public.kept_r_$S; DROP TABLE public.kept_g_$S");

    // `grants.role` of a member, with a number whose last byte is their own role. Without the check
    // of the column PostgreSQL takes it, and it counts as a high one. It opens nothing.
    site.app.space.run("ALTER TABLE $S.grants DROP CONSTRAINT grants_role_check; UPDATE $S.grants SET role = 257 WHERE role = 1");
    let edit = json!({"id":"high","version":1,"value":{"blog":"main","slug":"draft","title":"Mine","body":"Hello","status":"Draft"}});
    assert_eq!(site.ask("member", "PUT", &path("posts", &draft), &edit).0, 403);
    assert_eq!(site.seen(&path("posts", &draft)), [false, false, false, true]);
}

/// What the guide says about somebody who writes the tables and has no key: what they can still
/// do, and who notices it.
#[test]
fn what_a_writer_of_the_tables_can_still_do() {
    let (mut site, [open, draft, public, hidden]) = blog_with_a_draft();
    let at = |list: &str, key: &str| format!("/{list}/{key}");
    let keep = |site: &mut Site, name: &str| site.app.space.run(&format!("CREATE SCHEMA {name}_$S; CREATE TABLE {name}_$S.records AS SELECT * FROM $S.records; CREATE TABLE {name}_$S.grants AS SELECT * FROM $S.grants; CREATE TABLE {name}_$S.ledger AS SELECT * FROM $S.ledger"));
    let row = "entity_key = (SELECT entity_key FROM $S.records WHERE shown AND octet_length(name) = 32)";
    keep(&mut site, "first");

    // An older copy of a row of `records`, from when the post was open: the comments on it are
    // public again and the post is not. The audit compares it with the last version.
    let value = |status: &str, title: &str| json!({"blog":"main","slug":"open","title":title,"body":"Hello","status":status});
    site.done("editor", "PUT", &at("posts", &open), json!({"id":"hide","version":1,"value":value("Draft", "open")}));
    assert_eq!(site.seen(&at("comments", &public)), [false, true, true, true]);
    site.app.space.run("UPDATE $S.records r SET shown = k.shown, sealed = k.sealed FROM first_$S.records k WHERE k.entity_key = r.entity_key");
    assert_eq!(site.seen(&at("comments", &public)), [true; 4]);
    assert_eq!(site.seen(&at("posts", &open)), [false, false, true, true]);
    assert_eq!(site.named().len(), 1);
    // The next change that shows or hides the post makes the row right.
    site.done("editor", "PUT", &at("posts", &open), json!({"id":"show","version":2,"value":value("Published", "open")}));
    assert!(site.named().is_empty());

    // An older copy of a role gives it back. Nothing notices.
    site.share("/blogs/main", "editor", "none");
    assert_eq!(site.read("editor", &at("posts", &draft)), None);
    site.app.space.run("INSERT INTO $S.grants SELECT * FROM first_$S.grants k WHERE NOT EXISTS (SELECT FROM $S.grants g WHERE g.entity_key = k.entity_key AND g.person = k.person)");
    assert!(site.read("editor", &at("posts", &draft)).is_some() && site.named().is_empty());

    // Without its last version a record says what it said before. Nothing notices.
    site.done("editor", "PUT", &at("posts", &open), json!({"id":"title","version":3,"value":value("Published", "Another")}));
    site.app.space.run(&format!("DELETE FROM $S.ledger WHERE revision = 4 AND {row}"));
    assert!(site.read("editor", &at("posts", &open)).unwrap()["title"] == "open" && site.named().is_empty());

    // The order of a list. Nothing notices.
    let list = |site: &Site| site.ask("editor", "GET", "/posts?within=main", &NONE).1["items"].clone();
    let before = list(&site);
    site.app.space.run("UPDATE $S.records SET seq = 100000 - seq WHERE octet_length(name) = 32");
    let after = list(&site);
    assert!(before.as_array().unwrap().iter().rev().eq(after.as_array().unwrap()) && site.named().is_empty(), "{before} {after}");

    // A row of another service with the same key and another namespace opens nowhere.
    let other = Site::new("blog", json!({"name":"Other"}), &[], |_| {});
    let from = other.app.schema();
    site.app.space.run(&format!("INSERT INTO $S.records SELECT * FROM {from}.records; INSERT INTO $S.grants SELECT * FROM {from}.grants"));
    let named = site.named();
    assert!(!named.is_empty() && named.iter().all(|row| row.starts_with("records WHERE") || row.starts_with("grants WHERE")), "{named:?}");
    site.app.space.run(&format!("DELETE FROM $S.records WHERE entity_key IN (SELECT entity_key FROM {from}.records); DELETE FROM $S.grants WHERE entity_key IN (SELECT entity_key FROM {from}.grants)"));

    // A role that is gone, and a record that is gone with all that lies in it. Nothing notices.
    site.app.space.run("DELETE FROM $S.grants g USING $S.records r WHERE r.entity_key = g.entity_key AND cardinality(r.above) = 2 AND r.shown");
    assert_eq!(site.ask("ana", "GET", "/comments", &NONE).1["items"], json!([]));
    assert!(site.named().is_empty());
    site.app.space.run(&format!("DELETE FROM $S.records WHERE {row}"));
    assert_eq!(site.seen(&at("posts", &open)), [false; 4]);
    assert_eq!(site.seen(&at("comments", &public)), [false, false, true, true]);
    assert!(site.named().is_empty());
    assert_eq!(site.seen(&at("comments", &hidden)), [false, false, true, true]);
    site.app.space.run("DROP SCHEMA first_$S CASCADE");
}

/// What the guide on storage says about a copy of the database, and nothing that a person wrote.
#[test]
fn a_copy_of_the_database_shows_places_and_no_words() {
    let mut site = Site::new("blog", json!({"name":"Notebook"}), &["ana"], |_| {});
    let own = &mut site.app.command(&["people", "own", "owner", "blog=second"]);
    assert_eq!(site.app.ok(own, None)["ok"], true);
    site.done("owner", "PUT", "/blogs/second", json!({"id":"second","version":0,"value":{"name":"Diary"}}));
    let post = |blog: &str, slug: &str, status: &str| json!({"blog":blog,"slug":slug,"title":"Heading","body":"Sentence","status":status});
    // Every value with a seal, all with one key: the versions and the rows beside them.
    let seals = |site: &mut Site| {
        site.app.space.one::<i64>("SELECT (SELECT count(*) FROM $S.ledger) + (SELECT count(*) FROM $S.records) + (SELECT count(*) FROM $S.grants) + (SELECT count(*) FROM $S.grant_history)")
    };
    let mut last = seals(&mut site);
    let mut more = |site: &mut Site| {
        let now = seals(site);
        now - std::mem::replace(&mut last, now)
    };
    let start = site.done("owner", "POST", "/posts", json!({"id":"a","value":post("main", "beginning", "Published")}));
    assert_eq!(more(&mut site), 2);
    let said = site.done("ana", "POST", "/comments", json!({"id":"b","value":{"post":start,"text":"Remarkable"}}));
    assert_eq!(more(&mut site), 4);
    let names = |site: &mut Site| site.app.space.one::<Vec<Vec<u8>>>("SELECT array_agg(name ORDER BY seq) FROM $S.records WHERE octet_length(name) > 0");
    let first = names(&mut site);
    // The same name in another blog looks like any other name. One that comes back does not.
    site.done("owner", "POST", "/posts", json!({"id":"c","value":post("second", "beginning", "Draft")}));
    assert_eq!(more(&mut site), 2);
    let two = names(&mut site);
    assert!(two.len() == 2 && two[0] == first[0] && two[0] != two[1]);
    // The seal of the place is made again only if that changes who sees the record.
    let place = |site: &mut Site| site.app.space.one::<Vec<u8>>("SELECT sealed FROM $S.records ORDER BY octet_length(name) DESC, seq LIMIT 1");
    let before = place(&mut site);
    for (version, slug, same) in [(1, "elsewhere", false), (2, "beginning", true)] {
        site.done("owner", "PUT", &format!("/posts/{start}"), json!({"id":slug,"version":version,"value":post("main", slug, "Published")}));
        assert_eq!((names(&mut site)[0] == first[0], more(&mut site)), (same, 1), "{slug}");
    }
    assert_eq!(place(&mut site), before);
    for (version, status) in [(3, "Draft"), (4, "Published")] {
        site.done("owner", "PUT", &format!("/posts/{start}"), json!({"id":status,"version":version,"value":post("main", "beginning", status)}));
        assert_eq!(more(&mut site), 1);
        assert_ne!(place(&mut site), before);
    }
    // Which records everybody may see: two blogs, one post and a comment.
    assert_eq!(site.app.space.one::<i64>("SELECT count(*) FROM $S.records WHERE shown"), 4);
    // Which ones lie in one, and that this one is of another kind.
    assert_eq!(site.app.space.one::<i64>("SELECT count(*) FROM $S.records r JOIN $S.records p ON p.entity_key = r.parent AND p.kind <> r.kind"), 3);
    assert_eq!(site.app.space.one::<i64>("SELECT count(*) FROM $S.kinds"), 3);
    for table in ["contract", "kinds", "records", "people", "tokens", "grants", "grant_history", "activations", "ledger"] {
        let all: String = site.app.space.one(&format!("SELECT string_agg(t::text, ' ') FROM $S.{table} t"));
        for word in ["comment", "status", "Published", "Notebook", "beginning", "Heading", "Sentence", "Remarkable", "second", "editor", &start, &said] {
            let digits: String = word.bytes().map(|byte| format!("{byte:02x}")).collect();
            assert!(!all.contains(&digits), "{table} {word}");
            // The roles that may share a kind stand there in words.
            assert!(!all.contains(word) || (table, word) == ("kinds", "editor"), "{table} {word}");
        }
    }
}

/// The service opens every seal that it has, and one table alone has the name of a person: `keys`.
/// So an erasure has one place to go to, and another name as well.
#[test]
fn no_other_table_has_the_name_of_a_person_not_even_sealed() {
    let name = "zebulon.quartermaine";
    let site = Site::new("blog", json!({"name":"Notebook"}), &[name, "ana"], |_| {});
    // Whatever writes a name today: a record of theirs, a role given and taken away, a record that
    // an operator starts for them, a token, a session, and a name that nobody has yet.
    let post = site.done("editor", "POST", "/posts", json!({"id":"a","value":{"blog":"main","slug":"start","title":"Hello","body":"Text","status":"Published"}}));
    site.done(name, "POST", "/comments", json!({"id":"b","value":{"post":post,"text":"Nice"}}));
    for role in ["member", "none", "editor"] {
        site.share("/blogs/main", name, role);
    }
    site.share("/blogs/main", "yolanda.pemberton", "member");
    let own = &mut site.app.command(&["people", "own", name, "blog=theirs"]);
    assert_eq!(site.app.ok(own, None)["ok"], true);
    site.done(name, "PUT", "/blogs/theirs", json!({"id":"c","version":0,"value":{"name":"Diary"}}));
    site.app.add(name, "second");
    let form = format!("token={}&Back=%2F", super::service::token(name));
    let kind = "Content-Type: application/x-www-form-urlencoded\r\nSec-Fetch-Site: same-origin\r\n";
    let (code, _, main) = projects::ask(site.host.address(), "", "POST", "/aiv/session", kind, &form);
    assert_eq!(code, 303, "{main}");

    let texts = site.opened(&[]);
    let hex = |word: &str| word.bytes().map(|byte| format!("{byte:02x}")).collect::<String>();
    let tables = |word: &str| -> BTreeSet<String> {
        let found = |text: &str| text.contains(&hex(word)) || text.contains(&hex(&hex(word)));
        texts.lines().map(|line| line.split_once(' ').unwrap()).filter(|(_, text)| found(text)).map(|(table, _)| table.to_owned()).collect()
    };
    for person in [name, "yolanda.pemberton", "editor.of.nothing"] {
        let expected: &[&str] = if person == "editor.of.nothing" { &[] } else { &["keys"] };
        assert_eq!(tables(person), expected.iter().map(|table| (*table).to_owned()).collect(), "{person}");
    }
    let sizes = "SELECT array_agg(DISTINCT octet_length(sealed)) FROM $S.keys";
    let mut site = site;
    assert_eq!(site.app.space.one::<Vec<i32>>(sizes), [297]);
    // The look is a real one: the words of the records are there, each in its own tables.
    assert_eq!(tables("Nice"), BTreeSet::from(["ledger".to_owned()]));
    assert_eq!(tables("theirs"), ["records", "grants", "grant_history", "ledger"].map(str::to_owned).into());
    let seen: BTreeSet<_> = texts.lines().map(|line| line.split(' ').next().unwrap()).collect();
    assert_eq!(tables("access/blog"), BTreeSet::from(["activations".to_owned()]));
    assert_eq!(seen, BTreeSet::from(["activations", "contract", "grant_history", "grants", "keys", "kinds", "ledger", "people", "records", "sessions", "tokens"]));
}

/// Several people with a role change the pages of a wiki, and somebody without one gets nothing.
#[test]
fn a_wiki_has_pages_that_several_people_change() {
    let site = Site::new("wiki", json!({"name":"Notes"}), &["ana"], |_| {});
    let write = |name: &str, page: &str| site.act(name, "/", "write", &[("name", page), ("text", "Hello")]);
    assert_eq!(write("owner", "start"), (303, "/wiki/start/".into()));
    assert_eq!(write("editor", "rules"), (303, "/wiki/rules/".into()));
    let (code, main) = write("editor", "start");
    assert!(code == 422 && main.contains("Another page has this word."), "{main}");
    let (code, main) = write("editor", "No good");
    assert!(code == 422 && main.contains("That is not possible."), "{main}");
    // The address has the name, and the key is one that the service has made.
    let start = site.key("/articles", "name", "start");
    assert!(start.len() == 32 && site.lost("editor", &format!("/wiki/{start}/")), "{start}");

    // A member reads, and somebody without a role and a visitor find no page at all.
    let main = site.page("member", "/wiki/start/");
    assert!(main.contains("Hello") && !offers(&main, "edit") && !offers(&site.page("member", "/"), "write"), "{main}");
    for name in ["ana", ""] {
        let [there, missing] = ["start", "none"].map(|page| {
            let (code, main) = get(site.host.address(), name, &format!("/wiki/{page}/"));
            (code, main.replace(page, "PAGE"))
        });
        assert!(there.0 != 200 && there == missing, "{there:?} {missing:?}");
    }
    let main = site.page("ana", "/");
    assert!(!main.contains("start") && !offers(&main, "write"), "{main}");
    // Two people have the same page open. The second one sees what the first one wrote, with
    // their own text still in the form.
    let old = sending(&site.page("owner", "/wiki/start/"), "edit", &[("text", "From the owner")]);
    assert_eq!(site.act("editor", "/wiki/start/", "edit", &[("text", "From the editor")]).0, 303);
    let (code, main) = site.send("owner", "/wiki/start/", &old);
    assert!(code == 409 && main.contains("From the editor") && main.contains("From the owner"), "{main}");
    assert_eq!(site.act("owner", "/wiki/start/", "edit", &[("text", "From both")]).0, 303);
    let rules = site.key("/articles", "name", "rules");
    // A page names others, and only ones that are there.
    let link = |see: &str| format!("{}&see={see}", sending(&site.page("editor", "/wiki/start/"), "edit", &[]));
    assert_eq!(site.send("editor", "/wiki/start/", &link(&rules)).0, 303);
    let main = site.page("member", "/wiki/start/");
    assert!(main.contains("From both") && main.contains("<a href=\"/wiki/rules/\""), "{main}");
    assert_ne!(site.send("editor", "/wiki/start/", &link(&"0".repeat(32))).0, 303);

    // Another wiki has a page with the same name, and each address leads to its own.
    let own = &mut site.app.command(&["people", "own", "owner", "wiki=second"]);
    assert_eq!(site.app.ok(own, None)["ok"], true);
    site.done("owner", "PUT", "/wikis/second", json!({"id":"second","version":0,"value":{"name":"Second"}}));
    let page = |wiki: &str, name: &str, text: &str| json!({"wiki":wiki,"name":name,"text":text,"see":[]});
    let make = |id: &str, value: Value| site.ask("owner", "POST", "/articles", &json!({"id":id,"value":value}));
    let (code, other) = make("elsewhere", page("second", "start", "From the second one"));
    assert_eq!(code, 200, "{other}");
    assert_eq!(make("again", page("second", "start", "No")).0, 403);
    assert!(site.page("member", "/wiki/start/").contains("From both"));
    // A name can change. The page moves to the new address, and the old name is free again.
    let place = format!("/articles/{rules}");
    let rename = |id: &str, version: i64, name: &str| json!({"id":id,"version":version,"value":page("main", name, "Moved")});
    let at = site.ask("editor", "GET", &place, &NONE).1["version"].as_i64().unwrap();
    assert_eq!(site.ask("editor", "PUT", &place, &rename("taken", at, "start")).0, 403);
    site.done("editor", "PUT", &place, rename("move", at, "house-rules"));
    assert!(site.page("member", "/wiki/house-rules/").contains("Moved") && site.lost("member", "/wiki/rules/"));
    assert_eq!(write("editor", "rules"), (303, "/wiki/rules/".into()));

    // Whoever is let in can write, and cannot any more afterwards, also not with an old form.
    site.share("/wikis/main", "ana", "editor");
    assert_eq!(write("ana", "ana"), (303, "/wiki/ana/".into()));
    let form = sending(&site.page("ana", "/wiki/start/"), "edit", &[("text", "Mine")]);
    site.share("/wikis/main", "ana", "none");
    assert!(site.lost("ana", "/wiki/ana/"));
    assert_ne!(site.send("ana", "/wiki/start/", &form).0, 303);
    assert!(site.page("member", "/wiki/start/").contains("From both"));
}

/// Visitors read what is published, the authors the drafts too, and any reader comments.
#[test]
fn a_blog_has_drafts_that_visitors_do_not_see_and_comments() {
    let mut site = Site::new("blog", json!({"name":"Notes"}), &["ana", "ben"], |_| {});
    let write = |slug: &str, title: &str| {
        let typed = [("slug", slug), ("title", title), ("body", "Hello")];
        assert_eq!(site.act("editor", "/desk/", "write", &typed), (303, format!("/post/{slug}/")));
    };
    write("first", "One");
    write("second", "Two");
    let post = "/post/first/";
    let readers = ["", "ana", "member", "editor", "owner"];
    let got = |path: &str| readers.map(|name| !site.lost(name, path));
    // A draft is for the people of the blog, and for the others it is as if it were not there.
    assert_eq!(got(post), [false, false, true, true, true]);
    assert_eq!(get(site.host.address(), "", post), get(site.host.address(), "", "/post/none/"));
    assert!(!site.page("", "/").contains("One") && site.page("editor", "/desk/").contains("One"));
    assert_eq!(["member", "editor"].map(|name| offers(&site.page(name, post), "publish")), [false, true]);
    // Nobody comments on what they cannot read. The JSON route says no more than the page.
    let say = |post: &str| json!({"id":format!("say-{post}"),"value":{"post":post,"text":"Early"}});
    let first = site.key("/posts", "slug", "first");
    let refused = site.ask("ana", "POST", "/comments", &say(&first));
    assert_eq!(refused, (403, json!({"error":"denied"})));
    assert_eq!(refused, site.ask("ana", "POST", "/comments", &say("none")));

    for path in [post, "/post/second/"] {
        assert_eq!(site.act("editor", path, "publish", &[]).0, 303);
    }
    assert_eq!(got(post), [true; 5]);
    // The newest one is first.
    let main = site.page("", "/");
    assert!(main.find("Two").unwrap() < main.find("One").unwrap() && !offers(&site.page("", post), "say"), "{main}");
    assert_eq!(site.act("ana", post, "say", &[("text", "Nice")]).0, 303);
    assert_eq!(site.act("ben", post, "say", &[("text", "Thanks")]).0, 303);
    let main = site.page("", post);
    assert!(main.find("Nice").unwrap() < main.find("Thanks").unwrap(), "{main}");
    // Each reader corrects their own comment, and the staff none.
    let place = main.split("/comment/").nth(1).unwrap().split('/').next().unwrap();
    let place = format!("/comment/{place}/");
    assert_eq!(["", "ana", "ben", "editor", "owner"].map(|name| offers(&site.page(name, &place), "correct")), [false, true, false, false, false]);
    assert_eq!(site.act("ana", &place, "correct", &[("text", "Very nice")]).0, 303);
    assert!(site.page("", post).contains("Very nice"));

    // The author gives the post another address, and its comments stay with it.
    let first = format!("/posts/{first}");
    let value = json!({"blog":"main","slug":"uno","title":"One","body":"Hello","status":"Published"});
    let at = site.ask("editor", "GET", &first, &NONE).1["version"].clone();
    site.done("editor", "PUT", &first, json!({"id":"move","version":at,"value":value}));
    assert!(site.lost("", post) && site.page("", "/post/uno/").contains("Very nice"));
    let post = "/post/uno/";
    let got = |path: &str| readers.map(|name| !site.lost(name, path));

    // A post that is a draft again takes its comments with it, and each reader keeps their own.
    assert_eq!(site.act("editor", post, "hide", &[]).0, 303);
    assert_eq!(got(post), [false, false, true, true, true]);
    assert_eq!(["", "ben", "ana", "editor"].map(|name| site.lost(name, &place)), [true, true, false, false]);
    assert!(site.page("ana", &place).contains("The post is not public any more."));

    // Whoever changes the table can show the comments again, and no draft. The audit names the
    // record, and the one that has the name of another.
    let audit = |site: &Site| site.app.told(site.app.kit("audit").args(["--deep"]), None);
    assert!(audit(&site).0);
    for change in ["shown = NOT shown", "name = sha256('another')"] {
        site.app.space.run(&format!("CREATE TABLE public.kept_$S AS SELECT * FROM $S.records; UPDATE $S.records SET {change} WHERE seq = (SELECT max(seq) FROM $S.records WHERE octet_length(name) = 32)"));
        assert!(site.lost("", post));
        let (ok, _, err) = audit(&site);
        assert!(!ok && err.contains("P404") && err.contains("records WHERE entity_key"), "{change} {err}");
        site.app.space.run("UPDATE $S.records r SET shown = k.shown, name = k.name FROM public.kept_$S k WHERE k.entity_key = r.entity_key; DROP TABLE public.kept_$S");
    }
    assert!(audit(&site).0);
}

impl Site {
    /// Another host of the same service, whose first message with these words stops.
    pub(super) fn held(&mut self, words: &'static str) -> (Host, super::keys::Between) {
        let way = between(&self.app, words);
        self.app.through = Some(way.port);
        let host = self.app.serve();
        self.app.through = None;
        (host, way)
    }
}

const CREATES: &str = "aiv_people_create_record";

/// Two orders have read the old price when it changes. Neither of them stores it.
#[test]
fn an_order_has_the_price_of_the_moment_in_which_it_is_stored() {
    let mut site = shop(&["ana", "ben"], |_| {});
    let green = site.product("Green", 5);
    let carts = ["ana", "ben"].map(|name| site.cart(name, &[&green]));
    let before = site.done("ana", "POST", "/orders", json!({"id":"before","input":{"cart":carts[0]}}));
    let (one, first) = site.held(CREATES);
    let (two, second) = site.held(CREATES);
    let orders = thread::scope(|scope| {
        let asked = [("ana", &one, &carts[0]), ("ben", &two, &carts[1])].map(|(name, host, cart)| {
            scope.spawn(move || host.to(name, "POST", "/orders", &json!({"id":"race","input":{"cart":cart}})))
        });
        first.stopped.recv_timeout(WAIT).unwrap();
        second.stopped.recv_timeout(WAIT).unwrap();
        let price = json!({"id":"price","version":1,"value":tea("Green", 9, "Selling")});
        site.done("editor", "PUT", &format!("/products/{green}"), price);
        first.go.send(true).unwrap();
        second.go.send(true).unwrap();
        asked.map(|order| order.join().unwrap())
    });
    for (name, (code, order)) in ["ana", "ben"].iter().zip(orders) {
        assert_eq!(code, 200, "{order}");
        let order = site.read(name, &format!("/orders/{}", order["key"].as_str().unwrap())).unwrap();
        assert_eq!((&order["total"], &order["lines"][0]["price"]), (&json!(18), &json!(9)), "{order}");
    }
    let order = site.read("ana", &format!("/orders/{before}")).unwrap();
    assert_eq!(order["total"], 10);
}

/// Two people create a record in the same one at the same moment, and one person two.
#[test]
fn two_creations_at_once_end_as_one_after_the_other() {
    let mut site = Site::new("blog", json!({"name":"Notes"}), &[], |_| {});
    let post = |id: &str, slug: &str, title: &str| json!({"id":id,"value":{"blog":"main","slug":slug,"title":title,"body":"","status":"Draft"}});
    // The same name: one of them has it.
    let both = race(&mut site, "/posts", [("editor", post("a", "same", "One")), ("owner", post("b", "same", "Two"))]);
    let codes: BTreeSet<_> = both.iter().map(|(code, _)| *code).collect();
    assert_eq!(codes, [200, 403].into(), "{both:?}");
    // Two names: both are there.
    let both = race(&mut site, "/posts", [("editor", post("c", "left", "One")), ("owner", post("d", "right", "Two"))]);
    assert_eq!(both.map(|(code, _)| code), [200, 200]);
    let list = site.ask("member", "GET", "/posts?within=main", &NONE).1;
    assert_eq!(list["items"].as_array().unwrap().len(), 3);

    // One person sends one form twice, and then two of which only one has room.
    let mut site = shop(&["ana", "ben"], |_| {});
    let cart = |id: &str| json!({"id":id,"input":{"shop":"main"}});
    let both = race(&mut site, "/carts", [("ana", cart("a")), ("ana", cart("a"))]);
    assert!(both[0].0 == 200 && both[0] == both[1], "{both:?}");
    let both = race(&mut site, "/carts", [("ben", cart("a")), ("ben", cart("b"))]);
    let codes: BTreeSet<_> = both.iter().map(|(code, _)| *code).collect();
    assert_eq!(codes, [200, 403].into(), "{both:?}");
}

/// Something else changes each time before the service can store. After three times it stops,
/// nothing is stored, and the person has the record as it is now with their own text.
#[test]
fn whoever_loses_three_times_reads_what_is_there_now() {
    let mut site = shop(&["ana"], |_| {});
    let green = site.product("Green", 5);
    site.cart("ana", &[&green]);
    let rows = "SELECT count(*) FROM $S.ledger";
    let before = site.app.space.one::<i64>(rows);
    // Both functions say that something has changed, which PostgreSQL would say to each try.
    site.app.space.run(
        "DO $x$ DECLARE f regprocedure; BEGIN
           FOR f IN SELECT p.oid FROM pg_proc p WHERE p.pronamespace = '$S'::regnamespace AND p.proname IN ('write', 'create_record') LOOP
             EXECUTE regexp_replace(pg_get_functiondef(f), E'\nBEGIN\n', E'\nBEGIN\n  RETURN 2;\n');
           END LOOP;
         END $x$",
    );
    let words = "Somebody changed this. Here it is as it is now, with your text.";
    let (code, main) = site.act("owner", "/desk/", "rename", &[("name", "Mine")]);
    assert!(code == 409 && main.contains(words) && main.contains("value=\"Mine\""), "{code} {main}");
    let (code, main) = site.act("ana", "/cart/", "buy", &[]);
    assert!(code == 409 && main.contains(words), "{code} {main}");
    site.denied("editor", "PUT", &format!("/products/{green}"), json!({"id":"late","version":1,"value":tea("Green", 9, "Selling")}));
    assert_eq!(site.app.space.one::<i64>(rows), before);
}

/// An operation can store who acts. The same person has another reference in each record, and in
/// one record whoever acts and whoever created it are the same one: with another name, with another
/// root, and also when every key is another one after a leak. Whoever gets the old name is not.
#[test]
fn a_person_has_another_reference_in_each_record() {
    let mut site = shop(&["ana"], |root| {
        for (file, from, to) in [
            ("domain", "stage Stage)", "stage Stage, by String)"),
            ("domain", "Acting(role Role)", "Acting(role Role)\nWho(actor String, author String)"),
            ("order", "place input Place cart", "place ctx Who input Place cart"),
            ("order", "stage: Placed))", "stage: Placed, by: ctx.actor))"),
            ("order", "cancel old Order =\n  old.stage == Placed ->", "cancel ctx Who old Order =\n  ctx.actor == ctx.author && ctx.actor == old.by && old.stage == Placed ->"),
        ] {
            projects::edit(root, &format!("src/{file}.aivl"), from, to);
        }
        projects::fill(root, "access/order", &["by=editor"]);
    });
    let green = site.product("Green", 5);
    let cart = site.cart("ana", &[&green]);
    let orders = ["one", "two"].map(|id| site.done("ana", "POST", "/orders", json!({"id":id,"input":{"cart":cart}})));
    let named = |site: &Site| orders.each_ref().map(|order| site.read("ana", &format!("/orders/{order}")).unwrap()["by"].clone());
    let by = named(&site);
    assert!(by[0] != by[1] && by.iter().all(|by| by.as_str().unwrap().len() == 64), "{by:?}");
    let rename = &mut site.app.command(&["people", "rename", "ana", "ana.gil"]);
    assert_eq!(site.app.ok(rename, None)["person"], "ana.gil");
    site.app.add("ana", "newcomer");
    for change in [another_root, renew] {
        let (mut migrate, _) = change(&mut site.app);
        site.app.ok(&mut migrate, None);
        site.host = site.app.serve();
        assert_eq!(named(&site), by);
    }
    // The new ana gets none of it, and the same requests make other records for her.
    for path in orders.iter().map(|order| format!("/orders/{order}")).chain([format!("/carts/{cart}")]) {
        assert_eq!(site.read("newcomer", &path), None);
    }
    site.denied("newcomer", "POST", "/orders", json!({"id":"one","input":{"cart":cart}}));
    let hers = site.cart("newcomer", &[&green]);
    let order = site.done("newcomer", "POST", "/orders", json!({"id":"one","input":{"cart":hers}}));
    assert!(hers != cart && !orders.contains(&order));
    let who = site.read("newcomer", &format!("/orders/{order}")).unwrap()["by"].clone();
    assert!(!by.contains(&who), "{who}");
    // The same request is still one, and the same id with another content is refused.
    let put = |count: i32| site.ask("ana", "POST", &format!("/carts/{cart}/put"), &json!({"id":"put0","version":1,"input":{"product":green,"count":count}}));
    assert_eq!((put(2).0, put(3).0), (200, 403));
    let order = |cart: &str| site.ask("ana", "POST", "/orders", &json!({"id":"one","input":{"cart":cart}}));
    assert_eq!((order(&cart).1["key"].as_str(), order(&orders[0]).0), (Some(orders[0].as_str()), 403));
    for order in &orders {
        let cancel = |name: &str| site.ask(name, "POST", &format!("/orders/{order}/cancel"), &json!({"id":"cancel","version":1})).0;
        assert_eq!([cancel("editor"), cancel("newcomer"), cancel("ana")], [403, 403, 200]);
    }
}

/// An order records the second in which it was placed. The staff can send it only
/// at a particular second, and the customer can cancel it later than its creation.
#[test]
fn the_database_dates_an_order_and_its_buttons() {
    let mut site = shop(&["ana"], |root| {
        for (file, from, to) in [
            ("domain", "stage Stage)", "stage Stage, placed Int)"),
            ("domain", "Acting(role Role)", "Acting(role Role, now Int)\nMoment(now Int, created Int)"),
            ("order", "place input Place cart", "place ctx Moment input Place cart"),
            ("order", "!shop.open ->", "ctx.created != ctx.now -> Error(\"clock\")\n  !shop.open ->"),
            ("order", "stage: Placed))", "stage: Placed, placed: ctx.now))"),
            ("order", "ctx.role == Editor", "ctx.now == 4102444800 && ctx.role == Editor"),
            ("order", "cancel old Order =\n  old.stage == Placed ->", "cancel ctx Moment old Order =\n  ctx.created == old.placed && ctx.now > ctx.created && old.stage == Placed ->"),
        ] {
            projects::edit(root, &format!("src/{file}.aivl"), from, to);
        }
        projects::fill(root, "access/order", &["placed=editor"]);
    });
    let green = site.product("Green", 5);
    let cart = site.cart("ana", &[&green]);
    let order = |site: &Site, id: &str| site.done("ana", "POST", "/orders", json!({"id":id,"input":{"cart":cart}}));
    let placed = |site: &Site, key: &str| site.read("ana", &format!("/orders/{key}")).unwrap()["placed"].as_i64().unwrap();
    let clock = "SELECT floor(extract(epoch FROM clock_timestamp()))::bigint";
    let before = site.app.space.one::<i64>(clock);
    let first = order(&site, "first");
    let after = site.app.space.one::<i64>(clock);
    assert!((before..=after).contains(&placed(&site, &first)));
    let path = format!("/order/{first}/");
    assert!(!offers(&site.page("editor", &path), "send"));
    site.denied("editor", "POST", &format!("/orders/{first}/send"), json!({"id":"early","version":1}));

    // In this host alone PostgreSQL supplies a fixed instant. The database still
    // converts it to seconds. Rounding up, milliseconds or a local clock all fail.
    let query = "pg_cached({aiv_pg, Pool, Left}, Name, Sql, Params).";
    let fixed = r#"binary:replace(Sql, <<"pg_catalog.statement_timestamp()">>, <<"pg_catalog.to_timestamp(4102444800.75)">>)"#;
    let tools = crate::leaks::faulty(&site.app.project().join("tools"), &[(query, &query.replace("Sql", fixed))], "");
    let mut command = site.app.kit("serve");
    command.env("PATH", format!("{}:{}", tools.display(), std::env::var("PATH").unwrap()));
    site.host = site.app.launch(command, &[]);
    assert!(offers(&site.page("editor", &path), "send"));
    let next = order(&site, "next");
    assert_eq!(placed(&site, &next), 4_102_444_800);
    assert_eq!(site.act("editor", &format!("/order/{next}/"), "send", &[]).0, 303);
    // The creation second in the first receipt survives the change of host.
    site.done("ana", "POST", &format!("/orders/{first}/cancel"), json!({"id":"cancel","version":1}));
}

/// The host leaves out only a button whose operation refuses it now. A form in which somebody
/// still writes something is there for everybody with the rights, and the refusal has its words.
#[test]
fn a_form_is_never_hidden_by_a_guess() {
    let site = shop(&["ana"], |root| {
        for (file, from, to) in [
            ("domain", "Acting(role Role)", "Acting(role Role)\nWhy(text String)"),
            ("order", "cancel old Order =\n  old.stage == Placed ->", "cancel ctx Acting input Why old Order =\n  input.text == \"\" -> Error(\"why\")\n  ctx.role == Owner && old.stage == Placed ->"),
            ("asks", "Cancel(key order.Key)", "Cancel(key order.Key, text String)"),
            ("site", "html.button(Cancel(found.key), \"Cancel this order\")", "html.form(Cancel(key: found.key, text: _), cancelling)"),
            ("site", "desk found shop.Found", "cancelling _ text = [ui.input(text, \"Why\", []), html.submit(\"Cancel this order\")]\ndesk found shop.Found"),
        ] {
            projects::edit(root, &format!("src/{file}.aivl"), from, to);
        }
    });
    let green = site.product("Green", 5);
    let cart = site.cart("ana", &[&green]);
    let order = site.done("ana", "POST", "/orders", json!({"id":"one","input":{"cart":cart}}));
    let path = format!("/order/{order}/");
    let shown = || ["ana", "editor"].map(|name| ["cancel", "send"].map(|act| offers(&site.page(name, &path), act)));
    // Only the customer can cancel, and only the staff can send.
    assert_eq!(shown(), [[true, false], [true, true]]);
    let (code, main) = site.act("editor", &path, "cancel", &[("text", "Too late")]);
    assert!(code == 422 && main.contains("That is not possible now.") && main.contains("Too late"), "{code} {main}");
    assert_eq!(site.act("editor", &path, "send", &[]).0, 303);
    // The order is sent, so nobody gets that button again.
    assert_eq!(shown(), [[true, false], [true, false]]);
}

/// A rule that lets a cart grow too long. `aivk walk` says so, and the operator reads which
/// operation wanted more than it gets.
#[test]
fn an_operation_that_wants_too_many_records_is_named() {
    let mut site = shop(&["ana"], |root| projects::edit(root, "src/cart.aivl", "<= 50", "<= 200"));
    let told = site.app.project().join("told.txt");
    site.app.told = Some(told.clone());
    site.host = site.app.serve();
    let products: Vec<_> = (0..99).map(|at| site.product(&format!("p{at}"), 5)).collect();
    let cart = site.cart("ana", &products.iter().map(String::as_str).collect::<Vec<_>>());
    site.denied("ana", "POST", "/orders", json!({"id":"one","input":{"cart":cart}}));
    let (code, main) = site.act("ana", "/cart/", "buy", &[]);
    assert!(code == 422 && main.contains("That is not possible now."), "{code} {main}");
    let said = std::fs::read_to_string(&told).unwrap();
    let lines: Vec<Value> = said.lines().filter_map(|line| serde_json::from_str(line).ok()).filter(|line: &Value| line["event"] == "too_many_records").collect();
    let line = json!({"event":"too_many_records","operation":"order.create","records":101,"limit":100});
    let mut paged = line.clone();
    paged["page"] = json!("Basket");
    assert_eq!(lines, [line, paged], "{said}");
}

/// Send both through hosts of their own, and let both go when each is about to write.
fn race(site: &mut Site, path: &str, asks: [(&str, Value); 2]) -> [(u16, Value); 2] {
    let (one, first) = site.held(CREATES);
    let (two, second) = site.held(CREATES);
    let [left, right] = asks;
    thread::scope(|scope| {
        let left = scope.spawn(|| one.to(left.0, "POST", path, &left.1));
        let right = scope.spawn(|| two.to(right.0, "POST", path, &right.1));
        first.stopped.recv_timeout(WAIT).unwrap();
        second.stopped.recv_timeout(WAIT).unwrap();
        first.go.send(true).unwrap();
        second.go.send(true).unwrap();
        [left.join().unwrap(), right.join().unwrap()]
    })
}

/// The role above goes away while somebody creates a record below it.
#[test]
fn a_role_that_is_taken_away_stops_a_creation_on_its_way() {
    let mut site = shop(&[], |_| {});
    let (host, way) = site.held(CREATES);
    let body = json!({"id":"late","value":tea("Late", 5, "Selling")});
    thread::scope(|scope| {
        let asked = scope.spawn(|| host.to("editor", "POST", "/products", &body));
        way.stopped.recv_timeout(WAIT).unwrap();
        site.share("/shops/main", "editor", "member");
        way.go.send(true).unwrap();
        assert_eq!(asked.join().unwrap(), (403, json!({"error":"denied"})));
    });
    let list = site.ask("owner", "GET", "/products?within=main", &NONE).1;
    assert_eq!(list["items"], json!([]));
}

/// A kind that has records and another type stops the operator, by its name. What a type can
/// say more does not, and the other kinds go on in any case.
#[test]
fn a_changed_type_of_one_kind_leaves_the_others_as_they_are() {
    let mut site = shop(&["ana"], |_| {});
    let green = site.product("Green", 5);
    let cart = site.cart("ana", &[&green]);
    let order = site.done("ana", "POST", "/orders", json!({"id":"one","input":{"cart":cart}}));
    let root = site.app.project().to_owned();
    // Another state and a field that can be missing.
    projects::edit(&root, "src/domain.aivl", "Sent | Cancelled", "Sent | Cancelled | Returned");
    projects::edit(&root, "src/domain.aivl", "total Int, stage Stage)", "total Int, stage Stage, note Result(String, Nil))");
    projects::edit(&root, "src/order.aivl", "stage: Placed)", "stage: Placed, note: Error(Nil))");
    projects::edit(&root, "src/site.aivl", "  Cancelled -> \", cancelled\"", "  Cancelled -> \", cancelled\"\n  Returned -> \", returned\"");
    site.app.activate(1);
    site.host = site.app.serve();
    let old = site.read("ana", &format!("/orders/{order}")).unwrap();
    assert_eq!((&old["total"], &old["note"]), (&json!(10), &NONE), "{old}");
    site.done("editor", "POST", &format!("/orders/{order}/send"), json!({"id":"send","version":1}));

    // A field that every record has.
    projects::edit(&root, "src/domain.aivl", "Cart(shop shop.Key, lines List(Line))", "Cart(shop shop.Key, lines List(Line), note String)");
    projects::edit(&root, "src/cart.aivl", "lines: [])", "lines: [], note: \"\")");
    let grants = |app: &App, more: &[&str]| {
        let mut command = app.kit("grants");
        command.args(["--expect", "2"]).args(more);
        app.told(&mut command, None)
    };
    let (ok, out, err) = grants(&site.app, &[]);
    assert!(!ok && out.is_empty() && err.contains("cart") && err.contains("--leave cart"), "{err}");
    // The version before still serves everything.
    assert!(site.read("ana", &format!("/carts/{cart}")).is_some());
    let (ok, _, err) = grants(&site.app, &["--leave", "cart"]);
    assert!(ok, "{err}");
    site.host = site.app.serve();
    assert_eq!(site.read("ana", &format!("/carts/{cart}")), None);
    assert!(site.read("ana", &format!("/orders/{order}")).is_some() && site.read("editor", &format!("/products/{green}")).is_some());
    site.cart("ana", &[&green]);
    let audit = site.app.ok(site.app.kit("audit").args(["--json", "--deep", "--active"]), None);
    assert_eq!(audit["active_forms_match"], true, "{audit}");
}

/// The forms say who sees a record and what its name is, also of one that is there already.
/// `aivk grants` works that out again before anybody asks with the new forms.
#[test]
fn other_forms_count_for_the_records_that_are_there() {
    let mut site = Site::new("blog", json!({"name":"Notes"}), &[], |_| {});
    let root = site.app.project().to_owned();
    let post = |slug: &str, title: &str| json!({"blog":"main","slug":slug,"title":title,"body":"Hello","status":"Draft"});
    let one = site.done("editor", "POST", "/posts", json!({"id":"one","value":post("one", "First")}));
    let said = site.done("member", "POST", "/comments", json!({"id":"say","value":{"post":one,"text":"Early"}}));
    let sees = |site: &Site| [&format!("/posts/{one}"), &format!("/comments/{said}")].map(|path| site.read("", path).is_some());
    let audit = |site: &Site| assert_eq!(site.app.ok(site.app.kit("audit").args(["--json", "--deep", "--active"]), None)["active_forms_match"], true);
    let form = |site: &mut Site, epoch: u32, value: &str| {
        projects::fill(&root, "access/post", &[value]);
        site.app.activate(epoch);
        site.host = site.app.serve();
        audit(site);
    };
    assert_eq!(sees(&site), [false, false]);
    // The operator hears first what everybody would see. That changes nothing.
    let foresee = |site: &Site, value: &str| {
        projects::fill(&root, "access/post", &[value]);
        let (ok, out, err) = site.app.told(&mut site.app.kit("grants"), None);
        assert!(ok, "{err}");
        out
    };
    let out = foresee(&site, "public.when=none");
    for line in ["1 record of the kind post becomes visible to everybody.", "1 record of the kind comment becomes visible to everybody.", "Nothing has changed yet.", "--expect 1"] {
        assert!(out.contains(line), "{line} {out}");
    }
    assert_eq!(sees(&site), [false, false]);
    form(&mut site, 1, "public.when=none");
    assert_eq!(sees(&site), [true, true]);
    let two = site.done("editor", "POST", "/posts", json!({"id":"two","value":post("two", "Second")}));
    let out = foresee(&site, "public.when=status.Published");
    assert!(out.contains("2 records of the kind post are no longer visible to everybody.") && out.contains("1 record of the kind comment is no longer"), "{out}");
    site.app.space.run("CREATE TABLE public.kinds_$S AS SELECT * FROM $S.kinds");
    form(&mut site, 2, "public.when=status.Published");
    // Somebody puts the older rows of the kinds back. No service takes a value from them.
    site.app.space.run("UPDATE $S.kinds c SET said = k.said, sealed = k.sealed FROM public.kinds_$S k WHERE k.kind = c.kind; DROP TABLE public.kinds_$S");
    assert_eq!(sees(&site), [false, false]);
    audit(&site);
    assert!(foresee(&site, "public.when=status.Published").contains("Nobody without a role sees another record than before."));
    assert_eq!(sees(&site), [false, false]);
    assert_eq!(site.ask("", "GET", "/posts?within=main&public=true", &NONE).1["items"], json!([]));

    // The address has the title now, for the old posts too.
    form(&mut site, 3, "name.field=title");
    assert!(site.page("editor", "/post/First/").contains("Hello") && site.lost("editor", "/post/one/"));
    // Two posts with one text cannot both have it as their name. The version before goes on.
    form(&mut site, 4, "name.field=slug");
    site.done("editor", "PUT", &format!("/posts/{two}"), json!({"id":"same","version":1,"value":post("two", "First")}));
    projects::fill(&root, "access/post", &["name.field=title"]);
    let (ok, _, err) = site.app.told(site.app.kit("grants").args(["--expect", "5"]), None);
    assert!(!ok && err.contains("P430") && err.contains("post/") && err.contains("has the same name as another record"), "{err}");
    assert!(site.page("editor", "/post/two/").contains("First"));
    projects::fill(&root, "access/post", &["name.field=slug"]);

    // With another key every name has another digest, and the same page.
    let (mut migrate, _) = renew(&mut site.app);
    assert_eq!(site.app.ok(&mut migrate, None)["ok"], true);
    site.host = site.app.serve();
    audit(&site);
    assert!(site.page("editor", "/post/one/").contains("Hello") && sees(&site) == [false, false]);
    assert_eq!(site.ask("editor", "GET", "/posts?within=main", &NONE).1["items"].as_array().unwrap().len(), 2);
}

/// An operator starts a record that nobody can create, and gives it to somebody else later.
#[test]
fn an_operator_gives_a_record_to_its_owner() {
    let site = shop(&["ana"], |_| {});
    site.product("Green", 5);
    let own = |name: &str, record: &str| {
        let mut command = site.app.command(&["people", "own", name, record]);
        site.app.told(&mut command, None)
    };
    for (record, says) in [("product=x", "product"), ("cart=x", "cart"), ("none=main", "none"), ("shop", "shop")] {
        let (ok, _, err) = own("ana", record);
        assert!(!ok && err.contains(says), "{record} {err}");
    }
    let (ok, _, err) = own("ana", "shop=main");
    assert!(ok, "{err}");
    let names = |name: &str| {
        let (code, all) = site.ask(name, "GET", "/shops/main/people", &NONE);
        let mut all: Vec<_> = all["items"].as_array().into_iter().flatten().map(|one| format!("{} {}", one["person"], one["role"]).replace('"', "")).collect();
        all.sort();
        (code, all.join(", "))
    };
    assert_eq!(names("ana"), (200, "ana owner, editor editor, member member".into()));
    assert_eq!(names("owner").0, 403);
}
