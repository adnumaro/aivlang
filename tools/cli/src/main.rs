mod about;
mod access;
mod acts;
mod advice;
#[cfg(feature = "native")]
mod arm64;
mod assurance;
mod backend;
mod base;
#[cfg(feature = "server")]
mod bundle;
mod cache;
mod case_layout;
mod check_rule;
mod compose;
mod context;
mod contract;
mod database;
#[cfg(feature = "server")]
use aiv_postgres::policy as db_policy;
use aiv_transition::show::{self, Message, Name, Shown};
use aiv_transition::shown;
mod decision;
mod delivery;
mod derive;
mod describe;
#[cfg(feature = "server")]
mod dev;
#[cfg(feature = "server")]
mod devdb;
mod discover;
#[cfg(feature = "server")]
mod dispatch;
mod effects;
mod equations;
mod evidence;
mod external;
mod forms;
mod gleam;
mod hex_policy;
mod holes;
mod impact;
mod infra;
mod inputs;
#[cfg(feature = "javascript")]
mod javascript;
mod judge;
mod kinds;
mod library;
mod loops;
mod once;
mod operation;
mod outbound;
mod outcome;
mod pages;
mod prepare;
mod project;
mod protocol;
mod readings;
mod record;
mod repair;
#[cfg(feature = "server")]
mod repartition;
mod resources;
#[cfg(feature = "server")]
mod root_key;
mod runtime;
mod samples;
mod single;
mod skeleton;
mod starter;
mod syntax;
mod teach;
mod terms;
mod typed_vote;
mod web;
mod witness;
pub use aiv_transition::Policy;

use clap::{Parser, Subcommand};

use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[cfg(not(feature = "server"))]
fn server_required() -> Diagnostic {
    Diagnostic::project(
        "X107",
        "Use the server Kit for this project. Check requirements with aivk prepare PROJECT --plan.",
    )
}

pub const EXT: &str = "aivl";
const MANIFEST: &str = "aiv.toml";
const KNOWN: &[&str] = &[
    "Read", "Write", "Print", "Trace", "Clock", "Person", "Abort", "External", "Machine",
];
type Effects = BTreeMap<String, BTreeSet<String>>;

impl From<aiv_transition::Diagnostic> for Diagnostic {
    fn from(d: aiv_transition::Diagnostic) -> Self {
        Self::at(&d.code, &d.module, d.offset, d.message)
    }
}

#[derive(Debug)]
pub struct Diagnostic {
    cause: Option<Box<repair::Cause>>,
    issues: Option<Box<[Message]>>,
    details: Option<Box<serde_json::Value>>,
    code: String,
    module: String,
    offset: u32,
    message: Message,
    /// What else is wrong in a program that also has holes.
    hidden: Option<Box<Diagnostic>>,
}
/// One-based line and column of a byte.
fn position(text: &str, offset: usize) -> (usize, usize) {
    let prefix = &text[..text.floor_char_boundary(offset)];
    let row = prefix.bytes().filter(|b| *b == b'\n').count();
    let col = prefix.rsplit('\n').next().unwrap_or("").chars().count();
    (row + 1, col + 1)
}
impl Diagnostic {
    pub fn at(code: &str, module: &str, offset: u32, message: impl Into<Message>) -> Self {
        Self {
            cause: None,
            issues: None,
            details: None,
            code: code.into(),
            module: module.into(),
            offset,
            message: message.into(),
            hidden: None,
        }
    }
    fn project(code: &str, message: impl Into<Message>) -> Self {
        Self::at(code, "", 0, message)
    }
    fn report(&self, src: &BTreeMap<String, String>, as_json: bool, extension: &str, single: bool) {
        let mut file = None;
        let mut line = None;
        let mut col = None;
        let mut excerpt = None;
        if let Some(source) = src.get(&self.module) {
            file = Some(if single {
                "<stdin>".into()
            } else {
                format!("src/{}.{extension}", self.module)
            });
            let (row, pos) = position(source, self.offset as usize);
            line = Some(row);
            col = Some(pos);
            // The pattern and the subject can share the same source line.
            if self.code != "N005" {
                excerpt = source.lines().nth(row - 1);
            }
        }
        // A refusal with its finished line needs no lesson.
        let hint = match project::finished(self) {
            true => None,
            false => teach::hint(&self.code, &self.message),
        };
        let allowing = self.allowing();
        if as_json {
            let mut value = json!({"ok":false,"code":self.code,"file":file,"line":line,"column":col,"message":self.message});
            if let Some(issues) = &self.issues {
                value["issues"] = json!(issues);
            }
            if let Some(details) = &self.details {
                value["details"] = json!(details);
            }
            if let Some(text) = hint {
                value["hint"] = json!(text);
            }
            if let Some(command) = &allowing {
                value["command"] = json!(command);
            }
            show::json_error(&value);
        } else {
            show::refusal(&self.code, &self.message, hint);
            if let (Some(path), Some(row), Some(pos)) = (file, line, col) {
                show::warn(shown!["  ", Name(&path), ":", row, ":", pos]);
                if let Some(text) = excerpt {
                    show::excerpt(text, pos);
                }
            }
            if let Some(command) = &allowing {
                show::warn(shown!["  ", project::ALLOW, Name(command)]);
            }
        }
    }
}
impl From<std::io::Error> for Diagnostic {
    fn from(e: std::io::Error) -> Self {
        Self::project("IO01", e.to_string())
    }
}

#[derive(Parser)]
#[command(
    name = "aivk",
    version,
    about = "Aiv Kit · Project tools and Aiv compiler for BEAM"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Action,
}

#[cfg(any(feature = "native", feature = "javascript"))]
#[derive(Clone, clap::ValueEnum)]
enum BuildTarget {
    #[cfg(feature = "native")]
    #[value(name = "aarch64-linux")]
    Aarch64Linux,
    /// Emit the entire pure client. Keep service code separate.
    #[cfg(feature = "javascript")]
    Javascript,
}

#[derive(Subcommand)]
enum PeopleChange {
    /// Read the SHA-256 of a token from the input and give that token to the person.
    Add {
        /// Somebody who has this name already gets one token more, and the report says so.
        name: String,
        #[command(flatten)]
        db: database::Target,
    },
    /// Give somebody another name. Their tokens, records and grants stay theirs, and whoever gets
    /// the old name later has none of them.
    Rename {
        old: String,
        new: String,
        #[command(flatten)]
        db: database::Target,
    },
    /// Remove every token of the person. Their records and grants stay.
    Remove {
        name: String,
        #[command(flatten)]
        db: database::Target,
        /// Remove only the token whose SHA-256 is in the input.
        #[arg(long)]
        one_token: bool,
    },
    /// Start a record that nobody can create in the service, as shop=main, and give it to its
    /// owner. The owner of one that is there already loses it.
    Own {
        name: String,
        /// The kind of the record and its key.
        #[arg(value_name = "KIND=KEY")]
        record: String,
        #[command(flatten)]
        db: database::Target,
    },
    /// Print a line for each person: the name, the tokens and the records.
    List {
        #[command(flatten)]
        db: database::Target,
    },
    /// Erase somebody, with everything that is about them. Alone it changes nothing, and says what that
    /// takes and what it leaves.
    Erase {
        /// A name, or KIND=KEY for a record that stands for a person. With --due or --from only the
        /// project stands here.
        #[arg(value_name = "NAME", required_unless_present_any = ["due", "from"])]
        name: Option<String>,
        #[command(flatten)]
        db: database::Target,
        /// The digest of what the command has printed. From then on nobody gets anything of theirs.
        #[arg(long, value_name = "DIGEST")]
        expect: Option<String>,
        /// Take them back, as long as the days of erase_days are not over. After that it needs --list, and
        /// the list must not have them.
        #[arg(long, group = "lists", conflicts_with = "expect")]
        undo: bool,
        /// The name that they get then, if somebody else has theirs by now.
        #[arg(long = "name", value_name = "NEW", requires = "undo")]
        called: Option<String>,
        /// End every erasure whose days are over. A timer runs this.
        #[arg(long, group = "lists", requires = "list", conflicts_with_all = ["expect", "from"])]
        due: bool,
        /// The list of everybody who is erased. With --due it gets a line for each before anything is
        /// destroyed. It has to be newer than every backup, and no login of the database may write it.
        #[arg(long, value_name = "FILE", requires = "lists")]
        list: Option<PathBuf>,
        /// After a restore: say who of this list is in the tables again. With --expect they are erased
        /// again, before the service starts.
        #[arg(long, value_name = "FILE", conflicts_with = "undo")]
        from: Option<PathBuf>,
    },
    /// Print the list of everybody who is erased from the tables, for whoever has lost the file.
    Erased {
        #[command(flatten)]
        db: database::Target,
    },
}

impl PeopleChange {
    fn db(&self) -> &database::Target {
        match self {
            Self::Add { db, .. } | Self::Rename { db, .. } | Self::Remove { db, .. } | Self::Own { db, .. } | Self::List { db }
            | Self::Erase { db, .. } | Self::Erased { db } => db,
        }
    }

    /// The project. Without a person it stands in the place of the name.
    fn place(&self) -> Result<&Path, Diagnostic> {
        let db = self.db();
        match self {
            Self::Erase { name: Some(first), due, from, .. } if *due || from.is_some() => match db.path == Path::new(".") {
                true => Ok(Path::new(first)),
                false => Err(Diagnostic::project("P430", "Give the project alone with --due and with --from. They are about everybody whose time is over, or who is in the list.")),
            },
            _ => Ok(&db.path),
        }
    }
}

#[cfg(feature = "server")]
#[derive(Subcommand)]
enum KeyChange {
    /// Write a new root key and the name of its namespace into a new file, which only this account
    /// can read. For another key of a namespace that is there, put the line of the old file under
    /// the new one and run aivk migrate.
    New {
        /// Outside every project. AIV_KEY_FILE has its absolute path later.
        file: PathBuf,
        /// The namespace that this key is for, as the other commands name it.
        #[arg(long, value_name = "NAMESPACE")]
        postgres: String,
    },
}

#[derive(Subcommand)]
enum Action {
    /// Review business decisions before writing code. Use --strict to fail on warnings.
    Advise(advice::Args),
    /// Preview, derive or verify a pinned document service from a product specification.
    Derive(derive::Args),
    /// Generate and exhaustively check a finite decision or a reviewed change.
    Decide(decision::Args),
    /// Compare a pure Boolean decision over every input of its bounded signature.
    Witness {
        operation: String,
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        against: PathBuf,
        /// Require exactly the changes listed in the reviewer's JSON file.
        #[arg(long, value_name = "FILE")]
        expect: Option<PathBuf>,
    },
    /// Check a rule against independent cases and require them to notice a missing actor check.
    CheckRule(check_rule::Args),
    /// Run the cases of a pure rule on OTP and on Linux ARM64 and report each different answer.
    #[cfg(feature = "native")]
    CheckTargets(check_rule::targets::Args),
    /// List calls affected by a change without skipping whole-project verification.
    Impact {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// The project before the change.
        #[arg(long)]
        against: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Verify affine resources and generation-bound replies in a project.
    Protocol {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Recover pending deliveries from a typed encrypted history.
    #[cfg(feature = "server")]
    Dispatch(dispatch::Args),
    /// Check or run a closed console program from stdin.
    Single {
        #[arg(long)]
        check: bool,
        #[arg(long, requires = "check")]
        json: bool,
    },
    /// Infer an operation's signature, effects and call sites without loading its body into a prompt.
    Describe {
        operation: String,
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Print only the inferred signature and any effects on one line.
        #[arg(long, conflicts_with = "json")]
        signature: bool,
        #[arg(long)]
        json: bool,
    },
    /// Find allowed direct calls by type, parameter or field in a checked operation.
    Discover {
        operation: String,
        #[arg(default_value = ".")]
        path: PathBuf,
        #[command(flatten)]
        query: discover::Query,
        #[arg(long)]
        json: bool,
    },
    /// Learn Aiv from short lessons. Alone it names those for each kind of program. Name an operation for a compact task card.
    Teach {
        #[arg(conflicts_with_all = ["error", "bootstrap"])]
        operation: Option<String>,
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Explain one diagnostic without opening a project.
        #[arg(long, conflicts_with = "bootstrap")]
        error: Option<String>,
        #[command(flatten)]
        topic: Box<teach::Topic>,
        /// Request the full imported API reference for an operation.
        #[arg(long, requires = "operation")]
        reference: bool,
        /// Print the small AGENTS.md used in new projects.
        #[arg(long)]
        bootstrap: bool,
        /// Check a stock Gleam target with its sidecar.
        #[arg(long, requires = "operation")]
        gleam: bool,
        #[arg(long)]
        json: bool,
    },
    /// Read a checked public operation and its module policy as JSON.
    Focus {
        operation: String,
        #[arg(long)]
        gleam: bool,
        #[arg(default_value = ".")]
        path: PathBuf,
    },
    /// Check a replacement body from stdin without changing the project.
    Fill {
        operation: String,
        #[arg(long)]
        gleam: bool,
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Emit the checked module to stdout instead of a short JSON acknowledgement.
        #[arg(long)]
        emit: bool,
    },
    /// Print a task card and the fingerprint of its checked project as JSON.
    Ticket {
        operation: String,
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        gleam: bool,
    },
    /// Read a request before implementing it. Issue the task, check replies and compare them.
    Reading(readings::Args),
    /// Check a JSON array of ticketed bodies from stdin. Emit changed modules without writing files.
    Compose {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Repeat once for each authorized operation. The batch must cover exactly these operations.
        #[arg(long, value_name = "MODULE.FUNCTION")]
        allow: Vec<String>,
        #[arg(long)]
        gleam: bool,
    },
    /// Write the header of an equation, one row per alternative and a hole for each decision.
    /// Name a module for all its missing equations. Never write files.
    Skeleton {
        /// MODULE.FUNCTION, or MODULE for every equation that it calls and lacks.
        operation: String,
        #[arg(default_value = ".")]
        path: PathBuf,
        /// List the alternatives of this parameter.
        #[arg(long)]
        case: Option<String>,
    },
    /// Print each diagnostic with its contract and prechecked repairs as JSON. Apply one by identifier.
    Repair {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Project fingerprint printed by the preview.
        #[arg(long, requires = "apply")]
        base: Option<String>,
        /// Write exactly this repair. Rejected without writes if the project changed.
        #[arg(long, value_name = "ID", requires = "base")]
        apply: Option<String>,
    },
    /// Create a project in a new directory.
    New {
        path: PathBuf,
        /// Start a typed, guarded PostgreSQL service.
        #[arg(long)]
        web: bool,
        /// Start a project with typed child operations and host-assigned keys.
        #[arg(long, conflicts_with = "web")]
        records: bool,
    },
    /// List the fields of a form in contracts/, each with its value or with what it takes, or fill them.
    Form {
        /// The form by its folder and its name, as outbound/gateway. To list a part of it, one of its calls, as outbound/gateway.charge, or a type, as outbound/gateway.Charge. Without a name: every form of the project.
        name: Option<String>,
        /// Values to fill in by their whole names, as host=localhost charge.path=/v1/charges Charge.order=metadata.order. A name alone tells about it. The folder of a project can stand here too, as in aivk contract.
        #[arg(value_name = "FIELD=VALUE")]
        values: Vec<String>,
        /// Take this call out of its destination.
        #[arg(long)]
        remove: bool,
        /// Print how a program makes this call, with a row for each outcome.
        #[arg(long = "use", conflicts_with = "remove")]
        usage: bool,
        /// Show one version of a form that lies anywhere, for git diff.
        #[arg(long, value_name = "PATH", conflicts_with_all = ["name", "values", "remove", "usage"])]
        file: Option<PathBuf>,
        /// Write a form of another version of the Kit with the fields of this one. It keeps each value that still has a field.
        #[arg(long, requires = "name", conflicts_with_all = ["values", "remove", "usage", "file", "merge"])]
        update: bool,
        /// Settle every form that git could not merge. With the three files %O %A %B it is the merge driver of git.
        #[arg(long, num_args = 0..=3, value_names = ["BASE", "OURS", "THEIRS"], conflicts_with_all = ["name", "values", "remove", "usage", "file"])]
        merge: Option<Vec<PathBuf>>,
        /// The project that holds the form, if it is not this folder.
        #[arg(long)]
        project: Option<PathBuf>,
    },
    /// Approve a destination, record one live exchange, take what the recordings show, or make a key.
    Contract {
        /// seal approves a destination, or every other form if it has no name, for an operator. record sends one request. show prints one stored reply whole. fill finds each value that a recording has under another key. key makes the key pair of an approver or a recorder.
        kind: String,
        /// A destination, as gateway, one of its calls, as gateway.charge, or a new sample, as gateway.charge.paid. For key, its holder. seal without a name is about every other form of the project.
        name: Option<String>,
        #[arg(default_value = ".")]
        path: PathBuf,
        /// One input of the call to record. Repeat it for each input.
        #[arg(long = "input", value_name = "NAME=VALUE")]
        inputs: Vec<String>,
        /// The private file of an approver for seal, of a recorder for record, or the new file for key. Outside every project.
        #[arg(long, value_name = "FILE")]
        key: Option<PathBuf>,
        /// Sign exactly what a review of seal --key showed.
        #[arg(long, value_name = "DIGEST")]
        expect: Option<String>,
    },
    /// Serve a site, or run a web project on a fresh disposable PostgreSQL database. A saved change starts the next version.
    #[cfg(feature = "server")]
    Dev {
        #[arg(default_value = ".")]
        path: PathBuf,
    },
    /// Check types, architecture, effects and the pages of a site. main does not run.
    Check {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[command(flatten)]
        drawing: judge::Drawing,
        #[arg(long)]
        json: bool,
    },
    /// Search files and directories for the terms of the list that AIV_PRIVATE_TERMS names.
    CheckPrivate {
        #[arg(required = true, value_name = "PATH")]
        paths: Vec<PathBuf>,
    },
    /// Apply aiv.toml to unmodified Gleam sources. Reports JSON. Run gleam build separately.
    CheckGleam {
        #[arg(default_value = ".")]
        path: PathBuf,
    },
    /// Validate and emit only the infrastructure bundle, optionally for stock Gleam.
    Generate {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        gleam: bool,
    },
    /// Show module grants and function effects for review or agent use.
    Inspect {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Probe the selected storage cipher with a disposable key. Returns JSON.
        #[arg(long)]
        crypto: bool,
        /// Emit the checked OpenAPI document for the guarded HTTP listener.
        #[arg(long, conflicts_with = "crypto")]
        web: bool,
        /// List every recorded provider reply with its outcome, and the command with which an operator approves them.
        #[arg(long, conflicts_with_all = ["crypto", "web", "json"])]
        samples: bool,
        #[arg(long)]
        json: bool,
    },
    /// List the signatures, effects, and grants available in a module.
    Context {
        module: String,
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Include public types from this module and its direct imports.
        #[arg(long)]
        types: bool,
        #[arg(long)]
        json: bool,
    },
    /// Install only the optional Kit components needed by the checked project.
    Prepare {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// List requirements without downloading or installing components.
        #[arg(long)]
        plan: bool,
        /// Request a JavaScript client explicitly.
        #[arg(long, value_parser = ["javascript"])]
        target: Option<String>,
    },
    /// Write the corrections that the Kit knows into src/ and generate an executable in build/. The default output is an escript.
    Build {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Select an optional output target.
        #[cfg(any(feature = "native", feature = "javascript"))]
        #[arg(long, value_enum)]
        target: Option<BuildTarget>,
        /// Use the native Aiv runtime without libc or OTP.
        #[cfg(feature = "native")]
        #[arg(long, requires = "target", required_if_eq("target", "aarch64-linux"))]
        freestanding: bool,
    },
    /// Package a PostgreSQL service as one executable for OTP. Corrects src/ like build, and writes contracts/learns/ like walk.
    Bundle {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// New directory for the standalone app.escript.
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Install the generated database policy using a separate migration login.
    Deploy {
        #[command(flatten)]
        db: database::Target,
        /// Print parameterized SQL for review without connecting or reading keys.
        #[arg(long)]
        dry_run: bool,
    },
    /// List, add, rename, remove or erase the people of a namespace that keeps its people in the database.
    People {
        #[command(subcommand)]
        change: PeopleChange,
    },
    /// Activate the validated grant directory, or the forms if the people are in the database. Or disable all guarded requests.
    Grants {
        #[command(flatten)]
        db: database::Target,
        /// Current grant epoch. Without it nothing changes, and the command says which one it is and
        /// how many records would become visible to everybody or stop being it.
        #[arg(long, required_if_eq("disable", "true"))]
        expect: Option<i64>,
        /// Disable without reading the identity directory.
        #[arg(long)]
        disable: bool,
        /// Go on without a kind of record that the forms no longer have. Its records stay in the
        /// database, and nobody reaches them.
        #[arg(long, value_name = "KIND")]
        leave: Vec<String>,
        /// Show every activation of this namespace: when it was, whose approvals of the forms
        /// counted, and which lines of them changed. It changes nothing.
        #[arg(long, conflicts_with_all = ["expect", "disable", "leave"])]
        history: bool,
    },
    /// Collect a redacted engineering record or verify a separately retained digest.
    Evidence(assurance::Args),
    /// Compare the installed PostgreSQL catalog and key binding with the checked contract.
    Audit {
        #[command(flatten)]
        db: database::Target,
        /// Read only the storage format declaration on one database. Does not verify the data.
        #[arg(long, conflicts_with_all = ["deep", "active", "erased"])]
        format_only: bool,
        /// Authenticate every stored frame and check revision continuity.
        #[arg(long)]
        deep: bool,
        /// Require the local identity file to match the enabled grant directory.
        #[arg(long)]
        active: bool,
        /// Require that everybody in this list is erased, and that it has everybody who is.
        #[arg(long, value_name = "FILE")]
        erased: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Move stopped aggregate projects to independent documents or verify a safe rollback.
    #[cfg(feature = "server")]
    Repartition(repartition::Args),
    /// Balance granted projects online across the configured PostgreSQL primaries.
    Rebalance {
        #[command(flatten)]
        db: database::Target,
        /// Reconcile continuously, waiting this many seconds between passes.
        #[arg(long, value_parser = clap::value_parser!(u64).range(1..=86400))]
        watch_seconds: Option<u64>,
    },
    /// Predict the initial PostgreSQL owner of a project without contacting the servers.
    Placement {
        #[command(flatten)]
        db: database::Target,
        #[arg(long)]
        key: String,
    },
    /// Make the file with the root key of a namespace.
    #[cfg(feature = "server")]
    Key {
        #[command(subcommand)]
        change: KeyChange,
    },
    /// Give a namespace another root key, as when somebody who knew it leaves. The file that
    /// AIV_KEY_FILE names has two lines for that, the new key and under it the old one. It takes a
    /// moment, touches no record, and a service that runs goes on. The old key still opens the
    /// records with the row of the table keys from before, which is in every backup.
    Migrate {
        #[command(flatten)]
        db: database::Target,
        /// One hand may have the old key and the row of the table keys from before, or somebody was
        /// inside the service. Seal every record again with new keys. No request is answered
        /// meanwhile, and afterwards no older key opens the records.
        #[arg(long, conflicts_with = "about")]
        leaked: bool,
        /// The forms say that something is about somebody else than the active ones did. Seal the
        /// versions that are there again for those people. No request is answered meanwhile, and the
        /// service is closed until aivk grants activates the forms.
        #[arg(long, conflicts_with = "leaked")]
        about: bool,
        /// How many values may go with that, because they would be about somebody who is closed or
        /// erased. The command says the number, and changes nothing without it.
        #[arg(long, value_name = "VALUES", requires = "about")]
        expect: Option<u32>,
    },
    /// Serve the pages of a site, generated reads or a typed transaction. Defaults to loopback HTTP.
    Serve {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long, default_value_t = 0)]
        port: u16,
        /// Transaction namespace in AIV_DATABASE_URL. Uses the BEAM connection pool.
        #[arg(long, conflicts_with = "workers")]
        postgres: Option<String>,
        /// Private HTTPS deployment file (absolute path). For sites and guarded web services.
        #[arg(long, value_name = "FILE")]
        https: Option<PathBuf>,
        #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u8).range(1..=64))]
        workers: u8,
    },
    /// Append one protected email envelope from stdin as the deployment owner.
    Provision {
        #[command(flatten)]
        db: database::Target,
    },
    /// Judge the pages of a project for somebody who hears them or uses a keyboard. No browser runs.
    Judge(judge::Args),
    /// Walk through the pages of a site as each person does, with records that the rule accepts, and judge each one. Say who learns a field of a service that they may not read, and write it into contracts/learns/. No browser and no database runs.
    #[cfg(feature = "server")]
    Walk(judge::walk::Args),
    /// Compare a design with Aiv pages in a local Chromium browser. Check their appearance and what changes after each press. The design can load its own files and fonts declared by the page.
    #[cfg(feature = "server")]
    Compare(judge::compare::Args),
    /// Run the checked entry on BEAM. Pure workers read JSON lines from stdin.
    Run {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Namespace for a protected email lookup. Only accepts authenticated requests.
        #[arg(long)]
        postgres: Option<String>,
    },
}

fn at(path: &Path) -> Shown {
    Name(&path.display().to_string()).into()
}

fn create(path: &Path) -> Result<(), Diagnostic> {
    fs::create_dir(path).map_err(|e| {
        Diagnostic::project(
            "IO02",
            shown!["Could not create ", at(path), " · ", Name(&e.to_string())],
        )
    })?;
    fs::create_dir(path.join("src"))?;
    fs::write(
        path.join(MANIFEST),
        include_str!("../../../examples/hello/aiv.toml"),
    )?;
    fs::write(
        path.join("src/main.aivl"),
        include_str!("../../../examples/hello/src/main.aivl"),
    )?;
    starter::hello(path)?;
    fs::write(path.join(".gitignore"), "/build/\n")?;
    fs::write(path.join(".gitattributes"), starter::ATTRIBUTES)?;
    fs::write(path.join("AGENTS.md"), teach::BOOTSTRAP)?;
    for file in ["CLAUDE.md", "GEMINI.md"] {
        fs::write(path.join(file), "@AGENTS.md\n")?;
    }
    show::whole(shown![
        "Created project in ",
        at(path),
        ". aivk teach names the lessons for each kind of program."
    ]);
    Ok(())
}

/// Ask the questions of an accepted program and keep its record. If one of them could not be
/// written, the old record stays, so that the next command asks it.
fn ask(root: &Path, app: &project::Checked) -> bool {
    let (notices, record) = record::Record::compare(root, app);
    for notice in &notices {
        show::refusal(notice.code, &notice.message.clone().into(), None);
    }
    let asked = notices.is_empty() || show::intact();
    if asked {
        record.write(root, record::CHECKED);
    }
    asked
}

fn execute(
    cmd: &Action,
    matches: &clap::ArgMatches,
    sources: &mut BTreeMap<String, String>,
) -> Result<(), Diagnostic> {
    use Action::*;
    // First, because every later diagnostic can print a name or a line of source.
    match cmd {
        Check { path, .. } | Build { path, .. } | Generate { path, .. } => {
            terms::project(path, false)?
        }
        Bundle { path, .. } => terms::project(path, true)?,
        Deploy { db, .. } => terms::project(&db.path, true)?,
        _ => {}
    }
    let root = match cmd {
        Evidence(_) => unreachable!("evidence owns both output streams"),
        Advise(opts) => return advice::run(opts),
        Derive(opts) => return derive::run(opts),
        Decide(opts) => return decision::run(opts),
        Reading(opts) => return readings::run(opts, sources),
        Witness {
            operation,
            path,
            against,
            expect,
        } => return witness::run(operation, path, against, expect.as_deref(), sources),
        CheckPrivate { paths } => return terms::run(paths),
        CheckRule(opts) => return check_rule::run(opts, sources),
        #[cfg(feature = "native")]
        CheckTargets(opts) => return check_rule::targets::run(opts, sources),
        Impact {
            path,
            against,
            json,
        } => return impact::run(path, against, *json),
        Protocol { path, json } => return protocol::run(path, *json, sources),
        #[cfg(feature = "server")]
        Dispatch(opts) => &opts.db.path,
        CheckGleam { path } | Generate { path, .. } => {
            let stock = !matches!(cmd, Generate { gleam: false, .. });
            let beside = operation::beside(path, stock)?;
            if beside.infra.is_empty() && matches!(cmd, CheckGleam { .. }) {
                return gleam::check(path, sources);
            }
            *sources = project::load_sources(path, if stock { gleam::EXT } else { EXT })?;
            let app = operation::check(&operation::config(path, stock)?, stock, sources, &beside)?;
            let bundle = &app.bundle;
            if matches!(cmd, Generate { .. }) {
                if beside.infra.is_empty() {
                    return Err(Diagnostic::project(
                        "I000",
                        "Declare contracts in infra/ first.",
                    ));
                }
                contract::permitted(path)?;
                bundle.publish(path)?;
            }
            show::json(
                &json!({"ok":true,"entry":app.entry,"modules":app.modules.len(),
                "effects":app.effects,"infrastructure":bundle.report()}),
            );
            return Ok(());
        }
        Ticket {
            operation,
            path,
            gleam,
        } => {
            return compose::ticket(path, operation, *gleam, sources);
        }
        Compose { path, allow, gleam } => {
            return compose::compose(path, allow, *gleam, sources);
        }
        Teach {
            operation,
            path,
            error,
            bootstrap,
            reference,
            topic,
            gleam,
            json,
        } => {
            let lessons = topic.samples(matches)?;
            if error.is_some() && lessons.as_ref().is_some_and(|text| text != teach::SYNTAX) {
                clap::Error::raw(
                    clap::error::ErrorKind::ArgumentConflict,
                    "--error explains one code. Ask for a topic in another call.\n",
                )
                .exit();
            }
            let card = if let Some(sample) = lessons.filter(|_| error.is_none()) {
                sample
            } else if let Some(op) = operation {
                teach::card(path, op, *gleam, *reference, sources)?
            } else if let Some(code) = error {
                teach::repair(code)?
            } else if *bootstrap {
                teach::BOOTSTRAP.to_string()
            } else {
                teach::intro()
            };
            if *json {
                let mut answer = json!({"ok":topic.unknown.is_empty(),"version":env!("CARGO_PKG_VERSION"),"operation":operation,"markdown":card});
                if !topic.unknown.is_empty() {
                    answer["unknown"] = json!(topic.unknown);
                }
                show::json(&answer);
            } else {
                show::page(&card);
            }
            // The author still gets the lessons that there are.
            if !topic.unknown.is_empty() {
                let unknown = topic.unknown.iter().map(|name| Name(name).into());
                return Err(Diagnostic::project(
                    "C001",
                    shown![
                        "There is no lesson ",
                        Shown::list(unknown, ", "),
                        ". aivk teach lists them all."
                    ],
                ));
            }
            return Ok(());
        }
        Focus {
            operation,
            path,
            gleam,
        }
        | Fill {
            operation,
            path,
            gleam,
            ..
        } => {
            *sources = project::load_sources(path, if *gleam { gleam::EXT } else { EXT })?;
            let mode = if let Fill { emit, .. } = cmd {
                Some(*emit)
            } else {
                None
            };
            return operation::run(path, operation, sources, mode, *gleam);
        }
        Skeleton {
            operation,
            path,
            case,
        } => return skeleton::run(path, operation, case.as_deref(), sources),
        Repair { path, base, apply } => {
            // Like `check`, a failing project exits with 1. Its report is already on stdout.
            if !repair::run(path, base.as_deref().zip(apply.as_deref()))? {
                std::process::exit(1);
            }
            return Ok(());
        }
        New { path, web, records } => {
            return if *records {
                starter::web(path, starter::Profile::Records)
            } else if *web {
                starter::web(path, starter::Profile::Tasks)
            } else {
                create(path)
            };
        }
        Form {
            name,
            values,
            remove,
            usage,
            file,
            merge,
            update,
            project,
        } => {
            let (project, values) = contract::beside(project.as_deref(), name.as_deref(), values)?;
            if let Some(files) = merge {
                return contract::merge(&project, files);
            }
            return match (file, name) {
                (Some(file), _) => contract::shown(file),
                (None, Some(name)) if *update => contract::update(&project, name),
                (None, Some(name)) if *usage => contract::usage(&project, name),
                // The folder of a project, as for any other command.
                (None, Some(name))
                    if !name.is_empty() && Path::new(name).join(MANIFEST).is_file() =>
                {
                    contract::overview(Path::new(name))
                }
                (None, Some(name)) => contract::sheet(&project, name, &values, *remove),
                (None, None) => contract::overview(&project),
            };
        }
        Contract {
            kind,
            name,
            path,
            inputs,
            key,
            expect,
        } => {
            return contract::create(
                path,
                kind,
                name.as_deref(),
                inputs,
                key.as_deref(),
                expect.as_deref(),
            );
        }
        #[cfg(feature = "server")]
        Dev { path } => return dev::run(path, sources),
        #[cfg(feature = "server")]
        Repartition(args) => return args.run(),
        #[cfg(feature = "server")]
        Key {
            change: KeyChange::New { file, postgres },
        } => return root_key::new(file, postgres),
        Single { check, json } => return single::run(sources, *check, *json),
        Deploy { db, .. }
        | Rebalance { db, .. }
        | Placement { db, .. }
        | Grants { db, .. }
        | Audit { db, .. }
        | Migrate { db, .. }
        | Provision { db } => &db.path,
        People { change } => change.place()?,
        Judge(args) => &args.path,
        #[cfg(feature = "server")]
        Walk(args) => &args.path,
        #[cfg(feature = "server")]
        Compare(args) => &args.project,
        Discover { path, .. }
        | Describe { path, .. }
        | Run { path, .. }
        | Serve { path, .. }
        | Prepare { path, .. }
        | Build { path, .. }
        | Bundle { path, .. }
        | Check { path, .. }
        | Inspect { path, .. }
        | Context { path, .. } => path,
    };
    *sources = project::load(root)?;
    if let Prepare {
        target: Some(_),
        plan,
        ..
    } = cmd
    {
        project::check_client(root, sources)?;
        return prepare::javascript(*plan);
    }
    #[cfg(feature = "javascript")]
    if let Build {
        target: Some(BuildTarget::Javascript),
        ..
    } = cmd
    {
        #[cfg(feature = "native")]
        if matches!(
            cmd,
            Build {
                freestanding: true,
                ..
            }
        ) {
            return Err(Diagnostic::project(
                "J001",
                "Omit --freestanding for JavaScript.",
            ));
        }
        let dest = javascript::build(root, sources)?;
        show::whole(shown!["Built JavaScript · ", at(&dest)]);
        return Ok(());
    }
    // The only commands that go on without an approved comparison, or when a
    // recording contradicts a contract.
    let unsampled = match cmd {
        Audit { .. } | Grants { disable: true, .. } | Grants { history: true, .. } => true,
        // It compares the samples itself, before anybody has approved them.
        Inspect { samples: true, .. } => true,
        #[cfg(feature = "server")]
        Dispatch(opts) => !opts.delivers(),
        _ => false,
    };
    let app = match cmd {
        // An author asks these while a hole is still open.
        Discover { .. } | Describe { .. } | Context { .. } => project::check_open(
            &project::config(root)?,
            sources,
            &project::Beside::read(root)?,
        )?,
        _ if unsampled => project::check_without_samples(root, sources)?,
        Check { drawing, .. } if !drawing.browser => project::check_report(root, sources)?,
        Inspect { .. } => project::check_report(root, sources)?,
        _ => project::check(root, sources)?,
    };
    // Who learns what stands in the contracts before a program goes out, so whoever signs them or
    // runs `aivk grants` hears of a change.
    #[cfg(feature = "server")]
    let app = match cmd {
        Bundle { .. } | Deploy { dry_run: false, .. } => judge::walk::out(root, app, sources)?,
        _ => app,
    };
    let bundle = &app.bundle;
    hex_policy::announce(&app.external);
    let n = app.policies.len();
    if matches!(cmd, Build { .. } | Bundle { .. } | Run { .. })
        && let Err(unsigned) = app.contracts.release()
    {
        // An operator signs the files as they are, so leave the corrected ones to sign.
        let fits = match cmd {
            Build { .. } => runtime::portable(&app),
            #[cfg(feature = "server")]
            Bundle { out, .. } => bundle::fits(&app, bundle, out),
            _ => return Err(unsigned),
        };
        if fits.is_ok() && app.contracts.signable() {
            // The headers name each effect after this, so it is the last chance to ask.
            if ask(root, &app) {
                app.corrections.write(root)?;
            }
        }
        return Err(unsigned);
    }
    // A service calls nobody, so only its own contracts keep it from starting. The others
    // carry the same contracts into a database. Whoever looks, or stops all requests,
    // needs no approval.
    if matches!(
        cmd,
        Serve { .. }
            | Deploy { .. }
            | Migrate { .. }
            | Grants { disable: false, history: false, .. }
            | People {
                change: PeopleChange::Add { .. } | PeopleChange::Remove { .. } | PeopleChange::Own { .. } | PeopleChange::Erase { .. }
            }
            | Rebalance { .. }
            | Provision { .. }
    ) {
        app.contracts.granted()?;
    }
    if matches!(
        cmd,
        Check { json: false, .. } | Build { .. } | Bundle { .. } | Run { .. }
    ) {
        for note in app.contracts.notes() {
            show::warn(note);
        }
        // A build names the effect in the header, and a program performs it. So neither goes
        // on after a question that nobody could hear.
        if !ask(root, &app) && !matches!(cmd, Check { .. }) {
            return Ok(());
        }
    }
    #[cfg(feature = "server")]
    if matches!(
        cmd,
        Deploy { .. }
            | Rebalance { .. }
            | Grants { .. }
            | People { .. }
            | Audit { .. }
            | Migrate { .. }
            | Dispatch(_)
    ) && !bundle.files.is_empty()
    {
        return Err(Diagnostic::project(
            "P401",
            "Database lifecycle commands require an isolated transaction project.",
        ));
    }
    // The hosts of these commands read the root key. That of a service or of a pipe says by itself
    // that the file has a second line, and a change of the key needs it.
    #[cfg(feature = "server")]
    match cmd {
        Migrate { about: false, .. }
        | Audit { format_only: false, json: true, .. }
        | Serve { postgres: Some(_), .. }
        | Run { postgres: Some(_), .. } => root_key::given(&[root], false)?,
        Dispatch(_)
        | Rebalance { .. }
        | Deploy { dry_run: false, .. }
        | Grants { .. }
        | People { .. }
        | Audit { format_only: false, .. }
        | Migrate { .. }
        | Provision { .. } => root_key::given(&[root], true)?,
        _ => {}
    }
    match cmd {
        #[cfg(feature = "server")]
        Dispatch(opts) => dispatch::run(&app, opts)?,
        #[cfg(feature = "server")]
        Placement { db, key } => db.placement(&app, key)?,
        #[cfg(feature = "server")]
        Rebalance { db, watch_seconds } => db.rebalance(&app, *watch_seconds)?,
        #[cfg(feature = "server")]
        Deploy { db, dry_run } => db.deploy(&app, *dry_run)?,
        #[cfg(feature = "server")]
        People {
            change: PeopleChange::List { db },
        } => db.list_people(&app)?,
        #[cfg(feature = "server")]
        People {
            change: PeopleChange::Rename { old, new, db },
        } => db.rename(&app, old, new)?,
        #[cfg(feature = "server")]
        People {
            change: PeopleChange::Own { name, record, db },
        } => {
            let Some((kind, key)) = record.split_once('=') else {
                return Err(Diagnostic::project("P430", "Name the kind of the record and its key, as shop=main."));
            };
            db.own(&app, name, kind, key)?
        }
        #[cfg(feature = "server")]
        People {
            change: PeopleChange::Erase { name, db, expect, undo, called, list, from, .. },
        } => match (name, list, from) {
            (Some(name), ..) if *undo => db.undo(&app, name, called.as_deref(), list.as_deref())?,
            (_, Some(list), _) => db.erase_due(&app, list)?,
            (_, _, Some(list)) => db.erase_again(&app, list, expect.as_deref())?,
            (Some(name), ..) => db.erase(&app, name, expect.as_deref())?,
            _ => unreachable!("clap asks for one of them"),
        },
        #[cfg(feature = "server")]
        People {
            change: PeopleChange::Erased { db },
        } => db.erased(&app)?,
        #[cfg(feature = "server")]
        People { change } => {
            let own = match change {
                PeopleChange::List { .. } | PeopleChange::Own { .. } | PeopleChange::Rename { .. }
                | PeopleChange::Erase { .. } | PeopleChange::Erased { .. } => unreachable!("above"),
                PeopleChange::Add { name, .. } => {
                    database::People::Add(name, database::token_fingerprint()?)
                }
                PeopleChange::Remove {
                    name,
                    one_token: true,
                    ..
                } => database::People::Remove(name, database::token_fingerprint()?),
                PeopleChange::Remove { name, .. } => database::People::RemoveAll(name),
            };
            change.db().people(&app, &own)?
        }

        #[cfg(feature = "server")]
        Grants {
            db,
            expect,
            disable,
            leave,
            history,
        } => match history {
            true => db.history(&app)?,
            false => db.grants(&app, *expect, *disable, leave)?,
        },
        #[cfg(feature = "server")]
        Audit { db, format_only: true, json, .. } => db.declared_format(&app, *json)?,
        #[cfg(feature = "server")]
        Audit {
            db,
            deep,
            active,
            erased,
            json,
            ..
        } => db.audit(&app, *deep, *active, *json, erased.as_deref())?,
        #[cfg(feature = "server")]
        Migrate { db, about: true, expect, .. } => db.answers(&app, *expect)?,
        #[cfg(feature = "server")]
        Migrate { db, leaked, .. } => db.migrate(&app, *leaked)?,
        Discover {
            operation,
            query,
            json,
            ..
        } => discover::show(&app, sources, operation, query, *json)?,
        Describe {
            operation,
            json,
            signature,
            ..
        } => describe::show(&app, operation, *json, *signature)?,
        #[cfg(feature = "server")]
        Dev { .. } | Repartition(_) | Key { .. } => unreachable!(),
        Impact { .. }
        | Evidence(_)
        | Witness { .. }
        | CheckRule(_)
        | CheckPrivate { .. }
        | Derive(_)
        | Decide(_)
        | Advise(_)
        | Protocol { .. }
        | Single { .. }
        | New { .. }
        | Contract { .. }
        | Form { .. }
        | Teach { .. }
        | Skeleton { .. }
        | Repair { .. }
        | Ticket { .. }
        | Reading(_)
        | Compose { .. }
        | Focus { .. }
        | Fill { .. }
        | Generate { .. }
        | CheckGleam { .. } => {
            unreachable!()
        }
        #[cfg(feature = "native")]
        CheckTargets(_) => unreachable!(),
        Context {
            module,
            types,
            json,
            ..
        } => context::show(&app, module, *types, *json)?,
        Check { drawing, .. } if drawing.browser && app.pages.is_none() => {
            return Err(Diagnostic::project("Y010", "There is no site for the browser to check. Use aivk check without --browser."));
        }
        Check { json: true, drawing, .. } => {
            let mut info = json!({"ok":true,"entry":app.entry,"modules":n});
            external::report(&app, &mut info);
            app.replies.report(&app, &mut info);
            app.contracts.report(&mut info);
            if let Some(design) = app.pages.as_ref().and_then(|site| site.looks.as_ref()) {
                info["contrast"] = json!(design.pairs);
            }
            let judged = app.pages.is_some().then(|| judge::check(root, &app, true, drawing)).transpose()?;
            if let Some(judged) = &judged {
                info["ok"] = json!(judged.good);
                info["judged"] = judged.report.clone();
            }
            let (notices, record) = record::Record::compare(root, &app);
            if !notices.is_empty() {
                let notices: Vec<_> = notices.iter().map(|notice| &notice.report).collect();
                info["notices"] = json!(notices);
            }
            show::json(&info);
            if notices.is_empty() || show::intact() {
                record.write(root, record::CHECKED);
            }
            if judged.is_some_and(|judged| !judged.good) {
                std::process::exit(1);
            }
        }
        Check { drawing, .. } => {
            let judged = app.pages.is_some().then(|| judge::check(root, &app, false, drawing)).transpose()?;
            if let Some(judged) = judged.as_ref().filter(|judged| !judged.good) {
                // As with `judge`, the findings are already out.
                if let Some(design) = app.pages.as_ref().and_then(|site| site.looks.as_ref()) {
                    for pair in &design.pairs {
                        show::warn(pair.line());
                    }
                }
                judged.lines.iter().cloned().for_each(show::warn);
                std::process::exit(1);
            }
            let modules = if n == 1 { "module" } else { "modules" };
            let count = app.effects.len();
            let functions = if count == 1 { "function" } else { "functions" };
            let mut line = vec![shown![
                "OK · ",
                n,
                " ",
                modules,
                " · ",
                count,
                " ",
                functions,
                " · types, architecture, and effects"
            ]];
            match app.replies.landed.len() {
                0 => {}
                1 => line.push(" · 1 outbound sample".into()),
                n => line.push(shown![" · ", n, " outbound samples"]),
            }
            if !app.replies.silent.is_empty() {
                let silent = app.replies.silent.iter().map(|answer| Name(answer).into());
                line.push(shown![
                    " · no recorded reply for ",
                    Shown::list(silent, ", ")
                ]);
            }
            show::say(Shown::join(line));
            if let Some(design) = app.pages.as_ref().and_then(|site| site.looks.as_ref()) {
                for pair in &design.pairs {
                    show::say(pair.line());
                }
            }
            if let Some(judged) = judged {
                judged.lines.into_iter().for_each(show::say);
                if cfg!(feature = "server") && app.service() {
                    show::say("aivk walk also says who learns a field that they may not read.".into());
                }
            }
        }
        #[cfg(not(feature = "server"))]
        Deploy { .. }
        | Rebalance { .. }
        | Placement { .. }
        | Grants { .. }
        | People { .. }
        | Audit { .. }
        | Migrate { .. }
        | Provision { .. }
        | Bundle { .. }
        | Serve { .. }
        | Inspect { crypto: true, .. } => return Err(server_required()),
        Prepare { plan, .. } => prepare::run(&app, !bundle.files.is_empty(), *plan)?,
        #[cfg(feature = "server")]
        Inspect { crypto: true, .. } => database::probe_cipher(&app)?,
        Judge(args) => {
            // As with `repair`, the report is already out.
            if !judge::run(root, &app, args)? {
                std::process::exit(1);
            }
        }
        #[cfg(feature = "server")]
        Walk(args) => {
            if !judge::walk::run(root, &judge::walk::sited(app), args)? {
                std::process::exit(1);
            }
        }
        #[cfg(feature = "server")]
        Compare(args) => {
            if !judge::compare::run(root, &app, args)? {
                std::process::exit(1);
            }
        }
        Inspect { samples: true, .. } => samples::review(root, &app)?,
        Inspect { web: true, .. } => show::json(web::document(&app)?),
        Inspect { json: true, .. } => {
            let mut info =
                json!({"ok":true,"entry":app.entry,"modules":app.policies,"effects":app.effects});
            external::report(&app, &mut info);
            outbound::report(&app.outbound, &mut info);
            if let Some(delivery) = &app.dispatch {
                info["dispatch"] = json!(delivery);
            }
            if app.mode == project::Entry::Private {
                info["privacy"] = json!({"principal":"authenticated","release":"owner","value":"Email","output":"Reply","effects":[]});
            }
            if let Some(gate) = &app.gate {
                info["access"] = gate.report();
            }
            if let Some(web) = &app.web {
                info["web"] = web.report.clone();
            }
            if let Some(rows) = &app.rows {
                info["records"] = rows.report.clone();
            }
            if let Some(site) = &app.pages {
                info["pages"] = site.report(&app.kinds);
            }
            if let Some(acts) = &app.acts {
                info["acts"] = acts.report(app.pages.as_ref());
            }
            if app.vote_shape.is_some() {
                info["transaction"] = json!({"namespace_shape": runtime::storage_shape(&app), "entry":"typed", "writes":if app.web.as_ref().is_some_and(|web|web.records.is_some()) {"parent_vote_and_record_operations"} else {"exact_value"}, "storage":"postgres"});
            }
            if let Some(storage) = database::storage_report(&app) {
                #[cfg(feature = "server")]
                if matches!(&app.storage, Some(database::Storage::Transaction(..))) {
                    info["required_storage_format"] = json!(db_policy::STORAGE_FORMAT);
                }
                info["storage"] = storage;
            }
            if !bundle.files.is_empty() {
                info["infrastructure"] = bundle.report();
            }
            show::json(&info);
        }
        Inspect { .. } => {
            for (name, policy) in &app.policies {
                show::say(shown![
                    Name(name),
                    " · direct grants ",
                    "{",
                    context::grants(policy),
                    "}"
                ]);
                for (symbol, row) in &app.effects {
                    if let Some((module, f)) = symbol.split_once('.')
                        && module == name
                    {
                        let vis = if policy.exports.contains(f) {
                            "pub"
                        } else {
                            "   "
                        };
                        let row = row.iter().map(|effect| Name(effect).into());
                        show::say(shown![
                            "  ",
                            vis,
                            " ",
                            Name(f),
                            " ! {",
                            Shown::list(row, ", "),
                            "}"
                        ]);
                    }
                }
            }
            if let Some(site) = &app.pages {
                show::say(shown!["pages/", Name(&site.module), " · the effects of each page"]);
                for page in &site.pages {
                    let row = page.effects.iter().map(|effect| Name(effect).into());
                    let address = &show::Message::from(page.shown());
                    // With several kinds of record each field has the name of its kind in front.
                    let read = app.kinds.iter().filter(|kind| page.reads_kind(&kind.name));
                    let read: Vec<_> = read.flat_map(|kind| {
                        let several = app.kinds.len() > 1;
                        let own = move |field: &str| if several { format!("{}.{field}", kind.name) } else { field.to_owned() };
                        kind.readers().into_iter().map(move |(field, role)| (own(field), role.to_owned()))
                    }).collect();
                    let who = match page.reads() {
                        true => {
                            let field = |(field, role): &(String, String)| match role.as_str() {
                                "member" if page.closed => Name(field).into(),
                                role => shown![Name(field), " (", Name(role), ")"],
                            };
                            let who = if page.closed { " · signed in" } else { " · everybody" };
                            shown![who, " · can show ", Shown::list(read.iter().map(field), ", ")]
                        }
                        false => shown![""],
                    };
                    show::say(shown!["  ", Name(&page.name), " ", address, " ! {", Shown::list(row, ", "), "}", who]);
                }
                if let Some(acts) = &app.acts {
                    show::say(shown!["acts/", Name(&acts.module), " · what each page offers"]);
                    let (every, own) = acts::shown(acts, site);
                    let every = (!every.is_empty()).then(|| ("Every page".to_owned(), every));
                    for (page, all) in every.into_iter().chain(own).filter(|(_, all)| !all.is_empty()) {
                        let all = all.iter().map(|act| Name(act).into());
                        show::say(shown!["  ", Name(&page), " · ", Shown::list(all, ", ")]);
                    }
                    let nowhere = acts.all.iter().filter(|act| acts.offered(act, Some(site)).is_empty());
                    let nowhere: Vec<_> = nowhere.map(|act| Name(&act.name).into()).collect();
                    if !nowhere.is_empty() {
                        show::say(shown!["  No page · ", Shown::list(nowhere, ", ")]);
                    }
                }
            }
        }
        #[cfg(feature = "native")]
        Build {
            target: Some(BuildTarget::Aarch64Linux),
            ..
        } => {
            if !bundle.files.is_empty() {
                return Err(Diagnostic::project(
                    "N001",
                    "Native builds cannot include infrastructure plans.",
                ));
            }
            let dest = arm64::build(root, &app)
                .map_err(|error| app.corrections.refused(error, sources))?;
            app.corrections.write(root)?;
            show::whole(shown!["Built Linux ARM64 · ", at(&dest)]);
        }
        Build { .. } => {
            runtime::portable(&app)?;
            app.corrections.write(root)?;
            // Without a main the pages are the whole program.
            if app.mode != project::Entry::Pages {
                let dest = bundle.build(root, &app)?;
                show::whole(shown!["Built · ", at(&dest)]);
            }
            if let Some(site) = &app.pages {
                let built = pages::write(root, &app, site)?;
                let folder = at(&built.folder);
                let pages = if built.pages == 1 { " page · " } else { " pages · " };
                let files = if built.files == 1 { " other file" } else { " other files" };
                let missing = if built.missing { "404.html · " } else { "" };
                show::whole(shown!["Built · ", folder, " · ", built.pages, pages, missing, built.files, files]);
                for page in built.others {
                    show::whole((&show::Message::from(page)).into());
                }
            }
        }
        #[cfg(feature = "server")]
        Bundle { out, json, .. } => {
            let dest = bundle::build(root, &app, bundle, out)?;
            match json {
                true => show::json(&json!({"ok":true,"bundle":dest,"findings":app.findings})),
                false => show::whole(shown!["Bundled · ", at(&dest)]),
            }
        }
        Run { postgres, .. } => runtime::run(&app, postgres.as_deref(), false)?,
        #[cfg(feature = "server")]
        Provision { db } => runtime::run(&app, Some(&db.postgres), true)?,
        #[cfg(feature = "server")]
        Serve {
            postgres: Some(namespace),
            port,
            https,
            ..
        } => {
            if app.mode != project::Entry::Transaction || !bundle.files.is_empty() {
                return Err(Diagnostic::project(
                    "I004",
                    "--postgres requires a transaction entry without separate HTTP plans.",
                ));
            }
            if let Some(path) = https
                && (!app.service() || !path.is_absolute())
            {
                return Err(Diagnostic::project(
                    "I004",
                    "--https requires a web service with roles and an absolute deployment file path.",
                ));
            }
            let artifact = bundle.build(root, &app)?;
            runtime::serve(&artifact, namespace, *port, &app, https.as_deref())?;
        }
        #[cfg(feature = "server")]
        Serve { port, https, .. } if pages::sited(&app) && bundle.files.is_empty() => {
            if https.as_ref().is_some_and(|path| !path.is_absolute()) {
                return Err(Diagnostic::project(
                    "I004",
                    "--https takes the absolute path of a deployment file.",
                ));
            }
            runtime::serve_site(root, &app, *port, https.as_deref())?;
        }
        #[cfg(feature = "server")]
        Serve { https: Some(_), .. } => {
            return Err(Diagnostic::project(
                "I004",
                "--https goes with a site or with --postgres NAMESPACE.",
            ));
        }
        #[cfg(feature = "server")]
        Serve { port, workers, .. } => bundle.serve(root, &app, *port, *workers)?,
    }
    Ok(())
}
/// A long equation is a deep tree, and each pass calls itself on its way down. The system
/// takes memory for this stack only as far as a program uses it. See equations::DEPTH.
const STACK: usize = 512 << 20;

fn main() -> ExitCode {
    let kit = std::thread::Builder::new().stack_size(STACK).spawn(run);
    let ended = kit.expect("a thread for the Kit").join();
    ended.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

fn run() -> ExitCode {
    let mut given = std::env::args_os().collect();
    let unknown = teach::unknown(&mut given, &<Cli as clap::CommandFactory>::command());
    let (mut args, parsed) = show::arguments::<Cli>(given);
    if let Action::Teach { topic, .. } = &mut args.cmd {
        topic.unknown = unknown;
    }
    if let Action::Evidence(options) = &args.cmd {
        return assurance::run(options);
    }
    let (_, matches) = parsed.subcommand().expect("required command");
    let mut sources = BTreeMap::new();
    if let Err(d) = execute(&args.cmd, matches, &mut sources) {
        // Whoever sees the refusal must not find an older artifact to ship.
        if let Action::Build { path, .. } = &args.cmd {
            contract::withdraw(path, &d);
        }
        let is_gleam = matches!(
            args.cmd,
            Action::CheckGleam { .. }
                | Action::Generate { gleam: true, .. }
                | Action::Ticket { gleam: true, .. }
                | Action::Compose { gleam: true, .. }
                | Action::Focus { gleam: true, .. }
                | Action::Fill { gleam: true, .. }
                | Action::Teach { gleam: true, .. }
        );
        #[cfg(feature = "native")]
        let targets = matches!(args.cmd, Action::CheckTargets(_));
        #[cfg(not(feature = "native"))]
        let targets = false;
        d.report(
            &sources,
            targets
                || matches!(
                    args.cmd,
                    Action::Impact { json: true, .. }
                        | Action::Witness { .. }
                        | Action::CheckRule(_)
                        | Action::Derive(_)
                        | Action::Decide(_)
                        | Action::Advise(advice::Args { json: true, .. })
                        | Action::Protocol { json: true, .. }
                        | Action::Audit { json: true, .. }
                        | Action::Judge(judge::Args { json: true, .. })
                        | Action::Single { json: true, .. }
                        | Action::Describe { json: true, .. }
                        | Action::Discover { json: true, .. }
                        | Action::Repair { .. }
                        | Action::Generate { .. }
                        | Action::Ticket { .. }
                        | Action::Reading(_)
                        | Action::Compose { .. }
                        | Action::Teach { json: true, .. }
                        | Action::CheckGleam { .. }
                        | Action::Fill { .. }
                        | Action::Focus { .. }
                        | Action::Check { json: true, .. }
                        | Action::Bundle { json: true, .. }
                        | Action::Prepare { .. }
                        | Action::Inspect { json: true, .. }
                        | Action::Inspect { crypto: true, .. }
                        | Action::Context { json: true, .. }
                ),
            if is_gleam { gleam::EXT } else { EXT },
            matches!(args.cmd, Action::Single { .. }),
        );
        return show::ended(false);
    }
    show::ended(true)
}
