//! A tree can never vouch for itself: whoever writes a contract could also
//! write its seal. So an approval and a recording carry a signature, and the
//! keys that count come from the environment of whoever runs a command, never
//! from the project. The Kit sees a name and a key. It does not matter whether
//! a person or another agent holds it, as long as the author cannot reach it.
use crate::{Diagnostic, MANIFEST, infra::identifier};
use aiv_transition::{
    show::{self, Message, Name},
    shown,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
};

pub const FILE: &str = "AIV_TRUST_FILE";
const SIGNER: &str = include_str!("../../../../runtime/beam/sign.escript");

/// The trust file or a key of this environment cannot be used.
pub fn wrong(why: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("U020", why)
}

/// No approval, or not enough of them, that counts in this environment.
pub fn nobody(why: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("U011", why)
}

/// The project is not as it was read before.
pub fn moved(why: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("U022", why)
}

/// A recording that no trusted recorder signed.
pub fn unrecorded(why: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("U023", why)
}

/// What the environment trusts: one project, and who may approve and record.
pub struct Trust {
    /// Where it was read, for a reader who asks whose word counts here.
    pub file: PathBuf,
    project: String,
    approvers: BTreeMap<String, String>,
    recorders: BTreeMap<String, String>,
    pub approvals: usize,
}

#[derive(Clone, Copy)]
pub enum Role {
    Approver,
    Recorder,
}

pub struct Key {
    pub name: String,
    private: String,
}

fn hex(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The widest folder around a project that says it belongs together: the
/// outermost repository, or the project itself when it lies in none. An author
/// can make a repository inside it, and that must not bring the line closer.
fn reach(root: &Path) -> Result<PathBuf, Diagnostic> {
    let root = root.canonicalize()?;
    let repositories = root.ancestors().filter(|dir| dir.join(".git").exists());
    Ok(repositories.last().unwrap_or(&root).into())
}

/// Whether only this account and the one of the system can put another file in the place
/// of this one. Whoever can write a folder can rename what lies in it, except where the
/// folder keeps each file for its owner, as /tmp does.
#[cfg(unix)]
fn alone(file: &Path) -> Result<bool, Diagnostic> {
    use std::os::unix::fs::MetadataExt;
    let own = tempfile::tempfile()?.metadata()?.uid();
    for (n, place) in file.ancestors().enumerate() {
        let meta = place.metadata()?;
        let shared = n > 0 && meta.mode() & 0o022 != 0 && meta.mode() & 0o1000 == 0;
        if shared || ![0, own].contains(&meta.uid()) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// A regular file under one name, outside the repository of the project.
/// `forbidden` are the mode bits that would let somebody else read or change
/// it. Nothing here can tell who runs as the same account.
fn outside(root: &Path, file: &Path, forbidden: u32) -> Result<PathBuf, Diagnostic> {
    let refuse = |why: &str| wrong(format!("The key material is not usable · {why}"));
    let meta = file
        .symlink_metadata()
        .map_err(|_| refuse("The file does not exist or cannot be read."))?;
    if !meta.is_file() {
        return Err(refuse("Expected a regular file."));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if meta.permissions().mode() & forbidden != 0 {
            return Err(refuse("Other accounts can reach the file."));
        }
        // The other name may lie in the project.
        if meta.nlink() > 1 {
            return Err(refuse("The file has a second name, a hard link."));
        }
    }
    let file = file.canonicalize()?;
    if file.starts_with(reach(root)?) {
        return Err(refuse(
            "It lies inside the project or its repository, where an author can write.",
        ));
    }
    // A worktree lies beside the main checkout, and the same author writes in both.
    let homes = crate::terms::homes(root, &mut BTreeSet::new());
    let homes = homes.map_err(|_| refuse("Nobody can say which folders belong to the repository of the project. Repair its .git."))?;
    if homes.iter().any(|home| file.starts_with(home)) {
        return Err(refuse(
            "It lies in another checkout of the repository of the project, where an author can write.",
        ));
    }
    #[cfg(unix)]
    if !alone(&file)? {
        return Err(refuse(
            "Another account owns the file or a folder on its way, or can write in one, so it can put another file there.",
        ));
    }
    Ok(file)
}

impl Trust {
    /// The trust of this environment. None when it names none.
    pub fn here(root: &Path) -> Result<Option<Self>, Diagnostic> {
        let Some(path) = std::env::var_os(FILE) else {
            return Ok(None);
        };
        // Somebody meant to name one, so this is no environment without trust.
        if path.is_empty() {
            return Err(wrong(format!(
                "{FILE} is set and empty. Name the trust file, or do not set it."
            )));
        }
        let path = PathBuf::from(path);
        if !path.is_absolute() {
            return Err(wrong(format!("{FILE} needs an absolute path.")));
        }
        let file = outside(root, &path, 0o022)?;
        let text = fs::read_to_string(&file)?;
        Self::parse(file, &text).map(Some)
    }

    fn parse(file: PathBuf, text: &str) -> Result<Self, Diagnostic> {
        let mut trust = Self {
            file,
            project: String::new(),
            approvers: BTreeMap::new(),
            recorders: BTreeMap::new(),
            approvals: 0,
        };
        for (i, line) in text.lines().enumerate().filter(|(_, l)| !l.is_empty()) {
            let words: Vec<_> = line.split(' ').collect();
            let fresh = match words[..] {
                ["project", name] if identifier(name) && trust.project.is_empty() => {
                    trust.project = name.into();
                    true
                }
                ["approvals", count] if trust.approvals == 0 => {
                    trust.approvals = count.parse().unwrap_or(0);
                    trust.approvals > 0
                }
                ["approver", name, key] if identifier(name) && hex(key) => {
                    // One key under two names would be two approvals of one.
                    !trust.approvers.values().any(|other| other == key)
                        && trust.approvers.insert(name.into(), key.into()).is_none()
                }
                ["recorder", name, key] if identifier(name) && hex(key) => {
                    trust.recorders.insert(name.into(), key.into()).is_none()
                }
                _ => false,
            };
            if !fresh {
                return Err(wrong(format!(
                    "The trust file is not usable · line {} · Write project NAME once, approver NAME KEY and recorder NAME KEY for each key, and approvals N when one is not enough. Use each name and each approver's key once.",
                    i + 1
                )));
            }
        }
        trust.approvals = trust.approvals.max(1);
        if trust.project.is_empty() || trust.approvals > trust.approvers.len() {
            return Err(wrong(
                "The trust file is not usable · It names the project and at least as many approvers as it asks for.",
            ));
        }
        Ok(trust)
    }

    fn keys(&self, role: Role) -> &BTreeMap<String, String> {
        match role {
            Role::Approver => &self.approvers,
            Role::Recorder => &self.recorders,
        }
    }

    /// A listed approver as a reader can tell it apart: the name, which any
    /// trust file can give to any key, and the start of the public key.
    pub fn approver(&self, name: &str) -> String {
        let key = self.approvers.get(name).map_or("", String::as_str);
        format!("{name} {}", &key[..key.len().min(16)])
    }

    /// The text that a recorder signs. The mark covers the call, the place, the
    /// time and the reply. The names keep it from serving another project or
    /// another contract.
    pub fn recording(&self, destination: &str, mark: &str) -> String {
        format!(
            "aiv/recording-signature/v2 {} {destination} {mark}",
            self.project
        )
    }

    /// The text that an approver signs. The seal's digest covers the name of
    /// the destination and its contracts, and the program's digest the code that
    /// uses them. The project keeps one approval from serving another.
    pub fn approval(&self, seal: &str, program: &str) -> String {
        format!("aiv/approval/v2 {} {seal} {program}", self.project)
    }

    /// The text that an approver signs for every form that is not of a service
    /// outside. It says nothing about the program.
    pub fn contracts(&self, seal: &str) -> String {
        format!("aiv/contracts-approval/v1 {} {seal}", self.project)
    }

    /// Sign with a key that this environment lists for the role, so a wrong key
    /// is found by its holder and not by a deployment.
    pub fn sign(&self, role: Role, key: &Key, message: &str) -> Result<String, Diagnostic> {
        let done = run(json!({"task":"sign","private":key.private,"message":message}))?;
        let (Some(public), Some(signature)) = (done["public"].as_str(), done["signature"].as_str())
        else {
            return Err(wrong("The key did not sign."));
        };
        if self.keys(role).get(&key.name).map(String::as_str) != Some(public) {
            return Err(wrong(
                "The trust of this environment does not list this key for this role under its name.",
            ));
        }
        Ok(signature.into())
    }

    /// Which signatures a listed key of the role made, in the given order.
    pub fn verify(
        &self,
        role: Role,
        signed: &[(String, String, String)],
    ) -> Result<Vec<bool>, Diagnostic> {
        let keys = self.keys(role);
        let known: Vec<_> = signed
            .iter()
            .filter(|(n, ..)| keys.contains_key(n))
            .collect();
        if known.is_empty() {
            return Ok(vec![false; signed.len()]);
        }
        let items: Vec<_> = known
            .iter()
            .map(|(n, m, s)| json!([keys[n], m, s]))
            .collect();
        let answer = run(json!({"task":"verify","items":items}))?;
        let mut good = answer
            .as_array()
            .into_iter()
            .flatten()
            .map(|yes| yes == true);
        Ok(signed
            .iter()
            .map(|(name, ..)| keys.contains_key(name) && good.next() == Some(true))
            .collect())
    }
}

impl Trust {
    /// What a key signed last for a destination of this project.
    pub fn memory(&self, key: &Path, destination: &str) -> PathBuf {
        let mut file = key.as_os_str().to_owned();
        file.push(format!(".{}.{destination}", self.project));
        file.into()
    }
}

impl Key {
    pub fn read(root: &Path, file: &Path) -> Result<Self, Diagnostic> {
        let text = fs::read_to_string(outside(root, file, 0o077)?)?;
        match text.trim_end().split(' ').collect::<Vec<_>>()[..] {
            ["aiv-key", name, private] if identifier(name) && hex(private) => Ok(Self {
                name: name.into(),
                private: private.into(),
            }),
            _ => Err(wrong(
                "The key material is not usable · Expected the file that aivk contract key wrote.",
            )),
        }
    }
}

/// Make a key pair. The private half goes to one new file that only its owner
/// reads. The public half is printed, for the trust file of an operator.
pub fn generate(name: &str, file: &Path) -> Result<(), Diagnostic> {
    if !identifier(name) {
        return Err(Diagnostic::project("U013", "Name the holder with one lowercase identifier."));
    }
    let folder = file
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    if folder
        .ancestors()
        .any(|dir| dir.join(MANIFEST).exists() || dir.join(".git").exists())
    {
        return Err(wrong(
            "Keep the private key outside every project and repository. Nothing was written.",
        ));
    }
    let pair = run(json!({"task":"generate"}))?;
    let (Some(public), Some(private)) = (pair["public"].as_str(), pair["private"].as_str()) else {
        return Err(wrong("No key was made."));
    };
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(file)
        .and_then(|mut out| writeln!(out, "aiv-key {name} {private}"))
        .map_err(|e| Diagnostic::project("IO02", format!("Could not create the key file · {e}")))?;
    show::whole(shown![
        "Created ",
        Name(&file.to_string_lossy()),
        " · Only its holder may read it."
    ]);
    show::whole(shown![
        "Public half, for the trust file of an operator: ",
        Name(name),
        " ",
        Name(public)
    ]);
    Ok(())
}

fn run(request: Value) -> Result<Value, Diagnostic> {
    let temp = tempfile::tempdir()?;
    fs::write(temp.path().join("sign.escript"), SIGNER)?;
    let mut child = aivlang::beam_command("escript", &[])
        .env_remove("ERL_LIBS")
        .env_remove("ERL_FLAGS")
        .arg("sign.escript")
        .current_dir(temp.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Diagnostic::project("B001", format!("Could not run escript. {e}")))?;
    // The pipe closes at the end of this statement, which ends the request.
    child
        .stdin
        .take()
        .expect("a pipe")
        .write_all(request.to_string().as_bytes())?;
    let out = child.wait_with_output()?;
    serde_json::from_slice(&out.stdout)
        .ok()
        .filter(|_| out.status.success())
        .ok_or_else(|| wrong("Erlang/OTP could not use Ed25519."))
}
