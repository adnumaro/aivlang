//! Product evidence is independent from implementation source and runtime logs.
//! No application or model is executed while reviewing a requirement.
use aiv_transition::show::{self, Name, Shown};
use aiv_transition::shown;
use crate::{Diagnostic, runtime};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};

pub(crate) mod comparison;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Read product.toml from a directory or name a specification file.
    #[arg(default_value = ".")]
    pub path: PathBuf,
    /// Compare approvals, email use, document fields and missing decisions with a baseline.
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
    TextField { Title, Content }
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
    #[serde(default)]
    reject_blank: Vec<TextField>,
}
impl Document {
    pub fn reject_blank(&self) -> [bool; 2] {
        [TextField::Title, TextField::Content].map(|field| self.reject_blank.contains(&field))
    }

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
    if let Some(doc) = &spec.document
        && doc.reject_blank.len() != doc.reject_blank().into_iter().filter(|v| *v).count()
    {
        return Err(Diagnostic::project(
            "S001",
            "List each text field only once in document.reject_blank.",
        ));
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
    ("DOC03","warning","document","More readers can see a field than the baseline allowed.","An editor-only field becomes readable by an ordinary member.","Check each new reader in document_delta. Restore the earlier audience or seek explicit approval for wider access."),
    ("DOC04","warning","document.status_exp","The new storage projection reveals status in SQL.","A database reader can now see an unpublished state.","Keep status_exp disabled unless the disclosure and data migration are approved."),
    ("SPEC01","warning","product.toml","The review has lost a section of the previous contract.","Removing the identity section hides an unresolved login decision.","Restore removed_sections or approve their retirement separately. Missing evidence cannot establish equivalence."),
    ("ID13","warning","identity.email","The new policy retains a previously omitted address.","Provider login used to discard an optional email. A later policy keeps it for contact.","Review the new purpose and retention period. Omit the address unless collection is approved."),
    ("ID14","warning","identity.purpose","A retained address acquires a different use.","An address supplied for contact becomes an account recovery channel.","Confirm the new purpose and proof of control before using existing addresses."),
    ("PUB07","warning","publication","A previously denied publication can now pass.","A draft with just one current approval now satisfies a two-to-one quorum change.","Review the newly accepted vote combination in decision_delta. Keep the prior rule unless the relaxation is authorized."),
    ("PUB06","warning","publication.delivery","Retries can duplicate an external notification.","A retry follows a lost acknowledgement.","Require durable receiver deduplication or specify how to reconcile duplicates.")
}

pub(crate) fn clear(s: &Spec) -> bool {
    collect(s).is_empty()
}

pub(crate) fn finding_codes(s: &Spec) -> Vec<&'static str> {
    collect(s).into_iter().map(|rule| rule.code).collect()
}

// Short lessons use the exact same approved action as the full finding.
// The witness and motivation remain available through advise --explain.
pub(crate) fn repair(code: &str) -> Option<String> {
    let rule = RULES.iter().find(|r| r.code == code)?;
    Some(format!("{} · {}", rule.path, rule.action))
}

fn rule(code: &str) -> Rule {
    *RULES
        .iter()
        .find(|r| r.code == code)
        .expect("known product finding")
}

fn collect(s: &Spec) -> Vec<Rule> {
    let mut list = Vec::new();
    let mut emit = |condition: bool, id: &str| {
        if condition {
            list.push(rule(id))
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

pub(crate) fn run(args: &Args) -> Result<(), Diagnostic> {
    let (rules, digest, comparison) = if let Some(code) = &args.explain {
        let r = RULES.iter().find(|r| r.code == code).ok_or_else(|| {
            Diagnostic::project("S002", "Unknown rule. Use a code reported by aivk advise.")
        })?;
        (vec![*r], None, None)
    } else {
        let (spec, id) = load(&args.path)?;
        let mut findings = collect(&spec);
        let diff = if let Some(path) = &args.against {
            let (old, baseline) = load(path)?;
            Some((baseline, comparison::compare(&old, &spec, &mut findings)))
        } else {
            None
        };
        (findings, Some(id), diff)
    };
    let block = args.explain.is_none() && rules.iter().any(|r| args.strict || r.level == "error");
    if args.json {
        let mut result = json!({"ok":!block,"mode":if args.explain.is_some(){"explain"}else{"review"},"revision":digest,"findings":rules,"decision_delta":null,"evidence":"declared rules only"});
        if let Some((baseline, diff)) = comparison {
            result["baseline_revision"] = json!(baseline);
            result["decision_delta"] = diff.approval;
            result["email_delta"] = diff.email;
            result["document_delta"] = diff.document;
            result["removed_sections"] = json!(diff.removed);
        }
        show::json(&result);
    } else {
        for r in &rules {
            show::say(shown![Name(r.code), " ", Name(r.level), " · ", Name(r.path)]);
            show::say(shown!["  ", Name(r.risk)]);
            show::say(shown!["  Witness · ", Name(r.witness)]);
            show::say(shown!["  Action · ", Name(r.action)]);
        }
        if rules.is_empty() {
            show::say("No findings in the declared decisions. Implementation unverified.".into());
        }
        if let Some((_, diff)) = comparison {
            show::say(shown!["Approval comparison · ", Shown::json(&diff.approval)]);
            if !diff.email.is_null() {
                show::say(shown!["Email comparison · ", Shown::json(&diff.email)]);
            }
            if !diff.document.is_null() {
                show::say(shown!["Document comparison · ", Shown::json(&diff.document)]);
            }
            if !diff.removed.is_empty() {
                show::say(shown!["Removed sections · ", Shown::list(diff.removed.iter().map(|name| Name(name).into()), ", ")]);
            }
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
