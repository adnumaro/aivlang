//! Exercise guarded web services with a separate, verifying TLS client.
use super::*;
use std::{os::unix::fs::PermissionsExt, process::Output};

#[path = "ssr.rs"]
mod ssr;

// Bound both the client and startup refusal checks. Replies fit in a pipe.
fn finish(mut child: Child) -> Output {
    let deadline = Instant::now() + Duration::from_secs(12);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("Transport test process timed out");
        }
        thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().unwrap()
}

fn openssl(dir: &Path, args: &str, input: &str) -> Vec<u8> {
    let mut child = Command::new("openssl")
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .current_dir(dir)
        .args(args.split_ascii_whitespace())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // Bearer credentials go only through stdin.
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = finish(child);
    assert!(out.status.success(), "OpenSSL failed");
    out.stdout
}

fn https_exchange(dir: &Path, addr: &str, request: &str) -> (u16, String, String) {
    let response = openssl(
        dir,
        &format!(
            "s_client -quiet -connect {addr} -tls1_3 -verify_return_error \
             -verify_hostname localhost -servername localhost -CAfile cert.pem"
        ),
        request,
    );
    let (head, text) = std::str::from_utf8(&response)
        .unwrap()
        .split_once("\r\n\r\n")
        .expect("missing HTTPS envelope");
    let status = head
        .strip_prefix("HTTP/1.1 ")
        .unwrap()
        .split_ascii_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    (status, head.to_owned(), text.to_owned())
}

fn https_config(f: &Fixture) -> (PathBuf, Value) {
    let dir = f.root.path();
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
    openssl(
        dir,
        "req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=localhost \
         -addext subjectAltName=DNS:localhost -keyout key.pem -out cert.pem",
        "",
    );
    let path = dir.join("https.json");
    let config = json!({
        "host":"localhost", "bind":"127.0.0.1",
        "cert_file":dir.join("cert.pem"), "key_file":dir.join("key.pem")
    });
    fs::write(&path, config.to_string()).unwrap();
    for file in ["cert.pem", "key.pem", "https.json"] {
        fs::set_permissions(dir.join(file), fs::Permissions::from_mode(0o600)).unwrap();
    }
    (path, config)
}

// Inspect the actual module identities and import table inside the archive.
// The same clean OTP environment will then run this exact file.
const CHECK_ARCHIVE: &str = r#"
    false = os:getenv("ERL_LIBS"),
    false = os:find_executable("elixir"),
    false = os:find_executable("mix"),
    non_existing = code:which('Elixir.Postgrex'),
    non_existing = code:which(elixir),
    {ok, Sections} = escript:extract("app.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    true = lists:keymember("aiv_entry.beam", 1, Files),
    Modules = [begin
        [Name] = filename:split(Name),
        true = lists:prefix("aiv", Name),
        ".beam" = filename:extension(Name),
        {ok, {Module, [{imports, Imports}, {atoms, Atoms}]}} =
            beam_lib:chunks(Bin, [imports, atoms]),
        Name = atom_to_list(Module) ++ ".beam",
        [] = [A || {_,A} <- Atoms,
              lists:prefix("Elixir.", atom_to_list(A)) orelse
              lists:member(A, [elixir, postgrex, db_connection])],
        {Module, Imports}
    end || {Name, Bin} <- Files],
    true = length(Modules) =:= map_size(maps:from_list(Modules)),
    Otp = code:root_dir() ++ "/",
    lists:foreach(fun({_, Imports}) ->
        lists:foreach(fun({M,_,_}) ->
            true = lists:keymember(M, 1, Modules) orelse
                case code:which(M) of
                    preloaded -> true;
                    Path when is_list(Path) -> lists:prefix(Otp, Path);
                    _ -> false
                end
        end, Imports)
    end, Modules),
    halt()."#;

fn native_bundle(f: &Fixture, project: &Path, config: &Path) -> Host {
    let root = f.root.path();
    let otp = aivlang::beam_command("erl", &[])
        .env_remove("ERL_LIBS")
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .args([
            "-no_dot_erlang",
            "-noshell",
            "-eval",
            r#"io:put_chars(filename:join(code:root_dir(), "bin")), halt()."#,
        ])
        .output()
        .unwrap();
    assert!(otp.status.success(), "OTP installation unavailable");
    let bin = PathBuf::from(String::from_utf8(otp.stdout).unwrap());
    assert!(bin.is_absolute() && bin.join("escript").is_file());
    // Keep the system's package-manager directories out of PATH. The OTP
    // shell launcher uses dirname to locate its own installation.
    let tools = root.join("tools");
    fs::create_dir(&tools).unwrap();
    std::os::unix::fs::symlink("/usr/bin/dirname", tools.join("dirname")).unwrap();
    let path = std::env::join_paths([bin, tools]).unwrap();
    let isolated = |program: &str| {
        let mut cmd = Command::new(program);
        cmd.env_clear()
            .env("PATH", &path)
            .env("HOME", root)
            .env("TMPDIR", root)
            .env("ERL_FLAGS", "+S 1:1 +A 1 -no_dot_erlang")
            .env("ERL_CRASH_DUMP_SECONDS", "0");
        cmd
    };
    // A previous Kit installation must not be needed or linked into the archive.
    let unused = root.join("unused");
    let ebin = unused.join("postgrex/ebin");
    fs::create_dir_all(&ebin).unwrap();
    fs::write(ebin.join("postgrex.app"), "invalid\n").unwrap();
    let out = root.join("bundle");
    let build = isolated(KIT)
        .env("ERL_LIBS", unused)
        .env("AIV_PRIVATE_TERMS", "none")
        .arg("bundle")
        .arg(project)
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "service bundle failed with only OTP available"
    );
    assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
    let dir = root.join("standalone");
    fs::create_dir(&dir).unwrap();
    fs::rename(out.join("app.escript"), dir.join("app.escript")).unwrap();
    let probe = isolated("erl")
        .current_dir(&dir)
        .args(["-noshell", "-eval", CHECK_ARCHIVE])
        .output()
        .unwrap();
    assert!(
        probe.status.success(),
        "expected a self-contained native BEAM archive"
    );
    let mut service = isolated("escript");
    service
        .current_dir(dir)
        .args(["app.escript", "--postgres", &f.ns, "--port", "0"])
        .env("AIV_DATABASE_URL", &f.db)
        .env("AIV_IDENTITY_FILE", root.join("directory"))
        .env("AIV_EDITORIAL_KEY", &f.key);
    serve_https(service, config)
}

fn start_https(f: &Fixture, project: &Path, config: &Path, bundled: bool) -> Host {
    if bundled {
        native_bundle(f, project, config)
    } else {
        serve_https(f.cli(project, "serve"), config)
    }
}

fn serve_https(mut command: Command, config: &Path) -> Host {
    let child = command
        .arg("--https")
        .arg(config)
        .env("AIV_TRACE", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut host = Host {
        child,
        address: String::new(),
    };
    let stdout = host.child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(BufReader::new(stdout).lines().next());
    });
    let line = rx
        .recv_timeout(Duration::from_secs(30))
        .unwrap()
        .expect("HTTPS service failed to start")
        .unwrap();
    let port: u16 = line
        .strip_prefix("https://localhost:")
        .unwrap()
        .strip_suffix('/')
        .unwrap()
        .parse()
        .unwrap();
    host.address = format!("127.0.0.1:{port}");
    host
}

fn no_http(address: &str, request: &str) {
    let mut socket =
        TcpStream::connect_timeout(&address.parse().unwrap(), Duration::from_secs(3)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    let start = Instant::now();
    socket.write_all(request.as_bytes()).unwrap();
    let mut bytes = vec![];
    if let Err(e) = socket.read_to_end(&mut bytes) {
        assert_eq!(e.kind(), std::io::ErrorKind::ConnectionReset);
    }
    assert!(!bytes.windows(5).any(|s| s == b"HTTP/"));
    if request.is_empty() {
        eprintln!(
            "Idle TLS handshake closed in {} ms",
            start.elapsed().as_millis()
        );
        assert!(
            start.elapsed() >= Duration::from_secs(4),
            "handshake closed immediately"
        );
    }
}

#[test]
fn https_requires_tls_exact_authority_and_one_bearer() {
    verify_https(false)
}

#[test]
fn bundled_https_works_without_external_libraries() {
    verify_https(true)
}

fn verify_https(bundled: bool) {
    let f = Fixture::new();
    let (project, _) = tasks(&f);
    let (config, _) = https_config(&f);
    let mut host = start_https(&f, &project, &config, bundled);
    let addr = &host.address;
    let host_header = format!("Host: {}\r\n", addr.replace("127.0.0.1", "localhost"));
    let owner = format!("Authorization: Bearer {}\r\n", f.owner);
    let member = format!("Authorization: Bearer {}\r\n", f.member);

    let send = |request: &str, expected: u16| {
        let (status, _, text) = https_exchange(f.root.path(), addr, request);
        assert_eq!(status, expected);
        serde_json::from_str::<Value>(&text).unwrap()
    };
    let get =
        |headers: &str, expected| send(&format!("GET {TASK} HTTP/1.1\r\n{headers}\r\n"), expected);
    let create = json!({"id":"create","version":0,
        "value":{"title":"Build shelves","status":"Open","effort":9,"notes":PRIVATE}})
    .to_string();
    let put = format!(
        "PUT {TASK} HTTP/1.1\r\n{host_header}{owner}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{create}",
        create.len()
    );
    assert!(send(&put, 200)["version"] == 1);
    assert!(get(&host_header, 403) == json!({"error":"denied"}));
    get(&format!("Host: {addr}\r\n{member}"), 400);
    get(&format!("Host: localhost\r\n{member}"), 400);
    get(
        &format!("{}{member}", host_header.to_ascii_uppercase()),
        400,
    );
    get(&member, 400);
    let duplicate = host_header.to_ascii_lowercase();
    get(&format!("{host_header}{duplicate}{member}"), 400);
    let duplicate = member.replace("Authorization", "authorization");
    get(&format!("{host_header}{owner}{duplicate}"), 400);
    get(&format!("{host_header}{member}{duplicate}"), 400);
    get(
        &format!(
            "{host_header}Authorization: Bearer {}, Bearer {}\r\n",
            f.owner, f.member
        ),
        403,
    );
    get(&format!("{host_header}{member}X-Other: x\r\n {owner}"), 400);
    get(
        &format!("{host_header}{member}X-Other: x\r\n\t{host_header}"),
        400,
    );

    // Exceed the acceptor count before checking that HTTPS still works.
    for _ in 0..17 {
        no_http(addr, &format!("GET {TASK} HTTP/1.1\r\n{host_header}\r\n"));
    }
    no_http(addr, "");
    // A completed handshake gets a separate, bounded HTTP read deadline.
    let start = Instant::now();
    send(&format!("GET {TASK} HTTP/1.1\r\n{host_header}"), 400);
    eprintln!(
        "Incomplete HTTPS request refused in {} ms",
        start.elapsed().as_millis()
    );
    assert!(start.elapsed() >= Duration::from_secs(4));
    assert!(
        get(&format!("{host_header}{member}"), 200)
            == json!({
                "key":"a","version":1,"value":{"title":"Build shelves","status":"Open","effort":9}
            })
    );
    let mut stderr = host.child.stderr.take().unwrap();
    drop(host);
    let mut log = vec![];
    stderr.read_to_end(&mut log).unwrap();
    f.assert_redacted(&log, "PRIVATE KEY", "Build shelves");
    assert!(!log.is_empty());
    for line in log.split(|&b| b == b'\n').filter(|line| !line.is_empty()) {
        assert!(serde_json::from_slice::<Value>(line).is_ok());
    }
}

#[test]
fn https_refuses_invalid_deployments_before_announcing_a_listener() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let (project, _) = tasks(&f);
    let (file, config) = https_config(&f);
    let dir = f.root.path();
    // Build once. Test the same packaged entry point used after Kit exec.
    assert!(
        aivlang::beam_command(KIT, &[])
            .arg("build")
            .arg(&project)
            .output()
            .unwrap()
            .status
            .success()
    );
    let refused = || {
        let service = aivlang::beam_command("escript", &[])
            .arg(project.join("build/task.escript"))
            .args(["--postgres", &f.ns, "--port", "0", "--https"])
            .arg(&file)
            .env("AIV_TRACE", "1")
            .env("AIV_DATABASE_URL", &f.db)
            .env("AIV_IDENTITY_FILE", dir.join("directory"))
            .env("AIV_EDITORIAL_KEY", &f.key)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let out = finish(service);
        assert_eq!(out.status.code(), Some(74));
        assert!(out.stdout.is_empty());
        f.assert_redacted(&out.stderr, "PRIVATE KEY", "secret-marker");
        assert!(out.stderr.starts_with(b"Aiv HTTPS unavailable."));
        assert_eq!(out.stderr.as_slice().lines().count(), 1);
    };

    for name in ["https.json", "cert.pem", "key.pem"] {
        let path = dir.join(name);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        refused();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    }
    let linked = dir.join("link.pem");
    symlink(dir.join("key.pem"), &linked).unwrap();
    for (field, invalid) in [
        ("key_file", json!(linked)),
        ("key_file", json!("key.pem")),
        ("cert_file", json!(dir.join("absent.pem"))),
        ("host", json!("localhost:443")),
        ("host", json!("*.localhost")),
        ("host", json!("other.test")),
        ("host", json!("localhost\r\nsecret-marker")),
        ("bind", json!("127.1")),
        ("bind", json!("localhost")),
        ("password", json!("secret-marker")),
    ] {
        let mut bad = config.clone();
        bad[field] = invalid;
        fs::write(&file, bad.to_string()).unwrap();
        refused();
    }
    let duplicate = format!(r#"{{"host":"localhost",{}"#, &config.to_string()[1..]);
    fs::write(&file, duplicate).unwrap();
    refused();

    fs::write(&file, config.to_string()).unwrap();
    fs::write(dir.join("key.pem"), "secret-marker").unwrap();
    refused();
    openssl(dir, "genrsa -out key.pem 2048", "");
    refused();
}
