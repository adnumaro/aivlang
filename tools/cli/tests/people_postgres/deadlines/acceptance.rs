//! Every client has its own token. The listener queues their requests behind
//! its sixteen turns. Each client waits for a receipt before asking again.
use super::*;
use std::collections::BTreeSet;

const CLIENTS: usize = 80;
const HOLDS: usize = 800;
const REBOOKED: usize = 240;
const PAGE: usize = 100;

fn reserve(site: &Site, people: &[&str], end: i64) -> BTreeSet<String> {
    assert_eq!(people.len(), CLIENTS);
    let host = &site.host;
    let gate = &Barrier::new(CLIENTS);
    let replies = thread::scope(|scope| {
        let clients: Vec<_> = people.iter().map(|&who| scope.spawn(move || {
            let mut keys = Vec::new();
            let mut busy = 0usize;
            gate.wait();
            for n in 0..HOLDS / CLIENTS {
                let id = format!("{who}-{n}");
                let body = json!({"id":id,"value":seat("Held", Some(end), &id)});
                for attempt in 0..=3 {
                    let (status, reply) = host.to(who, "POST", "/seats", &body);
                    if status == 503 && attempt < 3 {
                        busy += 1;
                        thread::yield_now();
                        continue;
                    }
                    assert_eq!(status, 200, "{who} {id} {reply}");
                    let key = reply["key"].as_str().unwrap().to_owned();
                    assert_eq!(reply, json!({"commit":true,"id":id,"key":key,"version":1}));
                    keys.push(key);
                    break;
                }
            }
            (keys, busy)
        })).collect();
        clients.into_iter().map(|client| client.join().unwrap()).collect::<Vec<_>>()
    });
    let busy: usize = replies.iter().map(|(_, retries)| retries).sum();
    let keys: BTreeSet<_> = replies.into_iter().flat_map(|(keys, _)| keys).collect();
    assert_eq!(keys.len(), HOLDS);
    println!("{}", json!({"phase":"create","clients":CLIENTS,"attempts":HOLDS+busy,"responses_200":keys.len(),"responses_503":busy}));
    keys
}

// The shop lists seats oldest first. Compare every page, even the keys that
// receive no further request from any customer.
fn listed(site: &Site, version: u64, rebooked: usize) -> Vec<String> {
    let mut keys = Vec::new();
    let mut after = String::new();
    for _ in 0..HOLDS / PAGE {
        let path = format!("/seats?within=main&limit={PAGE}{after}");
        let (code, page) = site.ask("owner", "GET", &path, &Value::Null);
        assert_eq!(code, 200, "{page}");
        let rows = page["items"].as_array().unwrap();
        assert_eq!(rows.len(), PAGE);
        for row in rows {
            assert_eq!(row["version"], if keys.len() < rebooked { 3 } else { version });
            keys.push(row["key"].as_str().unwrap().to_owned());
        }
        if keys.len() < HOLDS {
            after = format!("&after={}", page["next"].as_str().unwrap());
        } else {
            assert_eq!(page["next"], Value::Null);
        }
    }
    keys
}

// The first 240 seats each consume two versions in one transaction. The
// operator starts with the last two seats, then works through the whole shop.
fn history(site: &mut Site, start: i64, ended: usize) -> Vec<i64> {
    let schema = site.app.schema();
    let rows = site.app.space.admin.query(&format!(
        "SELECT r.seq, array_agg(l.revision::bigint ORDER BY l.revision),
                count(DISTINCT l.xmin::text) FILTER (WHERE l.revision > 1)
         FROM {schema}.records r JOIN {schema}.ledger l USING(entity_key)
         WHERE r.seq > $1 GROUP BY r.seq ORDER BY r.seq"
    ), &[&start]).unwrap();
    assert_eq!(rows.len(), HOLDS);
    rows.iter().enumerate().map(|(i, row)| {
        let expected: &[i64] = match i {
            i if i < REBOOKED => &[1, 2, 3],
            i if i >= HOLDS - ended => &[1, 2],
            _ => &[1],
        };
        assert_eq!(row.get::<_, Vec<i64>>(1), expected, "seat {i}");
        assert_eq!(row.get::<_, i64>(2), i64::from(expected.len() > 1), "seat {i}");
        row.get(0)
    }).collect()
}

fn expire(site: &Site, after: i64, limit: usize) -> Command {
    let mut command = site.app.command(&["people", "expire", "seat"]);
    command.args(["--after", &after.to_string(), "--limit", &limit.to_string()]);
    command
}

#[test]
#[ignore = "800 holds by 80 clients on a disposable PostgreSQL primary"]
fn eight_hundred_holds_and_two_interrupted_operators() {
    let names: Vec<_> = (0..CLIENTS).map(|n| format!("buyer{n}")).collect();
    let people: Vec<_> = names.iter().map(String::as_str).collect();
    let mut site = Site::new("shop", json!({"name":"Tickets","open":true}), &people, seats);
    for &person in &people {
        let share = json!({"person":person,"role":"editor"});
        let (code, reply) = site.ask("owner", "POST", "/shops/main/people", &share);
        assert_eq!((code, &reply["role"]), (200, &json!("editor")), "{reply}");
    }
    let start = site.app.space.one::<i64>("SELECT max(seq) FROM $S.records");
    let before = site.app.space.one::<i64>(ROWS);
    let end = site.app.space.one::<i64>("SELECT floor(extract(epoch FROM clock_timestamp()))::bigint - 30");
    clocks(&mut site, end - 1, end, None);
    let receipts = reserve(&site, &people, end);
    let keys = listed(&site, 1, 0);
    assert_eq!(keys.iter().cloned().collect::<BTreeSet<_>>(), receipts);
    at(&mut site.app.space, end);
    assert_eq!(listed(&site, 2, 0), keys);
    assert_eq!(site.app.space.one::<i64>(ROWS), before + HOLDS as i64);

    for (i, key) in keys.iter().take(REBOOKED).enumerate() {
        let id = format!("again{i}");
        let path = format!("/seats/{key}/book");
        let body = book(&id, 2, end + 86_400);
        let receipt = site.ask("owner", "POST", &path, &body);
        assert_eq!(receipt, (200, json!({"commit":true,"key":key,"id":id,"version":3})));
        assert_eq!(site.ask("owner", "POST", &path, &body), receipt);
    }
    assert_eq!(listed(&site, 2, REBOOKED), keys);
    let seq = history(&mut site, start, 0);
    remove_clock(&mut site.app.space);
    site.host = site.app.serve();

    // Interrupt one session at its record lock. In a separate operator copy,
    // lose the reply just after pg_migrate has committed that same page.
    let last = seq[HOLDS - 3];
    interrupt_operator(&mut site, last);
    assert_eq!(history(&mut site, start, 0), seq);
    let commit = "people_expire_page(Conn, Ns, Schema, K, From, Size)\n            end)";
    let lost = format!("{commit}, erlang:halt(77)");
    let mut command = patched(&site, expire(&site, last, 2), &[(commit, &lost)]);
    site.app.refused(&mut command, "P430", "repeat the same page");
    assert_eq!(history(&mut site, start, 2), seq);
    let retry = site.app.ok(&mut expire(&site, last, 2), None);
    assert_eq!(retry, json!({"checked":2,"expired":0,"next":null}));

    let mut after = start;
    for offset in (0..HOLDS).step_by(PAGE) {
        let stop = offset + PAGE;
        let expired = (offset..stop).filter(|i| (REBOOKED..HOLDS-2).contains(i)).count();
        let next = (stop < HOLDS).then_some(seq[stop - 1]);
        let result = site.app.ok(&mut expire(&site, after, PAGE), None);
        assert_eq!(result, json!({"checked":PAGE,"expired":expired,"next":next}));
        after = seq[stop - 1];
    }
    assert_eq!(history(&mut site, start, HOLDS - REBOOKED), seq);
    assert_eq!(listed(&site, 2, REBOOKED), keys);
    assert_eq!(site.app.space.one::<i64>(ROWS), before + (2 * HOLDS + REBOOKED) as i64);
    deep_audit(&mut site);
    println!("{}", json!({
        "rebooked_without_operator":REBOOKED,"replayed_receipts":REBOOKED,
        "expired_by_operator":HOLDS-REBOOKED,"interrupted_operators":2,
        "seat_history_rows":site.app.space.one::<i64>(ROWS)-before
    }));
}
