//! What the service stores, offline and with random keys.
mod projects;
use std::process::Command;

/// The published answers of the cipher, and every way in which a sealed value refuses to open.
#[test]
fn the_stored_format_holds() {
    let output = aivlang::beam_command("escript", &[])
        .arg("tests/fixtures/seal.escript")
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success() && said.is_empty(), "{said}");
}

/// What the queue keeps beside the ledger, with the functions of its host: an answer opens in its
/// own namespace alone, and a commit and a ticket have their names from the head of the version. So
/// both stay when the fields are destroyed, and another version has others.
#[test]
fn the_queue_names_a_version_by_its_head_and_binds_an_answer_to_its_namespace() {
    let host = include_str!("../../../runtime/beam/dispatch.escript");
    let parts = ["commit", "veil", "veiled", "selected"].map(|name| {
        let (_, rest) = host.split_once(&format!("\n{name}(")).unwrap();
        format!("{name}({}\n", rest.split_once("\n\n").unwrap().0)
    });
    let script = r#"#!/usr/bin/env escript
-mode(compile).
-compile(nowarn_unused_function).
-define(MAX_FRAME, 1048576).
-include("ROOT/../../packages/server/seal.hrl").
aiv_shape() -> <<"typed">>.
stored(_) -> ok.
QUEUE
main([]) ->
    Key = crypto:strong_rand_bytes(32),
    Place = {answer, <<1:256>>, <<2:256>>},
    Sealed = veiled(veil(<<"shop">>, Key), Place, <<"text">>),
    <<"text">> = unveiled(veil(<<"shop">>, Key), Place, Sealed),
    error = unveiled(veil(<<"desk">>, Key), Place, Sealed),
    Command = #{<<"id">> => <<"one">>, <<"key">> => <<"k">>, <<"version">> => 0, <<"value">> => #{<<"status">> => <<"Approved">>}},
    Names = fun(Texts) ->
        {ok, Ticket} = selected({<<"status">>, #{<<"Approved">> => [<<"call">>]}, Key, none}, Command, Texts),
        [commit(<<"shop">>, Key, Texts), Ticket]
    end,
    [[Head, Part], [Next, _]] = [seal_texts(Command#{<<"version">> := V}) || V <- [0, 1]],
    [Commit, Ticket] = Names([Head, Part]),
    [Commit, Ticket] = Names([Head, <<0:(bit_size(Part))>>]),
    [] = [Commit, Ticket] -- ([Commit, Ticket] -- Names([Next, Part])).
"#;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("queue.escript");
    std::fs::write(&file, script.replace("ROOT", env!("CARGO_MANIFEST_DIR")).replace("QUEUE", &parts.concat())).unwrap();
    let output = aivlang::beam_command("escript", &[]).arg(&file).output().unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success() && said.is_empty(), "{said}");
}

#[test]
#[cfg(feature = "server")]
fn local_provider_probe_uses_no_deployment_inputs() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    std::fs::create_dir(dir.join("src")).unwrap();
    for file in ["src/reserve.aivl", "src/domain.aivl"] {
        std::fs::copy(
            std::path::Path::new("../../examples/booking").join(file),
            dir.join(file),
        )
        .unwrap();
    }
    projects::modules(&dir, include_str!("projects/booking.toml"));
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(["inspect", "--crypto"])
        .arg(dir)
        .env("AIV_SECRET", "probe-secret-canary")
        .env("AIV_DATABASE_URL", "probe-db-canary")
        .env("ERL_FLAGS", "invalid-probe-canary")
        .output()
        .unwrap();
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    let raw = String::from_utf8(out.stdout).unwrap();
    assert!(!raw.contains("canary") && !raw.contains("AIV_SECRET"));
    let report: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(report["cipher"], "xaes-256-gcm");
    assert_eq!((&report["known_answers"], &report["round_trip"]), (&true.into(), &true.into()));
    assert_eq!(report["rejected"].as_array().unwrap().len(), 4);
    assert_eq!(report["scope"], "local_storage_codec");
    assert!(!report["providers"].as_array().unwrap().is_empty());
    assert!(!dir.join("build").exists());
    for (project, code) in [
        (dir, "P423"),
        (std::path::Path::new("../../examples/approval"), "P401"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .args(["inspect", "--crypto"])
            .arg(project)
            .env("PATH", dir)
            .output()
            .unwrap();
        assert!(!out.status.success() && out.stdout.is_empty());
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&out.stderr).unwrap()["code"],
            code
        );
    }
}
