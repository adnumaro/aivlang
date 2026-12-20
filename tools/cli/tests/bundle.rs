#![cfg(feature = "server")]
//! No database, sockets or service credentials. The positive archive test
//! additionally needs the Kit's precompiled Postgrex build dependencies.
use std::{fs, path::Path, process::Command};

const CANARY: &str = "synthetic-bundle-secret";

fn bundle(project: impl AsRef<Path>, dest: &Path) -> Command {
    let mut cmd = aivlang::beam_command(env!("CARGO_BIN_EXE_aivk"), &[]);
    cmd.arg("bundle")
        .arg(project.as_ref())
        .arg("--out")
        .arg(dest)
        .env("ERL_FLAGS", "+S 1:1 +A 1")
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
fn an_incomplete_driver_never_publishes_a_partial_service() {
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("release");
    let ebin = root.path().join("postgrex/ebin");
    fs::create_dir_all(&ebin).unwrap();
    fs::write(ebin.join("postgrex.app"), CANARY).unwrap();
    refuses(
        bundle("../../examples/tasks", &dest).env("ERL_LIBS", root.path()),
        "B002",
    );
    assert!(!dest.exists());
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
}

#[test]
#[ignore = "requires the precompiled Kit driver from just driver"]
fn relocated_archive_starts_the_driver_without_loading_project_files_or_external_libraries() {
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
    let built = bundle(root, &dest).output().unwrap();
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
        ["db_connection.app","decimal.app","elixir.app","jason.app","logger.app",
         "postgrex.app","telemetry.app"] =
            lists:sort([N || {N,_} <- Files, filename:extension(N) =:= ".app"]),
        lists:foreach(fun({Name,Bin}) ->
            [Name] = filename:split(Name),
            Bytes = case filename:extension(Name) of
                ".app" -> Bin;
                ".beam" ->
                    {ok,M,Chunks} = beam_lib:all_chunks(Bin),
                    Name = atom_to_list(M) ++ ".beam",
                    iolist_to_binary([B || {_,B} <- Chunks])
            end,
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
