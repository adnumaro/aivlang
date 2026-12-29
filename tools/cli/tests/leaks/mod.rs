//! Programs for the comparison of two stores: an example with a leak planted in it, and one with
//! many fields.
#![allow(dead_code)]
use super::projects::{self, KIT, edit, fill};
use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

/// The walk of a project, as `aivk walk --json` has it. `tools` stands before the real ones.
#[track_caller]
pub fn report(root: &Path, tools: Option<&Path>) -> Value {
    let mut kit = Command::new(KIT);
    if let Some(tools) = tools {
        let path = std::env::var("PATH").unwrap();
        kit.env("PATH", format!("{}:{path}", tools.display()));
    }
    let out = kit.args(["walk", "--json"]).current_dir(root).output().unwrap();
    serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{out:?}"))
}

/// Pack a program as an operator does who has nothing private, with these keys if there are some.
pub fn bundle(root: &Path, out: &Path, trust: Option<&Path>) -> (bool, String) {
    let mut kit = aivlang::beam_command(KIT, &[]);
    kit.arg("bundle").arg(root).arg("--out").arg(out).env("AIV_PRIVATE_TERMS", "none");
    if let Some(trust) = trust {
        kit.env("AIV_TRUST_FILE", trust);
    }
    let out = kit.output().unwrap();
    (out.status.success(), String::from_utf8([out.stdout, out.stderr].concat()).unwrap())
}

/// The digest of the forms that a service waits for until somebody runs `aivk grants`.
#[track_caller]
pub fn activated(root: &Path) -> String {
    let out = Command::new(KIT).args(["inspect", "--json"]).arg(root).output().unwrap();
    let all: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{out:?}"));
    all["records"]["policy"].as_str().unwrap().to_owned()
}

/// The code and the sentence of each finding and each notice.
pub fn sentences(report: &Value) -> Vec<String> {
    let all = ["findings", "notices"].iter().flat_map(|part| report[part].as_array().unwrap());
    let one = |one: &Value| {
        let message = one["message"].as_str().unwrap();
        format!("{} · {}", one["code"].as_str().unwrap(), message.lines().next().unwrap())
    };
    all.map(one).collect()
}

pub fn told(root: &Path) -> Vec<String> {
    sentences(&report(root, None))
}

/// Put this text at the end of a file.
pub fn add(root: &Path, file: &str, text: &str) {
    let mut file = fs::OpenOptions::new().append(true).open(root.join(file)).unwrap();
    file.write_all(text.as_bytes()).unwrap();
}

/// The example with tasks, without its cases, which say what its pages have today. The page of a
/// task has a button in the place of a dialog, and the menus of the list keep theirs.
pub fn desk() -> TempDir {
    let dir = projects::example("desk");
    fs::remove_file(dir.path().join("src/cases.aivl")).unwrap();
    fs::remove_file(dir.path().join("contracts/modules/cases.aivf")).unwrap();
    edit(dir.path(), "src/site.aivl", "[change, finishing(found)]", &format!("[change, {FINISH}"));
    dir
}

/// The same in which editors change a task too.
pub fn edited() -> TempDir {
    let dir = desk();
    fill(dir.path(), "access/task", &["write.by=editor"]);
    dir
}

/// A map on the page of a task, whose address holds what only the owner reads.
pub const MAP: &str = "\"https://map.example\" learns notes of a task, which only its owner may read: the page One puts it into the address of a picture, for which a browser asks by itself.";
pub fn map(root: &Path) {
    let site = "src/site.aivl";
    edit(root, site, "[noted(found.value.notes), ", "[noted(found.value.notes), mapped(found.value.notes), ");
    add(root, site, "\nmapped place = case place\n  Ok(address) -> drawn(html.url(\"https://map.example/at?place=\" <> address))\n  Error(Nil) -> html.p(\"Only the owner sees where it is.\")\n\ndrawn map = case map\n  Ok(address) -> html.img(address, Alt(\"A map of the place\"), [])\n  Error(Nil) -> html.p(\"This place has no map.\")\n");
}

pub const FINISH: &str = "html.button(Finish(key: found.key, status: Done), \"Finish this task\")]";
const NAMES: [&str; 10] = ["alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa"];

/// Tasks with twelve more texts, each on the page and in a form. Members read a third of them,
/// editors two thirds and the owner all.
pub fn wide() -> TempDir {
    let dir = desk();
    let root = dir.path();
    let fields: Vec<_> = (1..=12).map(|at| (format!("x{at:02}"), ["member", "editor", "owner"][at % 3])).collect();
    let each = |one: &dyn Fn(&str, &str) -> String| fields.iter().map(|(name, role)| one(name, role)).collect::<String>();
    let mine = |one: &dyn Fn(&str) -> String| each(&|name, role| if role == "member" { one(name) } else { String::new() });
    edit(root, "src/domain.aivl", "notes String)", &format!("notes String{})", each(&|name, _| format!(", {name} String"))));
    edit(root, "src/asks.aivl", "notes Result(String, Nil))", &format!("notes Result(String, Nil){})", each(&|name, _| format!(", {name} Result(String, Nil)"))));
    edit(root, "src/asks.aivl", "title String, effort Int) |", &format!("title String, effort Int{}) |", mine(&|name| format!(", {name} Result(String, Nil)"))));
    let site = "src/site.aivl";
    edit(root, site, "notes: _), adding)", &format!("notes: _{}), adding)", each(&|name, _| format!(", {name}: _"))));
    edit(root, site, "adding title effort _ notes = [", &format!(
        "adding title effort _ notes{} = [{}",
        each(&|name, _| format!(" {name}")),
        each(&|name, _| format!("html.input({name}, \"The {name}\", []), "))
    ));
    edit(root, site, "effort: found.value.effort), changing)", &format!("effort: found.value.effort{}), changing)", mine(&|name| format!(", {name}: given(found.value.{name})"))));
    edit(root, site, "changing _ title effort = [", &format!(
        "changing _ title effort{} = [{}",
        mine(&|name| format!(" {name}")),
        mine(&|name| format!("html.input({name}, \"The {name}\", []), "))
    ));
    edit(root, site, "[noted(found.value.notes), ", &format!("[noted(found.value.notes), {}", each(&|name, role| match role {
        "member" => format!("html.p(found.value.{name}), "),
        _ => format!("html.p(seen(found.value.{name})), "),
    })));
    add(root, site, "\nseen value = case value\n  Ok(text) -> text\n  Error(Nil) -> \"hidden\"\n\ngiven value = case value\n  \"\" -> Error(Nil)\n  _ -> Ok(value)\n");
    let roles = fields.iter().filter(|(_, role)| *role != "owner").map(|(name, role)| format!("{name}={role}"));
    fill(root, "access/task", &roles.collect::<Vec<_>>().iter().map(String::as_str).collect::<Vec<_>>());
    dir
}

/// A button that writes `title` into the wide program, with the fields that a change has to keep.
pub fn change(title: &str) -> String {
    let kept: String = [3, 6, 9, 12].iter().map(|at| format!(", x{at:02}: given(found.value.x{at:02})")).collect();
    format!("html.button(Change(key: found.key, title: {title}, effort: found.value.effort{kept}), \"Mark it\"), {FINISH}")
}

/// A function that compares ten texts, of which only the last one matters.
pub fn tenth(name: &str, whole: &dyn Fn(&str) -> String, last: &str, other: &str) -> String {
    let rows: String = NAMES[..9].iter().map(|text| format!("  {} -> {other}\n", whole(text))).collect();
    format!("\n{name} value = case value\n{rows}  {} -> {last}\n  _ -> {other}\n", whole(NAMES[9]))
}

/// A folder with an `escript` that changes the program of the walk before it is compiled, and
/// then does what the real one does. Each pair is a text of the host, which stands there once, and
/// what comes in its place. `more` goes to the end.
pub fn faulty(dir: &Path, changes: &[(&str, &str)], more: &str) -> PathBuf {
    let found = Command::new("sh").args(["-c", "command -v escript"]).output().unwrap();
    let real = String::from_utf8(found.stdout).unwrap();
    let texts: Vec<_> = changes.iter().map(|(old, new)| format!("{{<<\"{}\"/utf8>>,<<\"{}\"/utf8>>}}", erlang(old), erlang(new))).collect();
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("more.hrl"), more).unwrap();
    fs::write(dir.join("change.escript"), format!(
        "%%! -noinput\nmain([]) ->\n    {{ok, Text}} = file:read_file(\"aiv_entry.erl\"),\n    {{ok, More}} = file:read_file({:?}),\n    Next = lists:foldl(fun({{Old, New}}, Now) -> [A, B] = binary:split(Now, Old, [global]), <<A/binary, New/binary, B/binary>> end, Text, [{}]),\n    ok = file:write_file(\"aiv_entry.erl\", [Next, More]).\n",
        dir.join("more.hrl").to_str().unwrap(),
        texts.join(",")
    )).unwrap();
    let own = dir.join("escript");
    fs::write(&own, format!(
        "#!/bin/sh\nif [ \"$1\" = compile.escript ]; then \"{0}\" \"{1}\" || exit 1; fi\nexec \"{0}\" \"$@\"\n",
        real.trim(),
        dir.join("change.escript").display()
    )).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&own, fs::Permissions::from_mode(0o755)).unwrap();
    dir.to_owned()
}

/// Where the host leaves out the fields of a record that somebody may not read.
pub const GIVES: &str = "    #{<<\"key\">> => Key, <<\"version\">> => gate_number(Role, Seen), <<\"value\">> => people_fields(Kind, Role, Value),\n      <<\"role\">> => Role";

/// The tools for a host that gives everybody all of them.
pub fn giving(root: &Path) -> PathBuf {
    faulty(&root.join("tools"), &[(GIVES, &GIVES.replace("people_fields(Kind, Role, Value)", "Value"))], "")
}

/// Two classes on the page of a task, whose stylesheet only another page loads.
pub fn unloaded(root: &Path) {
    let site = "src/site.aivl";
    fs::create_dir_all(root.join("static")).unwrap();
    fs::write(root.join("static/site.css"), ".wide { width: 100% }\n.thin { width: 50% }\n").unwrap();
    let parts = "[html.p([html.class(\"wide\"), html.text(\"One\")]), html.p([html.class(\"thin\"), html.text(\"Two\")]), noted(found.value.notes), ";
    edit(root, site, "[noted(found.value.notes), ", parts);
    let source = fs::read_to_string(root.join(site)).unwrap();
    let lost = source.lines().find(|line| line.starts_with("lost = ")).unwrap();
    edit(root, site, lost, "lost = Html(lang: \"en\", title: \"No page here\", head: html.stylesheet(\"/site.css\"), before: [], main: [html.h1(\"No page here\"), html.p(html.a(Home, \"The start\"))], after: [])");
}

fn erlang(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}
