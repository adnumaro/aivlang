//! Projects for a test, made from an example of the repository. Only the Kit writes
//! a form, so a test changes one through `aivk form`, as an author does.
use aiv_transition::form::{self, file, lower};
use std::{
    ffi::OsStr,
    fs,
    io::Read,
    ops::Deref,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::{TempDir, tempdir};
use toml::{Table, Value};

/// Copy one folder with everything in it, if it is there.
pub fn copy(from: &Path, to: &Path) {
    let Ok(entries) = fs::read_dir(from) else {
        return;
    };
    fs::create_dir_all(to).unwrap();
    for entry in entries {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        match entry.file_type().unwrap().is_dir() {
            true => copy(&entry.path(), &to),
            false => drop(fs::copy(entry.path(), to).unwrap()),
        }
    }
}

/// A root key in a file, as an operator has it. A command takes it as the path, in
/// `.env("AIV_KEY_FILE", &key)`. As a text it is the 64 digits, for a test that looks for them. The
/// file goes with it.
pub struct RootKey {
    _folder: TempDir,
    path: PathBuf,
    namespace: String,
    digits: String,
}

impl RootKey {
    pub fn new(namespace: &str) -> Self {
        let mut bytes = [0; 32];
        fs::File::open("/dev/urandom").unwrap().read_exact(&mut bytes).unwrap();
        let digits: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        Self::of(namespace, &digits)
    }

    /// The same with digits that the test chooses.
    pub fn of(namespace: &str, digits: &str) -> Self {
        let folder = tempdir().unwrap();
        let path = folder.path().join("root.key");
        let key = Self { _folder: folder, path, namespace: namespace.into(), digits: digits.into() };
        key.write(&key.line());
        key
    }

    /// Another key for the namespace, with this one in the second line, as `aivk migrate` wants them.
    pub fn next(&self) -> Self {
        let key = Self::new(&self.namespace);
        key.write(&(key.line() + &self.line()));
        key
    }

    /// Take the second line out, as the command says at its end.
    pub fn settle(&self) {
        self.write(&self.line());
    }

    pub fn path(&self) -> String {
        self.path.to_str().unwrap().to_owned()
    }

    pub fn line(&self) -> String {
        format!("{} {}\n", self.namespace, self.digits)
    }

    /// Put another text into the file.
    pub fn write(&self, text: &str) {
        fs::write(&self.path, text).unwrap();
        #[cfg(unix)]
        fs::set_permissions(&self.path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    }
}

impl AsRef<OsStr> for RootKey {
    fn as_ref(&self) -> &OsStr {
        self.path.as_os_str()
    }
}

impl Deref for RootKey {
    type Target = str;
    fn deref(&self) -> &str {
        &self.digits
    }
}

/// Ask `ps` again and again while `work` runs, and count for each text the answers that have it. With
/// `e` an answer lists every program of this account with the variables with which it started.
#[cfg(unix)]
pub fn listed<T, const N: usize>(texts: [&str; N], work: impl FnOnce() -> T) -> (T, [usize; N]) {
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    /// Ends the questions also if `work` panics.
    struct Ended<'a>(&'a AtomicBool);
    impl Drop for Ended<'_> {
        fn drop(&mut self) {
            self.0.store(true, SeqCst);
        }
    }
    let ended = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let asked = scope.spawn(|| {
            let mut seen = [0; N];
            while !ended.load(SeqCst) {
                let out = Command::new("ps").args(["axeww", "-o", "command"]).output().unwrap();
                let list = String::from_utf8_lossy(&out.stdout);
                for (count, text) in seen.iter_mut().zip(texts) {
                    *count += usize::from(list.contains(text));
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            seen
        });
        let done = {
            let _ended = Ended(&ended);
            work()
        };
        (done, asked.join().unwrap())
    })
}

/// An example with its sources and contracts, and without its recorded replies.
pub fn example(name: &str) -> TempDir {
    let dir = tempdir().unwrap();
    place(name, dir.path());
    dir
}

/// The same in a folder that the test chooses.
pub fn place(name: &str, to: &Path) {
    let places = ["../../examples", "tests/fixtures"].map(|folder| Path::new(folder).join(name));
    let from = places.into_iter().find(|from| from.is_dir()).expect("an example or a fixture");
    fs::create_dir_all(to).unwrap();
    for folder in ["src", "contracts", "static"] {
        copy(&from.join(folder), &to.join(folder));
    }
    fs::copy(from.join("aiv.toml"), to.join("aiv.toml")).unwrap();
}

/// A private deployment file for `--https` with a certificate for localhost, which stands beside
/// it as cert.pem.
#[cfg(unix)]
pub fn certificate(folder: &Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    // A host follows no symbolic link to a private file.
    let folder = folder.canonicalize().unwrap();
    let file = |name: &str| folder.join(name);
    let made = Command::new("openssl")
        .args(["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1"])
        .args(["-nodes", "-days", "2", "-subj", "/CN=localhost"])
        .args(["-addext", "subjectAltName=DNS:localhost", "-keyout"])
        .arg(file("key.pem"))
        .arg("-out")
        .arg(file("cert.pem"))
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    let config = format!(
        "{{\"host\":\"localhost\",\"cert_file\":{:?},\"key_file\":{:?}}}",
        file("cert.pem"),
        file("key.pem")
    );
    fs::write(file("https.json"), config).unwrap();
    for name in ["key.pem", "cert.pem", "https.json"] {
        fs::set_permissions(file(name), fs::Permissions::from_mode(0o600)).unwrap();
    }
    file("https.json")
}

/// The two parts of the key in a file that `aivk contract key` wrote.
pub fn private(file: &str) -> String {
    let text = fs::read_to_string(file).unwrap();
    text.trim_end().rsplit(' ').next().unwrap().to_owned()
}

/// A signature over a text of the holder of `public`, made without the Kit: Ed25519 and then
/// SLH-DSA-SHA2-128s, each by its part of `private`. A forger can give parts of two keys.
#[track_caller]
pub fn signature(private: &str, public: &str, text: &str) -> Vec<u8> {
    let dir = tempdir().unwrap();
    let script = r#"#!/usr/bin/env escript
main([Private, Public, Text]) ->
    <<Ed:32/binary, Slh:64/binary>> = binary:decode_hex(list_to_binary(Private)),
    All = iolist_to_binary(["aiv/two-signatures/v1 ed25519+slh-dsa-sha2-128s ", Public, "\n", Text]),
    ok = file:write_file("signature", [crypto:sign(eddsa, none, All, [Ed, ed25519]),
        crypto:sign(slh_dsa_sha2_128s, none, All, Slh)]).
"#;
    fs::write(dir.path().join("sign.escript"), script).unwrap();
    let mut sign = Command::new("escript");
    sign.args(["sign.escript", private, public, text]);
    let out = sign.current_dir(dir.path()).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    fs::read(dir.path().join("signature")).unwrap()
}

/// A PATH whose OTP does not know SLH-DSA, as one with an OpenSSL before 3.5. Each script of
/// the Kit runs there under a name of the algorithm that no OTP has.
#[cfg(unix)]
pub fn older_otp(folder: &Path) -> String {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var("PATH").unwrap();
    let mut all = std::env::split_paths(&path).map(|dir| dir.join("escript"));
    let real = all.find(|file| file.is_file()).unwrap();
    let older = folder.join("older");
    fs::create_dir(&older).unwrap();
    let script = format!(
        "#!/bin/sh\nsed s/slh_dsa_sha2_128s/slh_dsa_missing/ \"$1\" > older.escript\nshift\nexec {real:?} older.escript \"$@\"\n"
    );
    fs::write(older.join("escript"), script).unwrap();
    fs::set_permissions(older.join("escript"), fs::Permissions::from_mode(0o755)).unwrap();
    format!("{}:{path}", older.display())
}

/// Fill fields of a form. No value makes no command.
#[track_caller]
pub fn fill(kit: &str, root: &Path, form: &str, values: &[&str]) {
    if values.is_empty() {
        return;
    }
    let mut kit = Command::new(kit);
    kit.args(["form", form]).args(values);
    let out = kit.arg("--project").arg(root).output().unwrap();
    assert!(out.status.success(), "{form} {values:?} {out:?}");
}

/// Run one command as a lesson or a message of the Kit writes it, in the project.
#[track_caller]
pub fn command(kit: &str, root: &Path, line: &str) {
    let folder = Path::new(kit).parent().unwrap();
    let out = Command::new("sh")
        .args(["-ec", line])
        .current_dir(root)
        .env("PATH", format!("{}:/usr/bin:/bin", folder.display()))
        .output()
        .unwrap();
    assert!(out.status.success(), "{line} {out:?}");
}

/// Change the text of one file. It has to be there.
#[track_caller]
pub fn edit(root: &Path, file: &str, from: &str, to: &str) {
    let text = fs::read_to_string(root.join(file)).unwrap();
    let changed = text.replacen(from, to, 1);
    assert_ne!(changed, text, "{file} · {from}");
    fs::write(root.join(file), changed).unwrap();
}

/// Each form of a project by the name that a command takes, as outbound/shop.
pub fn forms(root: &Path) -> Vec<String> {
    fn walk(folder: &Path, name: &str, found: &mut Vec<String>) {
        for entry in fs::read_dir(folder).into_iter().flatten() {
            let entry = entry.unwrap();
            let own = entry.file_name().into_string().unwrap();
            let whole = format!("{name}{own}");
            match entry.file_type().unwrap().is_dir() {
                true => walk(&entry.path(), &format!("{whole}/"), found),
                false => found.extend(whole.strip_suffix(".aivf").map(str::to_owned)),
            }
        }
    }
    let mut found = Vec::new();
    walk(&root.join("contracts"), "", &mut found);
    found.sort();
    found
}

/// The values of a form as the Kit lists them, a line for each.
#[track_caller]
pub fn listing(kit: &str, root: &Path, form: &str) -> String {
    let file = root.join(format!("contracts/{form}.aivf"));
    let out = Command::new(kit)
        .args(["form", "--file"])
        .arg(file)
        .output()
        .unwrap();
    assert!(out.status.success(), "{form} {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// Write a form anew from such a listing, after some of its text changed.
#[track_caller]
pub fn refill(kit: &str, root: &Path, form: &str, listing: &str) {
    fs::remove_file(root.join(format!("contracts/{form}.aivf"))).unwrap();
    fill(kit, root, form, &listing.lines().collect::<Vec<_>>());
}

/// Write one file of a project, and aiv.toml with the forms of its tables.
#[track_caller]
pub fn write(root: impl AsRef<Path>, file: &str, text: impl AsRef<str>) {
    let (root, text) = (root.as_ref(), text.as_ref());
    if file == "aiv.toml" {
        return modules(root, text);
    }
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Write a project from the tables that the Kit makes of its forms. A test can state
/// many projects by one text with a change, and the Kit still reads real forms: this
/// fills one for each contract in the text. aiv.toml gets the rest. The sources have to
/// be there, because a form has the name of the record that `main` decides about.
#[track_caller]
pub fn manifest(root: impl AsRef<Path>, text: impl AsRef<str>) {
    let (root, text) = (root.as_ref(), text.as_ref());
    offered(root, text).unwrap_or_else(|issue| panic!("{issue}\n{text}"));
}

/// The same for a text that a form can refuse. Then nobody can write the project, and
/// the issue is the one that `aivk form` shows.
#[track_caller]
pub fn offered(root: &Path, text: &str) -> Result<(), serde_json::Value> {
    for folder in ["access", "web", "queries", "collections", "records", "pages", "queue", "visible"] {
        let _ = fs::remove_dir_all(root.join("contracts").join(folder));
    }
    tried(root, text)
}

/// Write aiv.toml and the form of each module in the text. The other contracts that the
/// project has stay.
#[track_caller]
pub fn modules(root: impl AsRef<Path>, text: impl AsRef<str>) {
    let (root, text) = (root.as_ref(), text.as_ref());
    tried(root, text).unwrap_or_else(|issue| panic!("{issue}\n{text}"));
}

/// aiv.toml as somebody wrote it, without the tables of its modules.
fn rest(text: &str) -> String {
    let own = ["modules", "intent", "inputs", "external"];
    let mut inside = false;
    let kept = text.split_inclusive('\n').filter(|line| {
        if let Some(header) = line.trim_start().strip_prefix('[') {
            let name = header.trim_start_matches(['[', ' ', '"', '\'']);
            inside = own.iter().any(|own| {
                name.strip_prefix(own)
                    .is_some_and(|rest| rest.starts_with(['.', ']', ' ', '"', '\'']))
            });
        }
        !inside
    });
    kept.collect()
}

/// The same as `modules` for a text that a form can refuse.
#[track_caller]
pub fn tried(root: &Path, text: &str) -> Result<(), serde_json::Value> {
    let (config, forms, types) = split(root, text);
    let written = rest(text);
    let same = written.parse::<Table>().ok() == config.parse::<Table>().ok();
    let _ = fs::remove_file(root.join("aiv.toml"));
    fs::write(root.join("aiv.toml"), if same { written } else { config }).unwrap();
    let _ = fs::remove_dir_all(root.join("contracts/modules"));
    for (whole, values) in forms {
        let Some((kind, name)) = form::find(&whole) else {
            let message = format!("{whole} is no name of a form.");
            return Err(serde_json::json!({"code": "U013", "message": message}));
        };
        let mut sheet = file::Sheet::new(kind);
        for (own, value) in values {
            sheet.set(&own, &value).map_err(|problem| {
                let message = format!("{whole} · {own} · {}", problem.why);
                serde_json::json!({"code": problem.code, "message": message})
            })?;
        }
        let to = root.join(kind.place(name, file::AIVF));
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(to, file::write(name, &sheet)).unwrap();
    }
    for (whole, text) in types {
        fs::write(root.join(format!("contracts/{whole}.aivl")), text).unwrap();
    }
    Ok(())
}

/// aiv.toml with the tables of its forms, as the Kit reads them.
pub fn joined(root: &Path) -> String {
    let config = fs::read_to_string(root.join("aiv.toml")).unwrap();
    let forms = lower::Forms::read(root).unwrap();
    let tables = forms.tables().unwrap_or_else(|_| panic!("a form is open or wrong"));
    format!("{config}\n{}", toml::to_string(&tables).unwrap())
}

type Values = Vec<(String, String)>;

/// The texts of a list as a form has them.
fn words(value: &Value) -> String {
    let all = value.as_array().unwrap().iter();
    let all: Vec<_> = all.map(|one| one.as_str().unwrap()).collect();
    if all.is_empty() { "none".into() } else { all.join(", ") }
}

/// What each module may do, and what its functions are for.
fn owned(all: &mut Table) -> (Vec<(String, Values)>, Vec<(String, String)>) {
    let mut take = |name: &str| match all.remove(name) {
        Some(Value::Table(own)) => own,
        _ => Table::new(),
    };
    let (modules, intent) = (take("modules"), take("intent"));
    let (inputs, external) = (take("inputs"), take("external"));
    let (mut forms, mut types) = (Vec::new(), Vec::new());
    for (module, policy) in &modules {
        let policy = policy.as_table().unwrap();
        let mut values = Values::new();
        for (name, value) in policy.iter().filter(|(name, _)| *name != "effects") {
            values.push((name.clone(), words(value)));
        }
        if !policy.contains_key("exports") {
            values.push(("exports".into(), "none".into()));
        }
        // A form that says nothing about calls allows none, and so does this one. A test
        // whose module uses another one of the project says what it may call.
        let used = policy.get("imports").and_then(Value::as_array).into_iter().flatten();
        let mut used = used.filter_map(Value::as_str);
        // A form refuses any other name by itself.
        let used = used.find(|path| form::module(path) && !path.starts_with("aiv/"));
        if let (Some(used), None) = (used, policy.get("calls")) {
            panic!("[modules.{module}] imports {used}. Write its calls, as calls = [\"{used}.total\"], [\"any\"] or [].");
        }
        let grants = policy.get("grants").map(words).unwrap_or_default();
        if let Some(policy) = external.get("policy").filter(|_| grants.contains("External")) {
            values.push(("advisories".into(), policy.as_str().unwrap().into()));
        }
        for (function, own) in policy.get("effects").and_then(Value::as_table).into_iter().flatten() {
            values.push((format!("{function}.effects"), words(own)));
        }
        let own = |key: &str| {
            let (of, function) = key.rsplit_once('.').unwrap();
            (of == module).then(|| function.to_owned())
        };
        for (key, said) in &intent {
            let Some(function) = own(key) else { continue };
            for (name, value) in said.as_table().unwrap() {
                let text = match value {
                    Value::Table(params) => {
                        let one = |(name, text): (&String, &Value)| format!("{name} {text}");
                        params.iter().map(one).collect::<Vec<_>>().join(", ")
                    }
                    value => value.as_str().unwrap().to_owned(),
                };
                values.push((format!("{function}.{name}"), text));
            }
        }
        let given = inputs.iter().filter_map(|(key, fields)| {
            let start: String = own(key)?.split('_').map(|word| {
                let (first, rest) = word.split_at(1);
                first.to_uppercase() + rest
            }).collect();
            Some(format!("{start}Input({})\n", words(fields).replace(':', " ")))
        });
        let given: String = given.collect();
        if !given.is_empty() {
            types.push((format!("modules/{module}"), given));
        }
        forms.push((format!("modules/{module}"), values));
    }
    (forms, types)
}

fn split(root: &Path, text: &str) -> (String, Vec<(String, Values)>, Vec<(String, String)>) {
    let mut all: Table = text.parse().unwrap_or_else(|e| panic!("{e}\n{text}"));
    let mut forms = Vec::new();
    let mut take = |name: &str| all.remove(name).map(|own| own.as_table().unwrap().clone());
    let (access, web, queue) = (take("access"), take("web"), take("dispatch"));
    if let Some(service) = web.as_ref().and_then(|web| web.get("service")) {
        let queries = web.as_ref().and_then(|web| web.get("queries"));
        let names: Vec<_> = match queries {
            Some(Value::Table(own)) => own.keys().cloned().collect(),
            Some(own) => words(own).split(", ").map(str::to_owned).collect(),
            _ => Vec::new(),
        };
        let service = service.as_str().unwrap().to_owned();
        let exports = ["main".to_owned()].into_iter().chain(names);
        let exports: Vec<_> = exports.map(Value::from).collect();
        let imports = vec![Value::from("aiv/tx"), Value::from("domain")];
        // The module domain has types alone, so there is nothing to call.
        let none = || Value::Array(Vec::new());
        let own = Table::from_iter([
            ("calls".into(), none()),
            ("exports".into(), exports.into()),
            ("imports".into(), imports.into()),
        ]);
        let none = Table::from_iter([("calls".into(), none()), ("exports".into(), none())]);
        let modules = [(service.clone(), own.into()), ("domain".into(), none.into())];
        all.insert("entry".into(), service.into());
        all.insert("modules".into(), Table::from_iter(modules).into());
    }
    let (own, types) = owned(&mut all);
    forms.extend(own);
    let entry = all.get("entry").and_then(Value::as_str).unwrap_or("").to_owned();
    let record = |fields: &[&str]| {
        let source = fs::read_to_string(root.join(format!("src/{entry}.aivl")));
        let source = source.unwrap_or_else(|_| panic!("Write src/{entry}.aivl first."));
        // main can leave the type out. Then it is the record that has these fields.
        let own = named(&source, "main").filter(|own| own != "Result");
        form::text_of(&own.unwrap_or_else(|| holder(root, fields)))
    };
    // A service with roles starts in the module of its record.
    if access.is_some() {
        all.remove("entry");
    }
    // A name stands as it is, and the default of a field as a value.
    let pair = |table: &Value, names: bool| -> String {
        let one = |(name, value): (&String, &Value)| match value {
            Value::String(text) if names => format!("{name} {text}"),
            value => format!("{name} {value}"),
        };
        let all: Vec<_> = table.as_table().unwrap().iter().map(one).collect();
        if all.is_empty() { "none".into() } else { all.join(", ") }
    };
    if let Some(access) = access {
        let mut values = Values::new();
        for (name, value) in &access {
            match name.as_str() {
                "publish" => values.push(("publish.field".into(), value.as_str().unwrap().into())),
                "minimum" => values.push(("publish.minimum".into(), value.to_string())),
                "sql_plaintext" => values.push(("sql.plaintext".into(), words(value))),
                "member" | "editor" | "owner" => {
                    let fields = value.as_array().unwrap().iter();
                    let own = fields.map(|f| (f.as_str().unwrap().to_owned(), name.clone()));
                    values.extend(own);
                }
                "read" => {
                    let read = value.as_table().unwrap();
                    let plain = |(field, role): (&String, &Value)| {
                        let role = role.as_str().unwrap();
                        (field.clone(), role.trim_end_matches(" Exp").to_owned())
                    };
                    values.extend(read.iter().map(plain));
                    let exposed = read.iter().filter(|(_, role)| {
                        role.as_str().unwrap().ends_with(" Exp")
                    });
                    let exposed: Vec<_> = exposed.map(|(field, _)| field.as_str()).collect();
                    if !exposed.is_empty() {
                        values.push(("sql.plaintext".into(), exposed.join(", ")));
                    }
                }
                other => panic!("no access.{other}"),
            }
        }
        let fields = values.iter().map(|(name, _)| name.as_str());
        let fields: Vec<_> = fields.filter(|name| !name.contains('.')).collect();
        forms.push((format!("access/{}", record(&fields)), values));
    }
    if let Some(web) = web {
        let base = web["base"].as_str().unwrap().trim_start_matches('/').to_owned();
        let mut own = Values::new();
        let listed = |name: &str, key: &str| {
            let all = web.get(key).and_then(Value::as_array);
            all.is_some_and(|all| all.iter().any(|one| one.as_str() == Some(name)))
        };
        for (name, value) in &web {
            match name.as_str() {
                "base" | "service" | "documents" | "collaborate" => {}
                "collection" => own.push(("list".into(), value.to_string())),
                "owned" => own.push(("owned".into(), value.to_string())),
                "queries" => {
                    let operation = |query: &str| format!("{entry}.{query}");
                    // Names alone mean every field of the view that each one takes.
                    let all: Vec<_> = match value {
                        Value::Table(all) => {
                            all.iter().map(|(query, own)| (query.clone(), words(own))).collect()
                        }
                        names => {
                            let names = words(names);
                            let reads = |q: &str| (q.to_owned(), viewed(root, &operation(q)).join(", "));
                            names.split(", ").map(reads).collect()
                        }
                    };
                    for (query, reads) in all {
                        let values = vec![("operation".into(), operation(&query)), ("reads".into(), reads)];
                        forms.push((format!("queries/{query}"), values));
                    }
                }
                "post" => {
                    for (query, operation) in value.as_table().unwrap() {
                        let operation = operation.as_str().unwrap();
                        let reads = viewed(root, operation).join(", ");
                        let values = vec![("operation".into(), operation.into()), ("reads".into(), reads)];
                        forms.push((format!("queries/{query}"), values));
                    }
                }
                "collections" => {
                    for (list, about) in value.as_table().unwrap() {
                        let mut values = Values::new();
                        for (name, value) in about.as_table().unwrap() {
                            let text = match value {
                                Value::Table(_) => pair(value, name != "defaults"),
                                Value::String(text) => text.clone(),
                                value => value.to_string(),
                            };
                            values.push((name.clone(), text));
                        }
                        for (key, field) in [("documents", "document"), ("collaborate", "rooms")] {
                            values.push((field.into(), listed(list, key).to_string()));
                        }
                        forms.push((format!("collections/{list}"), values));
                    }
                }
                "records" => {
                    for (own, about) in value.as_table().unwrap() {
                        let mut values = Values::new();
                        for (name, value) in about.as_table().unwrap() {
                            let text = match value {
                                Value::Table(_) => pair(value, name != "defaults"),
                                Value::Array(_) => words(value),
                                Value::String(text) => text.clone(),
                                value => value.to_string(),
                            };
                            values.push((name.clone(), text));
                        }
                        forms.push((format!("records/{own}"), values));
                    }
                }
                other => panic!("no web.{other}"),
            }
        }
        if own.is_empty() {
            own.push(("list".into(), "false".into()));
        }
        forms.push((format!("web/{base}"), own));
    }
    assert!(queue.is_none(), "Fill the form of the queue with `fill`.");
    if let Some(Value::Table(visible)) = all.remove("visible") {
        for (table, columns) in visible {
            let columns: Vec<_> = columns.as_str().unwrap().split(' ').collect();
            let values = vec![("columns".into(), columns.join(", "))];
            forms.push((format!("visible/{table}"), values));
        }
    }
    (toml::to_string(&all).unwrap(), forms, types)
}

/// The type in the header of a function: of the proposal in main, or of the view.
fn named(source: &str, function: &str) -> Option<String> {
    let header = source.lines().find(|line| {
        line.strip_prefix(function).is_some_and(|rest| rest.starts_with([' ', '!']))
    })?;
    let header = header.split(" =").next()?;
    let mut words = header.split(' ').skip(1);
    let word = words.find(|word| {
        word.starts_with(|c: char| c.is_ascii_uppercase()) && !["String", "Int", "Bool"].contains(word)
    })?;
    Some(word.rsplit('.').next()?.to_owned())
}

/// Everything that the sources of a project say.
fn sources(root: &Path) -> String {
    let files = fs::read_dir(root.join("src")).unwrap();
    let texts = files.filter_map(|file| fs::read_to_string(file.unwrap().path()).ok());
    texts.collect::<Vec<_>>().join("\n")
}

/// The one record that has all of these fields.
fn holder(root: &Path, fields: &[&str]) -> String {
    let all = sources(root);
    let names = all.lines().filter_map(|line| line.split_once('('));
    let names = names.map(|(name, _)| name);
    let names = names.filter(|name| name.starts_with(|c: char| c.is_ascii_uppercase()));
    let mut names = names.filter(|name| {
        !name.contains([' ', '='])
            && fields.iter().all(|field| labels(&all, name).iter().any(|own| own == field))
    });
    let first = names.next().expect("a record with these fields").to_owned();
    assert!(names.next().is_none(), "Several records have {fields:?}.");
    first
}

/// The fields of the view that an operation takes.
fn viewed(root: &Path, operation: &str) -> Vec<String> {
    let (module, function) = operation.split_once('.').unwrap();
    let source = fs::read_to_string(root.join(format!("src/{module}.aivl"))).unwrap();
    // An operation that is not there reads nothing that matters.
    let Some(view) = named(&source, function) else {
        return vec!["title".into()];
    };
    let fields = labels(&sources(root), &view);
    assert!(!fields.is_empty(), "no record {view}");
    fields
}

/// The names of the fields of a record.
fn labels(all: &str, name: &str) -> Vec<String> {
    let start = format!("{name}(");
    let Some(own) = all.lines().find_map(|line| line.strip_prefix(&start)) else {
        return Vec::new();
    };
    let (mut depth, mut fields, mut word) = (0, Vec::new(), String::new());
    for c in own.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => break,
            ')' => depth -= 1,
            ',' if depth == 0 => fields.push(std::mem::take(&mut word)),
            _ => {}
        }
        if depth == 0 && c != ',' {
            word.push(c);
        }
    }
    fields.push(word);
    let first = |field: &String| field.trim().split(' ').next().unwrap().to_owned();
    fields.iter().map(first).collect()
}

/// The pages of the service `tasks` with a form to rename a task, one to add notes and a button
/// to finish it, and a search that changes nothing.
#[track_caller]
pub fn acting(kit: &str, root: &Path) {
    let texts = [
        ("asks", "Act = Rename(key task.Key, title String) | Finish(key task.Key, status Status) | Note(key task.Key, notes Result(String, Nil)) | Find(name String)\n"),
        ("sitemap", "Page = Home | Tasks(after Result(String, Nil)) | One(key task.Key) | Other(key task.Key)\n"),
        ("site", r#"view page!Read<task> = case page
  Home -> Ok(frame("Desk", html.form(Find(_), finding)))
  Tasks(after) -> after |> task.list tasks Ok
  One(key) -> case task.get(key)
    Ok(found) -> found |> one Ok
    Error(Nil) -> Error(Nil)
  Other(key) -> case task.get(key)
    Ok(_) -> Ok(frame("Other", html.button(Finish(key: task.key("b"), status: Done), "Finish")))
    Error(Nil) -> Error(Nil)
tasks page task.Listed = frame("Tasks", map(page.items, row))
row found task.Found = [html.id(found.key), html.text(found.value.title), html.button(Finish(key: found.key, status: Done), "Finish")] |> html.div
one found task.Found =
  version = found.version
  notes = noted(found.value.notes)
  found.value.title, [html.p(f"Version $version:d, $notes"), html.form(Rename(key: found.key, title: found.value.title), renaming), html.form(Note(key: found.key, notes: Error(Nil)), noting), html.button(Finish(key: found.key, status: Done), "Finish")] |> frame
noted notes = case notes
  Ok(text) -> text
  Error(Nil) -> "notes hidden"
renaming _ title = [ui.input(title, "Title", []), html.submit("Rename")]
noting _ notes = [ui.textarea(notes, "Notes", []), html.submit("Save")]
finding name = [ui.input(name, "Name", []), html.submit("Go")]
done act key page = case act
  Rename(title:, ..) -> html.done(One(task.key(key)), "Now it is " <> title <> ".")
  Finish(..) -> html.done(page, "Finished.")
  Note(..) -> html.done(One(task.key(key)), "Noted.")
  Find(name) -> html.go(One(task.key(name)))
refused act why page = case why
  Ok("taken") -> html.wrong("title", "This title is taken.")
  Ok(_) -> html.refused(place(page) <> " cannot change now.")
  Error(Nil) -> html.refused(named(act) <> " is not allowed.")
named act = case act
  Rename(..) -> "Renaming"
  _ -> "That"
place page = case page
  One(_) -> "This task"
  _ -> "Nothing here"
say trouble page = case trouble
  Empty -> "Fill this in."
  NoNumber -> "Write a whole number."
  NoDay -> "Write a day."
  NoChoice -> "Choose one."
  Stale -> "Somebody changed it. Here it is as it is now."
  SentBefore -> place(page) <> " has this form already."
  Unknown -> "Nobody knows whether that was saved."
lost = frame("Nothing here", [])
enter page = frame(place(page) <> " needs a key", html.sign_in("This key is not known.", signing))
signing token = [ui.password(token, "Your key", []), html.submit("Sign in")]
sorry = frame("Later", [])
frame title parts = Html(lang: "en", title, head: [], before: [], main: [html.h1(title), ..parts], after: [])
"#),
    ];
    for (name, text) in texts {
        fs::write(root.join(format!("src/{name}.aivl")), text).unwrap();
    }
    fill(kit, root, "web/tasks", &["list=true"]);
    // The rule refuses one title, and a finished task is closed.
    edit(root, "src/task.aivl", "old.status == Open && next == Task(..old, status: Done)", "old.status == Open");
    edit(root, "src/task.aivl", "  !allowed ->", "  prior != Error(Nil) && next.title == \"taken\" -> Reject(\"taken\")\n  !allowed ->");
    fill(kit, root, "modules/asks", &["exports=none", "imports=aiv/store/task,domain"]);
    fill(kit, root, "modules/sitemap", &["exports=none", "imports=aiv/store/task"]);
    fill(kit, root, "modules/site", &["exports=view,done,refused,say,lost,enter,sorry", "imports=aiv/html,asks,domain,sitemap", "grants=Read<task>", "calls=none"]);
    let pages = ["view=site.view", "missing=site.lost", "sign_in=site.enter", "failed=site.sorry", "Home.path=/", "Tasks.path=/desk/", "Tasks.state=after none", "One.path=/desk/{key}/", "Other.path=/other/{key}/"];
    fill(kit, root, "pages/sitemap", &pages);
    fill(kit, root, "acts/asks", &["done=site.done", "refused=site.refused", "say=site.say", "Rename.does=task.change", "Finish.does=task.change", "Note.does=task.change"]);
}

/// Both forms of a session on every page of `acting`, also on the one that asks for a key.
#[track_caller]
pub fn doors(root: &Path) {
    edit(root, "src/site.aivl", "[html.h1(title), ..parts]", "[html.h1(title), html.sign_in(\"This key is not known.\", signing), html.sign_out(\"Leave\"), ..parts]");
    edit(root, "src/site.aivl", "\" needs a key\", html.sign_in(\"This key is not known.\", signing))", "\" needs a key\", [])");
}

/// The same service, where each person may add two tasks, with a form for it on the first page.
#[track_caller]
pub fn adding(kit: &str, root: &Path) {
    acting(kit, root);
    edit(root, "src/asks.aivl", " | Find(", " | Add(title String, status Status, effort Int, notes String) | Find(");
    edit(root, "src/site.aivl", "\"Desk\", html.form(Find(_), finding)", "\"Desk\", [html.form(Find(_), finding), html.form(Add(title: _, status: Open, effort: 3, notes: \"Mine\"), adding)]");
    edit(root, "src/site.aivl", "finding name =", "adding title _ _ _ = [ui.input(title, \"Title\", []), html.submit(\"Add\")]\nfinding name =");
    edit(root, "src/site.aivl", "  Find(name) ->", "  Add(..) -> html.done(One(task.key(key)), \"Added.\")\n  Find(name) ->");
    fill(kit, root, "web/tasks", &["owned=2"]);
    fill(kit, root, "acts/asks", &["Add.does=task.create"]);
}

/// The names and values that a browser sends for the form of a page that asks this act, with
/// what somebody typed into some of its fields.
#[track_caller]
pub fn sending(page: &str, act: &str, typed: &[(&str, &str)]) -> String {
    let plain = |text: &str| text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&");
    let part = |tag: &str, name: &str| tag.split_once(&format!(" {name}=\"")).map(|(_, rest)| plain(rest.split('"').next().unwrap()));
    let asks = format!("name=\"Act\" value=\"{act} ");
    let form = page.split("<form").find(|form| form.contains(&asks)).unwrap_or_else(|| panic!("no form for {act}\n{page}"));
    let inputs = form.split("</form>").next().unwrap().split('<').filter(|tag| tag.starts_with("input") || tag.starts_with("textarea"));
    let mut body = String::new();
    for tag in inputs {
        let name = part(tag, "name").unwrap();
        let own = typed.iter().find(|(own, _)| *own == name).map(|(_, text)| (*text).to_owned());
        let text = own.or_else(|| part(tag, "value")).or_else(|| Some(plain(tag.split_once('>')?.1))).unwrap_or_default();
        let quoted: String = text.bytes().map(|byte| match byte { b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' => (byte as char).to_string(), byte => format!("%{byte:02X}") }).collect();
        body += &format!("{}{name}={quoted}", if body.is_empty() { "" } else { "&" });
    }
    body
}

/// The pages of `desk` with a title that everybody reads, and a front page that says whether
/// somebody has signed in.
#[track_caller]
pub fn public(kit: &str, root: &Path) {
    desk(kit, root);
    let site = "src/site.aivl";
    edit(root, site, "view page!Read<task>", "view page!Person,Read<task>");
    edit(root, site, "frame(\"Desk\", [])", "frame(\"Desk\", [who()])");
    let who = "who!Person = case person.signed_in()\n  True -> html.p(\"Signed in\")\n  False -> html.p(\"A visitor\")\n";
    edit(root, site, "lost = frame(\"Nothing here\", [])", &format!("{who}lost!Person = frame(\"Nothing here\", [who()])"));
    fill(kit, root, "modules/site", &["imports+=aiv/person", "grants+=Person"]);
    fill(kit, root, "access/task", &["title=public"]);
}

/// The same with drafts, which an editor publishes. Then everybody may read the title of a task, and
/// only somebody with a role on it what its state says.
#[track_caller]
pub fn published(kit: &str, root: &Path) {
    public(kit, root);
    for (file, from, to) in [
        ("src/domain.aivl", "Open | Done", "Draft | Published"),
        ("src/task.aivl", "next.status == Open", "next.status == Draft"),
        ("src/task.aivl", "old.status == Open && next == Task(..old, status: Done)", "next.title == old.title"),
        ("src/task.aivl", "task.status == Done", "task.status == Published"),
    ] {
        edit(root, file, from, to);
    }
    fill(kit, root, "access/task", &["publish.field=status", "publish.minimum=1"]);
    // This view decides itself what it reads for whom.
    let own = "case person.signed_in() || after == Ok(\"all\")\n    True -> after |> task.list tasks Ok\n    False -> Ok(frame(\"Tasks\", []))";
    edit(root, "src/site.aivl", "after |> task.list tasks Ok", own);
}

/// Give the service of the example `tasks` a page with its list and one for each task.
#[track_caller]
pub fn desk(kit: &str, root: &Path) {
    let view = r#"view page!Read<task> = case page
  Home -> Ok(frame("Desk", []))
  Tasks(after) -> after |> task.list tasks Ok
  One(key) -> case task.get(key)
    Ok(found) -> found |> one Ok
    Error(Nil) -> Error(Nil)
  Many(n) -> Ok(frame("Many", rows(n)))
tasks page task.Listed = "Tasks", [html.ul(map(page.items, row)), more(page.next)] |> frame
more next = case next
  Ok(key) -> html.p(html.a(Tasks(Ok(key)), "More"))
  Error(Nil) -> html.p("No more")
row found task.Found = html.li(html.a(One(found.key), found.value.title))
one found task.Found =
  version = found.version
  frame(found.value.title, html.p(f"Version $version:d, " <> noted(found.value.notes)))
noted notes = case notes
  Ok(text) -> text
  Error(Nil) -> "notes hidden"
rows n =
  n > 0 -> [read(f"none$n:d"), ..rows(n - 1)]
  _ -> []
read text =
  key = task.key(text)
  case task.get(key)
    Ok(_) -> html.p(text)
    Error(Nil) -> html.p("none")
lost = frame("Nothing here", [])
enter _ = frame("Sign in", [])
sorry = frame("Later", [])
frame title parts = Html(lang: "en", title, head: [], before: [], main: [html.h1(title), ..parts], after: [])
"#;
    let pages = "Page = Home | Tasks(after Result(String, Nil)) | One(key task.Key) | Many(n Int)\n";
    fs::write(root.join("src/sitemap.aivl"), pages).unwrap();
    fs::write(root.join("src/site.aivl"), view).unwrap();
    fill(kit, root, "modules/sitemap", &["exports=none", "imports=aiv/store/task"]);
    fill(
        kit,
        root,
        "modules/site",
        &["exports=view,lost,enter,sorry", "imports=aiv/html,domain,sitemap", "grants=Read<task>", "calls=none"],
    );
    fill(kit, root, "web/tasks", &["list=true"]);
    fill(
        kit,
        root,
        "pages/sitemap",
        &[
            "view=site.view", "missing=site.lost", "sign_in=site.enter", "failed=site.sorry", "Home.path=/",
            "Tasks.path=/desk/", "Tasks.state=after none", "One.path=/desk/{key}/", "Many.path=/many/{n}/",
        ],
    );
}

/// The status, the head and the text of the main element of a page, for whoever has this token.
pub fn page(address: &str, token: &str, path: &str, headers: &str) -> (u16, String, String) {
    ask(address, token, "GET", path, headers, "")
}

/// The same for every kind of request.
pub fn ask(address: &str, token: &str, method: &str, path: &str, headers: &str, body: &str) -> (u16, String, String) {
    use std::io::{Read, Write};
    let mut socket = std::net::TcpStream::connect(address).unwrap();
    // An act and the page after it can both wait for a database that does not answer.
    socket.set_read_timeout(Some(std::time::Duration::from_secs(20))).unwrap();
    let bearer = match token {
        "" => String::new(),
        token => format!("Authorization: Bearer {token}\r\n"),
    };
    let size = if body.is_empty() { String::new() } else { format!("Content-Length: {}\r\n", body.len()) };
    write!(socket, "{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n{bearer}{headers}{size}\r\n{body}").unwrap();
    let mut answer = String::new();
    socket.read_to_string(&mut answer).unwrap();
    assert!(token.is_empty() || !answer.contains(token));
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    let code = head.split(' ').nth(1).unwrap().parse().unwrap();
    let main = body.split_once("<main>").and_then(|(_, rest)| rest.split_once("</main>"));
    (code, head.to_owned(), main.map_or(body, |(main, _)| main).to_owned())
}

/// One header of an answer.
#[track_caller]
pub fn header<'a>(head: &'a str, name: &str) -> &'a str {
    let found = head.lines().find_map(|line| line.strip_prefix(&format!("{name}: ")));
    found.unwrap_or_else(|| panic!("no {name}\n{head}"))
}

/// Only the three PostgreSQL service fixtures opt in. Ordinary Cargo runs,
/// deployment tools and tests of the compiler itself use the system escript.
pub fn reuse_compiler(command: &mut Command) {
    if let Some(dir) = std::env::var_os("AIV_TEST_BEAM_DIR") {
        let path = std::env::var_os("PATH").unwrap();
        let dirs = std::iter::once(std::path::PathBuf::from(dir)).chain(std::env::split_paths(&path));
        command.env("PATH", std::env::join_paths(dirs).unwrap());
    }
}
