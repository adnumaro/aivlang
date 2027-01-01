//! An end that the rule refuses, and ends that new forms would no longer apply.
use super::*;
use crate::{leaks, projects};
use std::path::Path;

/// A free seat cannot say `blocked`, so the end of such a hold is refused. Members read only
/// the shop of a seat. A page lists the seats, and the staff can free one without its note.
fn strict(root: &Path) {
    seats(root);
    projects::edit(root, "src/seat.aivl", "next.ends == Error(Nil)", "next.ends == Error(Nil) && next.note != \"blocked\"");
    leaks::add(root, "src/seat.aivl", r#"
release old Seat = Ok(Seat(..old, state: Available, ends: Error(Nil), note: ""))
"#);
    projects::fill(root, "modules/seat", &["exports+=release"]);
    projects::fill(root, "web/seats", &["update=book seat.book, confirm seat.confirm, refuse seat.refuse, release seat.release, renew seat.renew"]);
    projects::fill(root, "access/seat", &["shop=member"]);
    projects::edit(root, "src/sitemap.aivl", "| Desk", "| Desk | Seats | Chair(key seat.Key)");
    projects::edit(root, "src/site.aivl", "Read<product>,Read<shop> = case page", "Read<product>,Read<seat>,Read<shop> = case page");
    projects::edit(root, "src/site.aivl", "  Basket -> Nil", r#"  Seats -> "Seats", seated(seat.list(place, Error(Nil))) |> frame Ok
  Chair(key) -> case seat.get(key)
    Ok(found) -> "A seat", html.ul([placed(found)]) |> frame Ok
    Error(Nil) -> Error(Nil)
  Basket -> Nil"#);
    leaks::add(root, "src/site.aivl", r#"
seated page seat.Listed = page.items |> map(placed) listed
placed found seat.Found = case found.value.note
  Ok(note) -> html.li("Seat " <> note)
  Error(Nil) -> html.li("Seat of the shop")
"#);
    projects::fill(root, "modules/site", &["grants+=Read<seat>"]);
    projects::fill(root, "modules/sitemap", &["imports+=aiv/store/seat"]);
    projects::fill(root, "pages/sitemap", &["Seats.path=/plan/", "Seats.state=none", "Chair.path=/seat/{key}/", "Chair.state=none"]);
}

fn listed(site: &Site, who: &str) -> Value {
    let (status, list) = site.ask(who, "GET", "/seats?within=main", &Value::Null);
    assert_eq!(status, 200, "{who} {list}");
    list["items"].clone()
}

#[test]
fn a_refused_end_stops_one_record_and_can_be_corrected() {
    let mut site = Site::new("shop", json!({"name":"Tickets","open":true}), &[], strict);
    controlled(&mut site, END - 1);
    let first = hold(&site, "first", Some(END));
    let blocked = hold(&site, "blocked", Some(END));
    let open = hold(&site, "open", None);
    let path = format!("/seats/{blocked}");
    let item = |key: &str, version: u64| json!({"key":key,"version":version});
    let rows = site.app.space.one::<i64>(ROWS);
    assert!(site.page("editor", "/plan/").contains("Seat blocked"));
    at(&mut site.app.space, END);

    // The other seats stay in every list. Whoever may correct the refused one finds its version.
    assert_eq!(listed(&site, "editor"), json!([item(&first, 2), item(&blocked, 1), item(&open, 1)]));
    visible(&site, &first, 2, seat("Available", None, "first"));
    visible(&site, &open, 1, seat("Held", None, "open"));
    let plan = site.page("editor", "/plan/");
    assert!(plan.contains("Seat first") && plan.contains("Seat open") && !plan.contains("Seat blocked"), "{plan}");
    // Nobody who reads the state gets the hold that should have ended.
    site.denied("editor", "GET", &path, Value::Null);
    assert_eq!(super::super::pages::get(site.host.address(), "editor", &format!("/seat/{blocked}/")).0, 404);
    // A member reads only the shop of a seat, which no end changes.
    assert_eq!(listed(&site, "member"), json!([item(&first, 1), item(&blocked, 1), item(&open, 1)]));
    let plain = json!({"key":blocked,"version":1,"value":{"shop":"main"}});
    assert_eq!(site.ask("member", "GET", &path, &Value::Null), (200, plain));
    assert_eq!(site.page("member", "/plan/").matches("Seat of the shop").count(), 3);

    // The end still counts. No late confirmation, no renewal, and the rule goes on deciding.
    for (op, body) in [
        ("confirm", json!({"id":"late","version":1})),
        ("confirm", json!({"id":"later","version":2})),
        ("refuse", json!({"id":"same_note","version":1})),
        ("renew", book("longer", 1, END + 30)),
        ("book", book("taken", 1, END + 30)),
        ("release", json!({"id":"wrong_version","version":2})),
    ] {
        site.denied("editor", "POST", &format!("{path}/{op}"), body);
    }
    site.denied("member", "POST", &format!("{path}/release"), json!({"id":"member","version":1}));
    assert_eq!(site.app.space.one::<i64>(ROWS), rows);

    // One change by a person, which ends the hold and says something else in the note.
    let ask = json!({"id":"fix","version":1});
    let receipt = (200, json!({"commit":true,"id":"fix","key":blocked,"version":2}));
    for _ in 0..2 {
        assert_eq!(site.ask("editor", "POST", &format!("{path}/release"), &ask), receipt);
    }
    assert_eq!(site.app.space.one::<i64>(ROWS), rows + 1);
    visible(&site, &blocked, 2, seat("Available", None, ""));
    assert!(!site.page("editor", "/plan/").contains("Seat blocked"));
    site.done("editor", "POST", &format!("{path}/book"), book("next", 2, END + 30));
    visible(&site, &blocked, 3, seat("Held", Some(END + 30), "next"));
    audit(&mut site);
}

// The service ran for a minute without an operator: one end is past, one is ahead and one seat
// has none. Each answer below comes from the actual clock of PostgreSQL.
#[test]
fn forms_without_the_deadline_wait_until_each_past_end_is_stored() {
    let mut site = shop();
    let now = site.app.space.one::<i64>("SELECT floor(extract(epoch FROM clock_timestamp()))::bigint");
    clocks(&mut site, now - 60, now - 60, None);
    let ended = hold(&site, "ended", Some(now - 30));
    let future = hold(&site, "future", Some(now + 3600));
    hold(&site, "open", None);
    remove_clock(&mut site.app.space);
    site.host = site.app.serve();
    let free = || visible(&site, &ended, 2, seat("Available", None, "ended"));
    free();

    let form = |value: &str| projects::fill(site.app.project(), "access/seat", &[&format!("deadline.at={value}")]);
    let told = "1 record of the kind seat has reached the end";
    for other in ["none", "state.Held,ends,Confirmed"] {
        form(other);
        site.app.refused(&mut site.app.kit("grants"), "P430", told);
        site.app.refused(site.app.kit("grants").args(["--expect", "1"]), "P430", told);
    }
    // Nothing has changed, and the service goes on with the former forms.
    free();

    // The end comes due between the first question and the lock: the first one still counts it as ahead.
    form("none");
    let early = ("ends => people_ends(Conn, Schema, Seal)", r#"ends => [One#{ended := 0} || One <- people_ends(Conn, Schema, Seal)]"#);
    let mut late = patched(&site, site.app.kit("grants"), &[early]);
    site.app.refused(late.args(["--expect", "1"]), "P430", told);
    free();

    // A closed service gets no more holds, and its last forms still say what has ended.
    form("state.Held,ends,Available");
    let closed = site.app.ok(site.app.kit("grants").args(["--disable", "--expect", "1"]), None);
    assert_eq!(closed["epoch"], 2, "{closed}");
    form("none");
    site.app.refused(&mut site.app.kit("grants"), "P430", told);
    site.app.refused(&mut site.app.command(&["people", "expire", "seat"]), "P430", "deadline.at");
    form("state.Held,ends,Confirmed");
    site.app.refused(&mut site.app.command(&["people", "expire", "seat"]), "P430", "active forms");
    form("state.Held,ends,Available");
    let stored = site.app.ok(&mut site.app.command(&["people", "expire", "seat"]), None);
    assert_eq!(stored, json!({"checked":3,"expired":1,"next":null}));

    form("none");
    let (ok, preview, why) = site.app.told(&mut site.app.kit("grants"), None);
    assert!(ok && preview.contains("1 record of the kind seat has an end ahead that these forms do not apply."), "{preview}{why}");
    site.app.activate(2);
    site.host = site.app.serve();
    visible(&site, &ended, 2, seat("Available", None, "ended"));
    visible(&site, &future, 1, seat("Held", Some(now + 3600), "future"));
    let (ok, preview, why) = site.app.told(&mut site.app.kit("grants"), None);
    assert!(ok && !preview.contains("an end ahead"), "{preview}{why}");
    deep_audit(&mut site);
}
