//! What `aivk grants` says before somebody activates the forms. A visitor asks the service that runs until
//! then and the one that runs afterwards, so each test also finds out whether it was true.
use super::{kinds::{Site, shop}, service::App, shown::{blog, sees}};
use crate::projects;
use serde_json::{Value, json};

pub(super) const CALM: &str = "Nobody without a role may read another record or field than before.";
pub(super) const CLOSED: &str = "The service is closed, so nobody reads anything now. This says all that everybody may read when it opens. The lines compare with the forms that were active before.";

/// What the command says about a change, without its last line, which has the number for `--expect`, and
/// without who learns something from the program, which it says each time.
#[track_caller]
fn preview(app: &App, expect: u32) -> String {
    let (ok, out, err) = app.told(&mut app.kit("grants"), None);
    let last = format!("Nothing has changed yet. To activate these forms: aivk grants PROJECT --postgres {} --expect {expect}\n", app.space.ns);
    assert!(ok && out.ends_with(&last), "{last}{out}{err}");
    let all = out[..out.len() - last.len()].lines();
    all.take_while(|line| !line.contains(" · learns/")).map(|line| line.to_owned() + "\n").collect()
}

fn lost(epoch: u32) -> String {
    format!("Nobody can say here what changes, because the row with the lines of activation {epoch} is gone or does not open. aivk grants --history names it.")
}

#[track_caller]
pub(super) fn says(app: &App, expect: u32, lines: &[&str]) {
    assert_eq!(preview(app, expect).lines().collect::<Vec<_>>(), lines);
}

fn activate(site: &mut Site, expect: u32) {
    site.app.activate(expect);
    site.host = site.app.serve();
}

/// The forms open a whole kind, then one field more of a kind that everybody reads, and then one kind
/// while they close another.
#[test]
fn an_operator_hears_what_opens_and_what_closes() {
    let mut site = shop(&["ana"], |_| {});
    let root = site.app.project().to_owned();
    let green = site.product("Green", 5);
    let cart = site.cart("ana", &[&green]);
    let sees = |site: &Site, path: &str| site.read("", path);
    projects::fill(&root, "access/order", &["lines=public", "shop=public", "stage=public", "total=public"]);
    let opens = ["Everybody reads lines, shop, stage, total of the kind order from then on.", "Everybody can list the records of the kind order from then on."];
    let lines = [
        "What changes in the forms since activation 1:",
        "  - access/order lines=editor", "  + access/order lines=public",
        "  - access/order shop=editor", "  + access/order shop=public",
        "  - access/order stage=editor", "  + access/order stage=public",
        "  - access/order total=editor", "  + access/order total=public",
    ];
    // Nobody has ordered anything yet.
    says(&site.app, 1, &[&opens[..], &lines[..]].concat());
    let order = site.done("ana", "POST", "/orders", json!({"id":"one","input":{"cart":cart}}));
    let (cart, green, order) = (format!("/carts/{cart}"), format!("/products/{green}"), format!("/orders/{order}"));
    says(&site.app, 1, &[&opens[..], &["1 record of the kind order becomes visible to everybody."], &lines[..]].concat());
    let list = |site: &Site| site.ask("", "GET", "/orders?within=main&public=true", &Value::Null).1["items"].as_array().map(Vec::len);
    assert_eq!((sees(&site, &order), list(&site)), (None, None));
    activate(&mut site, 1);
    assert_eq!((&sees(&site, &order).unwrap()["total"], list(&site)), (&json!(10), Some(1)));

    projects::fill(&root, "access/product", &["cost=public"]);
    says(&site.app, 2, &[
        "Everybody reads cost of the kind product from then on.",
        "What changes in the forms since activation 2:",
        "  - access/product cost=editor", "  + access/product cost=public",
    ]);
    assert_eq!(sees(&site, &green).unwrap()["cost"], Value::Null);
    activate(&mut site, 2);
    assert_eq!(sees(&site, &green).unwrap()["cost"], 1);

    projects::fill(&root, "access/cart", &["lines=public", "shop=public", "about.whom=owner"]);
    projects::fill(&root, "access/order", &["lines=editor", "shop=editor", "stage=editor", "total=editor"]);
    let said = preview(&site.app, 3);
    let wanted = [
        "Everybody reads lines, shop of the kind cart from then on.",
        "Nobody without a role reads lines, shop, stage, total of the kind order any more.",
        "Everybody can list the records of the kind cart from then on.",
        "Nobody without a role can list the records of the kind order any more.",
        "1 record of the kind cart becomes visible to everybody.",
        "1 record of the kind order is no longer visible to everybody.",
        "What changes in the forms since activation 3:",
    ];
    assert!(said.starts_with(&wanted.join("\n")) && !said.contains(CALM), "{said}");
    assert_eq!([&cart, &order].map(|path| sees(&site, path).is_some()), [false, true]);
    activate(&mut site, 3);
    assert_eq!([&cart, &order].map(|path| sees(&site, path).is_some()), [true, false]);
    says(&site.app, 4, &[CALM, "The forms are those of activation 4."]);
}

/// A kind opens with a rule that says which of its records everybody sees. The others stay hidden, and so
/// does one that lies in a hidden record.
#[test]
fn a_kind_that_opens_shows_the_records_that_its_rule_names() {
    let mut site = shop(&["ana", "ben", "cam"], |root| projects::fill(root, "access/shop", &["public.when=open.true"]));
    let root = site.app.project().to_owned();
    let own = &mut site.app.command(&["people", "own", "owner", "shop=dark"]);
    assert_eq!(site.app.ok(own, None)["ok"], true);
    let dark = |version: u8, open: bool| json!({"id":format!("dark{version}"),"version":version,"value":{"name":"Dark","open":open}});
    site.done("owner", "PUT", "/shops/dark", dark(0, true));
    let order = |shop: &str, name: &str, sent: bool| {
        let product = json!({"shop":shop,"name":"Tea","price":5,"cost":1,"sale":"Selling"});
        let product = site.done("owner", "POST", "/products", json!({"id":name,"value":product}));
        let cart = site.done(name, "POST", "/carts", json!({"id":"cart","input":{"shop":shop}}));
        site.done(name, "POST", &format!("/carts/{cart}/put"), json!({"id":"put","version":1,"input":{"product":product,"count":1}}));
        let order = site.done(name, "POST", "/orders", json!({"id":"order","input":{"cart":cart}}));
        if sent {
            site.done("owner", "POST", &format!("/orders/{order}/send"), json!({"id":"send","version":1}));
        }
        format!("/orders/{order}")
    };
    let orders = [order("main", "ana", true), order("main", "ben", false), order("dark", "cam", true)];
    site.done("owner", "PUT", "/shops/dark", dark(1, false));
    let fields = ["lines=public", "shop=public", "stage=public", "total=public", "public.when=stage.Sent"];
    projects::fill(&root, "access/order", &fields);
    let said = preview(&site.app, 1);
    let wanted = "Everybody reads lines, shop, stage, total of the kind order from then on.\nEverybody can list the records of the kind order from then on.\n1 record of the kind order becomes visible to everybody.\nWhat changes ";
    assert!(said.starts_with(wanted) && said.contains("\n  + access/order public.when=stage.Sent\n"), "{said}");
    let sees = |site: &Site| orders.each_ref().map(|path| site.read("", path).is_some());
    assert_eq!(sees(&site), [false; 3]);
    activate(&mut site, 1);
    assert_eq!(sees(&site), [true, false, false]);
    // Now the rule goes, and the shop around one of them still hides it.
    projects::fill(&root, "access/order", &["public.when=none"]);
    says(&site.app, 2, &[
        "1 record of the kind order becomes visible to everybody.",
        "What changes in the forms since activation 2:",
        "  - access/order public.when=stage.Sent",
    ]);
    activate(&mut site, 2);
    assert_eq!(sees(&site), [true, true, false]);
}

/// Nobody reads anything from a closed service, so the operator hears of all that is open afterwards, and
/// only the lines compare with the forms of before. If a row of the activations is gone or does not open,
/// nobody can know those.
#[test]
fn an_operator_hears_if_nobody_knows_what_was_open() {
    let mut site = shop(&[], |_| {});
    let root = site.app.project().to_owned();
    site.product("Green", 5);
    site.app.ok(site.app.kit("grants").args(["--disable", "--expect", "1"]), None);
    let open = |product: &'static str| [
        product,
        "Everybody reads name, open of the kind shop from then on.",
        "Everybody can list the records of the kind product from then on.",
        "Everybody can list the records of the kind shop from then on.",
        "1 record of the kind product becomes visible to everybody.",
        "1 record of the kind shop becomes visible to everybody.",
    ];
    let before = open("Everybody reads name, price, sale, shop of the kind product from then on.");
    says(&site.app, 2, &[&[CLOSED], &before[..], &["The forms are those of activation 1."]].concat());
    projects::fill(&root, "access/product", &["cost=public"]);
    let all = open("Everybody reads cost, name, price, sale, shop of the kind product from then on.");
    let lines = ["What changes in the forms since activation 1:", "  - access/product cost=editor", "  + access/product cost=public"];
    says(&site.app, 2, &[&[CLOSED], &all[..], &lines[..]].concat());
    let damaged = |site: &mut Site, change: &str, expect: u32| {
        site.app.space.run(change);
        says(&site.app, expect, &[&[&*lost(expect)], &all[..]].concat());
    };
    // Somebody sets the number back to a row that the contract does not have.
    damaged(&mut site, "UPDATE $S.contract SET grant_epoch = 1", 1);
    site.app.space.run("UPDATE $S.contract SET grant_epoch = 2");
    site.app.activate(2);
    damaged(&mut site, "UPDATE $S.activations SET at = at - interval '1 day' WHERE epoch = 3", 3);
    damaged(&mut site, "DELETE FROM $S.activations WHERE epoch = 3", 3);
    // The next row has all the lines again, and the one after it says that they are the same.
    site.app.activate(3);
    says(&site.app, 4, &[CALM, "The forms are those of activation 4."]);
    site.app.activate(4);
    says(&site.app, 5, &[CALM, "The forms are those of activation 5."]);
    // A row with a higher number is there if somebody activates the forms while the command looks.
    site.app.space.run("UPDATE $S.contract SET grant_epoch = 4");
    says(&site.app, 4, &[CALM, "The forms are those of activation 4."]);
    site.app.space.run("UPDATE $S.contract SET grant_epoch = 5");
    damaged(&mut site, "DELETE FROM $S.activations WHERE epoch = 4", 5);
    // Other forms have all their lines in their own row.
    projects::fill(&root, "access/product", &["cost=editor"]);
    site.app.activate(5);
    says(&site.app, 6, &[CALM, "The forms are those of activation 6."]);
    projects::fill(&root, "access/product", &["cost=public"]);
    site.app.activate(6);
    // The row of somebody who closes the service tells which lines the row before had.
    site.app.ok(site.app.kit("grants").args(["--disable", "--expect", "7"]), None);
    damaged(&mut site, "DELETE FROM $S.activations WHERE epoch = 7", 8);
}

/// `aivk migrate --about` closes the service and works the records out with the forms of its project. So the
/// table does not say any more what everybody read before.
#[test]
fn an_operator_hears_what_opens_after_a_migration() {
    let (mut site, root, post, said) = blog("public.when=status.Published");
    assert_eq!(sees(&site, &post, &said), [false, false]);
    projects::fill(&root, "access/post", &["public.when=none", "about.whom=above"]);
    site.app.ok(site.app.kit("migrate").arg("--about"), None);
    let wanted = [
        CLOSED,
        "Everybody reads name of the kind blog from then on.",
        "Everybody reads post, text of the kind comment from then on.",
        "Everybody reads blog, body, slug, status, title of the kind post from then on.",
        "Everybody can list the records of the kind comment from then on.",
        "Everybody can list the records of the kind post from then on.",
        "1 record of the kind blog becomes visible to everybody.",
        "1 record of the kind comment becomes visible to everybody.",
        "1 record of the kind post becomes visible to everybody.",
    ];
    let hears = |site: &Site, sentences: usize| {
        let said = preview(&site.app, 2);
        assert!(said.starts_with(&(wanted[..sentences].join("\n") + "\nWhat changes in the forms since activation 1:\n")), "{said}");
    };
    hears(&site, 9);
    // With the rule that was active before, the draft and the comment on it stay hidden.
    projects::fill(&root, "access/post", &["public.when=status.Published"]);
    hears(&site, 7);
    projects::fill(&root, "access/post", &["public.when=none"]);
    activate(&mut site, 2);
    assert_eq!(sees(&site, &post, &said), [true, true]);
}

/// Without a list somebody has to know the key of a record. With one everybody gets the keys of all that
/// they may read.
#[test]
fn an_operator_hears_of_a_list_for_everybody() {
    let (mut site, root, ..) = blog("public.when=none");
    let list = |site: &Site| site.ask("", "GET", "/blogs?public=true", &Value::Null);
    assert_eq!(list(&site).0, 404);
    projects::fill(&root, "web/blogs", &["list=true"]);
    says(&site.app, 1, &["Everybody can list the records of the kind blog from then on.", "What changes in the forms since activation 1:", "  + web/blogs list=true"]);
    activate(&mut site, 1);
    assert_eq!(list(&site).1["items"][0]["key"], "main");
    projects::fill(&root, "web/blogs", &["list=false"]);
    says(&site.app, 2, &["Nobody without a role can list the records of the kind blog any more.", "What changes in the forms since activation 2:", "  - web/blogs list=true"]);
    activate(&mut site, 2);
    assert_eq!(list(&site).0, 404);
}

/// The form of an address names its kind only if there are several.
#[test]
fn an_operator_hears_of_the_list_of_the_only_kind() {
    let mut app = App::new("none", "5", &[]);
    projects::fill(app.project(), "access/task", &["title=public", "about.whom=owner"]);
    says(&app, 1, &[
        "Everybody reads title of the kind task from then on.",
        "Everybody can list the records of the kind task from then on.",
        "What changes in the forms since activation 1:",
        "  - access/task title=member", "  + access/task title=public",
    ]);
    // Forms that open nothing can still take something away, and without the row nobody can say so.
    projects::fill(app.project(), "access/task", &["title=member"]);
    app.space.run("DELETE FROM $S.activations WHERE epoch = 1");
    says(&app, 1, &[&lost(1)]);
}

/// Before the first activation every line is new, and the history says the same ones afterwards.
#[test]
fn an_operator_hears_every_line_before_the_first_activation() {
    let app = App::empty("shop");
    app.ok(&mut app.kit("deploy"), None);
    let said = preview(&app, 0);
    let (open, lines) = said.split_once("Every line of the forms is new:\n").expect(&said);
    let wanted = [
        "Nobody has activated anything yet.",
        "Everybody reads name, price, sale, shop of the kind product from then on.",
        "Everybody reads name, open of the kind shop from then on.",
        "Everybody can list the records of the kind product from then on.",
        "Everybody can list the records of the kind shop from then on.",
    ];
    assert_eq!(open.lines().collect::<Vec<_>>(), wanted);
    assert!(lines.starts_with("  + access/cart\n") && lines.contains("\n  + access/shop open=public\n"), "{said}");
    app.activate(0);
    let (ok, history, err) = app.told(app.kit("grants").arg("--history"), None);
    assert!(ok && history.contains(&format!(" · No approval was asked for.\n{lines}A form that")), "{said}{history}{err}");
}
