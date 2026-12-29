//! The same change by a plain navigation and by the script. Run `just page-bench` on a quiet machine.
use crate::browser::{Browser, Reply, Site, Tab, html, page_script, reply, see};
use serde_json::{Value, json};
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

const RUNS: usize = 11;

/// Notes when the person clicks, and when a frame with another number has been drawn.
const CLOCK: &str = "{
    const now = () => performance.timeOrigin + performance.now();
    addEventListener('click', () => { sessionStorage.start = now(); delete sessionStorage.end }, true);
    const look = () => {
        const number = document.querySelector('#number')?.textContent;
        if (!number || number === sessionStorage.number) return;
        sessionStorage.number = number;
        requestAnimationFrame(() => {
            const drawn = new MessageChannel();
            drawn.port1.onmessage = () => sessionStorage.end = now();
            drawn.port2.postMessage(0);
        });
    };
    new MutationObserver(look).observe(document, { childList: true, characterData: true, subtree: true });
    addEventListener('pageshow', look);
}";

fn body(number: usize, rows: usize) -> String {
    let rows: String = (0..rows)
        .map(|row| {
            // The number changes at the top, and one row in ten changes its text.
            let text = if row % 10 == 0 { number } else { 0 };
            format!(
                "<tr id=\"row-{row}\"><td>{row}</td><td>Some words of row {row}, {text}</td>\
                 <td><a href=\"/item/{row}\">Open</a></td></tr>"
            )
        })
        .collect();
    format!(
        "<main><h1>List</h1><p id=\"number\">{number}</p>\
         <a id=\"link\" href=\"/list?{number}\">Next</a> <a id=\"other\" href=\"/other-{number}\">Other</a>\
         <form method=\"post\" action=\"/act\"><button id=\"act\">Act</button></form>\
         <table><tbody>{rows}</tbody></table></main>"
    )
}

/// `swap` makes the script take links to other pages too, which it does not do.
fn site(rows: usize, script: bool, swap: bool, before: Option<&'static str>) -> Site {
    let number = AtomicUsize::new(0);
    Site::start(move |request| {
        let mut reply: Reply = match request.path.as_str() {
            "/act" => see("/list"),
            "/swap.mjs" => {
                let source = std::fs::read_to_string(page_script()).unwrap();
                let rule = "if (!back && !data && new URL(to).pathname !== path) return;";
                assert!(source.contains(rule));
                reply(200, "text/javascript", source.replace(rule, ""))
            }
            "/rules.json" => reply(200, "application/speculationrules+json", before.unwrap()),
            _ => {
                let number = number.fetch_add(1, Ordering::Relaxed);
                let script = match (script, swap) {
                    (false, _) => "",
                    (_, false) => "<script type=\"module\" src=\"/page.mjs\"></script>",
                    (_, true) => "<script type=\"module\" src=\"/swap.mjs\"></script>",
                };
                html(format!(
                    "<!DOCTYPE html><html lang=\"en\"><head><title>List</title>\
                     <link rel=\"stylesheet\" href=\"/style.css\">{script}</head><body>{}</body></html>",
                    body(number, rows)
                ))
            }
        };
        reply.headers.push(("Connection", "keep-alive".to_owned()));
        if before.is_some() {
            reply
                .headers
                .push(("Speculation-Rules", "\"/rules.json\"".to_owned()));
        }
        reply
    })
}

/// The time from the click to the frame, in milliseconds.
fn time(tab: &Tab, step: impl Fn(&Tab)) -> f64 {
    step(tab);
    tab.wait("!!sessionStorage.end");
    let time = tab.js("sessionStorage.end - sessionStorage.start");
    std::thread::sleep(Duration::from_millis(50));
    time.as_f64().unwrap()
}

/// The median, the fastest and the slowest.
fn middle(mut times: Vec<f64>) -> Value {
    times.sort_by(f64::total_cmp);
    let round = |time: f64| (time * 10.0).round() / 10.0;
    json!([
        round(times[times.len() / 2]),
        round(times[0]),
        round(times[times.len() - 1])
    ])
}

fn latency(tab: &Tab, delay: u32) {
    tab.call("Network.enable", json!({}));
    tab.call(
        "Network.emulateNetworkConditions",
        json!({"offline":false, "latency":delay, "downloadThroughput":-1, "uploadThroughput":-1}),
    );
}

#[test]
#[ignore = "requires Chromium and a quiet machine"]
fn measure_the_time_until_the_change_shows() {
    const FETCH: &str = r#"{"prefetch":[{"source":"document","where":{"href_matches":"/other*"},"eagerness":"moderate"}]}"#;
    const BACK: &str = "{ const now = performance.timeOrigin + performance.now(); \
        delete sessionStorage.end; sessionStorage.start = now; history.back() }";
    let browser = Browser::start();
    let unit = "ms from the click to the frame: median, fastest, slowest";
    println!(
        "{}",
        json!({"browser":browser.version(), "runs":RUNS, "unit":unit})
    );
    for rows in [50, 1_000, 10_000] {
        for delay in [0, 40] {
            // Each variant has a tab, and they take turns, so that a busy moment meets all of them.
            let plain = site(rows, false, false, None);
            let script = site(rows, true, false, None);
            let swap = site(rows, true, true, None);
            let fetched = site(rows, false, false, Some(FETCH));
            let tabs = [&plain, &script, &swap, &fetched].map(|site| {
                let tab = browser.tab(CLOCK);
                tab.open(&site.at("/list"));
                latency(&tab, delay);
                tab
            });
            let [plain, script, swap, fetched] = &tabs;
            let mut times: Vec<Vec<f64>> = vec![vec![]; 9];
            for _ in 0..RUNS {
                let mut at = 0;
                let mut note = |time: f64| {
                    times[at].push(time);
                    at += 1;
                };
                for tab in [plain, script] {
                    note(time(tab, |tab| tab.click("#link")));
                    note(time(tab, |tab| tab.click("#act")));
                    tab.click("#link");
                    tab.wait("!!sessionStorage.end");
                    note(time(tab, |tab| {
                        tab.js(BACK);
                    }));
                }
                for tab in [plain, swap] {
                    note(time(tab, |tab| tab.click("#other")));
                }
                fetched.hover("#other");
                std::thread::sleep(Duration::from_millis(350));
                note(time(fetched, |tab| tab.click("#other")));
            }
            let mut times = times.into_iter().map(middle);
            let mut next = || times.next().unwrap();
            println!(
                "{}",
                json!({"rows":rows, "bytes":body(1, rows).len(), "latency":delay,
                    "plain":{"link":next(), "form":next(), "back":next()},
                    "script":{"link":next(), "form":next(), "back":next()},
                    "another page":{"plain":next(), "in place":next(), "plain, fetched on hover":next()}})
            );
        }
    }
}

const LEFT: &str = "({ text: field.value === 'typed', focus: document.activeElement.id === 'field',
                 caret: field.selectionStart === 1 && field.selectionEnd === 3, tick: tick.checked,
                 choice: pick.value === 'b', 'scroll of the page': scrollY === 500,
                 'scroll of a box': box.scrollTop === 60, details: more.open, dialog: ask.open,
                 popover: menu.matches(':popover-open'), sound: !song.paused })";

/// What is left of what the person was doing, after the same act with and without the script.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn measure_what_is_left_after_an_act() {
    let browser = Browser::start();
    for script in ["", "<script type=\"module\" src=\"/page.mjs\"></script>"] {
        let number = AtomicUsize::new(0);
        let site = Site::start(move |request| match request.path.as_str() {
            "/act" => see("/list"),
            "/tone.wav" => reply(200, "audio/wav", crate::tone()),
            _ => {
                let number = number.fetch_add(1, Ordering::Relaxed);
                html(format!(
                    "<!DOCTYPE html><html lang=\"en\"><head><title>{number}</title>\
                     <link rel=\"stylesheet\" href=\"/style.css\">{script}</head><body><main>\
                     <form id=\"act\" method=\"post\" action=\"/act\"></form><a id=\"link\" href=\"/list?next\">Next</a>\
                     <form id=\"note\" action=\"/note\"><input id=\"field\" name=\"field\"><input id=\"tick\" type=\"checkbox\">\
                     <select id=\"pick\"><option>a</option><option>b</option></select>\
                     <textarea id=\"box\" rows=\"2\">{}</textarea></form>\
                     <details id=\"more\"><summary>More</summary></details><div id=\"menu\" popover=\"manual\">Menu</div>\
                     <dialog id=\"ask\">Ask</dialog><audio id=\"song\" src=\"/tone.wav\" loop></audio>\
                     <div class=\"tall\"></div></main></body></html>",
                    "line\n".repeat(30)
                ))
            }
        });
        for act in [
            "document.querySelector('#link').click()",
            "act.requestSubmit()",
        ] {
            let tab = browser.tab("");
            tab.open(&site.at("/list"));
            tab.fill("#field", "typed");
            tab.js(
                "(async () => { tick.checked = true; pick.value = 'b'; box.scrollTop = 60; more.open = true;
                 ask.show(); menu.showPopover(); field.focus(); field.setSelectionRange(1, 3);
                 scrollTo(0, 500); await song.play() })()",
            );
            assert_eq!(
                tab.js(LEFT)
                    .as_object()
                    .unwrap()
                    .values()
                    .filter(|kept| *kept == false)
                    .count(),
                0
            );
            let before = tab.js("document.title");
            tab.js(act);
            tab.wait(&format!(
                "document.readyState === 'complete' && document.title !== {before}"
            ));
            std::thread::sleep(Duration::from_millis(300));
            let left = tab.js(LEFT);
            println!(
                "{}",
                json!({"script":!script.is_empty(), "act":act, "left":left})
            );
        }
    }
}
