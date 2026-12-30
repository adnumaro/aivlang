//! Horizontal overflow of a page at the widths of four screens.
use super::{Failure, Tab, wanted_place};
use serde_json::json;

pub(super) const WIDTHS: [u32; 4] = [320, 390, 768, 1440];

#[derive(Debug, PartialEq)]
pub(super) struct Overflow {
    pub(super) width: u32,
    pub(super) scroll_width: u32,
    pub(super) place: Option<(String, u32)>,
}

/// Run last, after the judge has moved the source locations out of the classes.
/// The tab stays at the last width. All sizes here are CSS pixels.
pub(super) fn overflow(tab: &Tab<'_>) -> Result<Vec<Overflow>, Failure> {
    let mut found = Vec::new();
    for width in WIDTHS {
        tab.size(width, 800, 1)?;
        let answer = tab.ask(include_str!("layout.mjs"), json!(width))?;
        let scroll_width = answer["scrollWidth"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| Failure::Refused("Chromium gave no page width".into()))?;
        if scroll_width > width {
            found.push(Overflow {
                width,
                scroll_width,
                place: wanted_place(&answer["place"]),
            });
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::judge::compare::{Browser, ask};

    #[test]
    #[ignore = "requires Chromium"]
    fn only_a_wider_document_fails_at_its_own_screen_widths() {
        let browser = Browser::page().unwrap_or_else(|_| panic!("no Chromium"));
        let tab = browser.tab().unwrap();
        tab.still().unwrap();
        let measure = |html: &str| {
            tab.size(1280, 800, 1).unwrap();
            tab.open(&format!(
                "data:text/html,<!doctype html><style>body{{margin:0}}</style>{html}"
            ))
            .unwrap();
            ask(&tab, json!({"do":"calm"})).unwrap();
            overflow(&tab).unwrap()
        };
        let controls = r#"
          <style>@media print { main { width: 2000px } }</style>
          <main class="aiv-part:site:3">
            <section style="overflow:auto"><div style="width:456px">Table</div></section>
            <svg style="display:none" width="2000" height="60"></svg>
            <svg width="40" height="40"><rect width="456" height="30"/></svg>
          </main>"#;
        assert!(measure(controls).is_empty());

        for element in ["html", "body"] {
            for value in ["hidden", "clip"] {
                let decoration = format!(
                    "<style>{element} {{ overflow-x: {value} }}</style><div style='width:1800px'>Wide</div>"
                );
                assert!(measure(&decoration).is_empty(), "{decoration}");
            }
        }
        // A body that clips its own contents need not clip the viewport.
        let wide = "<style>html { overflow: auto } body { width: 1800px; overflow-x: hidden }</style><p>Wide</p>";
        assert_eq!(measure(wide).len(), 4);
        let narrow = "<style>@media(max-width:400px) { body { overflow-x: clip } }</style><div style='width:900px'>Wide</div>";
        let widths: Vec<_> = measure(narrow).into_iter().map(|one| one.width).collect();
        assert_eq!(widths, [768]);

        let responsive = format!(
            r#"{controls}
              <style>
                @media (max-width: 400px) {{ article {{ width: 456px }} }}
                @media (width: 768px) {{ article {{ width: 820px }} }}
                @media (min-width: 1400px) {{ article {{ width: 1441px }} }}
              </style>
              <article class="aiv-part:site:9">News</article>"#
        );
        let at = |width, scroll_width| Overflow {
            width,
            scroll_width,
            place: Some(("site".to_owned(), 9)),
        };
        assert_eq!(
            measure(&responsive),
            [at(320, 456), at(390, 456), at(768, 820), at(1440, 1441)]
        );
        // Generated content can widen the document without a box to name.
        assert_eq!(
            measure(
                r#"<style>body::before { content:"X"; display:block; width:321px }</style><body>"#
            ),
            [Overflow {
                width: 320,
                scroll_width: 321,
                place: None
            }]
        );
        let long = format!(
            r#"<style>html {{ direction:rtl }}</style>
               <p class="aiv-part:site:9">{}</p>"#,
            "W".repeat(220)
        );
        let found = measure(&long);
        assert_eq!(found.len(), 4);
        assert!(
            found
                .iter()
                .all(|one| one.scroll_width > 1440 && one.place == Some(("site".to_owned(), 9)))
        );
    }
}
