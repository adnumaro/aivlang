//! The lesson on the library. The signatures come from the checked modules, so they
//! cannot differ from what a program gets.
use crate::{Diagnostic, context, equations::html, once, project, resources};
use std::collections::BTreeMap;
use std::fmt::Write;

/// What each module is for, and the lessons that go further. `name` stands for a store.
const MODULES: &[(&str, &str)] = &[
    ("aiv/clock", "the current time"),
    ("aiv/colors", "pairs of background and text colors"),
    ("aiv/console", "prints. See --print"),
    ("aiv/day", "a calendar day"),
    ("aiv/dict", "finds a value by its key, and counts different values. See --dict"),
    ("aiv/external/decimal", "adds decimal numbers exactly, with an Elixir package"),
    ("aiv/external/gleam_string", "reverses and capitalises text, with a Gleam package"),
    ("aiv/flow", "processes events in order, with safe repeats"),
    ("aiv/html", "builds an HTML page. See --html"),
    ("aiv/json", "reads and builds JSON. See --field --decode --array --object"),
    ("aiv/list", "counts the elements of a list"),
    #[cfg(feature = "native")]
    ("aiv/machine", "reads and writes memory in a native program"),
    ("aiv/observe", "logs where a value passes. See --trace"),
    ("aiv/once/name", "saves each version once"),
    ("aiv/outbound", "the outcomes of an outside call. See --contract"),
    ("aiv/person", "whether somebody has signed in"),
    ("aiv/privacy", "shows a stored address to its owner. See --privacy"),
    ("aiv/protocol", "values to use exactly once. See --protocol --transfer"),
    ("aiv/store", "keeps strings in memory"),
    ("aiv/store/name", "the same for one kind of data, with its own permissions"),
    ("aiv/style", "choices for the style of a part of a page"),
    ("aiv/text", "measures, trims and matches strings. See --text"),
    ("aiv/tx", "the answer of a service to a change. See --transaction"),
    ("aiv/ui", "the fields of a form, written in Aiv. aiv/html brings it along"),
];

/// One line for each module.
fn index() -> String {
    let mut text = String::from(
        "The modules of Aiv. An import starts with aiv/, as in aiv/dict. aivk teach --library=dict,text prints what two of them have.\n",
    );
    // The lesson on acts has the fields of a form, and no contract asks for them.
    for (path, what) in MODULES.iter().filter(|(path, _)| *path != crate::base::MODULE) {
        writeln!(text, "{} · {what}", &path["aiv/".len()..]).unwrap();
    }
    text.push_str("map, filter, all, any, find and fold need no module, see --lists. Write the rest as equations.\n");
    text
}

/// A project that imports this module alone and may use all of it.
fn config(path: &str) -> String {
    let resource = path.strip_prefix(resources::PREFIX);
    let store = resource.map(|name| format!(", \"Read<{name}>\", \"Write<{name}>\""));
    // Only this module needs the grant, and a program that has it cannot import an adapter.
    let native = if path == "aiv/machine" { ", \"Machine\"" } else { "" };
    let calls = match path.starts_with(once::PREFIX) {
        true => {
            let calls = ["request", "stage", "commit", "confirm"];
            let calls = calls.map(|name| format!("\"{path}.{name}\""));
            format!("calls = [{}]\n", calls.join(", "))
        }
        false => String::new(),
    };
    let sealed = match path {
        "aiv/privacy" => {
            "[encryption]\ncipher = \"aes-256-gcm\"\nkey_id = \"v1\"\nkey_env = \"AIV_SECRET\"\n[postgres]\nrole = \"aiv_reader\"\n"
        }
        _ => "",
    };
    format!(
        "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\nimports = [\"{path}\"]\ngrants = [\"Print\", \"Trace\", \"Clock\", \"Person\", \"Read\", \"Write\", \"External\"{}{native}]\n{calls}{sealed}",
        store.unwrap_or_default()
    )
}

fn functions(path: &str) -> Result<String, Diagnostic> {
    let main = match path {
        "aiv/privacy" => "main viewer email = privacy.reply(viewer,email)\n",
        _ => "main = 1\n",
    };
    let mut sources = BTreeMap::from([("main".to_owned(), main.to_owned())]);
    let app = project::check_config(&config(path), &mut sources, &Default::default())?;
    let interface = context::interface(&app, "main", true)?;
    let mut text = String::new();
    // Most elements have the same signature. What they take tells them apart.
    let mut same = None;
    let short = |key| {
        let name = crate::effects::public_name(key);
        name.rsplit('/').next().unwrap_or(name)
    };
    for (key, call) in &interface.available {
        let name = short(key);
        match html::element(key) {
            true => same = Some(call.line("html.ELEMENT", true)),
            false => writeln!(text, "{}", call.line(name, true)).unwrap(),
        }
    }
    let parts = interface.available.iter();
    let parts = parts.map(|(key, call)| (key.as_str(), short(key).to_owned(), &call.places));
    if let Some(same) = same {
        writeln!(text, "{same} for each element without a line of its own.").unwrap();
        writeln!(text, "One part, or one text, stands without a list, as in html.p(html.br) and html.p(\"a\").").unwrap();
    }
    for rule in html::rules(parts, true) {
        writeln!(text, "{rule}").unwrap();
    }
    if path == "aiv/observe" {
        text.push_str("trace(a)->a!Trace\n");
    }
    for line in interface.types(path) {
        writeln!(text, "{line}").unwrap();
    }
    Ok(text)
}

/// The line of a module, asked with or without `aiv/`.
fn line(name: &str) -> Option<(String, &'static str)> {
    let short = name.strip_prefix("aiv/").unwrap_or(name).to_lowercase();
    // A project names its stores. The list has one line for all of them.
    let listed = match short.split_once('/') {
        Some((kind @ ("store" | "once"), own)) if resources::valid_name(own) => {
            format!("{kind}/name")
        }
        _ => short.clone(),
    };
    let found = MODULES
        .iter()
        .find(|(path, _)| path["aiv/".len()..] == listed)?;
    Some((format!("aiv/{short}"), found.1))
}

pub(crate) fn known(name: &str) -> bool {
    line(name).is_some()
}

/// The list of modules without a name, or what each named one has.
pub(crate) fn lesson(names: &[&str]) -> Result<String, Diagnostic> {
    if names.iter().all(|name| name.is_empty()) {
        return Ok(index());
    }
    let mut text = String::new();
    let mut found = Vec::new();
    for name in names {
        // The arguments were read before. See teach::unknown.
        let (path, what) = line(name).expect("known module");
        write!(text, "{path} · {what}\n{}", functions(&path)?).unwrap();
        // No contract names the fields of a form.
        let import = if path == crate::base::MODULE { html::MODULE.to_owned() } else { path };
        if !found.contains(&import) {
            found.push(import);
        }
    }
    let paths: Vec<_> = found.iter().map(String::as_str).collect();
    writeln!(text, "{}{}", project::ALLOW, project::approve("MODULE", &paths)).unwrap();
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn both_parts_of_a_form_need_only_one_import() {
        let lesson = lesson(&["html", "ui"]).unwrap();
        assert!(lesson.contains("ui.input("), "{lesson}");
        assert_eq!(lesson.matches("imports+=aiv/html").count(), 1);
        assert!(!lesson.contains("imports+=aiv/ui"));
    }

    #[test]
    fn every_module_of_the_library_has_a_line_and_its_functions() {
        let listed: BTreeSet<_> = MODULES.iter().map(|(path, _)| *path).collect();
        let stores = ["aiv/store/name", "aiv/once/name"];
        let library = project::library().map(|(path, _)| path).chain(stores);
        assert_eq!(listed, library.collect());
        assert!(MODULES.is_sorted());
        for path in listed {
            assert!(!functions(path).unwrap().is_empty(), "{path}");
        }
    }
}
