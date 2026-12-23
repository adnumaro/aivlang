#![cfg(feature = "server")]
//! Exercise service packaging with OTP alone, without a database or credentials.
use std::{fs, path::Path, process::Command};

const CANARY: &str = "synthetic-bundle-secret";

fn bundle(project: impl AsRef<Path>, dest: &Path) -> Command {
    let mut cmd = aivlang::beam_command(env!("CARGO_BIN_EXE_aivk"), &[]);
    cmd.arg("bundle")
        .arg(project.as_ref())
        .arg("--out")
        .arg(dest)
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .env("AIV_PRIVATE_TERMS", "none")
        .env("AIV_TASKS_KEY", CANARY)
        .env("AIV_ADMIN_DATABASE_URL", CANARY)
        .env("AIV_DATABASE_URL", CANARY)
        .env("AIV_IDENTITY_FILE", CANARY);
    cmd
}

fn refuses(cmd: &mut Command, code: &str) {
    let out = cmd.output().unwrap();
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    let error = String::from_utf8(out.stderr).unwrap();
    assert!(
        error.starts_with(code) && !error.contains(CANARY),
        "{error}"
    );
}

#[test]
fn requires_postgres_and_a_new_destination() {
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("release");
    refuses(&mut bundle("../../examples/hello", &dest), "P401");
    assert!(!dest.exists());
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("app.escript"), "previous").unwrap();
    refuses(&mut bundle("../../examples/tasks", &dest), "B003");
    assert_eq!(fs::read(dest.join("app.escript")).unwrap(), b"previous");
    #[cfg(unix)]
    {
        let link = root.path().join("link");
        std::os::unix::fs::symlink(root.path().join("missing"), &link).unwrap();
        refuses(&mut bundle("../../examples/tasks", &link), "B003");
        assert!(link.is_symlink() && !link.exists());
    }
}

#[test]
fn ui_archive_contains_only_the_selected_stylesheet() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = Path::new("../../examples/editor");
    fs::create_dir(root.join("src")).unwrap();
    for file in ["src/page.aivl", "src/domain.aivl", "src/screen.aivl"] {
        fs::copy(source.join(file), root.join(file)).unwrap();
    }
    let config = fs::read_to_string(source.join("aiv.toml")).unwrap();
    let probe = r#"
        {ok, Sections} = escript:extract("app.escript", []),
        {archive, Archive} = lists:keyfind(archive, 1, Sections),
        {ok, Files} = zip:extract(Archive, [memory]),
        {"aiv_entry.beam", Entry} = lists:keyfind("aiv_entry.beam", 1, Files),
        {ok, {aiv_entry, [{literals, Literals}]}} = beam_lib:chunks(Entry, [literals]),
        [Css] = [B || {_, B} <- Literals, is_binary(B), binary:match(B, <<".aiv-fields">>) =/= nomatch],
        {_, _} = binary:match(Css, <<"repeat(auto-fit">>),
        nomatch = binary:match(Css, [<<"url(">>, <<"@import">>]),
        Modern = os:getenv("PROFILE") =:= "modern",
        Modern = binary:match(Css, <<"@container">>) =/= nomatch,
        Modern = binary:match(Css, <<"container-type: inline-size">>) =/= nomatch,
        halt()."#;
    for (profile, setting) in [("baseline", ""), ("modern", "compatibility = 'modern'")] {
        fs::write(root.join("aiv.toml"), format!("{config}\n{setting}\n")).unwrap();
        let dest = root.join(profile);
        let built = bundle(root, &dest).output().unwrap();
        assert!(built.status.success(), "{built:?}");
        let inspect = aivlang::beam_command("erl", &[])
            .current_dir(dest)
            .env("PROFILE", profile)
            .args(["+S", "1:1", "+A", "1", "-noshell", "-eval", probe])
            .output()
            .unwrap();
        assert!(inspect.status.success(), "{inspect:?}");
    }
}

#[test]
fn linker_accepts_otp_but_refuses_a_dependency_available_only_on_the_builder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let libs = root.join("libs");
    fs::create_dir_all(libs.join("local/ebin")).unwrap();
    for file in ["bundle.escript", "aiv_bundle.erl"] {
        fs::copy(Path::new("../../runtime/beam").join(file), root.join(file)).unwrap();
    }
    let run = |program: &str, args: &[&str]| {
        aivlang::beam_command(program, &[])
            .current_dir(root)
            .env("ERL_FLAGS", "+S 1:1 +A 1 -no_dot_erlang")
            .env("ERL_LIBS", &libs)
            .args(args)
            .output()
            .unwrap()
    };
    fs::write(
        root.join("local.erl"),
        "-module(local).\n-export([encode/1]).\nencode(X) -> X.\n",
    )
    .unwrap();
    let built = run("erlc", &["-o", "libs/local/ebin", "local.erl"]);
    assert!(built.status.success(), "{built:?}");
    let archive = r#"
        true = code:which(local) =/= non_existing,
        {ok,aiv_entry,Bin} = compile:file("aiv_entry.erl", [binary]),
        ok = escript:create("program.escript", [shebang, {archive, [{"aiv_entry.beam", Bin}], []}]),
        halt()."#;
    for (provider, allowed) in [("local", false), ("json", true)] {
        fs::write(
            root.join("aiv_entry.erl"),
            format!("-module(aiv_entry).\n-export([main/1]).\nmain(X) -> {provider}:encode(X).\n"),
        )
        .unwrap();
        let program = run("erl", &["-noshell", "-eval", archive]);
        assert!(program.status.success(), "{program:?}");
        let packed = run("escript", &["bundle.escript"]);
        assert_eq!(packed.status.success(), allowed, "{packed:?}");
        assert_eq!(root.join("app.escript").exists(), allowed);
    }
    let checked = run("escript", &["app.escript", "--check"]);
    assert!(checked.status.success(), "{checked:?}");
    assert_eq!(checked.stdout, b"OK\n");
}

#[test]
fn relocated_service_needs_no_project_files_or_external_libraries() {
    let source = tempfile::tempdir().unwrap();
    let root = source.path();
    fs::create_dir(root.join("src")).unwrap();
    for file in ["aiv.toml", "src/task.aivl", "src/domain.aivl"] {
        fs::copy(
            Path::new("../../examples/tasks").join(file),
            root.join(file),
        )
        .unwrap();
    }
    fs::create_dir(root.join("build")).unwrap();
    for file in [
        ".env",
        "identity.json",
        "local.toml",
        "build/old.beam",
        "build/task.escript",
    ] {
        fs::write(root.join(file), CANARY).unwrap();
    }
    let dest = root.join("output");
    // Even a conflicting aiv_entry in a supplied code path must be ignored.
    let shadow = root.join("libs/shadow/ebin");
    fs::create_dir_all(&shadow).unwrap();
    fs::write(shadow.join("aiv_entry.beam"), CANARY).unwrap();
    let built = bundle(root, &dest)
        .env("ERL_LIBS", root.join("libs"))
        .output()
        .unwrap();
    assert!(
        built.status.success() && built.stderr.is_empty(),
        "{built:?}"
    );
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 1);
    let deployed = tempfile::tempdir().unwrap();
    let dir = deployed.path();
    let service = dir.join("moved service.escript");
    fs::copy(dest.join("app.escript"), &service).unwrap();
    source.close().unwrap();

    let run = |args: &[&str]| {
        aivlang::beam_command("escript", &[])
            .current_dir(dir)
            .env_remove("ERL_LIBS")
            .env("ERL_FLAGS", "+S 1:1 +A 1")
            .arg(&service)
            .args(args)
            .output()
            .unwrap()
    };
    let check = run(&["--check"]);
    assert!(
        check.status.success() && check.stderr.is_empty(),
        "{check:?}"
    );
    assert_eq!(check.stdout, b"OK\n");
    for flag in ["--ledger", "--key-check", "--transaction", "--verify"] {
        assert_eq!(run(&[flag, "tasks"]).status.code(), Some(64));
    }

    // Inspect the decompressed archive. Searching the outer zip bytes would
    // miss a copied profile or a secret embedded in a compressed BEAM file.
    let probe = r#"
        {ok, Sections} = escript:extract("moved service.escript", []),
        {archive, Archive} = lists:keyfind(archive, 1, Sections),
        {ok, Files} = zip:extract(Archive, [memory]),
        {"aiv_entry.beam", Entry} = lists:keyfind("aiv_entry.beam", 1, Files),
        true = lists:keymember("aiv_bundle.beam", 1, Files),
        {ok, {aiv_entry, [{atoms, Atoms}]}} = beam_lib:chunks(Entry, [atoms]),
        true = lists:keymember(aiv_pg_open, 2, Atoms),
        true = lists:keymember(aiv_pg_query, 2, Atoms),
        false = lists:keymember(ssr_view, 2, Atoms),
        lists:foreach(fun({Name,Bin}) ->
            [Name] = filename:split(Name),
            ".beam" = filename:extension(Name),
            true = lists:prefix("aiv", Name),
            {ok,M,Chunks} = beam_lib:all_chunks(Bin),
            Name = atom_to_list(M) ++ ".beam",
            {ok,{M,[{imports,Imports}]}} = beam_lib:chunks(Bin,[imports]),
            lists:foreach(fun({Mod,_,_}) ->
                false = lists:prefix("Elixir.", atom_to_list(Mod)),
                true = lists:keymember(atom_to_list(Mod) ++ ".beam",1,Files)
                    orelse code:which(Mod) =/= non_existing
            end, Imports),
            Bytes = iolist_to_binary([B || {_,B} <- Chunks]),
            nomatch = binary:match(Bytes, list_to_binary(os:getenv("CANARY")))
        end, Files),
        halt()."#;
    let inspect = aivlang::beam_command("erl", &[])
        .env_remove("ERL_LIBS")
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .env("CANARY", CANARY)
        .current_dir(dir)
        .args(["-noshell", "-eval", probe])
        .output()
        .unwrap();
    assert!(inspect.status.success(), "{inspect:?}");
}
