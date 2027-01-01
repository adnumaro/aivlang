//! Compile and package in an isolated directory. The build command never runs the program.
use crate::{
    Diagnostic, backend, outbound,
    project::{Checked, Entry},
};
use aiv_transition::show::{Message, Name};
use aiv_transition::shown;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

pub const TX: &str = aiv_standard::TX;
pub const JSON: &str = aiv_json::CONTRACT;

pub(crate) fn kit_bin() -> std::io::Result<PathBuf> {
    // macOS may report /var/... for a Kit installed under /private/var.
    // Resolve only the executable. The linker must still reject symlinks
    // in the optional component directories below the installation.
    let exe = std::env::current_exe()?.canonicalize()?;
    let parent = exe.parent().ok_or(std::io::ErrorKind::NotFound)?;
    if matches!(
        parent.file_name().and_then(|n| n.to_str()),
        Some("debug" | "release")
    ) && let Some(build) = parent.parent()
        && build.ends_with("target")
        && let Some(repo) = build.parent()
    {
        return Ok(repo.join("bin"));
    }
    Ok(parent.to_path_buf())
}

/// Service and maintenance workers use the same embedded PostgreSQL client.
pub(crate) fn service_command(inputs: &[&str]) -> std::process::Command {
    let mut inputs = inputs.to_vec();
    if inputs.iter().any(|name| {
        matches!(*name, "AIV_DATABASE_URL" | "AIV_ADMIN_DATABASE_URL")
            || name.starts_with("AIV_DATABASE_URL_")
    }) {
        inputs.extend(["AIV_PG_CA_FILE", "AIV_PG_KEY_EXCHANGE"]);
    }
    let mut cmd = aivlang::beam_command("escript", &inputs);
    cmd.env_remove("ERL_LIBS").env_remove("ERL_FLAGS");
    cmd
}

/// Aiv prints and traces with functions that give their value back. A checked Gleam
/// source sees the plain modules instead.
pub const WORDS: &[(&str, &str)] = &[
    (
        "aiv/console",
        r#"@external(erlang, "aiv_rt", "println")
fn println(text: String) -> Nil
pub fn print(text: String) -> String {
  println(text)
  text
}
"#,
    ),
    (
        "aiv/observe",
        r#"@external(erlang, "aiv_rt", "tap")
fn tap(site: String, value: a) -> a
pub fn trace(value: a, site: String) -> a { tap(site, value) }
"#,
    ),
];

pub const BUILTINS: &[(&str, &str)] = &[
    #[cfg(feature = "native")]
    (
        "aiv/machine",
        include_str!("../../../runtime/native/machine.gleam"),
    ),
    (
        "aiv/external/decimal",
        r#"@external(erlang, "aiv_bridge", "decimal_add")
pub fn add(left: String, right: String) -> Result(String, Nil)
"#,
    ),
    (
        "aiv/external/gleam_string",
        r#"@external(erlang, "aiv_bridge", "gleam_reverse")
pub fn reverse(text: String) -> Result(String, Nil)
@external(erlang, "aiv_bridge", "gleam_uppercase")
pub fn uppercase(text: String) -> Result(String, Nil)
"#,
    ),
    (crate::protocol::MODULE, crate::protocol::LIBRARY),
    ("aiv/privacy", aiv_standard::PRIVACY),
    ("aiv/html", aiv_standard::HTML),
    ("aiv/colors", aiv_standard::COLORS),
    ("aiv/style", aiv_standard::STYLE),
    ("aiv/day", aiv_standard::DAY),
    ("aiv/tx", TX),
    (outbound::OUTCOME, aiv_outbound::OUTCOME),
    ("aiv/json", JSON),
    (
        "aiv/text",
        r#"@external(erlang, "aiv_json", "size")
pub fn length(s: String) -> Int
@external(erlang, "erlang", "byte_size")
pub fn bytes(s: String) -> Int
@external(erlang, "aiv_json", "trim")
pub fn trim(s: String) -> String
@external(erlang, "aiv_json", "nonblank")
pub fn nonblank(s: String) -> Bool
@external(erlang, "aiv_json", "matches")
pub fn matches(s: String, regex: String) -> Bool
"#,
    ),
    (
        "aiv/list",
        "@external(erlang, \"erlang\", \"length\")\npub fn length(items: List(a)) -> Int\n",
    ),
    (
        "aiv/console",
        "@external(erlang, \"aiv_rt\", \"println\")\npub fn println(message: String) -> Nil\n",
    ),
    (
        "aiv/observe",
        "@external(erlang, \"aiv_rt\", \"tap\")\npub fn tap(site: String, value: a) -> a\n",
    ),
    (
        "aiv/clock",
        "@external(erlang, \"aiv_rt\", \"now\")\npub fn now() -> Int\n",
    ),
    (
        "aiv/person",
        "@external(erlang, \"aiv_rt\", \"signed_in\")\npub fn signed_in() -> Bool\n",
    ),
    (
        "aiv/store",
        "@external(erlang, \"aiv_rt\", \"get_value\")\npub fn get(key: String) -> Result(String, Nil)\n@external(erlang, \"aiv_rt\", \"put_value\")\npub fn put(key: String, value: String) -> Nil\n",
    ),
];

pub(crate) fn tool(
    app: &Checked,
    program: &str,
    dir: &Path,
    args: &[String],
) -> Result<(), Diagnostic> {
    // Offline probes can request debug_info on ordinary application builds.
    let plain = !app.external.is_empty();
    beam(program, plain, dir, args)
}

/// Compile the Erlang files of a program in `dir`, side by side in one VM. When this
/// returns, each of them has its .beam beside it, with the bytes of `erlc +deterministic`.
pub(crate) fn compile_erlang(
    app: &Checked,
    dir: &Path,
    files: &[String],
) -> Result<(), Diagnostic> {
    // While somebody develops, most files are the same as in the version before.
    let before = fs::read_to_string(dir.join(BEFORE)).ok().map(PathBuf::from);
    let taken = |file: &&String| {
        let Some(before) = &before else { return false };
        let [old, new] = [before, dir].map(|dir| fs::read(dir.join(file)));
        let beam = Path::new(file).with_extension("beam");
        matches!((old, new), (Ok(old), Ok(new)) if old == new)
            && fs::copy(before.join(&beam), dir.join(&beam)).is_ok()
    };
    let changed: Vec<_> = files.iter().filter(|file| !taken(file)).cloned().collect();
    if changed.is_empty() {
        return Ok(());
    }
    fs::write(dir.join("compile.escript"), aiv_runtime::COMPILE)?;
    let args = [&["compile.escript".to_owned()], &changed[..]].concat();
    tool(app, "escript", dir, &args)
}

/// The file in a folder of `aivk dev` with the folder of the version before.
pub(crate) const BEFORE: &str = "before";

/// The output of a tool whose standard input is a pipe that nobody writes to. The
/// system closes it when the Kit ends, also after SIGKILL. A script that waits for
/// that does not outlive the Kit.
pub(crate) fn held(command: &mut std::process::Command) -> std::io::Result<Output> {
    let command = command.stdin(Stdio::piped());
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let held = child.stdin.take();
    let out = child.wait_with_output();
    drop(held);
    out
}

/// Run a BEAM tool of the Kit. `plain` drops the flags of the caller too.
pub(crate) fn beam(
    program: &str,
    plain: bool,
    dir: &Path,
    args: &[String],
) -> Result<(), Diagnostic> {
    let mut command = aivlang::beam_command(program, &[]);
    // Never resolve modules from a library tree outside the compiler.
    command.env_remove("ERL_LIBS");
    if plain {
        command.env_remove("ERL_FLAGS");
    }
    let failed = |e| {
        Diagnostic::project(
            "B001",
            format!("Could not run {program}. Check that Erlang/OTP is on PATH. {e}"),
        )
    };
    command.args(args).current_dir(dir);
    let out = held(&mut command).map_err(failed)?;
    if !out.status.success() {
        return Err(Diagnostic::project(
            "B002",
            Message::framed(
                shown![Name(program), " · "],
                &[out.stdout, out.stderr]
                    .map(|text| String::from_utf8_lossy(&text).into_owned())
                    .concat(),
            ),
        ));
    }
    Ok(())
}

pub(crate) fn storage_shape(app: &Checked) -> String {
    let shape = local_storage_shape(app);
    if app.shards().is_empty() {
        shape
    } else if app.movable() {
        shape_id(&format!(
            "aiv/rebalance/v1 {shape} {}",
            app.shards().join(",")
        ))
    } else {
        shape_id(&format!("aiv/shards/v1 {shape} {}", app.shards().join(",")))
    }
}

fn local_storage_shape(app: &Checked) -> String {
    if app.mode == Entry::Private {
        // Never allow an unrestricted transaction reader to open this history.
        shape_id("aiv/privacy.Email owner-only v1")
    } else if let Some(gate) = &app.gate {
        if let Some(base) = app.web.as_ref().and_then(|web| web.records.as_ref()) {
            return shape_id(&format!(
                "aiv/records/v1 {base} {}",
                app.vote_shape.as_ref().unwrap()
            ));
        }
        if let Some(related) = &gate.related {
            // Only admit frames committed under the same ID, reference,
            // capacity and root allocation rules. Roles can change live.
            return shape_id(&format!(
                "aiv/related v1 {:?} {related} {}",
                gate.owned,
                app.vote_shape.as_ref().unwrap()
            ));
        }
        if let Some(quota) = gate.owned {
            // These frames have host-assigned slots and subject-scoped
            // request IDs. Never open them with per-record grants or a
            // smaller slot range that would hide existing receipts.
            return shape_id(&format!(
                "aiv/owned v1 {quota} {}",
                app.vote_shape.as_ref().unwrap()
            ));
        }
        // A new quorum does not invalidate historical receipts. A changed
        // disclosure layout needs an explicit data migration. V1 contains
        // no revision author. Never infer one from a mutable directory.
        shape_id(&format!(
            "aiv/access v2 {:?} {}",
            gate.exposed,
            app.vote_shape.as_ref().unwrap()
        ))
    } else if app.rows.is_some() {
        shape_id("aiv/kinds v1")
    } else {
        app.vote_shape
            .as_deref()
            .map(shape_id)
            .unwrap_or_else(|| "raw".into())
    }
}

// Older services compare this binding on every request. Keep the seal and
// inbox identities stable while retiring the old authorization protocol.
// In a service with kinds of record no type is in here: each kind says its own.
#[cfg(feature = "server")]
pub(crate) fn contract_shape(app: &Checked) -> String {
    let shape = storage_shape(app);
    let binding = if app.gate.is_some() {
        shape_id(&format!("aiv/access grants v1 {shape}"))
    } else {
        shape
    };
    shape_id(&format!("aiv/storage {} {binding}", crate::db_policy::STORAGE_FORMAT))
}

#[cfg(feature = "server")]
pub(crate) fn storage_host(app: &Checked) -> Result<String, Diagnostic> {
    let (seal, role) = crate::database::contract(app)?;
    let rows = app.rows.is_some();
    let mut policy = crate::database::policy_template(
        role,
        app.mode == Entry::Private,
        app.projected(),
        app.gate.is_some() || rows,
        rows,
        crate::web::sessions(app),
    )?;
    policy.push_str(&format!(
        "\naiv_storage_format() -> {}.\naiv_contract_shape() -> <<\"{}\">>.\n",
        crate::db_policy::STORAGE_FORMAT,
        contract_shape(app)
    ));
    if let Some(gate) = &app.gate
        && !gate.exposed.is_empty()
    {
        let keys = gate
            .exposed
            .iter()
            .map(|k| format!("<<\"{k}\">>"))
            .collect::<Vec<_>>()
            .join(",");
        policy.push_str(&format!("\n-define(AIV_PROJECTED, [{keys}]).\n"));
    }
    Ok(format!(
        "{policy}\naiv_storage() -> {{\"{}\",<<\"{role}\">>}}.\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
        seal.key_env,
        aiv_postgres::CONNECT,
        aiv_postgres::QUERY,
        aiv_server::POSTGRES,
        aiv_server::PEOPLE,
        aiv_server::ERASE,
        aiv_server::SEAL,
        aiv_server::MAINTENANCE
    ))
}

pub fn compile(app: &Checked, dir: &Path) -> Result<PathBuf, Diagnostic> {
    compile_with_admin(app, dir, "")
}

#[cfg(not(feature = "server"))]
fn service_wrapper(_: &Checked, _: &str, _: &str) -> Result<String, Diagnostic> {
    Err(crate::server_required())
}

#[cfg(feature = "server")]
fn service_wrapper(app: &Checked, entry: &str, admin: &str) -> Result<String, Diagnostic> {
    let wrapper = if app.mode == Entry::Private {
        let service = [
            include_str!("../../../runtime/beam/privacy.erl"),
            aiv_server::IDENTITY,
        ]
        .join("\n")
        .replace("$entry", entry);
        format!(
            "{service}\naiv_shape() -> <<\"{}\">>.\n{}\n{}",
            storage_shape(app),
            aiv_server::CONTACT_STORE,
            storage_host(app)?
        )
    } else {
        let call = if let Some(schema) = &app.vote_shape {
            let id = storage_shape(app);
            let vote = if !admin.is_empty() && app.dispatch.is_some() {
                // The dispatcher asks another process, see delivery_entry.
                "aiv_vote(_,_,_) -> error(no_program)."
            } else if crate::kinds::unary(app) {
                r#"aiv_vote(_,Next,_) -> case '$entry':main(Next) of true -> commit; false -> {reject,<<"invalid">>} end."#
            } else {
                "aiv_vote(Key,Next,Prior) -> '$entry':main(Key,Next,Prior)."
            };
            let invalid = if app.gate.is_some() || app.rows.is_some() {
                "invalid_record"
            } else {
                r#"#{<<"reject">> => <<"invalid_record">>}"#
            };
            format!(
                "{}\n{vote}\naiv_invalid_record() -> {invalid}.\naiv_schema() -> {schema}.\naiv_shape() -> <<\"{id}\">>.\n",
                aiv_server::TYPED
            )
        } else {
            format!("{}\naiv_shape() -> <<\"raw\">>.\n", aiv_server::TRANSACTION)
        };
        let worker = aiv_runtime::WORKER
            .replace("$args", r#"["--transaction"]"#)
            .replace("$pipe", aiv_runtime::PIPE)
            .replace("$invoke", &call)
            .replace("$entry", entry);
        {
            // Only a checked pure transaction may opt into hosting its own ledger.
            let storage = storage_host(app)?;
            let (topology, routing) = if app.shards().is_empty() {
                (String::new(), "")
            } else {
                let nodes = app
                    .shards()
                    .iter()
                    .map(|id| format!("<<\"{id}\">>"))
                    .collect::<Vec<_>>()
                    .join(",");
                (
                    format!("-define(AIV_SHARDS, [{nodes}]).\n"),
                    aiv_server::SHARDS,
                )
            };
            let routing = if app.movable() {
                format!("{}\n{}", routing, aiv_server::MOVE)
            } else {
                routing.to_string()
            };
            let topology = if app.movable() {
                format!("{topology}-define(AIV_REBALANCE,true).\n")
            } else {
                topology
            };
            let maintenance = if admin.is_empty() {
                ""
            } else if app.dispatch.is_some() {
                "main([\"--dispatch\" | Args]) -> dispatch_main(Args);\n"
            } else if app.movable() {
                "main([\"--rebalance\",Name]) -> rebalance(Name, move);\nmain([\"--ownership\",Name]) -> rebalance(Name, audit);\n"
            } else {
                "main([\"--repartition\" | Args]) -> repartition(Args);\n"
            };
            let records = app.web.as_ref().is_some_and(|web| web.records.is_some());
            // The dispatcher reads and signs guarded revisions. It serves nobody.
            let queue = !admin.is_empty() && app.dispatch.is_some();
            let guarded = if app.rows.is_some() {
                "-define(AIV_GATED,true).\n-define(AIV_WEB,true).\n-define(AIV_KINDS,true)."
            } else if queue && app.gate.is_some() {
                "-define(AIV_GATED,true)."
            } else if records {
                "-define(AIV_GATED,true).\n-define(AIV_WEB,true).\n-define(AIV_RECORD_HOST,true)."
            } else if app.web.is_some() {
                "-define(AIV_GATED,true).\n-define(AIV_WEB,true)."
            } else if app.gate.is_some() {
                "-define(AIV_GATED,true)."
            } else {
                ""
            };
            let asks = app
                .dispatch
                .as_ref()
                .filter(|_| app.gate.is_some() && !queue)
                .map(crate::delivery::asks)
                .unwrap_or_default();
            let access = app
                .gate
                .as_ref()
                .map(|g| {
                    [&g.host(), aiv_server::IDENTITY, aiv_server::ACCESS, aiv_server::GATE].join("\n")
                })
                .unwrap_or_default();
            let web = app
                .web
                .as_ref()
                .filter(|_| !queue)
                .map(|web| {
                    format!(
                        "{}\n{}\n{}",
                        web.host(),
                        aiv_http::HTTPS,
                        if records { aiv_server::RECORDS } else { "" }
                    )
                })
                .unwrap_or_default();
            // What each kind of record is, and the addresses of all of them. The rules for a
            // request need the words of the storage, so they come after it.
            let (web, storage) = match &app.rows {
                Some(rows) => (
                    [&rows.host(), aiv_server::IDENTITY, aiv_http::HTTPS].join("\n"),
                    [&storage, aiv_server::GATE].join("\n"),
                ),
                None => (web, storage),
            };
            // The pages of a service. An operator's worker has none.
            let pages = served(app, admin)
                .then(|| {
                    [
                        "-define(AIV_PAGES,true).",
                        &crate::pages::host(app),
                        aiv_server::SESSION,
                        aiv_http::PAGES,
                        aiv_runtime::FAILURE,
                    ]
                    .join("\n")
                })
                .unwrap_or_default();
            // After the operations of the service, whose words it uses.
            let acts = served(app, admin).then_some(aiv_http::ACTS).unwrap_or_default();
            let fallback = "main(_) -> halt(64).";
            let (head, tail) = worker.split_once(fallback).expect("worker main fallback");
            const PAST: &str = "main([\"--activation\",Name,Epoch]) -> activation_row(Name,Epoch);\nmain([\"--activations\",Name]) -> activation_list(Name);\n";
            let modes = if app.rows.is_some() {
                let start = head.split_once("main(").expect("worker entry").0;
                format!(
                    "{start}{PAST}main([\"--people-check\",Name|People]) -> people_check(Name,People);\nmain([\"--people-kinds\",Name]) -> people_kinds(Name);\nmain([\"--people-row\",Name,Person]) -> people_row(Name,Person);\nmain([\"--people-name\",Name,Old,New]) -> people_renamed(Name,Old,New);\nmain([\"--people-start\",Name,Person,Kind,Key,Role]) -> people_start(Name,Person,Kind,Key,Role);\nmain([\"--people-list\",Name]) -> people_list(Name);\nmain([\"--people-told\",Name,Kinds]) -> people_corrected(Name,Kinds,preview);\nmain([\"--people-told\",Name,Kinds,Pid]) -> people_corrected(Name,Kinds,list_to_integer(Pid));\nmain([\"--people-ends\",Name,Pid]) -> people_ends_told(Name,Pid);\nmain([\"--people-answers\",Name,Expect]) -> seal_answers(Name,Expect);\n\
                     main([\"--people-expire\",Name,Kind,After,Limit]) -> people_expire(Name,Kind,After,Limit);\n\
                     main([\"--people-look\",Name,Whom,Days,Backups]) -> erase_look(Name,Whom,Days,Backups);\n\
                     main([\"--people-close\",Name,Whom,Number,Days]) -> erase_close(Name,Whom,Number,Days);\n\
                     main([\"--people-undo\",Name,Whom,Called,How]) -> erase_undo(Name,Whom,Called,How);\n\
                     main([\"--people-there\",Name]) -> erase_there(Name);\n\
                     main([\"--people-gone\",Name,Env]) -> erase_list(Name,Env);\n\
                     main([\"--people-end\",Name,Mode]) -> erase_end(Name,Mode);\n"
                )
            } else if app.gate.is_some() {
                // A guarded program has neither a raw decision channel nor a file host.
                let start = head.split_once("main(").expect("worker entry").0;
                let record_grants = if records {
                    "main([\"--record-activate\",Name,Epoch]) -> rec_activate(Name,Epoch);\n"
                } else {
                    ""
                };
                format!(
                    "{start}{PAST}{record_grants}main([\"--grant-check\",Name]) -> gate_check(Name);\n"
                )
            } else {
                format!("{head}main([\"--ledger\" | Args]) -> ledger(files, Args);\n")
            };
            format!(
                "{modes}{maintenance}main([\"--postgres\" | Args]) -> ledger(postgres, Args);\n\
                 main([\"--verify\",Name]) -> seal_verify(Name);\n\
                 main([\"--key-check\",Name]) -> seal_check(Name);\n\
                 main([\"--migrate\",Name,Env,What]) -> seal_migrate(Name,Env,What);\n\
                 {fallback}{tail}\n{topology}{guarded}{asks}\n{pages}\n{}\n{}\n{access}\n{acts}\n{web}\n{storage}\n{routing}\n{admin}",
                aiv_server::LEDGER,
                aiv_http::LISTEN
            )
        }
    };
    Ok(wrapper)
}

/// Extra maintenance entry points belong only in temporary operator workers.
/// Whether this program runs on OTP.
pub(crate) fn portable(app: &Checked) -> Result<(), Diagnostic> {
    match crate::project::declares_machine(&app.policies) {
        true => Err(Diagnostic::project(
            "N001",
            "Machine requires build --target aarch64-linux --freestanding.",
        )),
        false => Ok(()),
    }
}

pub(crate) fn compile_with_admin(
    app: &Checked,
    dir: &Path,
    admin: &str,
) -> Result<PathBuf, Diagnostic> {
    portable(app)?;
    let entry = backend::beam_name(&app.entry);
    let wrapper = match app.mode {
        Entry::Worker => aiv_runtime::worker(&entry),
        Entry::Private | Entry::Transaction => service_wrapper(app, &entry, admin)?,
        // The build calls the view. Nothing starts this program.
        Entry::Pages => "-module(aiv_entry).\n-export([main/1]).\nmain(_) -> halt(64).\n".into(),
        Entry::Console => format!(
            "-module(aiv_entry).\n-export([main/1]).\nmain([\"--transaction\"]) -> halt(64);\nmain([\"--ledger\"|_]) -> halt(64);\nmain([\"--postgres\"|_]) -> halt(64);\nmain(_) -> io:setopts([{{encoding,unicode}}]), ok = console(), {}\n    try '{entry}':main() of _ -> ok\n    %% The program has said it (aiv_value.erl).\n    catch error:{{needs_itself,_}} -> halt(1);\n        _:Reason:Stack -> failed(Reason, Stack) end.\n\n{}\n{}",
            // The client takes its credentials before the program is loaded.
            if app.outbound.is_empty() {
                String::new()
            } else {
                format!("ok = {}:start(), ", outbound::HOST)
            },
            aiv_runtime::CONSOLE,
            aiv_runtime::FAILURE
        ),
    };
    #[cfg(feature = "server")]
    if served(app, admin) {
        crate::pages::stage(app, dir)?;
    }
    assemble(app, dir, admin, &wrapper, None, false)
}

/// Whether this is a service that also has pages, and no worker of an operator.
#[cfg(feature = "server")]
fn served(app: &Checked, admin: &str) -> bool {
    admin.is_empty() && (app.web.is_some() || app.rows.is_some()) && app.pages.is_some()
}

/// The host of a program that has pages and no service.
#[cfg(feature = "server")]
pub(crate) fn site(app: &Checked, dir: &Path) -> Result<PathBuf, Diagnostic> {
    portable(app)?;
    crate::pages::stage(app, dir)?;
    assemble(app, dir, "", &site_wrapper(app), None, true)
}

/// The same program for `aivk compare`: each part of a page says where the source builds it, and
/// the clock stands still.
#[cfg(feature = "server")]
pub(crate) fn compared(app: &Checked, dir: &Path) -> Result<PathBuf, Diagnostic> {
    portable(app)?;
    crate::pages::stage(app, dir)?;
    let wrapper = roomier(site_wrapper(app));
    assemble(app, dir, "", &wrapper, Some(&BTreeMap::new()), true)
}

/// As in judge.hrl: with the places of its parts a page takes more memory.
#[cfg(feature = "server")]
fn roomier(wrapper: String) -> String {
    let heap = "-define(VIEW_HEAP, 4000000).";
    assert!(wrapper.contains(heap), "the memory of a view");
    wrapper.replacen(heap, "-define(VIEW_HEAP, 6400000).", 1)
}

#[cfg(feature = "server")]
fn site_wrapper(app: &Checked) -> String {
    let own = crate::pages::host(app);
    [
        "-module(aiv_entry).\n-export([main/1]).\nmain([\"--site\" | Args]) -> site(Args);\nmain(_) -> halt(64).",
        "-include_lib(\"kernel/include/file.hrl\").\n-define(MAX_FRAME, 1048576).\n-define(LOCAL, {127,0,0,1}).",
        &own,
        aiv_http::LISTEN,
        aiv_http::PAGES,
        aiv_http::ACTS,
        aiv_http::HTTPS,
        aiv_server::IDENTITY,
        aiv_runtime::FAILURE,
    ]
    .join("\n")
}

/// The program that gives `aivk walk` its pages, in the folder that comes back. It is the host
/// of the pages with one more entry, so what a person may read has one source. No program that
/// serves somebody has this entry.
#[cfg(feature = "server")]
pub(crate) fn walked(
    app: &Checked,
    own: &str,
) -> Result<(tempfile::TempDir, std::process::Command), Diagnostic> {
    portable(app)?;
    let temp = tempfile::tempdir()?;
    let wrapper = match served(app, "") {
        true => {
            let mut wrapper = service_wrapper(app, &backend::beam_name(&app.entry), "")?;
            // Everything that a page asks of the service goes through one function, and an
            // operation of the program gets its records from another one. Everybody who walks
            // is known. Whoever asks for a change gets as far as PostgreSQL, which has another
            // answer in each place (twice.hrl).
            for (first, own) in [
                ("page_service(Intent, Digest, Owner) ->", "page_service(Intent, Person, {walk, World}) -> walk_service(Intent, Person, World);"),
                ("page_knows(none, _, Known, _) ->", "page_knows(_, {walk, _}, Known, _) -> Known;"),
                ("people_load(_, _, Wanted, _) when", "people_load({walk, World}, _, Wanted, _) -> walk_load(World, Wanted);\npeople_load({postgres, {twice, World, Person}, _}, _, Wanted, _) -> twice_load(World, Person, Wanted);"),
                ("people_receipt({postgres, Pool, {Schema, Seal}}, Request) ->", "people_receipt({postgres, {twice, _, _}, _}, _) -> none;"),
                ("people_taken({postgres, Pool, {Schema, Seal}}, K, Label) ->", "people_taken({postgres, {twice, _, _}, _}, _, _) -> throw({aiv_rejected, <<\"taken\">>});"),
                ("people_entity(Seal, K, Key) ->", "people_entity(#{twice := true}, K, Key) -> people_name(K, Key);"),
                ("people_laid({postgres, Pool, {Schema, Seal}}, Self,", "people_laid({postgres, {twice, _, _}, {_, Seal}}, _, _, _, _, Next, _) -> {Seal, [{[], Next}], []};"),
                ("seal_frame(Seal, Position, #{<<\"value\">> := Value} = Command, [About, Fields]) when", "seal_frame(#{twice := true}, _, Bound, _) -> twice_frame(Bound);"),
                ("people_call({postgres, Pool, {Schema, #{proof := Proof} = Seal}},", "people_call({postgres, {twice, World, _}, _}, _, K, _, _) -> twice_store(World, K);"),
                ("people_checked(Live, Self, K, Function, Params, none, none, none) ->", "people_checked({postgres, {twice, World, _}, _}, _, K, _, _, _, _, _) -> twice_store(World, K);"),
            ] {
                assert!(wrapper.contains(first) || app.rows.is_none(), "{first}");
                wrapper = wrapper.replacen(first, &format!("{own}\n{first}"), 1);
            }
            // The clock of the program stands still too (`assemble`).
            wrapper.replace("erlang:system_time(second)", "1767225600")
        }
        false => site_wrapper(app),
    };
    let last = "main(_) -> halt(64).";
    assert!(wrapper.contains(last), "the last entry of the host");
    let wrapper = roomier(wrapper);
    let wrapper = wrapper.replacen(last, &format!("main([\"--walk\" | Most]) -> walk(Most);\n{last}"), 1);
    let wrapper = [&wrapper, own, aiv_runtime::WALK, aiv_runtime::TWICE].join("\n");
    if !app.builtins.contains_key(crate::equations::html::MODULE) {
        // A service without pages. Nobody asks for one, and the packager wants to see both.
        let html = "-module('aiv@html').\n-export([read/1,render/1,answer/6]).\nread(_) -> {error,nil}.\nrender(_) -> <<>>.\nanswer(_,_,_,_,_,_) -> <<>>.\n";
        fs::write(temp.path().join("aiv@html.erl"), html)?;
        fs::write(temp.path().join("aiv@pages.erl"), crate::pages::source(app)?)?;
    }
    let program = assemble(app, temp.path(), "", &wrapper, Some(&BTreeMap::new()), true)?;
    let mut command = aivlang::beam_command("escript", &[]);
    command.env_remove("ERL_LIBS").current_dir(temp.path());
    command.arg(program).arg("--walk");
    Ok((temp, command))
}

/// Run a program with this entry in the folder that comes back. In it every part of a page
/// says where the source builds it, and `values` names the equations that the entry calls.
/// Nothing but the entry runs, so `main` does nothing.
pub(crate) fn judged(
    app: &Checked,
    body: &str,
    values: &BTreeMap<&str, Vec<String>>,
) -> Result<tempfile::TempDir, Diagnostic> {
    portable(app)?;
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let wrapper = format!(
        "-module(aiv_entry).\n-export([main/1]).\nmain(_) ->\n    try {body} of _ -> ok\n    catch error:{{needs_itself,_}} -> halt(1);\n        _:Reason:Stack -> failed(Reason, Stack) end.\n{}\n{}",
        aiv_runtime::JUDGE,
        aiv_runtime::FAILURE
    );
    let program = assemble(app, dir, "", &wrapper, Some(values), false)?;
    let mut command = aivlang::beam_command("escript", &[]);
    command.env_remove("ERL_LIBS").current_dir(dir).arg(program);
    let out = held(&mut command)?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(Diagnostic::project(
            "R001",
            Message::framed("A page could not be built. ".into(), &said),
        ));
    }
    Ok(temp)
}

/// Compile the program behind this entry and pack it in one file. `values` names what the
/// entry asks for in each module, and then a page says where the source builds its parts.
/// `site` says that the entry is the host of its pages.
fn assemble(
    app: &Checked,
    dir: &Path,
    admin: &str,
    wrapper: &str,
    values: Option<&BTreeMap<&str, Vec<String>>>,
    site: bool,
) -> Result<PathBuf, Diagnostic> {
    fs::write(dir.join("aiv_entry.erl"), wrapper)?;
    // Every application module with an export is a root. External harnesses may call its
    // public operations even when main does not. The packager links builtins
    // separately, using the imports left after Erlang code generation.
    // A dispatcher's child gets only what its operations reach.
    #[cfg(feature = "server")]
    let sliced = app
        .dispatch
        .as_ref()
        .filter(|_| !admin.is_empty())
        .map(|delivery| crate::delivery::program(app, delivery));
    #[cfg(not(feature = "server"))]
    let sliced = None;
    let mut files = vec!["aiv_entry.erl".into()];
    for (name, module) in sliced.as_ref().unwrap_or(&app.modules) {
        // The judge calls the values of every module.
        if values.is_none() && !app.ships(name) {
            continue;
        }
        let file = format!("{}.erl", backend::beam_name(&module.name));
        if let Some(values) = values {
            let values = values.get(name.as_str()).map_or(&[][..], Vec::as_slice);
            let code = backend::generate_placed(module, &app.effects, values);
            fs::write(dir.join(&file), code)?;
        } else if let Some(web) = &app.web
            && web.records.is_some()
        {
            fs::write(dir.join(&file), &web.record_sources[name])?;
        } else {
            fs::write(dir.join(&file), backend::generate(module, &app.effects))?;
        }
        files.push(file);
    }
    compile_erlang(app, dir, &files)?;
    // The packager trusts a few modules by name, and only the Kit adds those
    // from here on. So the compiler may leave nothing but what it was given.
    // Repartitioning has compiled the former program into this folder.
    for made in fs::read_dir(dir)? {
        let file = made?.file_name().to_string_lossy().into_owned();
        if let Some(name) = file.strip_suffix(".beam")
            && !name.starts_with("aivold@@")
            && !files.contains(&format!("{name}.erl"))
        {
            return Err(Diagnostic::project(
                "N105",
                format!(
                    "The compiled program has a module {name} that its source does not have. The compiler is at fault. Report it. Nothing was built."
                ),
            ));
        }
    }
    for module in app.builtins.values() {
        let file = format!("{}.erl", backend::beam_name(&module.name));
        fs::write(dir.join(file), backend::generate(module, &app.effects))?;
    }
    let runtime = match values {
        None => aiv_runtime::RUNTIME.to_owned(),
        // Whoever judges a page twice gets the same answer, also on another day.
        Some(_) => {
            let now = "now() -> erlang:system_time(second).";
            assert!(aiv_runtime::RUNTIME.contains(now), "the clock of the runtime");
            aiv_runtime::RUNTIME.replace(now, "now() -> 1767225600.")
        }
    };
    fs::write(dir.join("aiv_rt.erl"), runtime)?;
    fs::write(dir.join("aiv_value.erl"), aiv_runtime::VALUE)?;
    fs::write(dir.join("aiv_json.erl"), aiv_json::BEAM)?;
    fs::write(dir.join("aiv_search.erl"), aiv_json::SEARCH)?;
    if app.builtins.contains_key(crate::equations::html::MODULE) {
        let file = format!("{}.erl", backend::beam_name(crate::pages::MODULE));
        fs::write(dir.join(file), crate::pages::source(app)?)?;
    }
    if !app.outbound.is_empty() {
        let file = format!("{}.erl", outbound::HOST);
        fs::write(
            dir.join(file),
            outbound::host(&app.outbound, &|name| app.contracts.may(name)),
        )?;
    }
    fs::write(dir.join("package.escript"), aiv_runtime::PACKAGE)?;
    crate::external::link(app, dir)?;
    let mut args = vec!["package.escript".into()];
    // What the program would run beside, and how the packager keeps it away.
    let (held, secret) = match app.mode {
        _ if site => ("shared", "the key of its certificate"),
        Entry::Transaction if !admin.is_empty() && app.dispatch.is_some() => ("dispatch", ""),
        Entry::Transaction | Entry::Private => ("shared", "the ledger and its keys"),
        Entry::Console if !app.outbound.is_empty() => ("shared", "the credential of its calls"),
        Entry::Console | Entry::Worker | Entry::Pages => ("", ""),
    };
    // Whoever judges its pages has no secret and nothing to protect. But a review walks through a
    // program that nobody has approved, and the key of the approver lies on that computer.
    if values.is_some() {
        args.push("once".into());
    }
    if !held.is_empty() && (values.is_none() || site) {
        fs::write(dir.join("aiv_apply.erl"), aiv_runtime::APPLY)?;
        args.push(held.into());
    }
    let packaged = tool(app, "escript", dir, &args);
    if let Ok(found) = fs::read_to_string(dir.join("refused")) {
        return Err(Diagnostic::project(
            "N105",
            format!(
                "{} It would run beside {secret}. Its source passed every check, so the compiler is at fault. Report it with the source of that module. Nothing was built.",
                outbound::refused(&found, "cannot join the program")
            ),
        ));
    }
    packaged?;
    Ok(dir.join("program.escript"))
}

/// Flatten ordinary entry paths as before. A nested source can exceed a
/// single filename's byte limit even when each directory is short.
pub(crate) fn worker_file(entry: &str) -> String {
    let stem = if entry.len() + ".escript".len() > 255 {
        backend::beam_name(entry)
    } else {
        entry.replace('/', "_")
    };
    format!("{stem}.escript")
}

pub fn build(root: &Path, app: &Checked) -> Result<PathBuf, Diagnostic> {
    built(root, &worker_file(&app.entry), |dir| compile(app, dir))
}

/// Compile a program in a fresh directory and put it under this name in `build/`.
fn built(
    root: &Path,
    name: &str,
    compile: impl Fn(&Path) -> Result<PathBuf, Diagnostic>,
) -> Result<PathBuf, Diagnostic> {
    let out = root.join("build");
    if out.is_symlink() {
        return Err(Diagnostic::project(
            "B003",
            "build/ cannot be a symbolic link.",
        ));
    }
    fs::create_dir_all(&out)?;
    let staging = tempfile::tempdir_in(&out)?;
    let program = compile(staging.path())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755))?;
    }
    let dest = out.join(name);
    crate::terms::output(staging.path(), &dest)?;
    fs::rename(program, &dest)?;
    Ok(dest)
}

pub fn run(app: &Checked, namespace: Option<&str>, provision: bool) -> Result<(), Diagnostic> {
    if app.mode == Entry::Pages {
        return Err(Diagnostic::project(
            "A009",
            "This program has pages and no main, so there is nothing to run. aivk dev serves the pages, and aivk build writes them as files.",
        ));
    }
    let protected = app.mode == Entry::Private;
    let guarded = app.gate.is_some();
    if app.rows.is_some() {
        return Err(Diagnostic::project(
            "P410",
            "The people of this service are in the database, so it answers their requests and no lines of an input. Start it with aivk serve, or with aivk dev on a new database.",
        ));
    }
    if namespace.is_some() != (protected || guarded) || (provision && !protected) {
        return Err(Diagnostic::project(
            "P410",
            "Use --postgres NAME only with a protected email or access-controlled entry. No plaintext fallback is available.",
        ));
    }
    let tmp = tempfile::tempdir()?;
    let program = compile(app, tmp.path())?;
    let urls = database_inputs(app);
    let inputs = if protected || guarded {
        let key = crate::database::contract(app)?.0.key_env.as_str();
        if provision {
            vec![key, "AIV_ADMIN_DATABASE_URL"]
        } else {
            let mut vars = vec![key, "AIV_IDENTITY_FILE"];
            vars.extend(urls.iter().map(String::as_str));
            vars
        }
    } else {
        let mut vars = vec!["AIV_TRACE"];
        // A transaction only votes here. Its calls run through the dispatcher.
        if app.mode == Entry::Console && !app.outbound.is_empty() {
            let secrets = outbound::credentials(app);
            outbound::present(&secrets)?;
            vars.extend(secrets);
            vars.push(outbound::CA_FILE);
        }
        vars
    };
    let mut command = if protected || guarded {
        service_command(&inputs)
    } else {
        aivlang::beam_command("escript", &inputs)
    };
    if !app.external.is_empty() || !app.outbound.is_empty() {
        command.env_remove("ERL_LIBS").env_remove("ERL_FLAGS");
    }
    command.arg(program);
    if let Some(ns) = namespace {
        command.args([
            if provision {
                "--provision"
            } else {
                if guarded { "--postgres" } else { "--protected" }
            },
            ns,
        ]);
    }
    if app.mode == Entry::Transaction && !guarded {
        command.arg("--transaction");
    }
    let status = command.status()?;
    if (protected || guarded) && !status.success() {
        // The program has said what is wrong with the key exchange of its database.
        if status.code() == Some(78) {
            std::process::exit(78);
        }
        let message = if provision {
            "Provisioning did not confirm a commit. Check the owner connection, key, revision and input. Retry the same envelope."
        } else {
            "The protected reader is unavailable. Check the token directory permissions, service login and storage contract."
        };
        return Err(Diagnostic::project("P411", message));
    }
    ended(status)
}

/// How a program that the Kit ran has ended. With 141 its output lost its reader, and the
/// Kit ends the same way.
pub(crate) fn ended(status: std::process::ExitStatus) -> Result<(), Diagnostic> {
    match status.code() {
        Some(0) => Ok(()),
        Some(141) => {
            aiv_transition::show::unread();
            Ok(())
        }
        _ => Err(Diagnostic::project(
            "R001",
            format!("The program exited with {status}."),
        )),
    }
}

pub(crate) fn shape_id(schema: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(schema.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(crate) fn primary_url_name(id: &str) -> String {
    format!("AIV_DATABASE_URL_{}", id.to_ascii_uppercase())
}

pub(crate) fn database_inputs(app: &Checked) -> Vec<String> {
    if app.shards().is_empty() {
        vec!["AIV_DATABASE_URL".into()]
    } else {
        app.shards().iter().map(|id| primary_url_name(id)).collect()
    }
}

/// Serve the pages of a program that has no service. It ends with this command.
#[cfg(feature = "server")]
pub(crate) fn serve_site(
    root: &Path,
    app: &Checked,
    port: u16,
    https: Option<&Path>,
) -> Result<(), Diagnostic> {
    let name = worker_file(&app.entry).replace(".escript", "-site.escript");
    let program = built(root, &name, |dir| site(app, dir))?;
    let mut cmd = service_command(&["AIV_TRACE"]);
    cmd.arg(program)
        .args(["--site", "--port", &port.to_string()]);
    if let Some(path) = https {
        cmd.arg("--https").arg(path);
    }
    replace(cmd)
}

#[cfg(feature = "server")]
pub(crate) fn serve(
    program: &Path,
    namespace: &str,
    port: u16,
    app: &Checked,
    https: Option<&Path>,
) -> Result<(), Diagnostic> {
    let urls = database_inputs(app);
    if let Some(missing) = urls
        .iter()
        .find(|var| std::env::var_os(var).is_none_or(|v| v.is_empty()))
    {
        return Err(Diagnostic::project(
            "I004",
            format!("Set {missing} for PostgreSQL. See aivk teach --postgres."),
        ));
    }
    // Somebody who hands over a file believes that it says who may do what.
    if app.rows.is_some() && std::env::var_os("AIV_IDENTITY_FILE").is_some() {
        return Err(Diagnostic::project(
            "P430",
            "The people of this service are in the database, and AIV_IDENTITY_FILE names a file that nobody would read. Take the variable away. aivk people adds and removes people.",
        ));
    }
    let mut inputs = vec!["AIV_TRACE", &crate::database::contract(app)?.0.key_env];
    inputs.extend(urls.iter().map(String::as_str));
    if app.gate.is_some() {
        inputs.push("AIV_IDENTITY_FILE");
    }
    if app.web.as_ref().is_some_and(|web| web.records.is_some()) {
        inputs.push("AIV_TEST_RECORD_TIME");
    }
    let mut cmd = service_command(&inputs);
    cmd.arg(program)
        .args(["--postgres", namespace, "--port", &port.to_string()]);
    if let Some(path) = https {
        cmd.arg("--https").arg(path);
    }
    replace(cmd)
}

/// Become this service. Signals and the exit status are then its own.
#[cfg(feature = "server")]
fn replace(mut cmd: std::process::Command) -> Result<(), Diagnostic> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(cmd.exec().into())
    }
    #[cfg(not(unix))]
    {
        let status = cmd.status()?;
        if status.success() {
            Ok(())
        } else {
            Err(Diagnostic::project(
                "R001",
                format!("Service exited with {status}."),
            ))
        }
    }
}

#[cfg(all(test, feature = "server"))]
#[test]
fn postgres_hosts_embed_the_client_without_browser_code_or_plaintext_imports() {
    use crate::project;
    for name in [
        "booking",
        "privacy",
        "review",
        "tasks",
        "records",
        "documents",
    ] {
        let root = Path::new("../../examples").join(name);
        let app = project::check(&root, &mut project::load(&root).unwrap()).unwrap();
        let host = service_wrapper(&app, &backend::beam_name(&app.entry), "").unwrap();
        // Dispatch and follower workers also consume this complete fragment.
        let storage = storage_host(&app).unwrap();
        assert!(host.contains(&storage), "{name}");
        for fragment in [
            aiv_postgres::CONNECT,
            aiv_postgres::QUERY,
            aiv_server::POSTGRES,
        ] {
            assert_eq!(storage.matches(fragment).count(), 1, "{name}");
        }
        for fragment in [
            "AIV_SSR", "__Host-aiv-session", "ssr_html(", "--import-v1", "seal_import(",
        ] {
            assert!(!host.contains(fragment), "{name}");
        }
    }
}

#[cfg(test)]
mod compiling {
    use super::*;
    use crate::project;

    fn example(name: &str) -> Checked {
        let root = Path::new("../../examples").join(name);
        project::check(&root, &mut project::load(&root).unwrap()).unwrap()
    }

    /// What `erlc +deterministic` answers for the same files, as `beam` starts it.
    fn erlc(dir: &Path, args: &[&str]) -> Output {
        let mut command = aivlang::beam_command("erlc", &[]);
        command.env_remove("ERL_LIBS").current_dir(dir);
        command.arg("+deterministic").args(args).output().unwrap()
    }

    #[test]
    fn modules_compiled_side_by_side_have_the_bytes_of_erlc() {
        for name in [
            #[cfg(feature = "server")]
            "checkout",
            "approval",
            "values",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let app = example(name);
            compile(&app, dir.path()).unwrap();
            let mut names = vec!["aiv_entry".to_owned()];
            names.extend(app.modules.values().map(|m| backend::beam_name(&m.name)));
            let files: Vec<_> = names.iter().map(|name| format!("{name}.erl")).collect();
            fs::create_dir(dir.path().join("serial")).unwrap();
            let mut args = vec!["-o", "serial"];
            args.extend(files.iter().map(String::as_str));
            let out = erlc(dir.path(), &args);
            assert!(out.status.success(), "{out:?}");
            for module in names {
                let file = format!("{module}.beam");
                assert!(
                    fs::read(dir.path().join(&file)).unwrap()
                        == fs::read(dir.path().join("serial").join(&file)).unwrap(),
                    "{name}: {file}"
                );
            }
        }
    }

    /// Several modules fail, and the slowest of them is the first in the list. The text is
    /// that of erlc, which stops there: the warning of the module before it and its error.
    #[test]
    fn modules_that_fail_leave_the_text_of_erlc() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, body: &str| {
            let text = format!("-module({name}).\n-export([f/0]).\n{body}\n");
            fs::write(dir.path().join(format!("{name}.erl")), text).unwrap();
        };
        write("good", "f() -> ok.\nunused() -> ok.");
        let long: String = (0..3000).map(|n| format!("g({n}) -> {n};\n")).collect();
        write(
            "slow",
            &format!("f() -> g(1).\n{long}g(_) -> <<\"né 日\"/utf8>>, X."),
        );
        write("quick", "f() -> Y.");
        write("wrong", "f( -> ok.");
        let files = ["good.erl", "slow.erl", "quick.erl", "wrong.erl"];
        let expected = erlc(dir.path(), &files);
        assert!(!expected.status.success());
        let text = [expected.stdout, expected.stderr].concat();
        let text = String::from_utf8_lossy(&text).into_owned();
        assert!(
            text.contains("good.erl:4") && text.contains("slow.erl:"),
            "{text}"
        );
        assert!(
            !text.contains("quick.erl") && !text.contains("wrong.erl"),
            "{text}"
        );
        let expected = Diagnostic::project(
            "B002",
            Message::framed(shown![Name("escript"), " · "], &text),
        );
        let app = example("values");
        for _ in 0..3 {
            let said = compile_erlang(&app, dir.path(), &files.map(String::from)).unwrap_err();
            assert_eq!(format!("{said:?}"), format!("{expected:?}"));
        }
    }
}
