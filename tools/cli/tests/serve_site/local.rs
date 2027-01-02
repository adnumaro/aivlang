//! A font for one letter and a picture in a hidden panel. Both first come into use after load.
use super::{TempDir, browser, fs, projects};
use browser::Browser;
use serde_json::json;
use std::{
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

const VIEW: &str = r#"view page = case page
  Home -> frame([slip])
  Picture -> frame([slip, boat, html.form(Ordinary, asking)])
  Icon -> Html(lang: "en", title: "Boats", head: [html.stylesheet("/site.css"), html.icon("/tab.svg")], before: [], main: [html.h1("Boats"), slip], after: [])
  Ordinary -> frame([html.details(html.summary("Show"), panel), boat])
frame parts = Html(lang: "en", title: "Boats", head: html.stylesheet("/site.css"), before: [], main: [html.h1("Boats"), ..parts], after: [])
boat = html.img("/boat.svg", Decoration, [html.size(18, 12), html.lazy])
panel = html.p([html.class("panel"), html.text("Sailing")])
asking = [html.submit("Show boats")]
Size = Small | Large
Slip(name String, extra Bool, size Size)
slip = html.local_form(Slip(name: _, extra: False, size: _), filling)
filling name extra size =
  sizes = [html.option(Small, "Small"), html.option(Large, "Large")]
  who = [html.label_for(name, []), html.input(name, "Name", []), html.error_for(name, "Enter a name.")]
  which = [html.label_for(size, []), html.select(size, "Size", sizes, []), html.error_for(size, "Choose a size.")]
  [..who, ..which, html.label_for(extra, []), html.checkbox(extra, "Extra", []), panel, html.submit("Check"), html.reset("Clear")]
"#;

const STYLE: &str = r#"@import "letters/face.css";
.panel { display: none; background: url(flag.svg) }
details[open] .panel, form:has(#slip-extra:checked) .panel { display: block }
form span { display: none }
input:user-invalid + span, select:user-invalid + span { display: block }
"#;
const LETTERS: &str = r#"@font-face { font-family: Harbour; src: url(../boat.ttf); unicode-range: U+007A }
#slip-name { font-family: Harbour, sans-serif }
"#;

pub(super) fn project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    projects::write(
        root,
        "src/sitemap.aivl",
        "Page = Home | Picture | Icon | Ordinary\n",
    );
    projects::write(root, "src/site.aivl", VIEW);
    projects::write(root, "static/site.css", STYLE);
    projects::write(root, "static/letters/face.css", LETTERS);
    fs::copy(browser::serif_font(), root.join("static/boat.ttf")).unwrap();
    for (name, width) in [("boat", 18), ("flag", 9), ("tab", 12)] {
        projects::write(
            root,
            &format!("static/{name}.svg"),
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="12"><rect width="{width}" height="12" fill="red"/></svg>"#
            ),
        );
    }
    projects::modules(
        root,
        "entry='site'\n[modules.sitemap]\nexports=[]\n[modules.site]\nexports=['view']\nimports=['aiv/html','sitemap']\ncalls=[]\n",
    );
    projects::fill(
        root,
        "pages/sitemap",
        &[
            "view=site.view",
            "Home.path=/",
            "Picture.path=/picture/",
            "Icon.path=/icon/",
            "Ordinary.path=/ordinary/",
            "img=https://unused.example",
        ],
    );
    dir
}

/// Serve the actual build, without the test server's usual policy. Only the meta tag applies.
pub(super) fn files(root: PathBuf) -> browser::Site {
    browser::Site::start(move |request| {
        let path = request.path.split('?').next().unwrap();
        if path.split('/').any(|part| part == "..") {
            return browser::reply(404, "text/plain", "");
        }
        let mut file = root.join(path.trim_start_matches('/'));
        if path.ends_with('/') {
            file.push("index.html");
        }
        let kind = match file.extension().and_then(|own| own.to_str()) {
            Some("html") => "text/html",
            Some("css") => "text/css",
            Some("svg") => "image/svg+xml",
            Some("ttf") => "font/ttf",
            _ => return browser::reply(404, "text/plain", ""),
        };
        let Ok(bytes) = fs::read(file) else {
            return browser::reply(404, "text/plain", "");
        };
        let mut reply = browser::reply(200, kind, bytes);
        reply
            .headers
            .push(("Content-Security-Policy", String::new()));
        reply
    })
}

pub(super) fn policy(text: &str, picture: bool) {
    let sources = |name| {
        let mut rules = text
            .split(';')
            .map(str::split_whitespace)
            .filter_map(|mut rule| (rule.next() == Some(name)).then_some(rule));
        let mut words = rules
            .next()
            .unwrap_or_else(|| panic!("no {name} in {text}"))
            .collect::<Vec<_>>();
        assert!(rules.next().is_none(), "{text}");
        words.sort_unstable();
        words
    };
    assert_eq!(sources("font-src"), ["data:"], "{text}");
    if picture {
        assert_eq!(sources("img-src"), ["'self'", "data:"], "{text}");
    } else {
        assert_eq!(sources("img-src"), ["data:"], "{text}");
    }
}

pub(super) fn visit(browser: &Browser, origin: &str) {
    // The request log also has what the policy stops, so each page keeps its own list of that.
    let tab = browser.tab(
        "window.stopped = []; addEventListener('securitypolicyviolation', event => stopped.push(event.blockedURI))",
    );
    tab.call("Network.enable", json!({}));
    tab.call("Network.setCacheDisabled", json!({"cacheDisabled":true}));
    let icon = format!("{origin}/favicon.ico");
    let requests = || {
        let mut seen = browser.requests.lock().unwrap();
        seen.drain(..)
            .filter(|url| url != &icon)
            .collect::<Vec<_>>()
    };
    // A positive control for the request log, with the same files on the same host.
    tab.open(&format!("{origin}/ordinary/"));
    let sheet = "new URL(document.querySelector('link[rel=stylesheet]').href).pathname";
    let meta = "meta[http-equiv=\"Content-Security-Policy\" i]";
    assert_eq!(
        tab.js(&format!("document.head.querySelector('{meta}')")),
        serde_json::Value::Null
    );
    assert_eq!(tab.js(sheet), "/site.css");
    assert_eq!(tab.js("document.images[0].loading"), "lazy");
    assert!(!requests().iter().any(|url| url.ends_with("/flag.svg")));
    tab.click("summary");
    tab.wait("performance.getEntriesByType('resource').some(e => e.name.endsWith('/flag.svg'))");
    assert!(requests().contains(&format!("{origin}/flag.svg")));

    for (path, picture) in [("/", false), ("/icon/", true), ("/picture/", true)] {
        tab.open(&format!("{origin}{path}"));
        let content = tab.js(&format!(
            "document.head.querySelector('{meta}, link[rel=stylesheet]').content"
        ));
        policy(
            content
                .as_str()
                .expect("The policy must precede the first stylesheet"),
            picture,
        );
        let own = tab.js(sheet);
        assert!(
            own != "/site.css" && own.as_str().unwrap().ends_with(".css"),
            "{own}"
        );
        if path == "/picture/" {
            assert_eq!(tab.js("document.images[0].loading !== 'lazy' && document.images[0].naturalWidth === 18"), true);
        }
        if path == "/icon/" {
            // The icon can come after the page is complete.
            let own = format!("{origin}/tab.svg");
            let start = Instant::now();
            while !browser
                .requests
                .lock()
                .unwrap()
                .iter()
                .any(|url| url.starts_with(&own))
            {
                assert!(start.elapsed() < Duration::from_secs(15), "No {own}");
                thread::sleep(Duration::from_millis(5));
            }
        }
        let first = requests();
        assert!(
            !first
                .iter()
                .any(|url| url.ends_with("/flag.svg") || url.ends_with("/boat.ttf")),
            "{first:?}"
        );
        let face = "[...document.fonts].find(face => face.family === 'Harbour').status";
        assert_eq!(tab.js(face), "unloaded");
        let panel = "document.querySelector('.panel').getBoundingClientRect().height > 0";
        assert_eq!(tab.js(panel), false);
        tab.fill("#slip-name", "z");
        tab.wait(&format!("{face} === 'loaded'"));
        tab.js("const size = document.querySelector('select'); size.value = 'large'; size.dispatchEvent(new Event('change', {bubbles:true}))");
        tab.click("#slip-extra");
        assert_eq!(tab.js(panel), true);
        // A missing file or one blocked by policy cannot satisfy the picture check.
        let image = tab.js(r#"(async () => {
            const css = getComputedStyle(document.querySelector('.panel')).backgroundImage;
            if (!css.startsWith('url("data:image/')) return css;
            const flag = new Image();
            flag.src = css.slice(5, -2);
            await flag.decode();
            return [flag.naturalWidth, flag.naturalHeight];
        })()"#);
        assert_eq!(image, json!([9, 12]));
        assert_eq!(tab.js("document.forms[0].checkValidity()"), true);
        tab.click("button:not([type=reset])");
        tab.click("button[type=reset]");
        assert!(tab.same_document());
        assert_eq!(tab.js(panel), false);
        assert_eq!(tab.js("document.querySelector('#slip-name').value"), "");
        assert_eq!(tab.js("document.querySelector('select').value"), "");
        // Let the browser paint the cleared form before reading the network events.
        tab.js("new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))");
        let late = requests();
        assert!(late.is_empty(), "{origin}{path}: {late:?}");
        assert_eq!(tab.js("stopped"), json!([]), "{origin}{path}");
    }
    // The second form has an address. Its own submit button still goes there.
    tab.click("form[action] button");
    tab.wait("location.pathname === '/ordinary/' && document.readyState === 'complete'");
    assert!(
        requests()
            .iter()
            .any(|url| url.starts_with(&format!("{origin}/ordinary/")))
    );
    tab.call("Network.disable", json!({}));
}
