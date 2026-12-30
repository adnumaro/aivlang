//! A forward sample in an already loaded, script-free tab of Server::pages. Run last.
//! Only Tab is sent. Neither an unvisited control nor a group with its own keys is a defect.
use super::{Failure, Tab};
use serde_json::{Value, json};

const KEYBOARD: &str = include_str!("keyboard.mjs");
const TABS: u32 = 32;

pub(super) fn sample(tab: &Tab<'_>) -> Result<Value, Failure> {
    tab.size(1280, 800, 1)?;
    let mut done = tab.ask(KEYBOARD, json!("start"))?;
    let mut tabs = 0;
    while done == false && tabs < TABS {
        for kind in ["rawKeyDown", "keyUp"] {
            let event = json!({"type":kind, "key":"Tab", "code":"Tab", "windowsVirtualKeyCode":9});
            tab.call("Input.dispatchKeyEvent", event)?;
        }
        tabs += 1;
        done = tab.ask(KEYBOARD, json!("read"))?;
    }
    let mut report = tab.ask(KEYBOARD, json!("finish"))?;
    report["tabs"] = json!(tabs);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::judge::compare::{Browser, ask};

    #[test]
    #[ignore = "requires Chromium"]
    fn tab_reaches_the_control_without_pressing_it() {
        let browser = Browser::page().unwrap_or_else(|_| panic!("no Chromium"));
        let tab = browser.tab().unwrap();
        tab.still().unwrap();
        let visit = |html: &str| {
            tab.open(&format!("data:text/html,<!doctype html><body>{html}"))
                .unwrap();
            ask(&tab, json!({"do":"calm"})).unwrap();
            let report = sample(&tab).unwrap();
            assert!(!tab.sent());
            report
        };
        let report = visit(
            r#"
          <a href="about:blank">First</a>
          <form action="about:blank"><button>Submit</button></form>
          <button disabled>Disabled</button><button hidden>Hidden</button>
          <input type="radio" name="choice"><input type="radio" name="choice" checked>
          <input type="date">
          <button tabindex="-1" class="aiv-part:site:3">Skip</button>
          <button style="position:fixed;left:-900px" class="aiv-part:site:8">Outside</button>
          <label><input type="checkbox" style="position:absolute;left:-900px">Proxy</label>
          <div style="height:2000px"></div><button>Below</button>"#,
        );
        assert_eq!(report["controls"], 6);
        assert_eq!(report["reached"], 5);
        assert_eq!(report["boxes"], 4);
        assert_eq!(report["radios"], 2);
        assert_eq!(report["special"], 1);
        assert_eq!(report["pendingPlace"], "site:3");
        assert_eq!(report["partial"], true);
        assert_eq!(report["outside"].as_array().unwrap().len(), 1);
        assert_eq!(report["outside"][0]["place"], "site:8");
        assert_eq!(report["outside"][0]["left"].as_f64(), Some(-900.0));

        let report = visit(
            r#"<style>a {position:absolute; left:-900px} a:focus {left:4px}</style>
               <a href="about:blank">Revealed</a>"#,
        );
        assert_eq!(report["reached"], 1);
        assert_eq!(report["boxes"], 1);
        assert_eq!(report["partial"], false);
        assert_eq!(report["outside"], json!([]));

        let report = visit(
            r#"<style>a {position:fixed; left:-900px} a::before {content:'>'}</style>
               <a href="about:blank">With generated content</a>"#,
        );
        assert_eq!(report["reached"], 1);
        assert_eq!(report["boxes"], 0);
        assert_eq!(report["partial"], true);
        assert_eq!(report["outside"], json!([]));

        let report = visit(
            r#"<style>
                 a { position:absolute; width:1px; height:1px }
                 .clip { clip-path:inset(50%) }
                 .skip { overflow:hidden }
                 .skip:focus { width:auto; height:auto; overflow:visible }
               </style>
               <a class="clip aiv-part:site:7" href="about:blank">Lost</a>
               <a class="skip" href="about:blank">Revealed</a>
               <a href="about:blank">Unclipped</a>
               <a style="overflow:hidden" href="about:blank">Still hidden</a>"#,
        );
        assert_eq!(report["reached"], 4);
        assert_eq!(report["outside"].as_array().unwrap().len(), 2, "{report}");
        assert_eq!(report["outside"][0]["place"], "site:7");
        assert_eq!(report["outside"][0]["clipped"], true);
        assert_eq!(report["outside"][1]["clipped"], true);

        let report = visit(&"<button>Same</button>".repeat(40));
        assert_eq!(report["tabs"], TABS);
        assert_eq!(report["reached"], TABS);
        assert_eq!(report["partial"], true);
        assert_eq!(report["outside"], json!([]));
    }
}
