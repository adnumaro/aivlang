//! Two simulations on the same tab, after the measurements with the actual content.
//! These are observations to show separately. They do not fail a check.
use super::{Failure, Tab, layout::Overflow, wanted_place};
use serde_json::json;

pub(super) struct Simulation {
    pub(super) kind: &'static str,
    pub(super) overflow: Overflow,
}

// Run the very same measurement between the change of text and its restoration.
// Both functions run in the judge's isolated world, in one call.
const LONG_TEXT: &str = concat!(
    "(width) => (",
    include_str!("reflow.mjs"),
    ")(width, (",
    include_str!("layout.mjs"),
    "))"
);

/// Skip screens that already failed with their own text. The measurement of the document
/// cannot tell us whether a second, smaller overflow appeared inside the first one.
pub(super) fn simulated(tab: &Tab<'_>, baseline: &[Overflow]) -> Result<Vec<Simulation>, Failure> {
    let clean = |width| !baseline.iter().any(|one| one.width == width);
    let mut found = Vec::new();
    let mut measure = |kind: &'static str, width: u32, script: &str| -> Result<(), Failure> {
        let answer = tab.ask(script, json!(width))?;
        let scroll_width = answer["scrollWidth"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| Failure::Refused("Chromium gave no page width".into()))?;
        if scroll_width > width {
            found.push(Simulation {
                kind,
                overflow: Overflow {
                    width,
                    scroll_width,
                    place: wanted_place(&answer["place"]),
                },
            });
        }
        Ok(())
    };

    // Model the available CSS pixels at 200% on a 1440 by 800 screen. A change of pixel
    // density alone leaves media queries at 1440. This does not operate the browser's zoom.
    if clean(1440) {
        tab.size(720, 400, 2)?;
        measure("zoom-200", 720, include_str!("layout.mjs"))?;
    }
    for width in super::layout::WIDTHS {
        if clean(width) {
            tab.size(width, 800, 1)?;
            measure("long-text", width, LONG_TEXT)?;
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::judge::compare::{Browser, ask, layout};

    #[test]
    #[ignore = "requires Chromium"]
    fn simulated_reflow_keeps_the_page_and_its_own_findings_separate() {
        let browser = Browser::page().unwrap_or_else(|_| panic!("no Chromium"));
        let tab = browser.tab().unwrap();
        tab.still().unwrap();
        let open = |extra: &str| {
            let html = format!(
                r#"<!doctype html><style>
                  body {{ margin: 0 }}
                  @media (width: 720px) and (height: 400px) and (resolution: 2dppx) {{
                    article {{ width: 820px }}
                  }}
                  @media (max-width: 400px) {{ p {{ white-space: nowrap; font: 20px monospace }} }}
                  {extra}
                </style><article class="aiv-part:site:3">News</article>
                <p class="aiv-part:site:8">Open</p>"#
            );
            tab.size(1440, 800, 1).unwrap();
            tab.open(&format!("data:text/html,{html}")).unwrap();
            ask(&tab, json!({"do":"calm"})).unwrap();
        };
        let text = || {
            tab.ask("() => document.body.innerHTML", json!(null))
                .unwrap()
        };

        open("");
        let original = text();
        let baseline = layout::overflow(&tab).unwrap();
        assert!(baseline.is_empty());
        let trials = simulated(&tab, &baseline).unwrap();
        assert_eq!(text(), original);
        assert!(layout::overflow(&tab).unwrap().is_empty());
        let widths: Vec<_> = trials
            .iter()
            .map(|one| (one.kind, one.overflow.width))
            .collect();
        assert_eq!(
            widths,
            [("zoom-200", 720), ("long-text", 320), ("long-text", 390)]
        );
        assert_eq!(trials[0].overflow.scroll_width, 820);
        assert_eq!(trials[0].overflow.place, Some(("site".to_owned(), 3)));
        assert_eq!(trials[1].overflow.place, Some(("site".to_owned(), 8)));

        // At these two widths the original page already has a defect.
        open("@media (max-width: 400px) { p { width: 500px } }");
        let baseline = layout::overflow(&tab).unwrap();
        assert_eq!(baseline.len(), 2);
        let trials = simulated(&tab, &baseline).unwrap();
        assert_eq!(trials.len(), 1);
        assert_eq!(trials[0].kind, "zoom-200");
        assert_eq!(layout::overflow(&tab).unwrap(), baseline);
    }
}
