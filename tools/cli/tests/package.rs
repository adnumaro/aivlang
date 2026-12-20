//! Inspect and call the BEAMs extracted from a real build. Historical counts
//! are for the dev.6 packager that shipped all manifest-authorized builtins.
use std::{fs, process::Command};

fn check(config: &str, modules: &[(&str, &str)], before: usize, extras: &[&str], assertions: &str) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("aiv.toml"), config).unwrap();
    fs::create_dir(root.join("src")).unwrap();
    for (name, body) in modules {
        fs::write(root.join(format!("src/{name}.aivl")), body).unwrap();
    }
    let built = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("build")
        .arg(root)
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");

    let probe = r#"#!/usr/bin/env escript
%%! -noinput +S 1
-mode(compile).
main(Expected) ->
    {ok, Sections} = escript:extract("build/main.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    Names = lists:sort([Name || {Name, _} <- Files]),
    Names = lists:sort([M ++ ".beam" || M <- Expected]),
    lists:foreach(fun({Path, Bytes}) ->
        M = list_to_atom(filename:rootname(Path)),
        {module, M} = code:load_binary(M, Path, Bytes)
    end, Files),
    _Exports = fun(M) -> lists:sort(M:module_info(exports) -- [{module_info,0},{module_info,1}]) end,
    "#;
    fs::write(
        root.join("probe.escript"),
        format!("{probe}{assertions}.\n"),
    )
    .unwrap();
    let probe = Command::new("escript")
        .current_dir(root)
        .args(["probe.escript", "aivapp@@main", "aiv_entry"])
        .args(extras)
        .output()
        .unwrap();
    assert!(probe.status.success(), "{probe:?}");
    eprintln!("{before} -> {} BEAM modules", extras.len() + 2);
}

#[test]
fn type_only_imports_unused_grants_and_dead_private_calls_need_no_runtime() {
    check(
        r#"entry='main'
[modules.main]
exports=['main']
imports=['aiv/json','aiv/tx','aiv/clock','aiv/console','aiv/store','aiv/once/log','aiv/flow']
calls=[]
grants=['Clock','Write<drafts>']"#,
        &[(
            "main",
            "import aiv/json as j\nimport aiv/clock\nfn dead() { clock.now() }\npub pure main(v: j.Value) -> j.Value { v }",
        )],
        13,
        &[],
        "42 = 'aivapp@@main':main(42)",
    );
}

#[test]
fn public_api_outside_main_keeps_its_private_and_generated_dependencies() {
    check(
        r#"entry='main'
[modules.main]
exports=['main']
[modules.api]
exports=['save','request']
imports=['aiv/clock','aiv/store','aiv/once/log']
calls=['aiv/once/log.request']
grants=['Clock','Read','Write','Write<drafts>']"#,
        &[
            ("main", "pub pure main() { Nil }"),
            (
                "api",
                r#"import aiv/clock
import aiv/store
import aiv/store/drafts
import aiv/once/log
fn now() { clock.now() }
pub command save() ! {Clock, Read, Write, Write<drafts>} {
  store.put("k", "raw")
  let receipt = drafts.put(drafts.key("k"), "draft")
  #(now() > 0, store.get("k"), drafts.value(receipt))
}
pub pure request() { log.request(key: "k", revision: 1, id: "id") }"#,
            ),
        ],
        8,
        &["aivapp@@api", "aiv_rt", "aiv@once@log", "aiv@store@drafts"],
        r#"[{get_value,1},{now,0},{put_scoped,3},{put_value,2}] = _Exports(aiv_rt),
           {true,{ok,<<"raw">>},<<"draft">>} = 'aivapp@@api':save(),
           {request,<<"k">>,1,<<"id">>} = 'aivapp@@api':request()"#,
    );
}

#[cfg(feature = "server")]
#[test]
fn only_used_json_helpers_survive_transaction_linking() {
    check(
        include_str!("../../../examples/reservation/aiv.toml"),
        &[(
            "main",
            include_str!("../../../examples/reservation/src/main.aivl"),
        )],
        5,
        &["aiv_json"],
        r#"[{bool,2},{get,2},{int,2},{kind,1},{text,2}] = _Exports(aiv_json),
           commit = 'aivapp@@main':main(#{<<"action">> => <<"reserve">>, <<"quantity">> => 1},
                              #{<<"enabled">> => true, <<"available">> => 2})"#,
    );
}

#[test]
fn direct_and_transitive_dictionary_calls_both_survive() {
    let config = include_str!("../../../examples/stream/aiv.toml")
        .replace("\"aiv/flow\"", "\"aiv/flow\", \"aiv/dict\"")
        .replace("[\"main\"]", "[\"main\", \"empty\"]");
    let source = format!(
        "import aiv/dict\n{}\npub pure empty() {{ dict.delete(dict.new(), 1) }}",
        include_str!("../../../examples/stream/src/main.aivl")
    );
    check(
        &config,
        &[("main", &source)],
        6,
        &["aiv_rt", "aiv@dict", "aiv@flow"],
        "[{println,1}] = _Exports(aiv_rt),
         [{delete,2},{get,2},{insert,3}] = _Exports('aiv@dict'),
         #{} = 'aivapp@@main':empty(), nil = 'aivapp@@main':main()",
    );
}

// Exercise both source-level cross-module calls and the actual OTP imports
// emitted by the compiler's list and dictionary libraries.
#[test]
fn otp_names_do_not_change_source_identities_or_redirect_external_calls() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("src/aivapp")).unwrap();
    for (name, body) in [
        (
            "aiv.toml",
            r#"edition=1
entry="queue"
[modules.queue]
exports=["main"]
imports=["erlang","maps","json","aivapp/queue","aiv/console"]
grants=["Print"]
[modules.erlang]
exports=["count"]
imports=["aiv/list"]
[modules.maps]
exports=["count"]
imports=["aiv/dict"]
[modules.json]
exports=["say"]
[modules."aivapp/queue"]
exports=["ok"]
"#,
        ),
        (
            "src/queue.aivl",
            r#"import erlang
import maps
import json
import aivapp/queue as nested
import aiv/console
pub command main() -> Nil ! {Print} {
  console.println(json.say(erlang.count() + maps.count() + nested.ok()))
}
"#,
        ),
        (
            "src/erlang.aivl",
            r#"import aiv/list
pub pure count() { list.length([1, 2, 3]) }
"#,
        ),
        (
            "src/maps.aivl",
            r#"import aiv/dict
pub pure count() { dict.size(dict.insert(dict.new(),1,2)) }
"#,
        ),
        (
            "src/json.aivl",
            r#"pub pure say(n: Int) {
  case n {
    5 -> "queue:ok maps:ok erlang:ok"
    _ -> "bad"
  }
}
"#,
        ),
        (
            "src/aivapp/queue.aivl",
            r#"pub pure ok() { 1 }
"#,
        ),
    ] {
        fs::write(root.join(name), body).unwrap();
    }
    let kit = |action: &str| {
        Command::new(env!("CARGO_BIN_EXE_aivk"))
            .arg(action)
            .arg(root)
            .output()
            .unwrap()
    };
    let checked = kit("check");
    assert!(checked.status.success(), "{checked:?}");
    let result = kit("run");
    assert!(result.status.success(), "{result:?}");
    assert_eq!(result.stdout, b"queue:ok maps:ok erlang:ok\n");
    let built = kit("build");
    assert!(built.status.success(), "{built:?}");
    let executable = Command::new("escript")
        .arg(root.join("build/queue.escript"))
        .output()
        .unwrap();
    assert!(executable.status.success(), "{executable:?}");
    assert_eq!(result.stdout, executable.stdout);
}

#[test]
fn nested_entry_longer_than_a_single_filename_still_builds_and_runs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let entry = format!("{}/{}/queue", "a".repeat(130), "b".repeat(130));
    let src = root.join(format!("src/{entry}.aivl"));
    fs::create_dir_all(src.parent().unwrap()).unwrap();
    fs::write(&src, "main!Print = ~p\"ready\"\n").unwrap();
    fs::write(root.join("aiv.toml"), format!(
        "edition=3\nentry='{entry}'\n[modules.'{entry}']\nexports=['main']\nimports=['aiv/console']\ngrants=['Print']\n"
    )).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("build")
        .arg(root)
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    let files = fs::read_dir(root.join("build"))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(files.len(), 1);
    let artifact = files[0].path();
    assert!(
        artifact
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("aivapp@@@")
    );
    let ran = aivlang::beam_command("escript", &[])
        .arg(artifact)
        .output()
        .unwrap();
    assert!(ran.status.success(), "{ran:?}");
    assert_eq!(ran.stdout, b"ready\n");
}
