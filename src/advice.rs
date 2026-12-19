//! Product evidence is independent from implementation source and runtime logs.
//! No application or model is executed while reviewing a requirement.
use crate::{Diagnostic, runtime};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Read product.toml from a directory or name a specification file.
    #[arg(default_value = ".")]
    pub path: PathBuf,
    /// Compare approval behavior with an earlier specification.
    #[arg(long)]
    against: Option<PathBuf>,
    /// Treat recommendations as release blockers.
    #[arg(long)]
    strict: bool,
    /// Explain one rule without reading a project.
    #[arg(long,conflicts_with_all=["against","strict"])]
    explain: Option<String>,
    #[arg(long)]
    pub json: bool,
}

macro_rules! options {
    ($($name:ident { $($item:ident),+ })+) => {$(
        #[derive(Copy, Clone, Deserialize, Serialize, PartialEq, Eq)]
        #[serde(rename_all="snake_case")]
        enum $name { $($item),+ }
    )+}
}
options! {
    Provider { Oidc, Password, Hybrid, Passkey }
    Login { Provider, Email, Nickname, Passkey }
    Account { IssuerSubject, Subject, Email, Nickname, UserId }
    Retention { Omit, Encrypted, Plain }
    Purpose { Contact, Login, Recovery, None }
    Password { Argon2id, Reversible, Plain, FastHash, None }
    Link { Explicit, Email, Never }
    Delivery { Inbox, External, None }
    Audience { Owner, Editor, Member }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Identity {
    provider: Provider,
    login: Login,
    account_key: Account,
    email: Retention,
    purpose: Purpose,
    password: Password,
    link: Link,
    verified: Option<bool>,
    generic_errors: Option<bool>,
    rate_limit: Option<bool>,
    #[serde(default)]
    require_email: bool,
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Publication {
    pub minimum: u8,
    distinct: bool,
    current: bool,
    author_vote: bool,
    delivery: Delivery,
    #[serde(default)]
    deduplicate: bool,
    #[serde(default)]
    exactly_once: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Document {
    title: Audience,
    content: Audience,
    status: Audience,
    pub status_exp: bool,
    pub local_inbox: bool,
    pub nonempty_title: bool,
    pub nonempty_content: bool,
}
impl Document {
    pub fn fields(&self) -> [String; 3] {
        [self.title, self.content, self.status].map(|role| {
            match role {
                Audience::Owner => "owner",
                Audience::Editor => "editor",
                Audience::Member => "member",
            }
            .to_string()
        })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Spec {
    pub document: Option<Document>,
    pub requirement: String,
    identity: Option<Identity>,
    pub publication: Option<Publication>,
}

pub(crate) fn load(path: &Path) -> Result<(Spec, String), Diagnostic> {
    let path = if path.is_dir() {
        path.join("product.toml")
    } else {
        path.to_owned()
    };
    let invalid = || {
        Diagnostic::project(
            "S001",
            "Use a regular UTF-8 product.toml up to 64 KiB with a requirement and [identity] or [publication]. Unknown fields are rejected. See aivk teach --spec.",
        )
    };
    if path.is_symlink() || !path.is_file() || path.metadata()?.len() > 65536 {
        return Err(invalid());
    }
    let bytes = std::fs::read_to_string(path).map_err(|_| invalid())?;
    let spec:Spec=toml::from_str(&bytes).map_err(|e| {
        let line=e.span().map_or(1,|s|bytes.as_bytes()[..s.start.min(bytes.len())].iter().filter(|b|**b==b'\n').count()+1);
        Diagnostic::project("S001",format!("product.toml line {line}. Unknown, missing or malformed decision. See aivk teach --spec."))
    })?;
    if spec.requirement.trim().is_empty()
        || spec.requirement.len() > 4096
        || (spec.identity.is_none() && spec.publication.is_none())
        || spec.publication.as_ref().is_some_and(|p| p.minimum > 64)
    {
        return Err(invalid());
    }
    Ok((spec, runtime::shape_id(&bytes)))
}

#[derive(Serialize, Clone, Copy)]
struct Rule {
    code: &'static str,
    level: &'static str,
    path: &'static str,
    risk: &'static str,
    witness: &'static str,
    action: &'static str,
}
macro_rules! rules {
    ($(($code:literal,$level:literal,$path:literal,$risk:literal,$case:literal,$action:literal)),+ $(,)?)=>{
        const RULES:&[Rule]=&[$(Rule{code:$code,level:$level,path:$path,risk:$risk,witness:$case,action:$action}),+];
    }
}
rules! {
    ("ID01","error","identity.account_key","The identity can collide or change.","Two issuers assign subject 7. Two accounts share an email, or an account changes address.","Resolve a validated OIDC (iss, sub) to an immutable local user ID. Never merge accounts by email."),
    ("ID02","error","identity.link","Automatic linking grants access by address.","An address is reassigned to a new employee.","Require authenticated proof of control of both accounts or disable linking."),
    ("ID03","warning","identity.email","A database copy can expose every address.","A backup contains contact fields in cleartext.","Omit the address unless needed. Otherwise store it encrypted with separate key custody."),
    ("ID04","warning","identity.purpose","Contact data has no declared purpose.","A provider returns optional claims on every login.","Drop the claim before persistence or specify the approved purpose."),
    ("ID05","error","identity.verified","Login, contact or recovery may use an unverified address.","A user supplies someone else's address.","Prove control before using the address and reverify changes."),
    ("ID06","error","identity.password","Password storage does not match the sign-in methods.","A database copy contains recoverable passwords, or a password flow has no verifier.","Use a salted Argon2id verifier for password login. Use none for provider-only or passkey-only accounts."),
    ("ID07","warning","identity.require_email","Authentication depends on an optional OIDC claim.","A valid token omits email.","Use issuer and subject for login. Obtain a verified address separately if needed."),
    ("ID08","error","identity.login","Login requires a missing factor or contact field.","A provider-only account is prompted for a local password, or email login has no address.","Align the login identifier, retained claims, provider and verifier."),
    ("ID09","warning","identity.generic_errors","The outcome can disclose account existence.","A known identifier gets a distinct failure response.","Use equivalent failure responses and test status, body and timing."),
    ("ID10","warning","identity.rate_limit","Repeated requests are unconstrained.","A client retries a failed recovery request indefinitely.","Set a bounded attempt policy for login and recovery."),
    ("ID11","error","identity.account_key","A mutable alias controls durable ownership.","A nickname changes and is later reassigned.","Use an immutable local user ID and keep aliases separate."),
    ("PUB01","error","publication.distinct","Repeated votes may satisfy the quorum.","One reviewer votes twice.","Count distinct authorized subjects."),
    ("PUB02","error","publication.current","An old review may authorize new content.","Revision 1 is approved and revision 2 is published without review.","Bind votes to the approved revision and recheck authority at execution."),
    ("PUB03","warning","publication.author_vote","The author can approve their own work.","The author supplies the last vote.","Separate authorship and review or record the business exception."),
    ("PUB04","warning","publication.minimum","Approval is optional.","No reviewer approves a new draft.","Explicitly decide whether unreviewed delivery is acceptable."),
    ("PUB05","error","publication.exactly_once","The chosen sink cannot establish the promised result.","The receiver accepts work and the sender crashes before storing the receipt.","Use a deduplicating receiver and a stable key. Limit the guarantee to that receiver."),
    ("ID12","warning","identity.purpose","The email has an additional sign-in role.","A contact-only address becomes an account lookup key.","Set the purpose to login or use a separate login identifier."),
    ("DOC01","error","document.local_inbox","The specified audience conflicts with local delivery.","A team expects individual emails but the service records only one local marker.","Approve a local marker explicitly or choose another delivery profile."),
    ("DOC02","warning","document.status_exp","SQL reveals a state restricted at the API boundary.","A SQL reader sees a state hidden from a member.","Remove status_exp or confirm the wider storage visibility with a separate approved profile."),
    ("PUB06","warning","publication.delivery","Retries can duplicate an external notification.","A retry follows a lost acknowledgement.","Require durable receiver deduplication or specify how to reconcile duplicates.")
}

pub(crate) fn clear(s: &Spec) -> bool {
    collect(s).is_empty()
}

fn collect(s: &Spec) -> Vec<Rule> {
    let mut list = Vec::new();
    let mut emit = |condition: bool, id: &str| {
        if condition {
            list.push(*RULES.iter().find(|r| r.code == id).unwrap())
        }
    };
    if let Some(i) = &s.identity {
        let oidc = matches!(i.provider, Provider::Oidc | Provider::Hybrid);
        let password = matches!(i.provider, Provider::Password | Provider::Hybrid);
        let absent = i.email == Retention::Omit;
        emit(oidc && i.account_key != Account::IssuerSubject, "ID01");
        emit(i.link == Link::Email, "ID02");
        emit(i.email == Retention::Plain, "ID03");
        emit(!absent && i.purpose == Purpose::None, "ID04");
        emit(
            !absent
                && (i.purpose != Purpose::None || i.login == Login::Email)
                && i.verified != Some(true),
            "ID05",
        );
        emit(
            i.password
                != if password {
                    Password::Argon2id
                } else {
                    Password::None
                },
            "ID06",
        );
        emit(oidc && i.require_email, "ID07");
        emit(
            (absent && (i.purpose != Purpose::None || i.login == Login::Email || i.require_email))
                || match i.provider {
                    Provider::Oidc => i.login != Login::Provider,
                    Provider::Passkey => i.login != Login::Passkey,
                    _ => !matches!(i.login, Login::Nickname | Login::Email),
                }
                || (i.purpose == Purpose::Login && i.login != Login::Email),
            "ID08",
        );
        emit(i.generic_errors != Some(true), "ID09");
        emit(i.rate_limit != Some(true), "ID10");
        emit(!oidc && i.account_key != Account::UserId, "ID11");
        emit(
            i.login == Login::Email && i.purpose != Purpose::Login,
            "ID12",
        );
    }
    if let Some(d) = &s.document {
        emit(
            !d.local_inbox
                || s.publication
                    .as_ref()
                    .is_none_or(|p| p.delivery != Delivery::Inbox),
            "DOC01",
        );
        emit(d.status_exp && d.status != Audience::Member, "DOC02");
    }
    if let Some(p) = &s.publication {
        emit(!p.distinct && p.minimum > 1, "PUB01");
        emit(!p.current, "PUB02");
        emit(p.author_vote, "PUB03");
        emit(p.minimum == 0, "PUB04");
        emit(
            p.exactly_once
                && (p.delivery == Delivery::None
                    || (p.delivery == Delivery::External && !p.deduplicate)),
            "PUB05",
        );
        emit(p.delivery == Delivery::External && !p.deduplicate, "PUB06");
    }
    list
}

impl Publication {
    pub(crate) fn buildable(&self) -> bool {
        self.minimum > 0
            && self.distinct
            && self.current
            && !self.author_vote
            && self.delivery == Delivery::Inbox
    }
    fn accepts(&self, n: u8, repeat: u8, author: bool, current: bool) -> bool {
        (!self.current || current)
            && n + if self.distinct { 0 } else { repeat } + u8::from(self.author_vote && author)
                >= self.minimum
    }
}

/// Explore decision boundaries from smallest evidence up. A counterexample
/// is sound for this model. Absence of one never certifies arbitrary code.
fn difference(old: &Spec, new: &Spec) -> Value {
    let (Some(a), Some(b)) = (&old.publication, &new.publication) else {
        return json!({"status":"insufficient","scope":"approval_only"});
    };
    for count in 0..=64u8 {
        for repeated in 0..=count.saturating_sub(1) {
            for author in [false, true] {
                let Some(n) = (count - repeated).checked_sub(u8::from(author)) else {
                    continue;
                };
                if n == 0 && repeated > 0 {
                    continue;
                }
                for current in [true, false] {
                    let before = a.accepts(n, repeated, author, current);
                    let after = b.accepts(n, repeated, author, current);
                    if before != after {
                        return json!({"status":"changed","scope":"approval_only","before":before,"after":after,"witness":{"independent":n,"repetitions":repeated,"author":author,"current":current}});
                    }
                }
            }
        }
    }
    json!({"status":"same_in_model","scope":"approval_only","maximum_votes":64})
}

pub(crate) fn run(args: &Args) -> Result<(), Diagnostic> {
    let (rules, digest, delta) = if let Some(code) = &args.explain {
        let r = RULES.iter().find(|r| r.code == code).ok_or_else(|| {
            Diagnostic::project("S002", "Unknown rule. Use a code reported by aivk advise.")
        })?;
        (vec![*r], None, None)
    } else {
        let (spec, id) = load(&args.path)?;
        let diff = if let Some(path) = &args.against {
            Some(difference(&load(path)?.0, &spec))
        } else {
            None
        };
        (collect(&spec), Some(id), diff)
    };
    let block = args.explain.is_none() && rules.iter().any(|r| args.strict || r.level == "error");
    if args.json {
        println!(
            "{}",
            json!({"ok":!block,"mode":if args.explain.is_some(){"explain"}else{"review"},"revision":digest,"findings":rules,"decision_delta":delta,"evidence":"declared rules only"})
        );
    } else {
        for r in &rules {
            println!(
                "{} {} · {}\n  {}\n  Witness · {}\n  Action · {}",
                r.code, r.level, r.path, r.risk, r.witness, r.action
            )
        }
        if rules.is_empty() {
            println!("No findings in the declared decisions. Implementation unverified.")
        }
        if let Some(diff) = delta {
            println!("Approval comparison · {diff}")
        }
    }
    if block {
        return Err(Diagnostic::project(
            "S003",
            "Product review blocked. Resolve findings before proceeding.",
        ));
    }
    Ok(())
}
