//! An operator supplies the freeze digest separately. A calibration never
//! creates an approvable report, even when both input digests are present.
use super::{Case, Error, cases, fingerprint, policy};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

const SOURCES: [&str; 6] = [
    "aiv.toml",
    "contracts/access/document.aivf",
    "contracts/modules/document.aivf",
    "contracts/modules/domain.aivf",
    "src/domain.aivl",
    "src/document.aivl",
];

pub(super) struct Run {
    dir: PathBuf,
    pin: String,
    freeze: Value,
}

fn regular(path: &Path) -> Vec<u8> {
    assert!(path.symlink_metadata().unwrap().is_file());
    fs::read(path).unwrap()
}

fn namespace(target: &Value) -> Result<&str, Error> {
    let ns = target["namespace"].as_str().ok_or(Error::Invalid)?;
    if ns.len() != 28
        || !ns.starts_with("doc_")
        || !ns.as_bytes()[4..]
            .iter()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        || *target != json!({"namespace":ns,"project":"review","keys":["a","b","c"]})
    {
        return Err(Error::Mismatch);
    }
    Ok(ns)
}

fn evaluator() -> Value {
    let mut files = json!({});
    for path in [
        "tools/cli/tests/access_postgres.rs",
        "tools/cli/tests/observer/mod.rs",
        "tools/cli/tests/observer/target.rs",
        "tools/cli/tests/observer/policy.rs",
        "tools/cli/tests/observer/cases.rs",
        "tools/cli/tests/observer/binding.rs",
        "bench/observer/operator.escript",
        "bench/observer/indices.escript",
        "bench/observer/policy.json",
    ] {
        files[path] = fingerprint(&regular(&Path::new("../..").join(path))).into();
    }
    files
}

pub(super) fn copy_project(source: &Path, dest: &Path) -> Value {
    let mut files = json!({});
    for name in SOURCES {
        let bytes = regular(&source.join(name));
        files[name] = fingerprint(&bytes).into();
        fs::create_dir_all(dest.join(name).parent().unwrap()).unwrap();
        fs::write(dest.join(name), bytes).unwrap();
    }
    files
}

impl Run {
    pub(super) fn open(program: &str, input: &str) -> Option<Self> {
        let (dir, pin) = match (
            env::var_os("AIV_OBSERVER_RUN"),
            env::var_os("AIV_OBSERVER_PIN"),
        ) {
            (None, None) => return None,
            (Some(dir), Some(pin)) => (PathBuf::from(dir), pin.into_string().unwrap()),
            _ => panic!("verified observation needs both run and pin"),
        };
        assert!(
            dir.is_absolute()
                && !dir
                    .canonicalize()
                    .unwrap()
                    .starts_with(Path::new("../..").canonicalize().unwrap())
        );
        let bytes = regular(&dir.join("freeze.json"));
        assert_eq!(fingerprint(&bytes), pin, "unapproved freeze");
        let freeze = cases::decode(&bytes).expect("invalid operator freeze");
        assert!(freeze["format"] == 1 && program.len() == 64 && input.len() == 64);
        assert!(freeze["program"] == program && freeze["input"] == input);
        assert!(freeze["observer"] == evaluator(), "evaluator changed");
        policy::check(&freeze["policy"]).expect("unapproved policy");
        namespace(&freeze["target"]).expect("invalid review namespace");
        let evaluator = fingerprint(&regular(&env::current_exe().unwrap()));
        assert!(
            freeze["evaluator"] == evaluator
                && fingerprint(&regular(&dir.join("evaluator"))) == evaluator,
            "wrong observer executable"
        );
        Some(Self { dir, pin, freeze })
    }

    pub(super) fn prepare(&self, dest: &Path) -> (PathBuf, String, Vec<u8>) {
        let source = self.dir.join("candidate");
        assert_eq!(copy_project(&source, dest), self.freeze["sources"]);
        let manifest = |root: &Path| {
            fs::read_to_string(root.join("aiv.toml"))
                .unwrap()
                .parse::<toml::Table>()
                .unwrap()
        };
        let reference = Path::new("../../examples/review");
        assert!(
            manifest(dest) == manifest(reference),
            "changed review manifest"
        );
        assert!(
            regular(&dest.join("src/domain.aivl")) == regular(&reference.join("src/domain.aivl"))
        );
        let compiler = Path::new("../../bin/aivk").canonicalize().unwrap();
        assert_eq!(
            fingerprint(&regular(&compiler)),
            self.freeze["kit"],
            "wrong compiler"
        );
        let bytes = regular(&source.join("build/document.escript"));
        assert_eq!(fingerprint(&bytes), self.freeze["program"], "wrong service");
        (
            compiler,
            namespace(&self.freeze["target"]).unwrap().into(),
            bytes,
        )
    }

    pub(super) fn start(&self, cases: &[Case]) {
        assert!(!cases.is_empty() && cases.len() == self.freeze["cases"]);
        assert!(cases.iter().map(|c| c.steps.len()).sum::<usize>() == self.freeze["steps"]);
        let schedule: Vec<_> = cases.iter().map(cases::schedule).collect();
        assert!(
            schedule.iter().flatten().any(|e| e["kind"] == "commit"),
            "verified review needs a committed write"
        );
        assert!(
            schedule
                .iter()
                .flatten()
                .any(|e| e["kind"] == "reject" || e["kind"] == "denied"),
            "verified review needs a denial"
        );
        self.save(
            "started.json",
            &json!({"pin":self.pin,"evaluator":self.freeze["evaluator"],"schedule":schedule}),
        );
    }

    pub(super) fn verify_target(&self, ns: &str) {
        assert_eq!(namespace(&self.freeze["target"]).unwrap(), ns);
    }

    pub(super) fn bind(&self, report: &mut Value) {
        for name in ["kit", "program", "input", "policy", "target", "evaluator"] {
            assert!(
                report[name] == self.freeze[name],
                "observation outside freeze"
            );
        }
        report["started"] = fingerprint(&regular(&self.dir.join("started.json"))).into();
        report["format"] = json!(2);
        report["pin"] = json!(self.pin);
        report["authority"] = self.freeze["authority"].clone();
    }

    pub(super) fn save(&self, name: &str, value: &Value) {
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(self.dir.join(name))
            .expect("use a fresh operator run");
        file.write_all(&serde_json::to_vec(value).unwrap()).unwrap();
        file.sync_all().unwrap();
    }
}

#[test]
fn the_operator_anchors_a_single_review_namespace_and_key_set() {
    let ns = "doc_0123456789abcdef01234567";
    let target = json!({"namespace":ns,"project":"review","keys":["a","b","c"]});
    assert_eq!(namespace(&target), Ok(ns));
    for (field, value) in [
        ("namespace", json!("doc_other;")),
        ("project", json!("other")),
        ("keys", json!(["a", "b", "d"])),
    ] {
        let mut changed = target.clone();
        changed[field] = value;
        assert!(namespace(&changed).is_err());
    }
}
