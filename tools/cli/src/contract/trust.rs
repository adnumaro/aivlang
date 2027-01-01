//! A tree can never vouch for itself: whoever writes a contract could also
//! write its seal. So an approval and a recording carry a signature, and the
//! keys that count come from the environment of whoever runs a command, never
//! from the project. The Kit sees a name and a key. It does not matter whether
//! a person or another agent holds it, as long as the author cannot reach it.
//!
//! A signature is two, one of Ed25519 and one of SLH-DSA-SHA2-128s, and it counts
//! if both hold. A large quantum computer breaks the first alone. A key has two
//! parts in the same way. Nobody reads the 7,920 bytes of a signature, so they lie
//! in a file of their own beside what is signed, and git says one line about them.
use super::seal::hex;
use crate::{Diagnostic, MANIFEST, infra::identifier};
use aiv_transition::{
    form::store::{SIG, open, own},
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
/// The digits of a public and of a private key, each with its two parts.
const PUBLIC: usize = 128;
const PRIVATE: usize = 192;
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

/// Signatures by the name in their file: an approver, or the recording that is signed.
pub type Signatures = BTreeMap<String, Vec<u8>>;

/// The file of a signature beside what it signs: contracts/project.alice.sig is the one of
/// alice under contracts/project.seal, and samples/shop.move.paid.sig the one of a recording.
pub fn sig(file: &str, name: &str) -> String {
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    format!("{stem}.{name}.{SIG}")
}

/// Every signature beside a file of the project.
pub fn signatures(root: &Path, file: &str) -> Result<Signatures, Diagnostic> {
    let (folder, _) = file.rsplit_once('/').unwrap_or_default();
    let (stem, _) = file.rsplit_once('.').unwrap_or_default();
    let path = own(root, folder)?;
    let mut found = Signatures::new();
    if !path.is_dir() {
        return Ok(found);
    }
    for entry in fs::read_dir(path)? {
        let entry = format!("{folder}/{}", entry?.file_name().to_string_lossy());
        let name = entry.strip_prefix(stem).and_then(|rest| rest.strip_prefix('.'));
        let name = name.and_then(|rest| rest.strip_suffix(SIG)?.strip_suffix('.'));
        if let Some(name) = name
            && let Some(bytes) = open(root, &entry)?
        {
            found.insert(name.into(), bytes);
        }
    }
    Ok(found)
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

/// Refuse a file that lies where an author of the project can write. `copied` takes a .git that names
/// a missing folder for a copy without its repository. An author can write such a .git too, and then
/// nobody hears of the other checkouts. So that is not for a file that says who may approve something.
pub fn apart(root: &Path, file: &Path, copied: bool, refuse: impl Fn(&str) -> Diagnostic) -> Result<(), Diagnostic> {
    if file.starts_with(reach(root)?) {
        return Err(refuse(
            "It lies inside the project or its repository, where an author can write.",
        ));
    }
    // A worktree lies beside the main checkout, and the same author writes in both.
    let homes = crate::terms::homes(root, &mut BTreeSet::new(), copied);
    let homes = homes.map_err(|_| refuse("Nobody can say which folders belong to the repository of the project. Repair its .git."))?;
    if homes.iter().any(|home| file.starts_with(home)) {
        return Err(refuse(
            "It lies in another checkout of the repository of the project, where an author can write.",
        ));
    }
    Ok(())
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
    apart(root, &file, false, refuse)?;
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
                ["approver", name, key] if identifier(name) && hex(key, PUBLIC) => {
                    // One key under two names would be two approvals of one. Half a
                    // key has no other holder either.
                    let half = PUBLIC / 2;
                    let shared = |other: &String| other[..half] == key[..half] || other[half..] == key[half..];
                    !trust.approvers.values().any(shared)
                        && trust.approvers.insert(name.into(), key.into()).is_none()
                }
                ["recorder", name, key] if identifier(name) && hex(key, PUBLIC) => {
                    trust.recorders.insert(name.into(), key.into()).is_none()
                }
                _ => false,
            };
            if !fresh {
                return Err(wrong(format!(
                    "The trust file is not usable · line {} · Write project NAME once, approver NAME KEY and recorder NAME KEY for each key, and approvals N when one is not enough. KEY is the last word that aivk contract key prints. Use each name and each approver's key once.",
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

    /// Whether this environment lists the key for the role, so a wrong key is found by
    /// its holder and not by a deployment.
    pub fn admit(&self, role: Role, key: &Key) -> Result<(), Diagnostic> {
        self.listed(role, key, &run(json!({"task":"public","private":key.private}))?)
    }

    fn listed(&self, role: Role, key: &Key, done: &Value) -> Result<(), Diagnostic> {
        match self.keys(role).get(&key.name) {
            Some(public) if done["public"] == **public => Ok(()),
            _ => Err(wrong(
                "The trust of this environment does not list this key for this role under its name.",
            )),
        }
    }

    /// Sign with a key that this environment lists for the role. If `old` is the signature of
    /// this text by this key, it stays, and git has nothing to compare.
    pub fn sign(&self, role: Role, key: &Key, message: &str, old: &[u8]) -> Result<Vec<u8>, Diagnostic> {
        let done = run(json!({"task":"sign","private":key.private,"message":message,"old":digits(old)}))?;
        self.listed(role, key, &done)?;
        let hex = done["signature"].as_str().unwrap_or_default().as_bytes();
        let byte = |two: &[u8]| u8::from_str_radix(std::str::from_utf8(two).ok()?, 16).ok();
        let signature: Option<Vec<u8>> = hex.chunks(2).map(byte).collect();
        let whole = signature.filter(|signature| !signature.is_empty());
        whole.ok_or_else(|| wrong("The key did not sign."))
    }

    /// What holds of each signature by a listed key of the role, in the given order.
    pub fn verify(
        &self,
        role: Role,
        signed: &[(&str, &str, &[u8])],
    ) -> Result<Vec<Held>, Diagnostic> {
        let keys = self.keys(role);
        let known: Vec<_> = signed.iter().filter(|(name, ..)| keys.contains_key(*name)).collect();
        if known.is_empty() {
            return Ok(vec![Held::default(); signed.len()]);
        }
        let items = known.iter().map(|(name, text, by)| json!([keys[*name], text, digits(by)]));
        let answer = run(json!({"task":"verify","items":items.collect::<Vec<_>>()}))?;
        let answer = serde_json::from_value::<Vec<Held>>(answer).unwrap_or_default();
        let mut answer = answer.into_iter();
        let one = |(name, ..): &(&str, _, _)| keys.contains_key(*name).then(|| answer.next()).flatten();
        Ok(signed.iter().map(one).map(Option::unwrap_or_default).collect())
    }

    /// The listed approvers who signed this text, each with its key. Then what a reader has to
    /// know if they are too few: somebody has half a signature, or nobody has a file beside
    /// the seal, which happens when it did not go where the seal went.
    pub fn approvers(&self, seal: &str, text: &str, by: &Signatures) -> Result<(Vec<String>, String), Diagnostic> {
        let signed: Vec<_> = by.iter().map(|(name, by)| (name.as_str(), text, &by[..])).collect();
        let (mut whole, mut lacks) = (Vec::new(), String::new());
        for ((name, ..), held) in signed.iter().zip(self.verify(Role::Approver, &signed)?) {
            if held == BOTH {
                whole.push(self.approver(name));
            } else if let Some(half) = half(held) {
                lacks += &format!("The one of {name} does not count: {half} ");
            }
        }
        if by.is_empty() {
            lacks = format!("No signature lies beside it, as {}. ", sig(seal, "NAME"));
        }
        Ok((whole, lacks))
    }
}

fn digits(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether the signature of Ed25519 holds, and the one of SLH-DSA-SHA2-128s.
pub type Held = [bool; 2];
pub const BOTH: Held = [true, true];

/// What to say of half a signature. Nobody makes one by mistake: the file is damaged, or
/// somebody has a key of one algorithm that is not theirs.
pub fn half(held: Held) -> Option<&'static str> {
    match held {
        [true, false] => Some("the Ed25519 signature is good and the SLH-DSA-SHA2-128s one is not."),
        [false, true] => Some("the SLH-DSA-SHA2-128s signature is good and the Ed25519 one is not."),
        _ => None,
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
            ["aiv-key", name, private] if identifier(name) && hex(private, PRIVATE) => Ok(Self {
                name: name.into(),
                private: private.into(),
            }),
            _ => Err(wrong(
                "The key material is not usable · Expected the file that aivk contract key wrote.",
            )),
        }
    }
}

/// Write a key into one new file that only this account reads, outside every project.
pub fn keep(file: &Path, line: &str, refuse: impl Fn(&str) -> Diagnostic) -> Result<(), Diagnostic> {
    let folder = file
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    if folder
        .ancestors()
        .any(|dir| dir.join(MANIFEST).exists() || dir.join(".git").exists())
    {
        return Err(refuse(
            "Keep the private key outside every project and repository. Nothing was written.",
        ));
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(file)
        .and_then(|mut out| writeln!(out, "{line}").and_then(|()| out.sync_all()))
        .map_err(|e| Diagnostic::project("IO02", format!("Could not create the key file · {e}")))
}

/// Make a key pair. The private half goes to a file of its own. The public half is printed, for the
/// trust file of an operator.
pub fn generate(name: &str, file: &Path) -> Result<(), Diagnostic> {
    if !identifier(name) {
        return Err(Diagnostic::project("U013", "Name the holder with one lowercase identifier."));
    }
    let pair = run(json!({"task":"generate"}))?;
    let (Some(public), Some(private)) = (pair["public"].as_str(), pair["private"].as_str()) else {
        return Err(wrong("No key was made."));
    };
    keep(file, &format!("aiv-key {name} {private}"), |why| wrong(why.to_owned()))?;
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
    let answer = serde_json::from_slice::<Value>(&out.stdout).ok();
    let answer = answer.filter(|_| out.status.success());
    let answer = answer.ok_or_else(|| {
        wrong("Erlang/OTP could not sign with this key or check a signature. A damaged key file is one reason.")
    })?;
    match answer["without"].as_str() {
        None => Ok(answer),
        Some(otp) => Err(wrong(format!(
            "{otp} cannot check an approval or a recording. Each has a signature of Ed25519 and one of SLH-DSA-SHA2-128s. Install Erlang/OTP 28.4 or newer with OpenSSL 3.5 or newer."
        ))),
    }
}
