//! The forms of a page that stay in the browser, filled in by `local.mjs`. The page is there already
//! and comes from the Kit alone, so whatever it asks for now comes from what somebody types.
use super::{Failure, Tab, ask, cut, wanted_place};
use aiv_transition::show::{Foreign, Message, Name};
use aiv_transition::shown;
use serde_json::json;

const LOCAL: &str = include_str!("local.mjs");

pub(super) struct Finding {
    pub(super) rule: &'static str,
    pub(super) message: Message,
    pub(super) place: Option<(String, u32)>,
}

/// Visit each of them. A form that leaves ends the visit, because the page is another one then.
pub(super) fn visit(tab: &Tab<'_>, address: &str) -> Result<Vec<Finding>, Failure> {
    let mut all = Vec::new();
    for at in 0.. {
        tab.open(address)?;
        // This also moves the place of each part out of its class.
        ask(tab, json!({"do":"calm"}))?;
        let before = tab.wanted().len();
        let told = tab.ask(LOCAL, json!(at));
        let asked = tab.wanted().get(before).cloned();
        if let Some(asked) = asked.or_else(|| tab.sent().then(|| "another page".into())) {
            let own = asked.strip_prefix(address.trim_end_matches('/')).unwrap_or(&asked);
            let place = told.ok().and_then(|told| wanted_place(&told["place"]));
            all.push(Finding {
                rule: "local-leaves",
                message: shown!["Filling in this html.local_form made the page ask for ", Foreign(&cut(own)), ". So the site learns something about what somebody typed, such as that a field is right. Take the address out of the rule of the stylesheet that depends on a field, as in :valid or :checked. This check does not try every state, so look for others."].into(),
                place,
            });
            if tab.sent() {
                return Ok(all);
            }
            continue;
        }
        let told = told?;
        if told.is_null() {
            return Ok(all);
        }
        for one in told["found"].as_array().into_iter().flatten() {
            let field = one["field"].as_str().unwrap_or_default();
            let field = Name(field);
            let (rule, message) = match one["what"].as_str().unwrap_or_default() {
                "rest" => ("local-early", shown!["The words about a mistake in ", field, " show before anybody has typed. Hide them in the stylesheet and show them for a wrong field, as in .error { display: none } and input:user-invalid + .error { display: block }."]),
                "right" => ("local-early", shown!["The words about a mistake in ", field, " show while the field is right. Show them only for a wrong one, as in input:user-invalid + .error { display: block }."]),
                "cleared" => ("local-early", shown!["The words about a mistake in ", field, " still show after html.reset. Show them only for a wrong field, as in input:user-invalid + .error { display: block }."]),
                "kept" => ("local-kept", shown!["The field ", field, " still has what somebody typed after html.reset. Report this with the project."]),
                _ => ("local-late", shown!["Somebody leaves ", field, " empty or wrong and submits, and its words do not show. Put html.error_for right behind the control and add a rule, as in input:user-invalid + .error { display: block }."]),
            };
            all.push(Finding { rule, message: message.into(), place: wanted_place(&one["place"]) });
        }
    }
    Ok(all)
}
