#![cfg(feature = "server")]
//! Fail closed before building persistence into a project.
use serde_json::Value;
use std::{fs, io::Write, path::Path, process::{Command, Stdio}};
use tempfile::TempDir;

mod projects;

fn fixture(name: &str) -> TempDir {
    let dir = projects::example(name);
    let infra = Path::new("../../examples").join(name).join("infra");
    projects::copy(&infra, &dir.path().join("infra"));
    dir
}

fn kit(dir: &TempDir, action: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_aivk"));
    command
        .env_remove("AIV_KEY_FILE")
        .env_remove("AIV_DATABASE_URL")
        .env_remove("AIV_ADMIN_DATABASE_URL")
        .arg(action)
        .arg(dir.path());
    command
}

#[test]
fn a_transaction_needs_its_login_and_nothing_chooses_a_cipher_or_a_key() {
    for name in ["booking", "reservation"] {
        let dir = fixture(name);
        let path = dir.path().join("aiv.toml");
        let text = fs::read_to_string(&path).unwrap();
        let pure = text.split_once("[postgres]").unwrap().0;
        for bad in [
            pure.to_string(),
            format!("{text}[encryption]\ncipher = 'none'"),
            format!("{text}[encryption]\nkey_env = 'AIV_SHOP_KEY'"),
            format!("{text}[encryption]\nkey = 'sensitive_credential_marker'"),
            format!("{text}key = 'sensitive_credential_marker'"),
            text.replace("role = \"aiv_", "role = \"pg_"),
            text.replace("role = \"aiv_", "role = \"bad-name-"),
            text.replace(
                "[postgres]",
                "key = 'sensitive_credential_marker'\n[postgres]",
            ),
            format!("{pure}[visible]\nall='*'"),
        ] {
            fs::write(&path, bad).unwrap();
            let out = kit(&dir, "check").arg("--json").output().unwrap();
            assert!(!out.status.success());
            let err: Value = serde_json::from_slice(&out.stderr).unwrap();
            assert!(err["code"] == "P401" || err["code"] == "A000", "{err}");
            assert!(!err.to_string().contains("sensitive_credential_marker"));
            assert!(!dir.path().join("build").exists());
        }
        fs::write(&path, text).unwrap();
        let out = kit(&dir, "inspect").arg("--json").output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["storage"]["encryption"], "xaes-256-gcm");
        assert_eq!(report["storage"]["policy"], "append-only");
        let out = kit(&dir, "audit")
            .args(["--postgres", "test", "--json"])
            .output()
            .unwrap();
        assert!(!out.status.success());
        let refused: Value = serde_json::from_slice(&out.stderr).unwrap();
        let why = "Set AIV_KEY_FILE to the absolute path of the file with the root key of the namespace test.";
        assert_eq!(refused["code"], "P403");
        assert!(refused["message"].as_str().unwrap().starts_with(why), "{refused}");
    }
}

#[test]
fn sql_visible_fields_require_individual_approval_and_bind_the_bundle() {
    let dir = fixture("notebook");
    let original = kit(&dir, "generate").output().unwrap();
    assert!(original.status.success(), "{original:?}");
    aivlang::Plans::load(dir.path()).unwrap();
    let form = dir.path().join("contracts/visible/books.aivf");
    let filled = fs::read(&form).unwrap();
    for bad in [None, Some("columns-=id"), Some("columns+=extra")] {
        match bad {
            Some(columns) => projects::fill(dir.path(), "visible/books", &[columns]),
            None => fs::remove_file(&form).unwrap(),
        }
        let out = kit(&dir, "generate").output().unwrap();
        assert!(!out.status.success());
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stderr).unwrap()["code"],
            "P401"
        );
        assert!(aivlang::Plans::load(dir.path()).is_err());
        fs::write(&form, &filled).unwrap();
    }
    let store = dir.path().join("infra/storage.toml");
    fs::write(
        &store,
        fs::read_to_string(&store)
            .unwrap()
            .replace("String id title", "String id title\", \"String? secret"),
    )
    .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&kit(&dir, "check").arg("--json").output().unwrap().stderr)
            .unwrap()["code"],
        "P401"
    );
}

#[cfg(unix)]
#[test]
fn build_tools_and_key_check_receive_only_their_required_inputs() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fixture("booking");
    let key = projects::RootKey::new("example");
    // Check the actual environment at each process boundary, then run OTP.
    let wrapper = r#"#!/bin/sh
set -eu
bin=${0%/*}
tool=${0##*/}
test -z "${OTHER_SERVICE_SECRET+x}${AIV_ADMIN_DATABASE_URL+x}${AIV_DATABASE_URL+x}${AIV_TEST_DATABASE_URL+x}${AIV_PG_CA_FILE+x}"
if [ "${2-}" = "--key-check" ]; then
  test -f "$AIV_KEY_FILE"
  echo checked > "$bin/key_seen"
else
  test -z "${AIV_KEY_FILE+x}"
  echo checked > "$bin/${1##*/}.seen"
fi
PATH=${PATH#*:}
export PATH
exec "$tool" "$@"
"#;
    let path = dir.path().join("escript");
    fs::write(&path, wrapper).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    let out = kit(&dir, "audit")
        .args(["--postgres", "example", "--json"])
        .env(
            "PATH",
            format!(
                "{}:{}",
                dir.path().display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .env("AIV_KEY_FILE", &key)
        .env("OTHER_SERVICE_SECRET", "fake")
        .env("AIV_ADMIN_DATABASE_URL", "fake")
        .env("AIV_DATABASE_URL", "fake")
        .env("AIV_TEST_DATABASE_URL", "fake")
        .env("AIV_PG_CA_FILE", "fake")
        .output()
        .unwrap();
    assert!(!out.status.success());
    // The bad URL is checked after compilation and successful key confirmation.
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stderr).unwrap()["code"],
        "P402"
    );
    for name in ["compile.escript.seen", "package.escript.seen", "key_seen"] {
        assert!(dir.path().join(name).is_file(), "{name}");
    }
}

/// Exercise both owners without changing the owner of any file. Only root can give a group
/// read access. No other group or world permission is allowed.
#[cfg(unix)]
#[test]
fn the_owner_of_the_root_key_file_decides_whether_a_group_may_read_it() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("mode.escript");
    let check = r#"#!/usr/bin/env escript
-mode(compile).
-compile(nowarn_unused_function).
-define(MAX_FRAME, 1048576).
aiv_shape() -> <<"test">>.
stored(_) -> ok.
main([]) ->
    [] = [{Uid, Mode} || {Uid, Allowed} <- [{0, [0, 8#40]}, {1000, [0]}],
                         Mode <- lists:seq(0, 8#777),
                         seal_key_mode(Uid, Mode) =/= lists:member(Mode rem 8#100, Allowed)],
    {ok, Device} = file:open("/dev/null", [read, raw, binary]),
    try none = seal_file(Device) after file:close(Device) end,
    Path = os:getenv("AIV_KEY_FILE"),
    First = seal_roots(<<"shop">>),
    ok = file:delete(Path),
    true = First =:= seal_roots(<<"shop">>),
    ok = seal_forget(),
    undefined = get(aiv_root_lines),
    false = os:getenv("AIV_KEY_FILE").
"#;
    fs::write(&script, [check, aiv_server::SEAL].concat()).unwrap();
    let key = projects::RootKey::new("shop");
    let out = aivlang::beam_command("escript", &[])
        .env("AIV_KEY_FILE", &key).arg(script).output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[cfg(unix)]
fn exposed_key(file: &Path) -> String {
    let name = file.display();
    format!("AIV_KEY_FILE names {name}. Other accounts of this computer can reach it. Let only the account of the service read it: chmod 600 {name}. In a container give the secret the mode 0400 or 0440.")
}

/// The file with the root key, as the program of a build reads it. It makes the keys of a new
/// namespace here, which needs no database.
#[cfg(unix)]
#[test]
fn a_host_takes_the_first_line_of_its_namespace_and_says_what_is_wrong_with_any_other_file() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
    let dir = fixture("booking");
    let built = kit(&dir, "build").output().unwrap();
    assert!(built.status.success(), "{built:?}");
    let key = projects::RootKey::new("shop");
    let start = |file: Option<&Path>| {
        let mut host = aivlang::beam_command("escript", &[]);
        host.arg(dir.path().join("build/reserve.escript")).args(["--key-check", "shop"]);
        if let Some(file) = file {
            host.env("AIV_KEY_FILE", file);
        }
        let mut host = host.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        host.stdin.take().unwrap().write_all(b"\n").unwrap();
        let out = host.wait_with_output().unwrap();
        let said = String::from_utf8(out.stderr).unwrap();
        assert!(!said.contains(&key[..16]), "{said}");
        (out.status.code(), String::from_utf8(out.stdout).unwrap(), said)
    };
    let file = |text: &str| {
        key.write(text);
        start(Some(Path::new(&key.path())))
    };
    // Which root wraps the keys, by the mark that the table has.
    let mark = |text: &str| {
        let (code, told, said) = file(text);
        assert!(code == Some(0) && said.is_empty(), "{said}");
        serde_json::from_str::<Value>(&told).unwrap()["mark"].clone()
    };
    let (own, next, desk) = (key.line(), projects::RootKey::new("shop").line(), projects::RootKey::new("desk").line());
    let first = mark(&own);
    let bare = own.trim_end();
    for same in [bare.to_owned(), own.clone() + &next, own.clone() + next.trim_end(), own.clone() + &desk, desk.clone() + &own] {
        assert_eq!(mark(&same), first, "{same}");
    }
    assert_ne!(mark(&(next.clone() + &own)), first);
    let link = dir.path().join("link");
    key.write(&own);
    symlink(key.path(), &link).unwrap();
    assert_eq!(start(Some(&link)).0, Some(0));

    let path = key.path();
    let target = Path::new(&path);
    let root = target.metadata().unwrap().uid() == 0;
    for (mode, named, accepts) in [
        (0o400, target, true),
        (0o440, target, root),
        (0o640, target, root),
        (0o644, target, false),
        (0o644, link.as_path(), false),
    ] {
        fs::set_permissions(target, fs::Permissions::from_mode(mode)).unwrap();
        let (code, told, said) = start(Some(named));
        if accepts {
            assert_eq!(code, Some(0), "{said}");
            assert!(said.is_empty());
            assert_eq!(serde_json::from_str::<Value>(&told).unwrap()["mark"], first);
        } else {
            assert_eq!(code, Some(79), "{mode:o} {named:?}");
            assert!(told.is_empty());
            assert_eq!(said, format!("{}\n", exposed_key(named)));
        }
    }

    let digits = &*key;
    let refused = |(code, told, said): (Option<i32>, String, String), why: &str| {
        assert!(code == Some(79) && told.is_empty(), "{why}: {said}");
        assert!(said.lines().count() == 1 && said.contains(why), "{why}: {said}");
    };
    let line = "Line 1 is not the name of the namespace, a space and 64 hexadecimal digits in lower case.";
    for (text, why) in [
        (String::new(), "It is empty."),
        ("\n".into(), "It has an empty line."),
        (format!("{own}\n"), "It has an empty line. Take it out."),
        (format!("\n{own}"), "It has an empty line."),
        (format!("\u{feff}{own}"), "It begins with a byte order mark"),
        (own.replace('\n', "\r\n"), "It has a carriage return"),
        (format!("{own}{next}{desk}"), "It has more than two lines."),
        (format!("{own}{own}"), "Both lines have the same key."),
        (format!("{own}shop"), "Line 2 is not the name of the namespace"),
        // Two files without a line feed at the end, put together.
        (format!("{bare}{next}"), line),
        (format!("shop {}\n", digits.to_uppercase()), line),
        (format!("shop {}\n", &digits[1..]), line),
        (format!("shop  {digits}\n"), line),
        (format!("shop {digits} \n"), line),
        (format!("Shop {digits}\n"), line),
        (format!("{digits}\n"), line),
        ("x".repeat(1 << 20), line),
        (format!("shop {}\n", "00".repeat(32)), "Its root key is one byte again and again"),
        (format!("shop {}\n{own}", "a7".repeat(32)), "Its root key is one byte again and again"),
        (desk.clone(), "It is for the namespace desk and not for shop."),
    ] {
        let out = file(&text);
        assert!(out.2.starts_with(&format!("AIV_KEY_FILE names {}. ", key.path())), "{}", out.2);
        refused(out, why);
    }
    // A key that anybody can guess is good enough to be left.
    mark(&format!("{own}shop {}\n", "00".repeat(32)));
    refused(start(None), "Set AIV_KEY_FILE to the absolute path of the file with the root key of the namespace shop.");
    refused(start(Some(Path::new(""))), "Set AIV_KEY_FILE to the absolute path");
    refused(start(Some(Path::new("root.key"))), "Set AIV_KEY_FILE to the absolute path");
    for other in [dir.path().to_owned(), dir.path().join("nothing"), "/dev/null".into()] {
        refused(start(Some(&other)), "This account cannot read a file there.");
    }
}

/// The Kit does not read the file. It says what it sees from outside and hands the path on.
#[cfg(unix)]
#[test]
fn the_kit_looks_at_the_file_with_the_root_key_from_outside() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let dir = fixture("booking");
    let key = projects::RootKey::new("shop");
    let audit = |file: &Path| {
        let mut audit = kit(&dir, "audit");
        let out = audit.args(["--postgres", "shop"]).env("AIV_KEY_FILE", file).output().unwrap();
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        String::from_utf8(out.stderr).unwrap()
    };
    let file = &Path::new(&key.path()).canonicalize().unwrap();
    // Without a database the command ends there, and it has said nothing about a good file.
    assert!(audit(file).starts_with("P402 · "));
    fs::set_permissions(file, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(audit(file), format!("P403 · {}\n", exposed_key(file)));
    key.write(&(projects::RootKey::new("shop").line() + &key.line()));
    let said = audit(file);
    let second = "The file with the root key has a second line. Only aivk migrate and aivk repartition read it.";
    assert!(said.starts_with(second) && said.contains("P402 · "), "{said}");
    // What the host refuses comes with the code of the Kit.
    key.write("shop\n");
    let said = audit(file);
    assert!(said.starts_with("P403 · AIV_KEY_FILE names ") && said.contains("Line 1 is not"), "{said}");
    // Only of a file does the Kit say anything. A chmod 600 of a folder such as /etc breaks a computer.
    let [folder, pipe] = ["folder", "pipe"].map(|name| Path::new(&key.path()).with_file_name(name));
    fs::create_dir(&folder).unwrap();
    assert!(Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    for place in [&folder, &pipe] {
        fs::set_permissions(place, fs::Permissions::from_mode(0o755)).unwrap();
        let said = audit(place);
        assert!(said.starts_with("P403 · AIV_KEY_FILE names ") && said.contains("This account cannot read a file there."), "{said}");
    }
    // In the project it would go out with the source, also behind a link from outside.
    let inside = dir.path().join("root.key");
    fs::write(&inside, projects::RootKey::new("shop").line()).unwrap();
    let link = Path::new(&key.path()).with_file_name("link");
    symlink(&inside, &link).unwrap();
    for place in [&inside, &link] {
        let said = audit(place);
        assert!(said.starts_with("P403 · AIV_KEY_FILE names ") && said.contains("It lies inside the project"), "{said}");
    }
    // A link in the project to a file outside is only a name.
    let named = dir.path().join("named");
    key.write(&projects::RootKey::new("shop").line());
    symlink(file, &named).unwrap();
    assert!(audit(&named).starts_with("P402 · "));
}

/// A server can have a copy of a worktree or of a submodule. Its `.git` names a folder that stayed where the
/// copy comes from, and the service starts all the same. What is there keeps the key out as before.
#[cfg(unix)]
#[test]
fn a_copy_without_its_repository_takes_the_root_key_from_outside() {
    let (outer, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let app = outer.path().join("app");
    projects::place("tasks", &app);
    projects::fill(&app, "web/tasks", &["list=true", "owned=5"]);
    let key = projects::RootKey::new("shop");
    let run = |args: &[&str], file: &Path| {
        let mut kit = Command::new(env!("CARGO_BIN_EXE_aivk"));
        kit.args(args).args(["--postgres", "shop"]).current_dir(&app).env("AIV_KEY_FILE", file);
        for name in ["AIV_DATABASE_URL", "AIV_ADMIN_DATABASE_URL"] {
            kit.env_remove(name);
        }
        let out = kit.output().unwrap();
        assert!(!out.status.success(), "{out:?}");
        String::from_utf8(out.stderr).unwrap()
    };
    let [inside, linked] = [app.join("root.key"), other.path().join("root.key")];
    for file in [&inside, &linked] {
        fs::write(file, key.line()).unwrap();
        fs::set_permissions(file, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    }
    for named in ["/nowhere/main/.git/worktrees/app", "../.git/modules/app"] {
        fs::write(app.join(".git"), format!("gitdir: {named}\n")).unwrap();
        // Each command gets as far as the address of the database, which is missing.
        for (args, next) in [(&["audit"][..], "P402 · "), (&["serve", "--port", "0"], "I004 · Set AIV_DATABASE_URL")] {
            let said = run(args, Path::new(&key.path()));
            assert!(said.starts_with(next), "{named} {args:?} {said}");
            let said = run(args, &inside);
            assert!(said.starts_with("P403 · ") && said.contains("It lies inside the project or its repository"), "{said}");
        }
    }
    // The repository around the copy is there, with a worktree beside it.
    let linking = outer.path().join(".git/worktrees/other");
    fs::create_dir_all(&linking).unwrap();
    fs::write(linking.join("gitdir"), format!("{}\n", other.path().join(".git").display())).unwrap();
    fs::write(other.path().join(".git"), format!("gitdir: {}\n", linking.display())).unwrap();
    assert!(run(&["audit"], Path::new(&key.path())).starts_with("P402 · "));
    let said = run(&["audit"], &linked);
    assert!(said.starts_with("P403 · ") && said.contains("It lies in another checkout of the repository"), "{said}");
    // What nobody can read is no copy.
    fs::write(app.join(".git"), b"gitdir: \xff\n").unwrap();
    let said = run(&["audit"], Path::new(&key.path()));
    assert!(said.starts_with("P403 · ") && said.contains("Nobody can say which folders belong to the repository"), "{said}");
}

/// Every command of an erasure opens the tables, so each one looks at the file first.
#[cfg(unix)]
#[test]
fn the_commands_of_an_erasure_look_at_the_file_too() {
    let dir = fixture("tasks");
    projects::fill(dir.path(), "web/tasks", &["list=true", "owned=5"]);
    fs::write(dir.path().join("root.key"), projects::RootKey::new("shop").line()).unwrap();
    for args in [
        &["people", "erase", "bob"][..],
        &["people", "erase", "bob", "--undo"],
        &["people", "erase", "bob", "--undo", "--list", "erased.txt"],
        &["people", "erase", "--due", "--list", "erased.txt"],
        &["people", "erase", "--from", "erased.txt"],
        &["people", "erased"],
        &["audit", "--erased", "erased.txt"],
    ] {
        let mut kit = Command::new(env!("CARGO_BIN_EXE_aivk"));
        kit.args(args).args(["--postgres", "shop"]).current_dir(dir.path()).env("AIV_KEY_FILE", dir.path().join("root.key"));
        let said = String::from_utf8(kit.output().unwrap().stderr).unwrap();
        assert!(said.starts_with("P403 · AIV_KEY_FILE names ") && said.contains("It lies inside the project"), "{args:?} {said}");
    }
    assert!(!dir.path().join("erased.txt").exists());
}

/// The command never prints the key and never writes over a file or into a project.
#[cfg(unix)]
#[test]
fn a_new_key_comes_into_a_new_file_that_only_its_account_reads() {
    use std::os::unix::fs::PermissionsExt;
    let (home, project) = (tempfile::tempdir().unwrap(), fixture("booking"));
    let new = |file: &Path, namespace: &str| {
        let mut kit = Command::new(env!("CARGO_BIN_EXE_aivk"));
        kit.args(["key", "new"]).arg(file).args(["--postgres", namespace]).output().unwrap()
    };
    let [one, two] = ["one.key", "two.key"].map(|name| home.path().join(name));
    let mut all = Vec::new();
    for file in [&one, &two] {
        let out = new(file, "shop");
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        let text = fs::read_to_string(file).unwrap();
        let digits = text.strip_prefix("shop ").and_then(|rest| rest.strip_suffix('\n')).unwrap().to_owned();
        let told = String::from_utf8(out.stdout).unwrap();
        assert!(digits.len() == 64 && told.starts_with("Created ") && !told.contains(&digits), "{told}");
        all.push(text);
    }
    assert_ne!(all[0], all[1]);
    for (file, namespace, why) in [
        (one.clone(), "shop", "IO02 · Could not create the key file"),
        (project.path().join("root.key"), "shop", "P403 · Keep the private key outside every project"),
        (home.path().join("none"), "Shop", "P401 · Use a lowercase PostgreSQL namespace"),
    ] {
        let out = new(&file, namespace);
        let said = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success() && out.stdout.is_empty() && said.starts_with(why), "{said}");
    }
    assert_eq!(fs::read_to_string(&one).unwrap(), all[0]);
    assert!(!project.path().join("root.key").exists() && !home.path().join("none").exists());
}

/// Whoever still has the key in a variable gets a line for the shell, which keeps it.
#[cfg(unix)]
#[test]
fn the_refusal_of_a_key_in_a_variable_says_how_it_comes_into_a_file() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, home) = (fixture("booking"), tempfile::tempdir().unwrap());
    let manifest = dir.path().join("aiv.toml");
    let now = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, format!("{now}[encryption]\nkey_env = 'AIV_SHOP_KEY'\n")).unwrap();
    let out = kit(&dir, "check").output().unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    let from = said.find("(umask 077;").unwrap();
    let line = said[from..].split_inclusive("> FILE)").next().unwrap();
    let file = home.path().join("shop.key");
    let line = line.replace("NAMESPACE", "shop").replace("FILE", file.to_str().unwrap());
    let run = |key: &projects::RootKey| {
        Command::new("sh").args(["-c", &line]).env("AIV_SHOP_KEY", key.to_ascii_uppercase()).output().unwrap().status.success()
    };
    let key = projects::RootKey::new("shop");
    assert!(run(&key), "{line}");
    assert_eq!(fs::read_to_string(&file).unwrap(), key.line());
    assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    // It writes over nothing.
    assert!(!run(&projects::RootKey::new("shop")));
    assert_eq!(fs::read_to_string(&file).unwrap(), key.line());
}
