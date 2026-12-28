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

/// Run these functions of a host with the seal, in a program that ends with an error if a line of
/// `main` does not hold.
fn holds(host: &str, functions: &[&str], main: &str) {
    let mut script = String::from(
        r#"#!/usr/bin/env escript
-mode(compile).
-compile(nowarn_unused_function).
-define(MAX_FRAME, 1048576).
-include("ROOT/../../packages/server/seal.hrl").
aiv_shape() -> <<"typed">>.
stored(_) -> ok.
"#,
    );
    script = script.replace("ROOT", env!("CARGO_MANIFEST_DIR"));
    for name in functions {
        let (_, rest) = host.split_once(&format!("\n{name}(")).unwrap();
        script += &format!("{name}({}\n", rest.split_once("\n\n").unwrap().0);
    }
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("host.escript");
    std::fs::write(&file, format!("{script}main([]) ->\n{main}")).unwrap();
    let output = aivlang::beam_command("escript", &[]).arg(&file).output().unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success() && said.is_empty(), "{said}");
}

/// The key of a record in a batch stands in every store, so this value never changes. It was
/// computed apart from this code.
#[test]
fn the_key_of_a_record_in_a_batch_stays_the_same() {
    let main = r#"
    <<"r:9029b6f77faffe8b23f160a53bbe82383dbe544671fe6946282ddd78475a5246">> = rec_key({child, <<"demo">>, <<"7">>}),
    <<"r:f42033caddb6a563b60f0cd29201c8a2f3b4b7188929012cce0e4164c89e4ddf">> = rec_key(schema)."#;
    holds(include_str!("../../../packages/server/records.hrl"), &["rec_key"], main);
}

/// A head says exactly what this host knows. One with a name more comes from a later program, and what
/// that means can change the rest.
#[test]
fn a_head_with_another_name_opens_for_nobody() {
    let main = r#"
    Seal = seal_keys(<<"shop">>, <<"typed">>, seal_new()),
    Head = #{<<"id">> => <<"one">>, <<"key">> => <<"k">>, <<"version">> => 0, <<"kind">> => <<"bill 1">>, <<"made">> => [<<"ana">>, 1],
             <<"actor">> => <<"ana">>, <<"asked">> => {write, #{}}, <<"value">> => #{<<"total">> => 1}},
    Reads = fun(Command) ->
        try people_head(Seal, #{tag => <<"bill 1">>}, <<"k">>, seal_frame(Seal, 0, Command)) of {1, _, [_]} -> reads catch error:_ -> refused end
    end,
    reads = Reads(Head),
    [refused, refused, refused] = [Reads(One) || One <- [Head#{<<"closed">> => true}, maps:remove(<<"actor">>, Head), maps:remove(<<"actor">>, Head#{<<"closed">> => true})]].
"#;
    holds(include_str!("../../../packages/server/people.hrl"), &["people_head", "people_headed"], main);
}

/// What the queue keeps beside the ledger, with the functions of its host: an answer opens in its
/// own namespace alone, and a commit and a ticket have their names from the head of the version. So
/// both stay when the fields are destroyed, and another version has others.
#[test]
fn the_queue_names_a_version_by_its_head_and_binds_an_answer_to_its_namespace() {
    let main = r#"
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
    let host = include_str!("../../../runtime/beam/dispatch.escript");
    holds(host, &["commit", "veil", "veiled", "selected"], main);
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
    assert_eq!(report["signatures"], serde_json::json!({"Ed25519": true, "SLH-DSA-SHA2-128s": true}));
    assert!(!report["providers"].as_array().unwrap().is_empty());
    assert!(!dir.join("build").exists());
    // An OTP that cannot check an approval is named, and the storage of records works there.
    #[cfg(unix)]
    {
        let keys = tempfile::tempdir().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_aivk"));
        command.args(["inspect", "--crypto"]).arg(dir);
        let out = command.env("PATH", projects::older_otp(keys.path())).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["signatures"], serde_json::json!({"Ed25519": true, "SLH-DSA-SHA2-128s": false}));
        assert!(report["otp"].is_string() && report["round_trip"] == true, "{report}");
    }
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
