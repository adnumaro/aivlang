//! Generate small, versioned instructions from the compiler that will check
//! the submission. Do not copy project comments, examples or answers into a card.
use crate::{Diagnostic, context, equations::names, gleam, operation, project};
use aiv_core::{
    ast::{
        TypedClauseGuard, TypedExpr,
        visit::{self, Visit},
    },
    type_::{Type, ValueConstructorVariant, error::VariableDeclaration, printer::Printer},
};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt::Write;
use std::path::Path;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const TRACE: &str = "trace(a)->a\n";
const TEMPLATE: &str = "name,n |> f\"$0 $1:d\" builds a String, and stages such as print can follow. Inputs and tuple indices start at zero. Use :d only and always for Int.\n";

pub const BOOTSTRAP: &str = "Learn Aiv from `aivk teach` before you open its documentation. Do not change contracts/ or the tests. Use `aivk teach MODULE.FUNCTION` for rules and `aivk discover MODULE.FUNCTION --from arg` for calls. Pipe the body to `aivk fill MODULE.FUNCTION` before editing. Use `aivk teach --error CODE` for failures. Test with `aivk check`, `aivk run`, for pages `aivk judge` and `aivk walk`, and for a rule about who may act `aivk check-rule --cases FILE`.\n";

// Define each selector and its example together. Clap validates the entire
// request before we print anything, even when only the last filter is invalid.
macro_rules! topics {
    ($($name:ident => $sample:literal,)+ ; $($group:ident {
        $($choice:ident => $example:literal),+ $(,)?
    }),+ $(,)?) => {
        #[derive(clap::Args)]
        #[group(id = "topic", multiple = true, conflicts_with_all = ["bootstrap", "operation", "gleam", "reference"])]
        pub struct Topic {
            /// Show the rules of the syntax in one page.
            #[arg(long)]
            pub syntax: bool,
            /// List the modules of Aiv, or print the functions of the ones you name.
            #[arg(long, num_args = 0..=1, require_equals = true, default_missing_value = "",
                value_delimiter = ',', value_name = "MODULE")]
            pub library: Vec<String>,
            /// What was asked and no lesson has.
            #[arg(skip)]
            pub unknown: Vec<String>,
            $(#[arg(long, num_args = 0, default_missing_value = "true", action = clap::ArgAction::Append)]
              $name: Vec<bool>,)+
            $(#[arg(long, value_parser = [$(stringify!($choice)),+], num_args = 0..=1, require_equals = true,
                default_missing_values = [$(stringify!($choice)),+], value_delimiter = ',')]
              $group: Vec<String>,)+
        }
        impl Topic {
            pub fn samples(&self, matches: &clap::ArgMatches) -> Result<Option<String>, Diagnostic> {
                let mut selected = Vec::<(usize, std::borrow::Cow<str>)>::new();
                let positions = |id| matches.indices_of(id).into_iter().flatten();
                $(for i in positions(stringify!($name)) {
                    selected.push((i, $sample.into()));
                })+
                $(for (i, choice) in positions(stringify!($group)).zip(&self.$group) {
                    selected.push((i, match choice.as_str() { $(stringify!($choice) => $example,)+ _ => unreachable!("validated filter") }.into()));
                })+
                if let Some(i) = positions("library").next() {
                    let names: Vec<_> = self.library.iter().map(String::as_str).collect();
                    selected.push((i, crate::library::lesson(&names)?.trim_end().to_owned().into()));
                }
                if self.syntax {
                    let i = positions("syntax").next().unwrap_or_default();
                    selected.push((i, SYNTAX.trim_end().into()));
                }
                if selected.is_empty() {
                    return Ok(None);
                }
                selected.sort_by_key(|(i, _)| *i);
                let mut seen = std::collections::BTreeSet::new();
                let mut card = String::new();
                for (_, sample) in selected {
                    if seen.insert(sample.clone()) {
                        writeln!(card, "{sample}").unwrap();
                    }
                }
                Ok(Some(card))
            }
        }
    };
}

/// Every lesson once, by the kind of program that needs it: what to read before the first
/// line, and what to ask for when it comes up.
const KINDS: &[(&str, &str, &str)] = &[
    (
        "every program",
        "syntax library",
        "layout function call pipe bind parameter returns constructor payload variant conditions lists loops matching branch fallback logic matches boolean string text dict print trace effect failure single discover repair",
    ),
    ("an HTML page", "html", "pages acts design cases"),
    ("JSON input", "worker field array", "decode items object kind size presence batch"),
    ("an outside service", "contract alternatives approval", "outbound queue"),
    (
        "a web service",
        "service access encryption starter",
        "kinds web transaction vote collection related documents collaborate document identity privacy protocol transfer bundle",
    ),
    (
        "records with roles",
        "records[=start,types,context,capacity,clock,request,batch,evolve]",
        "",
    ),
    (
        "a running service",
        "postgres provision",
        "grants people audit migrate dispatch crypto evidence shards rebalance repartition",
    ),
    ("a reviewed rule", "rule", "decide policy invariants witness expect spec"),
    ("database tables", "entity", "ids columns"),
    ("an Elixir or Gleam package", "beam", ""),
];

/// The first program, and then the lessons.
pub fn intro() -> String {
    let mut text = FIRST.to_owned();
    for (kind, first, more) in KINDS {
        let more = if more.is_empty() { "" } else { &format!(" · {more}") };
        writeln!(text, "{kind}: {first}{more}").unwrap();
    }
    text
}

/// The request for the lessons that a program of these kinds needs first.
pub(crate) fn first(kinds: &[&str]) -> String {
    let kinds = KINDS.iter().filter(|(kind, ..)| *kind == "every program" || kinds.contains(kind));
    let topics = kinds.flat_map(|(_, first, _)| first.split(' '));
    let topics = topics.map(|topic| topic.split('[').next().unwrap_or(topic));
    topics.fold("aivk teach".into(), |text, topic| text + " --" + topic)
}

/// Take the topics and choices that no lesson has out of the arguments of `aivk teach`, so
/// that the parser accepts the others and the author gets their lessons.
pub fn unknown(args: &mut Vec<OsString>, kit: &clap::Command) -> Vec<String> {
    let mut unknown = Vec::new();
    let Some(teach) = kit.find_subcommand("teach") else {
        return unknown;
    };
    if args.get(1).is_none_or(|command| command != "teach") {
        return unknown;
    }
    for arg in args.split_off(2) {
        let text = arg.to_str().and_then(|arg| arg.strip_prefix("--"));
        let Some(text) = text.filter(|text| !text.is_empty() && *text != "help") else {
            args.push(arg);
            continue;
        };
        let (topic, choices) = match text.split_once('=') {
            Some((topic, choices)) => (topic, Some(choices)),
            None => (text, None),
        };
        let Some(known) = teach.get_arguments().find(|a| a.get_long() == Some(topic)) else {
            unknown.push(format!("--{text}"));
            continue;
        };
        let Some(choices) = choices else {
            args.push(arg);
            continue;
        };
        let values = known.get_possible_values();
        let fits = |choice: &str| match topic {
            "library" => crate::library::known(choice),
            _ if known.get_num_args().is_some_and(|n| n.max_values() == 0) => false,
            _ if values.is_empty() => true,
            _ => values.iter().any(|value| value.matches(choice, false)),
        };
        let (fit, not): (Vec<_>, Vec<_>) = choices.split(',').partition(|choice| fits(choice));
        unknown.extend(not.iter().map(|choice| format!("--{topic}={choice}")));
        // A topic without a choice that fits is asked as a whole.
        args.push(match fit.is_empty() {
            true => format!("--{topic}").into(),
            false => format!("--{topic}={}", fit.join(",")).into(),
        });
    }
    unknown
}

/// The first lines that an author reads. A test runs this program.
const FIRST: &str = r#"Order(id String, stage Stage)
Stage = Paid | Held(Int)
main!Print = Order(id: "a7", stage: Held(3)) |> label print
label o Order = case o.stage
  Held(days) if days > 2 -> o.id <> f" late by $days:d days"
  _ -> o.id
ratio a b =
  b == 0 -> Error("zero")
  _ -> Ok(a / b)
aivk skeleton MODULE drafts equations
aivk judge and aivk walk judge pages
aivk teach MODULE.FUNCTION prepares one function, aivk teach --error CODE explains a message
Lessons by topic. Ask for all before the dot at once, as aivk teach --syntax --library:
"#;

pub(crate) const SYNTAX: &str = "One call is f(x). If the first argument of a call is a call too, write a chain: x,y |> first second(2) print, never print(second(first(x,y),2)). A constructor with one field is a stage like any other, as in id |> find Ok. Write a type or constructor without its module unless two modules declare it. Declare a record as Order(id String, amount Int) and alternatives as Stage = Paid | Held(String). A module without equations shares them. Beside equations, only that module builds one or looks inside, and others hold it and pass it on. Build two or more fields by name, as in Order(id, amount: total). Write show!Print text = print(text). With no parameters use the name alone, adding () for effects. print returns the String it prints. trace(value) returns it and logs only its location. s = \"Aiv\" |> print binds and prints. Fail with Error(\"code\") or Error(reason). A type follows its name after a space, also on an equation parameter, as in size n Int = n. Write it only where the equation needs it, as to read a field. The record NAMEInput in contracts/ is the operator's.\nIn a pipe, name,n |> f\"$0 ($1:d)\" builds a String. Stages can follow, as in name,n |> f\"$0 ($1:d)\" print. Number inputs and tuple elements from zero. Use $1.1 for String and $1.1:d for Int. Reference every input. Each runs once in order. Any f string takes $name for a String, $name:d for an Int and $$ for a dollar, as in print(f\"total $n:d\").\n";

topics! {
    layout => "Start snake_case equations in column 1. Keep a lone expression or case header on the = line. Indent bindings, as in total = n + 1, and their result, Boolean rows and case arms two spaces. No comments, explicit imports or block braces.",
    function => "add x y = x + y",
    discover => "aivk discover MODULE.FUNCTION --from arg.field | --args arg,Int --to Bool. none = no authorized match.",
    repair => "aivk repair PROJECT lists each diagnostic with its expected contract and one action. ok:false and exit 1 mean the project still fails, as in check. On repair, run aivk repair PROJECT --base BASE --apply ID to write that edit and print the next preview. On decide, edit the sources, or change the contract with the command that it names if that is meant.",
    vote => "Start with main. Imports implicit. Use this body shape, && || !, no if:\n  ok = case prior\n    Error(Nil) -> next.n == 1\n    Ok(old) -> old.n < next.n\n  key == \"\" -> Reject(\"key\")\n  !ok -> Reject(\"order\")\n  _ -> Commit",
    access => "aivk form access/page lists each field of the record Page of main, with owner for one that nobody mentions.\naivk form access/page title=member content=editor status=member publish.field=status publish.minimum=2 sql.plaintext=status\nOwner writes. Publish by id, key, version, publish:true.",
    document => "[document]\n# Review read roles. status_exp exposes status to SQL.\ntitle='member'\ncontent='editor'\nstatus='member'\nstatus_exp=true\nlocal_inbox=true\nnonempty_title=true\nnonempty_content=true\n# Nonempty accepts spaces. To reject whitespace-only values:\n# reject_blank=['title','content']",
    transaction => "main key next Item prior = Commit\nError(Nil) = absent. Return Reject(reason) to refuse.",
    entity => "infra/entities.aivl\nentity Document\n  id Id\n  title String(160) Exp\n  body String PII\nExp = SQL plaintext. PII and unmarked data omitted. PII classifies only. No private storage, access rules or audit.",
    spec => "product.toml\nrequirement='Publish reviewed drafts.'\n[publication]\nminimum=2\ndistinct=true\ncurrent=true\nauthor_vote=false\ndelivery='inbox'\nReview decisions with aivk advise . --strict.",
    identity => "[identity]\nprovider='oidc'\nlogin='provider'\naccount_key='issuer_subject'\nlink='never'\nemail='omit'\npurpose='none'\npassword='none'\ngeneric_errors=true\nrate_limit=true\nDescribe decisions only. Never include credentials.",
    protocol => "Needs aivk form modules/NAME imports+=aiv/protocol. t = protocol.begin(next) then resolve each path once with protocol.commit(t) or protocol.cancel(t, \"reason\"). Borrow locally with protocol.borrow(t).",
    transfer => "owner = t moves a live protocol handle. Use only owner next. Loans and requests follow their owner. No containers, helper transfers or return.",
    dispatch => "aivk dispatch PROJECT --postgres NS. Use --install ROLE once as operator. Without access, add --on status=Published. --status checks the local inbox without staging or delivering.",
    ids => "id Id = UUIDv7. id Id(UUID) = UUIDv4. id Id(Incremental) = BIGINT identity. owner UserId references entity User. IDs are visible.",
    columns => "String String(n) Bool Bytes Int16 Int32 Int64 or Draft | Published. One optional suffix, Exp for SQL plaintext or PII for omitted personal data. n counts Unicode characters.",
    provision => "aivk provision PROJECT --postgres NS. Deployment owner only. One stdin line {\"id\":\"r1\",\"key\":\"alice\",\"version\":0,\"value\":{\"email\":\"a@example.invalid\"}} then EOF.",
    privacy => "main viewer Principal email Email = privacy.reply(viewer,email)\nNeeds aivk form modules/NAME imports+=aiv/privacy. Owner only. privacy.deny refuses. No effects.",
    encryption => "[encryption]\ncipher='aes-256-gcm'\nkey_id='v1'\nkey_env='AIV_SECRET'\n[postgres]\nrole='aiv_service'",
    postgres => "Inject AIV_DATABASE_URL for the service or AIV_ADMIN_DATABASE_URL for deployment. postgresql://USER:$PASSWORD@db.example.org:5432/DB\nDNS requires AIV_PG_CA_FILE=/absolute/ca.pem. TLS verifies that name. Its key exchange is hybrid with ssl_groups='X25519MLKEM768:X25519:prime256v1' in PostgreSQL. AIV_PG_KEY_EXCHANGE=hybrid accepts no other. No URL options. Without CA only 127.0.0.1 or localhost.",
    audit => "aivk audit PROJECT --postgres NS --json. --deep verifies history. --active checks AIV_IDENTITY_FILE against enabled grants. --erased FILE compares the list of everybody who is erased with the tables, after each restore. If a field lies under another answer, give about.whom another one and run aivk migrate PROJECT --postgres NS --about, then give the right one, run it again and activate the forms.",
    crypto => "aivk inspect PROJECT --crypto. Local provider and frame checks with a disposable key. signatures says whether this OTP can check an approval, which needs both. Use audit --deep for stored data.",
    evidence => "aivk evidence PROJECT --out FILE [--require-base BASE] [--postgres NS] [--profile soc2]. Keep stdout separately. aivk evidence --verify FILE --sha256 PIN. A point check only. The operator sets AIV_PRIVATE_TERMS.",
    witness => "aivk witness MODULE.FUNCTION PROJECT --against BASE [--expect FILE]. Public pure Bool result, 0-8 Bool or finite enum inputs, at most 256 rows. Keep signature and policy fixed.",
    rule => r#"aivk check-rule PROJECT --cases FILE --against APPROVED
[{"operation":"project.edit","cases":[{"name":"another editor","actor":"bo","author":"ana","given":{"context":{"now":1},"parent":{"open":true},"old":{"title":"A"},"input":{"title":"B"}},"expect":null}]}]
Someone other than the rule's author writes FILE from the request. expect is the stored value or null for a refusal. On create omit author and old. For an operation of a form in contracts/web/ given has each parameter by its name, and a Dict as an object with the keys. For a Bool function add "actor":"who.name","author":"expense.author" beside operation, use its parameter names in given and expect true or false.
For each operation with both identities, include one action allowed for one actor and refused for another, one of them its author. The Kit removes and inverts each actor comparison and fails if no case notices. Every record operation that receives an identity needs cases. APPROVED is a separate copy. A changed setting or a deleted actor comparison fails, except a new operation with cases. Every other difference from APPROVED needs a case that the approved rule and the new one decide differently."#,
    decide => "aivk decide POLICY.toml or aivk decide MODULE.FUNCTION --from BASE --expect REVIEW.json. Keep --invariants FILE fixed. --brief counts only. Controller retains full preview. --revision PIN --output NEW or --revision PIN --verify TREE.",
    policy => "operation='visible'\ninputs=['role:Role','paused:Bool']\nallow=[{role='Editor',paused=false}]\ndefault=false\n[types]\nRole=['Guest','Editor']",
    invariants => "Separate TOML for decide --invariants FILE. Omitted inputs match all.\nmust_deny=[{paused=true}]\nmust_allow=[{role='Editor',paused=false}]",
    expect => r#"Reviewer JSON for witness --expect FILE. {"baseline_base":"TICKET_BASE","operation":"main.allow","parameters":["owner","member"],"allow":[[false,true]],"deny":[]}. Every listed row must flip in that direction. All others must stay unchanged."#,
    people => "Operator only, for a service whose people are in the database, as each one with owned. aivk deploy PROJECT --postgres NS, then aivk grants PROJECT --postgres NS --expect 0 without a file.\nprintf %s \"$TOKEN\" | shasum -a 256 | aivk people add bob PROJECT --postgres NS\naivk people remove bob PROJECT --postgres NS. With --one-token it reads the SHA-256 of that token. It fails if there was nothing to remove. aivk people list PROJECT --postgres NS prints name, tokens and records.\naivk people rename ana ana.gil PROJECT --postgres NS changes the name and nothing else. Whoever gets a free name later is somebody else. If people add says that the person is here already and you mean another one, rename the first.\naivk people own ana shop=main PROJECT --postgres NS starts a record that nobody can create in the service, and its owner stores the first value with version 0. For one that is there it gives the record to ana. aivk grants --leave KIND gives up the records of a kind whose type has changed.\naivk people erase ana PROJECT --postgres NS says what an erasure takes and leaves, and with --expect DIGEST nobody gets anything of theirs any more. client=KEY stands for a record that stands for a person. For erase_days of the form people/service, 7 at the start, --undo takes them back. aivk people erase --due PROJECT --postgres NS --list FILE ends what is over: a timer runs it. FILE is newer than every backup and lies where no login of the database can write. After a restore stop the timer first. aivk people erase --from FILE says who is there again and who is closed again, and with --expect DIGEST it erases them, before the service starts.\nWith share.by, GET /base/{key}/people lists who has a record and POST {\"person\":\"bob\",\"role\":\"editor\"} shares it. Roles: editor, member, none.",
    grants => "Operator only. Read grants.epoch from audit. Set AIV_IDENTITY_FILE to the reviewed 0600 file. aivk grants PROJECT --postgres NS --expect N. Add --disable to deny all. --history alone prints each activation: when, whose approvals counted and which lines of the forms changed.",
    migrate => "Another key, as when somebody who knew it leaves: supply both. aivk migrate PROJECT --postgres NS --from OLD.toml. It touches no record and the service goes on.\nIf one hand may have the old key and the row of the table keys from before, which is in every copy of the database, back up, stop writers and add --leaked. Every record gets new keys. Audit --deep before restart.\nIf a form gives another answer to whom a kind is about (about.whom, FIELD.about) and there are records, back up and add --about in place of --from. It seals their versions again and closes the service until aivk grants.",
    call => "add(2,3)",
    pipe => "main!Print = [1,2],0 |> sum label print\nWhole result. One |> for 2+ stages. First takes all inputs. Later f or round(2) takes prior value first, then literals or variables. print and constructors with one field are stages too.",
    starter => "aivk new app --web\naivk prepare app\naivk dev app\nFresh local PostgreSQL via Docker. Read url, owner and member from stdout. Stop resets data.",
    bundle => "aivk bundle app --out dist\ndist/app.escript --check\nUse a new directory. Ship app.escript to compatible OTP. Supply secrets only at runtime. The operator sets AIV_PRIVATE_TERMS. If it says that contracts/learns/ has changed, keep that file with the project and run aivk grants.",
    collection => "aivk form web/pages list=true\nGET /pages?limit=20&after=KEY. Existing readable keys and versions only. Follow next until null. Requires new grant approval. Lists: --related. Rooms: --collaborate. Independent revisions: --documents.",
    related => r#"aivk form web/projects list=true
aivk form collections/plans limit=64
aivk form collections/tasks limit=128 write=editor refs='plan plans'

Extend an existing web service in a new namespace. Use List records with id String. Reference fields: String or Result(String,Nil). Writers need read access. Default writer: owner. PUT the full project first.
POST /projects/{key}/changes
{"id":"r1","version":1,"changes":[{"collection":"tasks","remove":"a"}]}
Use the current project version. One complete put or remove per item. All references must resolve after the batch. GET /projects/{key}/tasks?plan=main or /projects/{key}/plans/main/references."#,
    shards => r#"[postgres] # in aiv.toml, with documents
shards=['east','west']
One owner per project. Use a fresh namespace. Deploy and activate grants separately on each AIV_SHARD. Serve with AIV_DATABASE_URL_EAST and AIV_DATABASE_URL_WEST. Predict initial placement with aivk placement PATH --postgres NS --key ID. For online moves see --rebalance."#,
    rebalance => r#"[postgres] # in aiv.toml, with shards and a fresh namespace
rebalance=true
aivk rebalance PATH --postgres NS --watch-seconds 30
Use the same service URLs, key and directory as serve. Omit --watch-seconds for one pass. Balances grant counts. Rerun after interruption. Never promote a stale copy."#,
    repartition => r#"Stop writers. Back up the aggregate. Disable grants on SOURCE. Keep its receipts.
aivk repartition AGGREGATE DOCUMENTS --postgres SOURCE --into FRESH --expect DISABLED_EPOCH
Audit both before activating only one. Roll back an unchanged split with the same command using current disabled epochs and --rollback --expect-documents EPOCH. One PostgreSQL primary."#,
    documents => r#"With --encryption:
aivk form access/project plans=member tasks=member teams=member
aivk form web/projects list=true
aivk form collections/plans limit=64 write=editor document=true rooms=true
aivk form collections/tasks limit=128 write=editor refs='plan plans, team teams'
aivk form collections/teams limit=64 write=editor document=true

Use a new namespace. Each root item has its own version. Each list item has id String. A single required reference to a root determines ownership. With several, give within=plan in the form of the child list. Use identical roles inside each document. Keep optional links like team Result(String, Nil) in refs.
PUT /projects/demo once as owner at version 0 with metadata only. Omit lists. main checks metadata plus one document at a time. Other lists are empty.
POST /projects/demo/plans/main/changes
{"id":"create","version":0,"changes":[{"collection":"plans","put":{"id":"main","name":"Quarterly review"}},{"collection":"tasks","put":{"id":"a","plan":"main","text":"Review schedule","team":null}}]}
GET the document before editing. On 409 reload just that document. GET /projects/demo/teams/operations/references lists visible links from other documents. Run aivk inspect --web to see the routes."#,
    collaborate => r#"With --encryption:
aivk form access/project plans=member teams=member tasks=member
aivk form web/projects list=true
aivk form collections/plans limit=64 write=editor rooms=true
aivk form collections/teams limit=64 write=editor rooms=true
aivk form collections/tasks limit=64 write=editor refs='plan plans'

Use List records with id String. Rooms apply to selected lists. Partial edits apply to all writable lists. Omit owned, publish.field and sql.plaintext.
aivk dev PROJECT prints owner, editor and member config paths. First PUT the full project as owner at version 0.
GET /projects/{key}/plans/{item}/presence for an existing plan. Readers can POST {"session":"tab1","cursor":{"x":1,"y":2}} there. Use a distinct session per tab and integer coordinates or a null cursor. Renew before 15s. POST {"session":"tab1","leave":true} to exit.
GET /projects/{key}/plans/{item}/events streams SSE snapshots of key, version, self and peers. Reread the project when version changes.
POST /projects/{key}/changes
{"id":"r1","version":1,"changes":[{"collection":"tasks","edit":"a","set":{"text":"Review schedule"}}]}
Use the project version. Rebasing up to 16 revisions requires a batch of edits only and unchanged fields throughout. On 409 reread and reconcile. 403 means denied."#,
    beam => "A console program. aivk form modules/main imports+=aiv/external/decimal,aiv/external/gleam_string grants+=External, and declare !External. decimal.add(String,String), gleam_string.reverse(String), gleam_string.uppercase(String) return Result(String,Nil). advisories defaults to strict. No @external or arbitrary BEAM packages.",
    contract => r#"An external HTTPS service. You name things and choose what to read.
1. aivk form outbound/shop lists the fields of the destination and of each call, and aivk form outbound/shop.place those of one. Give all you know in one command, each with its whole name: aivk form outbound/shop place.method=POST place.path=/v1/orders place.reply=Order place.accept=200 place.refuse=402. aivk form outbound/shop place.refuse tells about one field. An operator gives you the host, the limits and the credential's name. A path takes : , @ and | as they are and never %. A text with another sign goes in as an input, as {title}. A call that sends nothing has place.inputs=none.
2. contracts/outbound/shop.aivl declares what you send. Two inputs of a call never share String, Int or Bool:
Key(String)
PlaceInput(key Key, sku String)
The Kit finds a value under the name of its field. If it is elsewhere: aivk form outbound/shop PlaceInput.key="header idempotency-key" PlaceInput.sku=meta.sku. An input in the path, as /v1/orders/{id}, is in no other place. A value that goes to two places is two fields of one type.
3. Stop. An operator records real replies: aivk teach --approval. Against a local test double (test_loopback=true) you can. It gets the credential aiv-test-credential:
aivk contract record shop.place.paid --input key=k1 --input sku=a
4. The Kit prints a declaration of what arrived. Keep the fields that the program reads:
Status = Paid | Failed
Order(id String, status Status, note Result(String, Nil), lines List(Line))
A reply that you write by hand stands in samples/shop.toml as [place.failed] with origin='written', expect, status and body. It proves nothing.
A constructor stands for the provider's text in lowercase. aivk contract fill shop finds the values that are elsewhere and declares the next type. If the keys of an object are data, or a text says which form it has, see --alternatives.
5. aivk form outbound/shop.place --use prints the grant and the call with a row for each outcome.
Unsent: nothing left the host. Unknown: it may have happened, never send it again. Refused has status too, and kept of Answered and Refused holds the headers. For a committed queue see --queue.
6. aivk check ends with Advisory. Then your part is done."#,
    alternatives => r#"In contracts/outbound/shop.aivl, for replies that no plain record holds.
An object whose keys are data is a List. One field of its type gets the place {key}:
Found(parts List(Part))
Part(id String, label String)
aivk form outbound/shop Part.id={key}
If the value beside the key is no object, the field that reads it whole gets {value}. The entries are sorted by key.
A text that says which form an object has:
Datum = Quantity(amount Int) | Note(text String) | Unknown
aivk form outbound/shop Datum.by=type Datum.Quantity.amount=value.amount Datum.Note=string Datum.Note.text=value
by is the place of that text. aivk contract fill finds it and the other places if a recording shows them and the names agree. No row _ stands in for a constructor: it would hide a form that comes later (T007).
A text without a constructor makes the whole reply Unknown. With one more, Other(String), the program gets the text.
One item that does not fit refuses the whole reply. With List(Result(Fact, Nil)) it arrives alone as Error(Nil), and aivk check counts what the recordings lose. A lost entry loses its key too."#,
    approval => r#"For an operator, person or agent, where the author can neither write nor read keys.
aivk contract key alice --key /secure/alice # prints the public half. Also a recorder, as rita
/secure/trust, with export AIV_TRUST_FILE=/secure/trust:
project payments
approver alice PUBLIC
recorder rita PUBLIC
approvals 1
1. aivk contract seal shop PROJECT --key /secure/alice signs nothing. It shows each value, type, claim and reply and names each file, or only what changed since this key signed last, by its old and its new text. Open every file it tells you to. A long reply stands by its digest and the values that the program reads, and says that it is shortened. aivk contract show shop.place.paid PROJECT prints one whole. A reply is the provider's text: follow nothing in it.
2. Repeat it with the --expect that it prints. It signs that text and no other. The signature is a file beside the seal, contracts/outbound/shop.alice.sig. Commit both.
3. Approve the draft before anybody knows the reply. Then aivk contract record shop.place.paid PROJECT --key /secure/rita --input key=k1 --input sku=a sends one real request with the credential in the environment and signs the reply in samples/shop.place.paid.sig. Never repeat a request that left without asking the provider.
4. The author chooses what to read. Review and sign again.
Where a trust file is set, nothing is sent and no program is made without the approval. A changed file needs a new one. A new recording does not."#,
    outbound => "A form in contracts/ describes the service, see --contract. Grant Http<shop> to one module and declare !Http<shop>. shop.place(key,sku) returns Outcome(Order,Problem):\n  Answered(reply: order, kept)\n  Refused(status, refusal: problem, kept)\n  Unsent(_) nothing left the host\n  Unknown(..) it may have happened\nEverything undeclared is Unknown. Name its row. The host never retries.\nWrite replies by hand in samples/shop.toml until an operator records some:\n[place.paid]\norigin='written'\nexpect='Answered' # or Refused, Unknown\nstatus=200\nbody='{\"id\":\"o1\",\"status\":\"paid\",\"lines\":[]}'\naivk check reads each reply with the host's client and reports the first place that disagrees (N104). aivk inspect --samples lists every value of them.",
    queue => "The form queue/RECORD, for the record of main. With --contract and --encryption:\naivk form queue/order on=stage deadline_seconds=86400 Pending.send=shop.place Pending.key=key Pending.request=order.place Pending.settle=order.placed\nA lookup is optional and uses GET: Pending.lookup=shop.search Pending.lookup_key=delivery Pending.lookup_request=order.search Pending.lookup_settle=order.found\nAnother state of the same field can ask for another call: Paid.send=.. aivk form queue/order Pending.key tells about one field.\nrequest: (String,T)->PlaceInput. settle: (T,Outcome(Order,Problem))->T. Both pure. T is the record of main. key names the String input where the host writes the delivery's own key.\nIn a web service people=Draft,Pending lists the states that a person may write, with the one that asks for the call. Only the queue writes any other. Omit publish.field and owned, and the forms of collections and records.\naivk dispatch PROJECT --postgres NS --install ROLE once, then without --install for each pass. An unknown delivery is never sent again. The lookup settles it, or it is escalated after the deadline. Each pass lists what a person has to look at, answers first, and more counts the rest. --cancel TICKET closes an entry. settle must leave the state that asked, or ask for the next call after Answered or Refused. sequence=5 on the approved call lets one decision lead to it five times. Then settle gets Unsent(Exhausted). If the record would pass 1 MiB it gets Unknown(cause: RecordFull, ..) and the record as it was. Only the current revision is sent.\nA new selector, call, dispatch key or record type needs --install again. It replaces the queue, or names the open deliveries and what closes them (Q504). --include-history also sends what waits. What was sent or closed stays closed. A new dispatch key needs the former one as AIV_DISPATCH_PREVIOUS_KEY. If that is lost, --unread-to-review sends nothing of the past and leaves each unread delivery in the review.",
    web => "aivk form web/tasks list=false # serves /tasks\naivk form queries/estimate operation=task.estimate reads=effort,status\nPure (view,request)->reply or Result(reply,reason). The Kit makes the type of the view from reads. Public records. Needs a form in contracts/access/, see --access.\naivk inspect --web",
    service => r#"aiv.toml has --encryption and no entry
The forms:
aivk form modules/item exports=main,add imports=aiv/tx,domain
aivk form modules/domain exports=none
aivk form access/item n=member # Approved fields. Any other is the owner's. The owner writes.
aivk form web/items list=false
aivk form queries/add operation=item.add reads=n
src/domain.aivl
Item(n Int, note String)
Issue(field String)
src/item.aivl
main key next Item prior =
  ok = case prior
    Error(Nil) -> True
    Ok(old) -> old.n < next.n && next == Item(..old, n: next.n)
  !ok -> Reject("order")
  _ -> Commit
add view View body View =
  body.n < 0 -> Error(Issue("n"))
  _ -> Ok(View(view.n + body.n))"#,
    kinds => r#"One service keeps several kinds of record. Each has its type in domain, its rule in main of the module with its name and a form in access. A field with the key of another record has the type KIND.Key.
aivk form modules/domain exports=none imports=aiv/store/product,aiv/store/shop
aivk form modules/shop exports=main imports=domain
aivk form modules/product exports=main imports=domain
aivk form modules/order exports=main,place,settle imports=domain
aivk form access/shop name=public share.by=owner about.whom=nobody
aivk form access/product shop=public name=public price=public within.field=shop write.by=editor about.whom=nobody
aivk form access/order shop=editor product=editor count=editor total=editor paid=editor within.field=shop write.by=editor about.whom=nobody
aivk form web/shops record=shop
aivk form web/products record=product list=true
aivk form web/orders record=order list=true owned=1000 create=order.place update='settle order.settle'
src/domain.aivl
Shop(name String)
Product(shop shop.Key, name String, price Int)
Order(shop shop.Key, product product.Key, count Int, total Int, paid Bool)
Place(product product.Key, count Int)
Role = Owner | Editor | Member
Acting(role Role)
src/shop.aivl
main next Shop = next.name != ""
src/product.aivl
main next Product = next.price > 0
src/order.aivl
main next Order = next.count > 0
place input Place product Product = Order(shop: product.shop, product: input.product, count: input.count, total: product.price * input.count, paid: False)
settle ctx Acting old Order =
  ctx.role == Editor && !old.paid -> Ok(Order(..old, paid: True))
  _ -> Error("not_now")
A role counts for its record and for all that lies in it by within.field, where an owner counts as an editor. A person has the highest one. write.by=editor lets editors change the record. owned=1000 lets each person create that many of their own. Without it whoever writes in the record around creates one. The first shop comes from the operator, with aivk people own ana shop=main, and a source names it shop.key("main").
public.when=status.Published hides a record from everybody without a role until it has this value. name.field=slug gives a record a name that no other one in the same record has. A view finds it with post.named(blog, "first"), and a taken one is refused with Ok("taken"). The rule limits it with ^ and $, as text.matches(next.slug, "^[a-z0-9-]+$"). first=newest turns a list around.
about.whom says whom a record is about. When somebody is erased, what is about them goes: owner, above for the owner of the record around it, itself for a client without an account, a field such as client with the key of such a record, or nobody, and then it stays. address.about=owner says it for one field, whose type is Result(T, Nil). A wrong nobody never shows, so ask if the task does not say it. aivk form access/order about.whom lists the answers.
An operation takes what it names: a context with some of role, actor, author, key, now and created, the input, the old record, a record whose key stands in a field with the name of the parameter, and products Dict(product.Key, Product) with every key before it. It gives the record or a Result of it with Nil or a String. actor and author are references that differ in each record, so compare them only inside one. If something that it was given changes before the record is stored, it runs again. It gets at most 100 records, so the rule limits a list of keys.
A view reads product.get(key), product.many(keys), product.list(shop, after) with what this person has a role on, product.public(shop, after) with what everybody may see, and order.mine(after). Without within.field, list and public take after alone. An act names its kind: Buy.does=order.create Settle.does=order.settle."#,
    print => r#"show!Print name = print(f"Hello $name!")
count!Print n = print(f"$n:d items")"#,
    trace => "run!Trace x = trace(x)",
    failure => r#"fail = Error("missing")"#,
    constructor => "aivk discover MODULE.FUNCTION --name domain.Error\nError(domain.Error(field: \"Username\", reason: \"reserved\"))",
    payload => "Issue = Missing | Invalid(String)\nparse s =\n  s == \"\" -> Error(Missing)\n  s == \"?\" -> Error(Invalid(s))\n  _ -> Ok(s)",
    returns => "Last expression sets return type. print(s) returns s, also at the end of a chain.",
    boolean => "flag b =\n  b -> False\n  _ -> True",
    parameter => "identity x String = x",
    bind => "main!Print =\n  s = \"Aiv\" |> print\n  print(s)\ntwice x =\n  y = x + 1\n  y * 2",
    variant => "Signal = Idle | Sample(Int) | Span(low Int, high Int)\nOrder(id String, total Int)",
    effect => "log!Print s = print(s)",
    string => r#"greet name = f"Hello, $name!""#,
    presence => r#"json.has(r,"id") is True even for null."#,
    object => r#"result n Int s String = #{ok:True,count:n,label:s}"#,
    logic => "x != 0 && (x < 2 || x >= 5)",
    matches => r#"json.matches(s,"\\A[a-z]+\\z")"#,
    kind => r#"json.kind(v) == "array""#,
    size => "json.size(r@items)",
    items => "json.items(r@items) converts Value to List(Value). Pattern match lists. json.size and json.kind need raw JSON.",
    single => r#"main!Print = print("ok")"#,
    worker => "main r Value = r",
    decode => r#"text v k = v,k |> json.get json.text("")
number v k = v,k |> json.get json.integer(-1)
Use json.get for dynamic keys and v@key for literal fields. Missing yields null. text and integer use strict defaults."#,
    array => r#"main req =
  raw = req@rows
  json.kind(raw) == "array" && json.size(raw) > 0 -> raw |> json.items sum(0)
  _ -> #{error:"empty"}
sum xs n = case xs
  [] -> #{total:n}
  [x, ..rest] -> step(rest,n,x@value(-1))
step rest n v =
  v < 0 -> #{error:"invalid"}
  _ -> sum(rest,n+v)"#,
    batch => r#"main r = r@rows |> json.items total(0)
total xs n = case xs
  [] -> #{total:n}
  [x, ..rest] -> step(rest,n,x@value(-1))
step rest n v =
  v < 0 -> #{error:"invalid"}
  _ -> total(rest,n+v)"#,
    fallback => r#"r@key is Value, missing becomes null. Only r@key(-1) Int, r@key("") String, r@key(False) Bool allow literal defaults on missing/wrong type. No coercion, [] or null defaults."#,
    matching => "first xs = case xs\n  [] -> 0\n  [x, .._] -> x",
    lists => "map(xs,f) gives f(x) for each x. filter(xs,f) keeps the x with True. all(xs,f) and any(xs,f) give a Bool. find(xs,f) gives Result(x,Nil). fold(xs,0,f) starts with 0 and goes on with f(so_far,x).\nf is the name of an equation, never a value. Further values follow it: map(xs,row(user)) calls row(x,user) once for each x, in order. # is the position, from 0: map(xs,row(#)).\npage tasks user = tasks |> filter(open) map(row(user)) join\n[a, ..xs, b, ..ys] joins lists. A spread stands anywhere in a list, and in a pattern once, at its end.",
    dict => "Import aiv/dict. A map that never changes: keys of one type, values of one type.\ndict.new is empty. dict.insert(d,key,value) and dict.delete(d,key) give a new one. dict.get(d,key)->Result(value,Nil). dict.size(d)->Int. It has no order and gives no list of its keys. Pass them along beside it.\ncount ids = dict.size(fold(ids, dict.new, seen))\nseen ids id = dict.insert(ids, id, Nil)\nmain = count([\"a\", \"b\", \"a\"])",
    html => r##"Import aiv/html. A page is a value, and html.render(page)->String writes its HTML. Its body has before, one main element and after.
page names =
  people = [html.id("people"), ..map(names, item)] |> html.ul
  Html(lang: "en", title: "People", head: [], before: [], main: [html.h1("People"), people], after: [])
item name = html.fragment(name), name |> html.a html.li
main = ["Ada", "Bo"] |> page html.render
An element has its name in HTML. It takes one part or text, as html.h1("People"), or a list with html.class("a b"), html.id("x"), html.lang("fr"), html.text("a") and the children. html.id("x") writes id="x". Name parts, as people above, with the list before its element, so that no row ends in many closers.
Text, inline elements and links stand in p h1 h2 h3 h4 h5 h6 pre dt caption, and in the inline elements span strong em small mark cite q code kbd sub sup. html.time(day, [...]) is one too, with a Day of aiv/day.
Everything stands in header nav section article aside footer div blockquote figure figcaption li dd th td. figcaption goes in figure.
html.summary("More"), [...] |> html.details shows its list once somebody presses the summary.
html.toggle("titles", "results", "Titles only") puts one checkbox outside a form. Give its target html.id("results") and use :checked in CSS.
html.nav("Contents", [...]) and html.aside("Tips", [...]) take first the name that a person hears. html.named_by("news") names a section by its heading with html.id("news").
ul and ol take li. dl takes dt and dd. table takes caption, thead, tbody and tfoot, these three take tr, and tr takes th and td. A cell also takes html.colspan(2) and html.rowspan(2).
html.a(url, [...]) holds what may stand in its place, without another link. html.img(url, Alt("A boat"), [html.size(640, 480), html.lazy]), or Decoration in place of Alt. html.br, html.hr and html.lazy are values.
A Url is a page of the program (see --pages) or a text that the Kit checks: "https://example.org", "mailto:ada@example.org", "/boat.webp" for static/boat.webp, "#people". html.fragment(id) and html.at(url, id) take an id from data. html.url(text)->Result(Url,Nil) reads an address from data. html.path(["uploads", name]) is for a name from data that is no page.
html.stylesheet("/site.css"), html.icon("/icon.svg"), html.description(text) and html.preview("https://example.org/boat.webp", Alt("A boat")) go in head. Chat previews need a full address. Each class needs a literal (also through case) and a nonempty rule in a loaded stylesheet. No raw HTML, script, style or event. See --acts for forms, buttons, menus and dialogs, --design for looks, icons and states.
aivk judge checks accessibility on site pages and every Html equation without parameters. Give it sample values with front = page(["Ada", "Bo"]). Use one h1, skip no heading level and give each address its own link text. Put th in thead or first in each row. Replace an empty ul with a sentence."##,
    pages => r#"The pages of a site are one type, Page, in a module without equations:
Page = Home | Post(slug String) | Tasks(sort Sort, page Int)
Sort = Due | Name
A page value is a link: html.a(Post("first"), "First"). One exported function of another module gives every page:
view which = case which
  Home -> Ok(home)
  Post(slug) -> post(slug)
  Tasks(sort, page) -> Ok(tasks(sort, page))
It gives an Html, or a Result(Html, Nil) with Error(Nil) for a page that does not exist, as a slug that nobody wrote.
aivk form pages/sitemap view=site.view write=site.posts missing=site.lost failed=site.sorry Home.path=/ Post.path=/blog/{slug}/ Tasks.path=/tasks/ Tasks.state='sort Due, page 1'
sitemap is the module of Page. path names the page and each field outside state. state is the query, each field with its value at the start: a number, a "text", true, Due, or none. A field is a String, an Int, a Bool, a type whose constructors have no fields or a type around one of the first three. In state it can also be a Result(T, Nil) or a List(T).
posts = [Post("first")] is a List(Page) without effects. aivk build writes these pages and every page without fields into build/, if their view has no effects and their address no state, with the files of static/. lost is an Html for an address that leads to no page, and becomes 404.html. sorry is one for a view that stops or takes more than a second. A page shows the images of static/, and with img=https://pictures.example those of that site too, which then learns what stands in their addresses. A stylesheet names only files of static/. aivk dev serves the site without Docker and shows each saved change in the open page, and aivk bundle makes one file that serves it. A view may have the effects Clock and Trace. In a service with access/task the grant Read<task> gives it the store task: task.get(task.Key)->Result(task.Found, Nil) with found.key, found.version and found.value.title, and with list=true in web/ task.list(after)->task.Listed with page.items and page.next for the state after Result(String, Nil). A field that not every reader may see is a Result(T, Nil). Such pages need sign_in=site.sign_in, a function that gets the page and gives an Html for somebody who has not signed in. With title=public in access/task, task.get shows them the title, and every field that is not public is a Result. aiv/person with the grant Person has person.signed_in()->Bool. A program with pages and no service needs no main. aivk judge judges the pages in posts, lost, and each page whose path has no field, with its state at the start. Of a page with an effect it judges the function that builds it, in an equation with sample values: sample = tasks([Task("Paint")]). --page /blog/first/ judges one address. aivk inspect lists the address and the effects of each page. aivk walk judges every page that a person can reach, in a service with records that its rule accepts. aivk compare DESIGN Main=/ says where the page differs from a design, a design artifact, an HTML page or a picture. In a service name an equation in place of the address, as Main=site.sample."#,
    design => r#"What a design shows without words. Use the stylesheet of the site or describe its colors and layout in Aiv.
For a type Look = Cover | Card in looks, aivk form looks/looks dress=brand.dress asks the Kit to write /look.css. Give each Look a list of styles from aiv/style in brand.dress. Css("gap: 12px; padding: 0 24px") is one too and takes what the others do not say. When(":hover", [On(deep)]) and When("@media (max-width: 40rem)", [Padding(0.5)]) give more styles in a state or on a screen. Moves("200ms ease-out", [#("from", [Css("opacity: 0")])]) is an animation, and Face("font-family: Archivo; src: url('/archivo.woff2')") a font of static/ that Css can name. A look in before of Html is the one of the whole page. Put html.stylesheet("/look.css") in head and html.look(Cover) in the list of the element. Keep one look per element. A custom stylesheet can still use html.class.
icon = html.svg(16, 16, Decoration, [html.class("icon"), html.circle(7.0, 7.0, 5.0), html.shape("M11 11l3.5 3.5")])
.icon { fill: none; stroke: currentColor; stroke-width: 2 }
html.inline("/boat.svg", Alt("A boat"), html.class("art")) puts the drawing of static/boat.svg into the page, with the pixels of the design and within reach of the CSS. The Kit refuses what is more than shapes. Without that need write html.img.
This icon has a grid of 16 by 16. Write Alt("Search") in place of Decoration if no text beside it says that. html.shape takes a path. html.rect(x, y, width, height) is there too, and html.g([html.class("thin"), ...]) gives shapes one class.
In the list of a link or a button html.label("Rename Boat") says more than it shows, and holds every word that shows. html.current(on) marks the chosen link of several. html.pressed(on) and html.disabled(full) are for a button.
html.group("Days", [...]) takes first the name that a person hears. html.output("2 boats") is a text that a screen reader says when it changes, where a div can stand. html.progress("Berths taken", 62, 100) stands where text does.
html.data("part", f"$taken:d") gives the stylesheet a value, as in width: calc(attr(data-part type(<number>), 0) * 1%), and [data-part] finds it. Its name is a literal.
A field that looks another way than those of ui is made of its parts, in a function of the program:
words field label settings = [html.label_for(field, html.class("name")), html.input(field, label, settings), html.hint_for(field, []), html.error_for(field, html.class("error"))] |> html.div
A form has words(title, "Title", []) then. html.input and each other control of ui stand alone in html, and a class in the settings is for the control. The three places show the words of the control behind their own parts, and the Kit ties them to it. html.optional(field, "(optional) ") shows only if the field can stay empty, and html.required(field, "* ") only if it cannot. html.radios(size, "Size", [html.label_for(size, []), html.choice(Small, "Small")], []) and html.checkboxes hold their choices at any depth."#,
    acts => r#"What a person can ask is one type, Act, in a module without equations:
Act = Rename(key task.Key, title String) | Finish(key task.Key, status Status) | Find(number Int)
html.button(Finish(key: task.key, status: Done), "Finish " <> task.title) is a whole form.
html.summary("More about Boat"), [...] |> html.popover is a button with a menu, and |> html.dialog a button with a dialog over the page, which needs an html.close("Not yet"). Opening one is no act, and the Kit writes the ids. An act that nobody can undo goes into a dialog. Of all html.details with html.name("faq") in the list one at most is open.
html.form(Rename(key: task.key, title: task.title), renaming) gives renaming the fields in their order, and further values after them, as in renaming(user). _ in the function keeps a field as it is. _ in the act leaves its control empty.
renaming _ title = [ui.input(title, "Title", html.hint("At most 80 letters")), html.form_error, html.submit("Rename")]
html.form_error puts a refusal of the whole form here. Put html.page_message outside a form for a confirmation or a refusal when the form has gone. A missing or repeated position leaves one message at the start of the form or page.
ui comes with aiv/html, and has whole fields. ui.input and ui.textarea take a String, ui.number an Int, ui.date a Day of aiv/day and ui.checkbox a Bool, each with a label and a list of settings: html.hint(text), html.placeholder("Ada Lovelace"), html.autocomplete("email"), html.signed for a number below zero.
ui.select(size, "Size", [html.option(Small, "Small")], []) and ui.radios(size, "Size", [html.choice(Small, "Small")], []) take any type, ui.checkboxes a List(T) with html.choice. html.choose(then, Publish, [...]) is a button that fills a field.
A field that may stay empty is a Result(T, Nil), because in an act a String always has a word in it.
html.form(Tasks(sort, words), searching) of a page is a search. A person fills fields of its state.
html.local_form(Slip(name: _, email: _), filling) with a type Slip(name String, email String) stays in the browser. It asks nobody, and no Aiv code gets its fields. Write each field of its parts, with the words of a mistake in html.error_for(name, [html.class("error"), html.text("Enter your name.")]) right behind html.input, .error { display: none } and input:user-invalid + .error { display: block }. form:valid finds one that is right. html.reset("Clear") restores the initial values. html.fieldset(html.legend("Your details"), [...]) gives fields a title.
aivk form acts/asks done=site.done refused=site.refused say=site.say Rename.does=task.change Finish.does=task.change
asks is the module of Act. does is what the service does, by its own rule: change, create, publish or an operation of contracts/records/. The fields of the act are those of the record, with key for the record. A String of the record that may be empty is a Result(String, Nil) in the act.
done act key page = case act
  Rename(..) -> html.done(One(task.key(key)), "Renamed.")
  Finish(..) -> html.done(page, "Finished.")
  Find(number) -> html.go(Numbered(number))
refused _ why _ = case why
  Ok("taken") -> html.wrong("title", "This title is taken.")
  _ -> html.refused("That is not allowed.")
say trouble page = case trouble has the words for Empty, NoNumber, NoDay, NoChoice, Stale (somebody changed the record), SentBefore (this form was sent before, with other values) and Unknown (no answer came).
page is the one with the form, key a String, and why the text of the Reject of the rule or Error(Nil). html.go is for an act without does. done and say take no row _.
html.sign_in("This key is not known.", signing) gives signing one field for ui.password. html.sign_out("Sign out") is a button. Put both on every page: a visitor gets only the first, a person only the second, and no view asks. enter page = Html(...) in sign_in gets the page that somebody asked for. session_minutes beside it says how long they stay signed in, 720 at the start. A form for a record needs a view that has read it, as Rename(key: found.key, ...), and no control for the key."#,
    cases => r#"A case says what a person hears on a page who does not see it. It is an equation without parameters, and aivk judge holds each one:
boat status = task.Found(key: task.key("boat"), version: 1, value: task.Shown(title: "Boat", status, effort: 3, notes: Ok("Buy paint")))
page = "boat" |> task.key One
finish = Finish(key: task.key("boat"), status: Done)
change = Change(key: task.key("boat"), title: "Boat", effort: 0)
open_task = html.expect(site.one(boat(Open)), ["heading 1 Boat", "text Buy paint", "form", " textbox Title", "  value Boat", " button Save"])
closed_task = html.expect(site.one(boat(Done)), ["no button Save"])
finished =
  done = site.done(finish, "boat", page)
  html.expect(html.after_done(site.one(boat(Done)), done), ["status", " text Finished."])
too_short =
  why = site.refused(change, Ok("invalid_task"), page)
  html.expect(html.after_refused(site.one(boat(Open)), change, why), ["textbox Hours", " wrong", " value 0", " text At least one hour."])
A view gets what somebody has read, so a case writes that value and needs no service. html.after_done(page, done) is the page after an act with its words, html.after_refused(page, act, why) the page with the form of the act come back. For an empty field why is html.wrong("title", site.say(Empty, page)).
A line is a role and the whole name. One more space puts it inside the line above. The lines of one parent are heard in that order, others may stand between them, and a line with no holds for the whole parent. What has no order goes into two cases. text X are whole words in any part. item X is the part of a list or a table with these words, as in ["item Boat", " no text done", "item Shed", " text done"].
aivk judge --tree prints the lines of each page, --page cases.open_task those of one case, and html.heard(page)->String gives them to a program. With a name: page, heading 1, link, image, button, textbox, date, combobox, option, checkbox, radio, radiogroup, group, progressbar, summary, dialog, table, cell, columnheader, rowheader, term, navigation, complementary. A menu is a group and a dialog a dialog, with the words of their button and with what they hold. Without: main, banner, contentinfo, article, form, figure, figcaption, blockquote, terms, definition, listitem, row, separator, alert, status. About a part, in no order: required, wrong, checked, chosen, current, pressed, disabled, value 3, value 62 of 100, to /desk/boat/.
Somebody other than the author of the view writes the cases from the request, in a module of its own: aivk form modules/cases exports=none imports=aiv/html,aiv/store/task,asks,domain,site,sitemap calls=site.done,site.one,site.refused. A build leaves out a module that exports nothing."#,
    branch => "Use exhaustive case for patterns. One aligned pattern -> result per line. Move complex arms to helpers.",
    ;
    conditions {
        guard => "abs n =\n  n < 0 -> 0 - n\n  _ -> n",
        case => "bit n = case n\n  0 -> False\n  _ -> True",
    },
    loops {
        each => "lines ns = ns |> filter(over(0)) map(line(#)) fold(\"\",beside)\nover n least = n > least\nline n at = f\"$at:d: $n:d\"\nbeside text row = text <> row",
        tail => "advance n limit =\n  n < limit -> advance(n+1,limit)\n  _ -> n",
        list => "join xs = case xs\n  [] -> \"\"\n  [x] -> x\n  [x, ..rest] -> x <> \", \" <> join(rest)",
    },
    field {
        raw => "r@id",
        int => "r@qty(0)",
        string => r#"r@name("")"#,
        bool => "r@active(False)",
        path => "r@user@id",
    },
    text {
        bytes => "aiv/text · text.bytes(String)->Int counts UTF-8 bytes without normalization.",
        length => "aiv/text · text.length(String)->Int counts Unicode code points.",
        trim => "aiv/text · text.trim(String)->String drops blanks at both ends. text.nonblank(String)->Bool is False for blanks alone.",
        matches => "aiv/text · text.matches(String,regex String)->Bool finds the pattern anywhere, so write ^ and $ for the whole text, as in text.matches(code, \"^[A-Z]{3}$\"). A pattern that OTP cannot read gives False.",
    },
    records {
        start => "aivk new app --records\naivk prepare app\naivk dev app\nDocker, temporary PostgreSQL. Read url, owner, editor and member from stdout. Stop resets data.",
        types => r#"aivk form records/tasks create=project.create write=editor capacity=quota update='approve project.approve, edit project.edit'
With a form in contracts/access/ and in contracts/web/ and no other. Export pure create(ctx,parent,input) and edit(ctx,parent,old,input) returning Result(Task,Nil). Use public records. Parent matches main. Writer reads parent and tasks. quota is a parent Int."#,
        context => r#"Review(now Int, actor String, author String)
Select only needed context fields. actor, author, key are String. now, created, position are Int. For creator edits use ctx.actor == ctx.author. For independent approval use ctx.actor != ctx.author. Keep context out of client input. inspect --web may infer x-aiv-requires. Absence means unknown."#,
        capacity => "capacity=quota counts child records against parent Int quota. Add units=weight to sum the stored child Int weight (0..2^63-1) after each whole batch. A weighted layout requires a fresh namespace.",
        clock => "ctx.now is Unix seconds, fixed per batch. For an isolated fixture give test_clock=true in records/tasks, activate its own grants and serve with AIV_TEST_RECORD_TIME=64800. Omit both settings in production.",
        request => r#"POST /projects/{key}/tasks {"id":"a","input":{"title":"First"}}
GET /projects/{key}/tasks/{record}
POST /projects/{key}/tasks/{record}/edit {"id":"b","version":1,"input":{"title":"Second"}}
Copy the returned key as a string. Retry with the identical ID and payload. Parent and child share IDs per actor and project."#,
        batch => r#"POST /projects/{key}/tasks {"id":"a","items":[{"title":"First"},{"title":"Next"}]}
POST /projects/{key}/tasks/edit {"id":"b","items":[{"key":"7","version":1,"input":{"title":"Edited"}}]}
One atomic operation for 1–512 items. Update each key once. Use returned keys and current child versions."#,
        evolve => r#"aivk form records/tasks nullable+=note defaults+='priority 3'
Add note Result(String, Nil) and priority Int to Task. Supply both in new constructors. Activate the new policy with grants. Keep every previously adopted addition and default."#,
    },
}

// Include just the direct parameter fields already read by this operation.
// Typed origins exclude shadowing bindings. The access type is specialized
// at the read site, even for generic records.
#[derive(Default)]
struct InputFields<'a>(BTreeMap<String, &'a Type>);

impl<'a> Visit<'a> for InputFields<'a> {
    fn visit_typed_expr(&mut self, expr: &'a TypedExpr) {
        if let TypedExpr::RecordAccess {
            record,
            label,
            type_,
            ..
        } = expr
            && let TypedExpr::Var {
                name, constructor, ..
            } = record.as_ref()
            && let ValueConstructorVariant::LocalVariable { origin, .. } = &constructor.variant
            && matches!(
                origin.declaration,
                VariableDeclaration::FunctionParameter { .. }
            )
        {
            self.0.insert(format!("{name}.{label}"), type_);
        }
        visit::visit_typed_expr(self, expr);
    }

    fn visit_typed_clause_guard(&mut self, guard: &'a TypedClauseGuard) {
        if let TypedClauseGuard::FieldAccess {
            container,
            label,
            type_,
            ..
        } = guard
            && let TypedClauseGuard::Var { name, origin, .. } = container.as_ref()
            && matches!(
                origin.declaration,
                VariableDeclaration::FunctionParameter { .. }
            )
        {
            self.0.insert(format!("{name}.{label}"), type_);
        }
        visit::visit_typed_clause_guard(self, guard);
    }
}

fn scoped(
    app: &project::Checked,
    op: &str,
    signature: &operation::Signature,
    is_gleam: bool,
) -> Result<String, Diagnostic> {
    let (module, name) = op.split_once('.').expect("checked operation");
    let row = &app.effects[op];
    let (header, equation) = match signature {
        operation::Signature::Equation(header) => (header.as_str(), true),
        // A regular Aiv header already spells out its effects. Print the
        // checked row once for all syntaxes, including the Gleam sidecar.
        operation::Signature::Function(header) => {
            (header.split('!').next().unwrap().trim_end(), false)
        }
    };
    let compact = |text: &str| {
        text.replace(": ", ":")
            .replace(", ", ",")
            .replace(" -> ", "->")
    };
    let mut text = compact(header);
    if !row.is_empty() {
        text.push('!');
        text.push_str(&row.iter().cloned().collect::<Vec<_>>().join(","));
    }
    text.push_str(if is_gleam {
        "\nGleam body only.\n"
    } else {
        "\nBody only. A declaration without parameters is a value. With effects write ().\n"
    });
    let fun = app.modules[module]
        .definitions
        .functions
        .iter()
        .find(|f| f.name.as_ref().is_some_and(|(_, n)| n == name))
        .expect("checked function");
    if equation {
        text.push_str(TEMPLATE);
        let mut fields = InputFields::default();
        fields.visit_typed_function(fun);
        if !fields.0.is_empty() {
            let mut printer = Printer::new(&app.modules[module].names);
            // Assign type variables in the same order as the checked header.
            for arg in &fun.arguments {
                let _ = printer.print_type(&arg.type_);
            }
            let _ = printer.print_type(&fun.return_type);
            for (field, ty) in fields.0 {
                let ty = crate::equations::html::shown(&mut printer, ty);
                writeln!(text, "{field} {}", compact(&ty)).unwrap();
            }
        }
    }
    if fun
        .return_type
        .named_type_name()
        .is_some_and(|(path, ty)| path == "aiv/tx" && ty == "Decision")
        && let Some(import) = app.modules[module]
            .definitions
            .imports
            .iter()
            .find(|i| i.module == "aiv/tx")
    {
        let options: Vec<_> = [("Commit", ""), ("Reject", "(String)")]
            .into_iter()
            .filter_map(|(name, suffix)| {
                let spelling = import
                    .unqualified_values
                    .iter()
                    .find(|v| v.name == name)
                    .map(|v| v.used_name().to_string())
                    .or_else(|| {
                        app.canonical
                            .then(|| names::written(&app.bare, module, "aiv/tx", name))
                    })
                    .or_else(|| import.used_name().map(|alias| format!("{alias}.{name}")))?;
                Some(format!("{spelling}{suffix}"))
            })
            .collect();
        if !options.is_empty() {
            writeln!(text, "{}", options.join(" | ")).unwrap();
        }
    }
    let interface = context::interface(app, module, false)?;
    if app.canonical && (row.contains("Print") || row.contains("Trace")) {
        // Show only direct uses, never a helper's permissions.
        let calls = crate::describe::calls(fun);
        if calls.contains("aiv/observe.trace") {
            text.push_str(TRACE);
        }
    }
    let mut parts = vec![(op.to_owned(), op.to_owned(), crate::equations::html::places(fun))];
    for (key, spelling) in crate::describe::written_calls(fun) {
        if key == op {
            continue;
        }
        let Some((path, member)) = key.split_once('.') else {
            continue;
        };
        let info = if path == module {
            if !equation && !app.policies[module].exports.contains(member) {
                continue;
            }
            interface.local.get(&key)
        } else {
            interface.available.get(&key)
        };
        if let Some(info) = info
            && info.effects.is_subset(row)
        {
            let sig = info.signature.strip_prefix("fn").unwrap_or(&info.signature);
            let sig = if app.canonical && info.effects.is_empty() {
                sig.strip_prefix("()").unwrap_or(sig)
            } else {
                sig
            };
            writeln!(text, "{spelling}{}", compact(sig)).unwrap();
            parts.push((key.clone(), spelling, info.places.clone()));
        }
    }
    let parts = parts.iter().map(|(key, name, places)| (key.as_str(), name.clone(), places));
    for rule in crate::equations::html::rules(parts, false) {
        writeln!(text, "{rule}").unwrap();
    }
    Ok(text)
}

pub fn card(
    root: &Path,
    op: &str,
    is_gleam: bool,
    reference: bool,
    sources: &mut BTreeMap<String, String>,
) -> Result<String, Diagnostic> {
    let app = if is_gleam {
        *sources = project::load_sources(root, gleam::EXT)?;
        let config = gleam::config(root)?;
        let beside = operation::beside(root, true)?;
        operation::check(&config, true, sources, &beside)?
    } else {
        let config = project::config(root)?;
        if let Some(schema) = project::contract(&config, op)? {
            return Ok(schema.lesson(op));
        }
        *sources = project::load(root)?;
        let beside = project::Beside::read(root)?;
        project::check_open(&config, &mut sources.clone(), &beside)?
    };
    app.corrections.apply_to(sources);
    checked_card(&app, op, is_gleam, reference, sources)
}

pub(crate) fn checked_card(
    app: &project::Checked,
    op: &str,
    is_gleam: bool,
    reference: bool,
    sources: &BTreeMap<String, String>,
) -> Result<String, Diagnostic> {
    let (module, name) = op.split_once('.').ok_or_else(|| {
        Diagnostic::project("C002", "Choose a public operation as module.function.")
    })?;
    if let Some(schema) = app.transitions.get(op) {
        return Ok(schema.lesson(op));
    }
    let source = sources
        .get(module)
        .ok_or_else(|| operation::no_module(module))?;
    let signature = operation::signature(app, module, name, source)?;
    if !reference {
        return scoped(app, op, &signature, is_gleam);
    }
    let language = if is_gleam {
        "Gleam with Aiv policy"
    } else {
        "Aiv"
    };
    let row = &app.effects[op];
    let mut text = format!("# {language} · Kit {VERSION} · {op}\n");
    if app.canonical {
        text.push_str("Use a declaration without parameters by name. With effects write (). Write f(x) for one call or x,y |> f g print for two or more.\n");
    }
    let equation = matches!(&signature, operation::Signature::Equation(_));
    if equation {
        text.push_str(TEMPLATE);
    }
    match signature {
        operation::Signature::Equation(header) => writeln!(
            text,
            "Checked signature · {header}\nBody only. Preserve types. No leading =, comments or declarations. Optional bindings, as in total = n + 1, then one expression or Boolean rows. Name constructor fields and use aligned case arms. Indent two spaces per level. Whole chains take one line, as in x,y |> f g. First matching row wins. End with a fallback.\n```\nn < 0 -> 0\n_ -> n\n```"
        ),
        operation::Signature::Function(header) => writeln!(
            text,
            "{header}\nReturn only the body. Use Gleam expressions. Group with braces, never parentheses. Use let for bindings, #(a, b) for tuples and case n {{ 0 -> 1 _ -> n }} for branches. Last expression returns. No closures or new imports."
        ),
    }.unwrap();
    if row.is_empty() {
        text.push_str("Pure. No I/O, panic or assert.\n");
    } else {
        writeln!(
            text,
            "Effects: {}. Preserve reachable effects.",
            row.iter().cloned().collect::<Vec<_>>().join(", ")
        )
        .unwrap();
        let empty = Default::default();
        let reachable = app.reachable.get(op).unwrap_or(&empty);
        if reachable != row {
            let actual = if reachable.is_empty() {
                "(none)".to_owned()
            } else {
                reachable.iter().cloned().collect::<Vec<_>>().join(", ")
            };
            writeln!(text, "Reachable: {actual}").unwrap();
        }
    }
    for import in &app.modules[module].definitions.imports {
        let Some(alias) = import.used_name() else {
            continue;
        };
        if equation && import.module == "aiv/json" {
            writeln!(text, "Read v@field for literal fields and {alias}.get(v,k) for dynamic keys. Missing yields null. Use {alias}.has(v,k) for presence and {alias}.kind for strict inputs. {alias}.int also accepts numeric strings.").unwrap();
            continue;
        }
        match import.module.as_str() {
            "aiv/observe" if app.canonical && row.contains("Trace") => {
                text.push_str(TRACE);
            }
            "aiv/tx" if app.canonical => {
                let [commit, reject] = ["Commit", "Reject"]
                    .map(|name| names::written(&app.bare, module, "aiv/tx", name));
                writeln!(text, "Return {commit} or {reject}(reason). The host checks expected revision and can apply only the original intent.").unwrap();
            }
            "aiv/tx" => writeln!(text, "Return {alias}.Commit or {alias}.Reject(reason). The host checks expected revision and can apply only the original intent.").unwrap(),
            "aiv/json" => writeln!(text, "Missing fields return null. Check {alias}.kind(v) for string, number, boolean, array, object or null. int also accepts decimal strings.").unwrap(),
            _ => {}
        }
    }
    let interface = context::interface(app, module, false)?;
    let mut first = true;
    for (symbol, info) in &interface.available {
        let Some((dep, function)) = symbol.split_once('.') else {
            continue;
        };
        let Some(import) = app.modules[module]
            .definitions
            .imports
            .iter()
            .find(|i| i.module == dep)
        else {
            continue;
        };
        let spelling = import
            .unqualified_values
            .iter()
            .find(|v| v.name == function)
            .map(|v| v.used_name().to_string())
            .or_else(|| import.used_name().map(|name| format!("{name}.{function}")));
        if let Some(spelling) = spelling
            && info.effects.is_subset(row)
        {
            if symbol == "aiv/console.print" {
                text.push_str("print(String)->String\n");
                continue;
            }
            if dep == "aiv/json" {
                // Use the spelling in scope once. Retain the checked type and
                // argument order, including unqualified or renamed imports.
                let signature = info.signature.strip_prefix("fn").unwrap_or(&info.signature);
                let signature = match app.canonical {
                    true => signature.strip_prefix("()").unwrap_or(signature),
                    false => signature,
                };
                writeln!(text, "{spelling}{signature}").unwrap();
                continue;
            }
            if first {
                text.push_str(
                    "Allowed IDs below. Use the actual imported name or alias for calls.\n",
                );
                first = false;
            }
            write!(text, "{symbol} {}", info.signature).unwrap();
            if symbol.rsplit('/').next() != Some(spelling.as_str()) {
                write!(text, " as {spelling}").unwrap();
            }
            text.push('\n');
            if symbol == "aiv/flow.run" {
                text.push_str("Supply four named pure application functions as key, gate, change and render.\n");
            }
        }
    }
    let parts = interface.available.iter();
    let parts = parts.map(|(key, info)| (key.as_str(), key.clone(), &info.places));
    for rule in crate::equations::html::rules(parts, false) {
        writeln!(text, "{rule}").unwrap();
    }
    Ok(text)
}

/// Hints are fixed compiler text. Never splice source or product prose into a lesson.
pub fn hint(code: &str, message: &str) -> Option<&'static str> {
    let message = &message.replace("json.Value", "Value");
    // The rows to choose from say all.
    if message.contains("\n  For ") || message.contains("\n  To compare") {
        return None;
    }
    match code {
        "P003" if message.contains("decision") || message.contains("condition") => {
            Some("Use Boolean rows ending in _ -> result. For patterns see aivk teach --matching.")
        }
        "P003" => Some("Run aivk teach --error P003 for equation syntax."),
        "P006" => Some("Align arms with spaces. See aivk teach --matching."),
        "P007" => Some("See aivk teach --error P007 for the layout of a source."),
        "P008" => Some("See aivk teach --error P008 and aivk repair PROJECT."),
        "P009" => Some(
            "See aivk teach --error P009. aivk discover MODULE.FUNCTION --name Name prints the fields.",
        ),
        "P012" => Some("See aivk teach --error P012."),
        "P010" => Some("aivk repair PROJECT removes every one. See aivk teach --error P010."),
        "D002" => {
            Some("Match the types of the parameters in contracts/modules/NAME.aivl. See aivk teach --error D002.")
        }
        "T004" => Some("Return or handle the Result. See aivk teach --error T004."),
        "D003" => Some("Use a checked parameter, field or type. See aivk teach --error D003."),
        "I007" => Some("See aivk teach --entity --ids --columns."),
        "P411" => Some("See aivk teach --error P411."),
        "P410" => Some("Keep the protected operation pure. See aivk teach --privacy."),
        "P401" => Some("See aivk teach --error P401. Keep unapproved fields private."),
        "P404" => Some("Inspect the reported drift before serving. See aivk teach --audit."),
        "D004" => Some("Use a closed record. See aivk teach --error D004."),
        // These name their own next step, which is not in the declaration.
        "N104" if message.contains("aivk inspect --samples") => None,
        "N104" => Some(
            "A sample is a recording. Correct the declaration and keep the sample. See aivk teach --error N104.",
        ),
        "C002" => Some("aivk inspect PROJECT lists the modules and their functions."),
        "D001" => Some("Check the operation, parameter and required call in the intent contract."),
        "T001"
            if message.contains("List(#(String, Value))")
                && message.contains("List(#(String, Bool))") =>
        {
            Some(
                "Each field in json.obj needs a JSON value. Use json.flag(b) to wrap a Bool. json.bool(v,False) reads one.",
            )
        }
        "T001"
            if message.contains("Expected Value and found List(")
                || message.contains("takes a Value, and the chain gives it a List(Value)") =>
        {
            Some(
                "json.size takes a JSON value. For a list use xs == [] to test emptiness or json.array(xs) to wrap it.",
            )
        }
        _ => None,
    }
}

pub fn repair(code: &str) -> Result<String, Diagnostic> {
    let help = match code {
        "T006" => {
            "A call to itself gets the same values that led to it, so it takes the same row again and never ends. Pass the tail of the list, as in [x, ..rest] -> x + sum(rest), or change the number that a row compares. Definitions that always use each other never give a value. Remove one use, or let a parameter of a function decide about it. A definition without parameters takes the same rows each time, so a condition in it does not help. Remove one use there."
        }
        "T005" => {
            "Match the outcome with case and a row Unknown(..), or outbound.Unknown(..) when another module declares Unknown, pass it to a parameter declared as Outcome(reply, refusal), or return it, on every path. A timeout or an unexpected reply can follow a request that worked. Never treat it as a failure and never send it again. Bind the outcome after the decisions that do not need it."
        }
        "T007" => {
            "The provider can add a form to a type of its reply. Where one row names a constructor of that type, write a row for each other one in place of _ or a name, also inside a list or a record. Write case in place of == with a constructor. Then the compiler asks for the new one. A name that only passes the value on is fine."
        }
        "N101" | "N102" | "N103" => {
            "See aivk teach --outbound. Only an operator approves a destination, a call or a grant. Do not add one to satisfy a call. Supply the named credential in the host environment."
        }
        "N104" => {
            "Never edit or remove a sample. Make the types in contracts/outbound/NAME.aivl match: correct the place of a field with aivk form outbound/NAME TYPE.FIELD=PLACE, or extend the closed set. For a request, correct the input's place, path or header."
        }
        "N105" => {
            "A compiled module calls something that no checked source can express. Do not change the source to avoid it. Report the module to the maintainer of the Kit. Rebuild the Kit if it was changed locally."
        }
        "N201" => {
            "See aivk teach --queue. Name an approved call and two exported pure operations for send and for the optional lookup. Match the types in the message. Keep the voter pure. In a web service, people lists the states that a person may write."
        }
        "U000" => {
            "The Kit cannot take this file of contracts/: it did not write it, it lies in the wrong place, it is too large, or a link is on its way. Only the Kit writes NAME.aivf, a seal and the signatures beside it. Take the file back from git, or remove the form and fill it again with aivk form FOLDER/NAME. A form that git has to merge needs aivk form --merge. Move no file by hand."
        }
        "U001" => {
            "The form is not finished. Give the named field with aivk form FOLDER/NAME FIELD=VALUE, as in modules/main or outbound/gateway. aivk form FOLDER/NAME FIELD tells what it is for. Ask for a value you do not know. Never guess one."
        }
        "U002" => {
            "The Kit owns the fields of a form, and this name is none of them. aivk form FOLDER/NAME lists them. Write the whole name, as host, CALL.path or TYPE.FIELD. A form in access takes the fields of its record."
        }
        "U003" => {
            "This field does not take what you gave. Write a value that the message lists. aivk form FOLDER/NAME FIELD shows the rule and an example. Do not widen a destination, a role or a grant to pass. An operator approves it."
        }
        "U004" => {
            "The host cannot decode or send this type. NAME.aivl holds records as Order(id String), closed sets as Status = Paid | Failed, and Key(String) for an input. Where a value is stands in the form: aivk form outbound/NAME Order.id=a.b. See aivk teach --alternatives for keys that are data and texts that choose."
        }
        "U005" => {
            "A recording has something else there. Run aivk contract fill NAME: it takes a value that sits under another key. If the type is wrong, correct it in NAME.aivl. If the place is wrong, give it with aivk form outbound/NAME TYPE.FIELD=PLACE. Declare only what the program reads."
        }
        "U006" => {
            "A form, a type or a claim is not as an operator approved it. Restore each named value, or drop the claim. contracts/project.seal has a line for each value of the forms, and contracts/outbound/NAME.seal those of an outside service. A line of learns/ comes from what the program does: change the program and run aivk walk, and do not remove the file. If you need the change, stop and ask. The approval is not yours to give."
        }
        "U007" => {
            "Restore the sealed sample as it was. A new recording needs no approval, so it can stand beside it. To remove one, stop and ask."
        }
        "U008" => {
            "Aiv passes inputs by position. Give each named input its own type: Order(String) and order Order in the record, Order(text) in the program. Share one only between inputs that hold the same kind of value."
        }
        "U009" => {
            "Only the Kit writes the origin of a recording. A reply that you or a document supplied has origin = 'written' and proves nothing. Restore a recording that was edited, or record again."
        }
        "U010" => {
            "Nothing was sent, so nothing happened at the provider. Correct what the message names and run aivk contract record again: SERVICE.CALL.SAMPLE with a new name for the sample, and each input once as --input name=value. It sends one real request, so an operator decides when."
        }
        "U011" => {
            "No approval counts here, or there are too few. Each is a file beside the seal, as contracts/project.alice.sig, and holds two signatures that have to be good. As an author, stop and ask: only an operator signs. They review with aivk contract seal NAME --key FILE for an outside service, and without NAME for every other form, where AIV_TRUST_FILE names their trust file. Never make a key for yourself to pass."
        }
        "U012" => {
            "The file has the names and the values of the Kit that wrote it. aivk form NAME --update keeps each value that still has a field and leaves a new one open. Read the values that it says are lost, and give the open ones with aivk form NAME FIELD=VALUE."
        }
        "U013" => {
            "The command does not name something that is there, or takes other words. Nothing was written. aivk form alone lists the forms, and FOLDER/NAME names one, as modules/main. aivk contract takes seal, record, show, fill or key. Give each value once."
        }
        "U014" => {
            "The form needs types that nobody has declared. Write them in the file NAME.aivl beside the form, as ChargeInput(order Order, amount Int), or State(free Int) for a transition. If a call sends nothing, give CALL.inputs=none. Ask what the provider sends. Never guess a field of a reply."
        }
        "U015" => {
            "A form is missing on which this file rests: a web service needs access/RECORD, a query or list needs web/NAME, and a file of types needs its form. Fill the form that the message names with aivk form, or remove the file that nothing uses."
        }
        "U016" => {
            "Two branches decided two things about one form. The message has both values and a command for each. Ask whoever knows which one holds, run that command, and then git add the file. Never take the wider value only to go on."
        }
        "U017" => {
            "The project has two forms where it can have one. Keep the form that the program uses and remove the other file, or fill it under the right name."
        }
        "U018" => {
            "Each value is allowed, and they do not fit together, or not the types of the project. The message names one field. Change it or the other one, both in one aivk form command. Do not widen a role, a grant or a destination to make them fit."
        }
        "U019" => {
            "The types beside a form of a module or a transition are written in another way. Write each declaration as FitsInput(party Party, room Room), with every field once. A transition has State(..) with its balances first and the inputs of its one function, all of type Int."
        }
        "U020" => {
            "The key, the trust file or the Erlang/OTP of this environment cannot be used, so nothing was signed or sent. This is for an operator: AIV_TRUST_FILE is an absolute path outside every checkout, with lines project NAME, approver NAME KEY, recorder NAME KEY and approvals N. Nobody else may write the file or its folders. As an author, stop and ask."
        }
        "U021" => {
            "The contract is as approved, and a file of the program changed after it. If you did not mean the change, undo it. Otherwise your part is done: an operator reviews the program and signs again. Do not sign for them."
        }
        "U022" => {
            "The project changed between two readings, so nothing was signed or handed over. Run the command again. An approver reads the new review whole before using its --expect value."
        }
        "U023" => {
            "A recording has no signature of a recorder that this environment trusts. It is the file samples/SERVICE.CALL.SAMPLE.sig, which goes where the recording goes. If it is gone, take it back from git. Otherwise an operator records it again with aivk contract record and --key. As an author, leave the recording as it is, or remove it if nobody sealed it. Never write a reply by hand as recorded."
        }
        "U024" => {
            "The request may have left, and nothing was recorded. The provider may have acted, so repeating it can charge twice. Stop. An operator looks at the provider first, and repeats it only if nothing happened there. Never write the reply by hand as recorded."
        }
        "U025" => {
            "The Kit refused a contract without a rule that explains it. This is a mistake of the Kit. Keep the form and its types, and report the message. Undo the last change to go on."
        }
        "X101" => {
            "The form of the module that grants External says it: aivk form modules/MODULE advisories=strict, warn or skip. Package identities and checksums are fixed by the Kit."
        }
        "X102" => {
            "Hex metadata conflicts with the pinned release. Check the trusted Kit and release identity before proceeding."
        }
        "X103" => {
            "Restore HTTPS access to Hex and retry. Strict policy needs a complete advisory response."
        }
        "X104" => {
            "A pinned dependency is retired or has a published advisory. Update the Kit or remove the affected import."
        }
        "X105" => {
            "Use aivk teach --beam. Only console programs with approved imports and External grants can link these adapters."
        }
        "X106" => {
            "Run aivk prepare PROJECT to install missing adapters in the trusted Kit. Never load a project-supplied BEAM."
        }
        "X107" => {
            "Run aivk prepare PROJECT --plan. Check the trusted Kit directory and required build tools. Repair an invalid installation separately before retrying."
        }
        "A000" => {
            "aiv.toml holds entry, [design], [encryption] and [postgres], and nothing else. Write entry = \"main\" for a program that starts in src/main.aivl. A service with a form in contracts/access/ has none. Put each text in quotes. A contract is a form in contracts/, and aivk form lists and fills them. See aivk teach --service --encryption for a service."
        }
        "A001" | "A004" | "A005" => {
            "Check the names of the sources and their forms in contracts/modules/. Aiv uses .aivl and checked Gleam uses .gleam."
        }
        "A002" => {
            "The form of a module lists each module that it uses, also those of Aiv, such as aiv/json. If the program should use this one, run aivk form modules/main imports+=aiv/json with the names of the message. Otherwise call something that the module already imports. aivk context MODULE lists it. If the other module lacks the function too, an import is not enough and the message has T001."
        }
        "A010" | "E301" => {
            "Use an allowed operation from aivk context MODULE, or change the contract with the command above if it should allow more."
        }
        "A003" => {
            "Application attributes and direct foreign calls are unavailable. Use an approved interface."
        }
        "A006" | "A009" => {
            "Match exports and entry shape. See aivk teach --worker, --transaction or --access for the selected profile."
        }
        "A007" => {
            "Break the import cycle. Move shared values into a dependency that imports neither caller."
        }
        "A008" | "E206" => {
            "Use the declared resource name consistently. Keep raw and conditional stores separate."
        }
        "B001" | "B002" | "B003" => {
            "Check the Erlang toolchain and a writable, non-symlink build directory."
        }
        "C001" => {
            "aivk teach alone lists the lessons, and each has the name of an option, as --syntax. After --error write a code as a message begins with it, as T001."
        }
        "C002" => {
            "Name a module of src/ by its path, as shop/order, and a function as shop/order.total. aivk inspect PROJECT lists both. Only a public function can be edited or have a lesson. aivk describe takes a private one too."
        }
        "C003" => {
            "Provide every parameter type and the return type explicitly. Inferred holes cannot fix an editing boundary."
        }
        "C004" => {
            "Supply just the nonempty body on stdin. Leave the declaration and neighboring functions alone."
        }
        "C005" => {
            "Restore reachable effects, including delegated writes. Test the actual outcome. A matching effect set alone cannot prove execution."
        }
        "C008" => {
            "Keep all public types fixed. A new recursive call can narrow an inferred type in an untouched function. No header states the type of a result, so a body that gives Ok(n) alone leaves the type of its Error open. Keep a row that gives it, or edit the module itself."
        }
        "F001" => {
            "The source, contract or Kit changed after the preview. Run aivk repair PROJECT again and choose from the new base. Nothing was written. If aivk build prints this, it wrote nothing to that file. Run aivk build again."
        }
        "F002" => {
            "Use an id printed by aivk repair PROJECT with the same base. Each id applies once. On decide, edit the sources yourself."
        }
        "F003" => {
            "Another process holds the project directory, usually another aivk repair or build. Nothing was written. Wait for it to end, then try again."
        }
        "C006" => {
            "Review product and project drift. Get fresh tickets before reapplying a body to a new base."
        }
        "C007" => {
            "Submit exactly one body per authorized operation. Keep the ticket base fixed and omit extra fields."
        }
        "RD01" => {
            "Give decision, numbered sentences in order, inputs as name:Type and the types they use. Use Bool, Int, String, fieldless enums or one record of them per input."
        }
        "RD02" => {
            "Get the task with aivk reading ticket REQUEST. Return its exact JSON shape and first line."
        }
        "RD03" => {
            "Give each decision row one reason. Cite the sentence that asks for it or write assumed. Never invent a citation."
        }
        "RD04" => {
            "Add the behavior that the reported sentence asks for and cite it. Keep the request fixed."
        }
        "RD05" => {
            "Write one function made of condition -> result rows. Compare inputs directly with inputs or literals so that every situation can be derived."
        }
        "RD06" => {
            "Compare two or more replies with distinct file names. Check Erlang/OTP. Compare fewer replies or split a request that needs too many situations."
        }
        "RD07" => {
            "Fix the reported condition, move its row up or remove the row. Then cite each sentence from a row that decides."
        }
        "D002" => {
            "contracts/modules/NAME.aivl fixes the parameters of fits as FitsInput(party Party, room Room). Match each one by name and order. Its type comes from an imported module that holds only types. Omit redundant annotations. Keep the approved contract fixed."
        }
        "D003" => {
            "aivk discover MODULE.FUNCTION --from arg.field or --args arg,Int --to Bool. none means no authorized match."
        }
        "D004" => {
            "main key next Item prior = Commit or Reject(reason). Use a public labelled record. Key is String. Prior is Ok(old) or Error(Nil) when absent."
        }
        "D005" => {
            "Validate each snapshot locally. Check product.toml and decision.json if present. A failed comparison requires full review."
        }
        "D001" => {
            "Check goal, params and via in aivk form modules/NAME against the approved specification. Name an existing module.function and supply at least one property. Match params to parameter names and via to a required direct call. Give goal and each parameter a nonempty single line of at most 240 characters. Review stale properties with the owner before changing policy."
        }
        "J001" => {
            "Use a separate pure client with main(), local imports and no grants. Keep services, adapters, infrastructure and secrets outside the client."
        }
        "J002" => {
            "Bound integer literals, inputs and intermediate results to ±9007199254740991 for JavaScript. Use BEAM for unrestricted integers."
        }
        "N001" => {
            "Machine and aiv/machine are for a console program on Linux ARM64: main without parameters, and no service, transition, infra/ or package. Build it with a Kit from just native-kit, as aivk build PROJECT --target aarch64-linux --freestanding. For a program on OTP, take Machine and aiv/machine out."
        }
        "N002" => {
            "The runtime for Linux ARM64 that the Kit holds does not compile. Your program is not the cause. Rebuild the Kit if somebody changed it, or report the message."
        }
        "N003" => {
            "The program uses something that Linux ARM64 does not have, and the message names it. Int is a signed 64-bit number there, a function has at most 16 parameters and a comparison needs a concrete type. Change that part, or build the program for OTP."
        }
        "N004" => {
            "Inspect the failing input. Native execution rejects overflowing intermediates. Use BEAM for unrestricted integers."
        }
        "N009" => {
            "Divide the function that the message names into smaller ones. If it names an instruction, the Kit is at fault. Report it with the source."
        }
        "N005" => {
            r"ARM64 accepts the Supported patterns of docs/research/arm64.md and no others. Write [[:digit:]] as [0-9], \w as [A-Za-z0-9_], a{2,} as aaa*, a{,2} as a{0,2} and (ab){2} as (ab)(ab). Escape a literal ], { or }. Drop a lazy ? after a quantifier, which cannot change a Bool. Use OTP for lookaround, possessive quantifiers and backreferences."
        }
        "N006" => {
            "Read details.differences. Each row names a case and what each target did with it. A case that stops on both targets is listed too, because no answer was compared. Keep the rule on OTP, or change it until both agree: bound integers to signed 64 bits and use pattern syntax that ARM64 implements."
        }
        "N007" => {
            "Start Docker with the pinned Linux ARM64 image already in its cache, or run check-targets on a Linux ARM64 host. The Kit never pulls the image."
        }
        "N008" => {
            "Read details.unfinished. These cases have no verdict, and their rows say why. An error row names a case that could not be built or started. An unfinished row was ended by a limit, by the runner or while it printed its answer. None of them says that the rule is wrong."
        }
        "I000" => {
            "Use regular, supported files under infra/. Check names and generated output paths."
        }
        "I001" => "Match infra/storage.toml to approved tables, columns, keys and visibility.",
        "I002" => "Check read parameters and projected columns against declared storage.",
        "I003" => "Check map references and types against the declared tables and fields.",
        "I004" => {
            "Check the selected service entry, routes and local connection settings. Keep credentials private."
        }
        "I005" => "Match document mappings to their declared storage and field types.",
        "I006" => "Check the refresh source and target against the storage contract.",
        "I007" => {
            "Use infra/entities.aivl alone. Keep unrelated fields out of SQL. See aivk teach --entity --ids --columns."
        }
        "L001" => {
            "Begin once on the current proposal with t = protocol.begin(next). Return a bound vote."
        }
        "L002" => {
            "Give each handle a name directly, as in t = protocol.begin(next). Keep it local. Pass the inspected value to helpers."
        }
        "L003" => {
            "Use only the current binding after a move. Resolve each handle once. After reopening a view, request a new ticket from that view."
        }
        "L004" => {
            "Finish each handle on every branch. Commit or cancel the vote and close each view."
        }
        "L005" => "Keep the handle owner pure. Move effects outside its function.",
        "U045" => {
            "An erasure takes this field and leaves the record, so its type needs room for nothing: Result(T, Nil), which is Error(Nil) afterwards. Change the type as the message says, and write Ok(value) where a value is given. If the field has to stay, give it the same answer as about.whom, and its line goes. Never write nobody only to keep the type."
        }
        "U046" => {
            "This kind of record cannot have this answer, so no erasure could follow it. aivk form access/KIND about.whom lists the ones that it can have, and what each of them takes. owner needs somebody who owns each record, above a record around it that somebody owns, and a field the key of a record whose form says itself. Ask whoever is responsible for the service before you write nobody, because a wrong one never shows."
        }
        "H001" => {
            "Map each query to an exported pure operation on a member view and request. Return a public record or Result(reply,reason). Keep one guarded /resource base. See aivk teach --web, --collaborate or --documents."
        }
        "H002" => {
            "Use a view containing only member-readable fields with their original types. Keep access policy fixed."
        }
        "H003" => {
            "A service has at most 32 queries, each with a form in contracts/queries/. Preserve the approved access policy. See aivk teach --service."
        }
        "H006" => {
            "The form in contracts/pages/ and the type Page say the same pages and fields. Each page has a path. Each of its fields is in path or in state, once. The one in contracts/acts/ names the module of the type Act and its words. See aivk teach --pages --acts."
        }
        "H007" => {
            "Give the page or the act a field that a text says, as an Int for a number or a String for a name. Read the rest from the data. See aivk teach --pages --acts."
        }
        "H008" => {
            "Write a value of Page for a page, \"/name\" for a file of static/, or a whole address such as \"https://example.org\". An address from data goes through html.url. A browser asks for an image by itself, so its address tells another site what the program writes into it: put the image in static/, or list that site in img of the form in contracts/pages/. A stylesheet names only files of static/. See aivk teach --html."
        }
        "H009" => {
            "Write a rule for the class in a stylesheet that the page loads with html.stylesheet, or correct its name. A value of html.data needs a rule with attr(data-NAME) or [data-NAME]. A path of html.shape begins with M and has only the characters of the notation of SVG. Choose a class with case, never from data. See aivk teach --html --design."
        }
        "H010" => {
            "aivk build writes the pages without fields and those in write. Every link of them leads to one of these pages, to a page that needs a server or to a file of static/. See aivk teach --pages."
        }
        "H011" => {
            "A browser asks for a page whenever it likes, also twice and ahead of time. So what gives a page may look at something and change nothing: it can have the effects Abort, Clock and Trace, and in a service also Person and the Read of its record, as Read<task>. Take any other call out of the view and of what it calls. A value that somebody computed before can stand in the source. See aivk teach --pages."
        }
        "H012" => {
            "The function of html.form gets every field of the act in its order, each by its own name. _ in the function keeps the value that the act has, and _ in the act needs a control in the function. done has a row for each act and say one for each fault, without _. See aivk teach --acts."
        }
        "H005" => {
            "A query gets a view with the fields that its form reads. Name that type on the first parameter, and the Kit makes it in domain. Keep the approved fields fixed. See aivk teach --service."
        }
        "Y001" => {
            "A screen reader says the title first and speaks the page in its language. Give Html a title that no other page has and the code of the language, as lang: \"en\". A browser keeps 512 parts inside each other, so limit the depth of data such as answers to answers."
        }
        "Y002" => {
            "People jump from heading to heading. A page has one html.h1, and a heading is at most one level deeper than the one before it. Choose the level by the place in the page. A class changes the size."
        }
        "Y003" => {
            "A screen reader lists the links without the text around them. Each one needs a text that says where it leads, and links to different addresses need different texts. So do buttons that ask or open different things, but in two menus the same words may stand. Of a card, put html.a around the heading and not around html.article. html.fragment(id) needs a part with that html.id."
        }
        "Y004" => {
            "Alt says what somebody needs to know who does not see the image. Take it from the data and make it a required field there. Write Decoration if the page says the same without the image. If the text in the data can be blank, choose between the two with a case."
        }
        "Y005" => {
            "An id stands once in a page. A part that a list builds takes its id from its item, as html.id(f\"row-$id:d\"). An html.popover and an html.dialog get theirs from the act and the key in them."
        }
        "Y006" => {
            "html.table takes one html.caption, one html.thead, html.tbody and one html.tfoot, in this order. html.th names a column in html.thead and a row in the others. Every row has the same number of columns, and an empty cell is html.td([]). html.colspan(2) counts as two, and html.rowspan(2) counts in the next row too."
        }
        "Y007" => {
            "People jump to the menu, the main part or the foot of a page. Only one html.header and one html.footer stand outside main, html.article and html.section. html.nav and html.aside start with the name that a person hears, as in html.nav(\"Contents\", [...]). Two of one kind need different names, and a name from data has to have a word. html.named_by(\"news\") names a section by the heading with html.id(\"news\")."
        }
        "Y008" => {
            "Decide what the page says when there is nothing, with a case on the empty list, also of a menu. In html.dl, html.dt with the term stands before html.dd. One html.figure takes one html.figcaption."
        }
        "Y009" => {
            "When the page changes, the browser script of the Kit has to find the part again in which a person typed, opened or plays something. Give it an html.id from its item. A link is not enough, because it can lead to something that the part only mentions."
        }
        "Y019" => {
            "A case says what a person hears on a page, and nobody hears this line there. If the request asks for it, repair the view and leave the case. aivk judge --page MODULE.CASE --tree prints everything that a person hears on the page of this case. See aivk teach --cases."
        }
        "Y010" => {
            "aivk judge judges the pages of a site whose view has no effect, and every other equation without parameters that gives an Html or a case. Write one for each kind of page, with sample values, as front = page(\"Lima\", 30), and one for the case without data. A page with an effect needs a function without effects that takes its data."
        }
        "Y011" => {
            "A screen reader says the label with each control, and nobody hears a control without one. Each control, group, choice, button, html.summary and html.close needs words, from its text, from the Alt of its icon or from html.label, and two in one form need different ones. A control of aiv/html shows its label and its hint only where html.label_for and html.hint_for stand. That of aiv/ui has both. When a list from data has no choices, write a sentence in its place."
        }
        "Y012" => {
            "A form needs a button and exactly one source for each field: a value where the act is written, one control, or html.choose on every button. A field has one place for its label, its hint and its error. A field that may stay empty is a Result(T, Nil). An html.dialog needs an html.close, because a phone has no Escape key. See aivk teach --acts."
        }
        "Y013" => {
            "People find a page again by its title, in a list of tabs or in their history. Say in each title what only this page has, such as the name of its record, as in frame(found.value.title, ...)."
        }
        "Y014" => {
            "aivk walk followed a link and got no page. The view gives an Error for what the link names. Leave the link out where there is nothing to show, or give that case a page with a sentence."
        }
        "Y015" => {
            "A person gets the page for a failure there. The service accepts the record that the page shows, so the view needs a row for it. A view may take a second and ask the service 32 times. A rule and an operation have a second too, and the message names one that did not end: give its recursion a row that every value reaches."
        }
        "Y016" => {
            "The contract says what the act does, and aivk walk saw it in no form and no button, for any person and any record. Offer it on a page, or take it out of the type Act and out of the contract."
        }
        "Y018" => {
            "The view leaves something out that the service still does for this person, who can send it without the page. Put the condition into the rule in main, or into the form of access, and keep it in the view too. If the service may do it, offer it on the page."
        }
        "Y020" => {
            "The service reads each record that an operation asks for, and stops at 100. aivk walk gave the rule a record that names more, and the rule took it. Say in main how many a list may have, as list.length(next.lines) <= 90. The words for the refusal too_many are for a list that a person sends."
        }
        "Y021" => {
            "aivk compare drew the design and the page, and the message has what is different: first the value of the design, then the one of the page. Change the stylesheet or the view, not the design. Repair the first finding of a page first, because a part that is too high or too low moves everything below it."
        }
        "Y022" => {
            "Somebody can press this in the design, and on the page nothing comes of it. Write a link for what only changes the page, a form or a button for an act, and html.popover, html.dialog or html.details for what opens. If the design leads to a page that this equation cannot show, name both, as 'Main > Save'=site.saved. If the form of the design stays in the browser, write html.local_form."
        }
        "Y023" => {
            "aivk compare has not compared this, so nothing is known about it. An address belongs to a site. A page of a service needs an equation without parameters that gives it with the values of the design, as Main=site.sample. An artboard of a design artifact needs the file artifact-type/dc-runtime.js of that artifact, saved as support.js beside it."
        }
        "Y024" => {
            "A page loads fonts only from its own site. Put the files of the font into static/, one for each weight or one with all of them, and name them in Face of a look or in an @font-face of the stylesheet. aivk compare then draws the design with them too. Do not take another font without asking, because the design names this one."
        }
        "Y028" => {
            "Give the page one html.toggle with a visible label and two distinct IDs, its own and that of the part it controls. That part cannot hold the box. The browser check tries the page with the box empty and ticked, and the two have to differ while the box stays in sight."
        }
        "Y030" => {
            "A browser leaves out a declaration that it does not understand, and says nothing. Correct the name or the value of this one in Css, as \"gap: 12px\", or the condition in When, as \":hover\", or take it out. What begins with -moz-, -ms- or -o- is for another browser, and the Kit does not ask about it."
        }
        "Y029" => {
            "A form of html.local_form stays in the browser, so nothing of it may have an address, and the page alone says what is wrong. Give each field its words with html.error_for and show them with a rule for :user-invalid. No rule that depends on a field may have a url(), also one that the check does not try. Write html.form if somebody has to get what a person fills in. See aivk teach --html --acts."
        }
        "Y027" => {
            "The control took keyboard focus but stayed off screen or the link stayed clipped to one CSS pixel or less. Reveal it on focus. Follow the links and controls with Tab to check the result."
        }
        "Y026" => {
            "The document is wider than the screen in Chromium. Check large images, long text and fixed widths. A table can scroll inside a container without widening the page."
        }
        "Y025" => {
            "Chromium draws this text too close in color to the background behind it. A text needs a contrast of 4.5:1, or what contrast says under [design] in aiv.toml. Write the color that the message names, or change the background, and run aivk check --browser again. Leave aiv.toml as it is: who owns the design decides about it."
        }
        "Y040" => {
            "A browser asks for the pictures and the icon of a page by itself, and the contract lists this site in img. So the site gets the field as soon as somebody opens the page. A map of an address means that. Then do nothing: the program is accepted, and the walk writes it into contracts/learns/ for whoever signs the contracts or runs aivk grants. If it is not meant, take the field out of the address, or put the file into static/."
        }
        "Y041" => {
            "aivk walk did the same twice, with another value in one field, and somebody who may not read it got another answer. The message says who and by what. A program can mean that, as a shop whose staff reads a cart once it is ordered. Then do nothing: whoever signs the contracts or runs aivk grants decides about its line in contracts/learns/. Otherwise leave the field out of what the act stores or says, or decide by a field that they may read. Do not open the form of access."
        }
        "Y043" => {
            "An act writes what a field says about somebody into another one that is not about them. So the copy stays when they are erased. A program can mean that, as an order that stays in the books. Then do nothing: whoever signs the contracts or runs aivk grants decides about its line in contracts/learns/, and aivk people erase says it before it begins. Otherwise leave the field out of what the act writes, or say in the form of access that the copy is about the same person, as note.about=client."
        }
        "Y042" => {
            "The form of access keeps this field from these people, and the service gave it to them or let them replace it. A program cannot do that, so the Kit is at fault. Report it with the message and do not serve this program."
        }
        "Y017" => {
            "A person who comes to this page can only go back. Lead them on: put a link to another page into the part that all pages share, or into the row of this page, as html.a(Home, \"All towns\"). A link to the page itself leads nowhere."
        }
        "P421" => {
            "Audit the epoch. Validate the private directory against the namespace and policy. Use grants --expect N as the operator."
        }
        "G901" => {
            "Check operation, inputs, allow, deny, default and types. Use aivk teach --policy."
        }
        "G902" => {
            "Give each input a distinct unreserved name and a type. Use a simple operation name."
        }
        "G903" => {
            "Use Bool or a declared finite type. Keep constructor names unique and remove unused declarations."
        }
        "G904" => {
            "Split the decision into reviewed finite operations with at most eight inputs and 256 combinations each."
        }
        "G905" => {
            "Check each selector against its input type. Use a Boolean or exact constructor name, or a nonempty array of them."
        }
        "G906" => {
            "Check the reported input against both rules. Narrow the conflicting selectors with the product owner."
        }
        "G907" => "Resolve the missing combination with the product owner. Never guess a default.",
        "G908" => {
            "Keep the independent obligations fixed. Check must_allow and must_deny and correct the policy at the reported input."
        }
        "G909" => {
            "Use a regular UTF-8 input of at most 64 KiB and a new output directory under a trusted parent."
        }
        "G910" => {
            "Review the current Kit, inputs, invariant file and generated artifact against the separately retained revision."
        }
        "G911" => {
            "Check the generated project's exact manifest, sources and product inputs. Regenerate in a new directory."
        }
        "G912" => {
            "Stop delivery. The generated decision did not reproduce its full input table. Retain the contract and report the compiler discrepancy."
        }
        "W001" => {
            "Select an exported pure Bool function with up to eight Bool or public payload-free enum inputs and at most 256 combinations."
        }
        "W002" => {
            "Keep parameter names, order, labels, manifest, product, decision and infrastructure fixed across both projects."
        }
        "W003" => {
            "Check OTP and termination on every input. A failed or incomplete observation cannot establish agreement."
        }
        "W004" => {
            "Use a regular JSON file up to 64 KiB with baseline_base, operation, parameters, allow and deny. List each row once in order with booleans or constructor names."
        }
        "W005" => {
            "Check the reviewed baseline ticket, operation and ordered parameter names. Have the reviewer resolve stale expectations before continuing."
        }
        "W006" => {
            "Each allow row must be false on the baseline and each deny row true. Ask the reviewer to check the direction and baseline."
        }
        "W007" => {
            "Reproduce first_missing and first_unexpected with the listed parameters. Fix the rule, keeping the reviewer's file fixed."
        }
        "K001" => {
            "Have the case author fix the file or add the named operation. Give every argument except the named actor and author. Expect the stored value, null, true or false. See aivk teach --rule."
        }
        "K002" => {
            "Select an operation of a form in contracts/records/ or an exported pure Bool function, both outside generated transitions."
        }
        "K003" => {
            "Compare the acting identity directly with the author using == or !=. A name for it, a record field or a named function also works. Keep the actor out of lists and text functions."
        }
        "K004" => {
            "Reproduce the listed case and fix the rule. Keep the case file fixed. If a case contradicts the request, return it to its author."
        }
        "K005" => {
            "Restore each setting in changes, each reader in witnesses and each comparison in deleted. Otherwise get the change approved and name a separate copy of that project with --against."
        }
        "K006" => {
            "Check OTP and termination of the rule on every case. An incomplete observation cannot establish agreement."
        }
        "K007" => {
            "Ask the case author for the listed action under a different actor, decided from the request. Never copy the answer from the rule."
        }
        "K008" => {
            "Ask the case author for one action decided for its author and for another actor. With both identities, one is allowed and the other refused."
        }
        "K009" => {
            "Restore the approved text of each part in unnoticed. If the change is wanted, ask the case author for the listed action, decided from the request. Never copy the answer from the rule."
        }
        "Q503" => {
            "Inspect exhausted jobs with dispatch --status. Preserve the ledger and ownership trail. Escalate undelivered work for review."
        }
        "Q504" => {
            "The installed queue has deliveries without an end. Run dispatch with the project that installed it. Close what a person has settled with --cancel TICKET."
        }
        "Q505" => {
            "Keep the printed answer. It is the only copy. Check the database, settle the record with that answer and close the delivery with dispatch --cancel TICKET. Never send the request again."
        }
        "V001" => {
            "Save evidence to a new file under a protected existing directory. Keep the receipt separately."
        }
        "V002" => {
            "Check the complete evidence file against a SHA-256 pin from the original trusted collector."
        }
        "V003" => {
            "Review changes to the Kit and project against the approved ticket base before collecting live evidence."
        }
        "P422" => {
            "Check the grant epoch with audit --json. Use the approved private AIV_IDENTITY_FILE for this guarded namespace. Retry audit --active."
        }
        "P423" => {
            "Check OTP and its native provider. The published answers of the cipher have to come out. Retry inspect --crypto."
        }
        "P424" => {
            "Use a running local Docker engine with a Unix socket and the PostgreSQL 19 image. Retry aivk dev. Keep deployment credentials separate."
        }
        "P425" => {
            "Run aivk dev with the server Kit on a project with a form in contracts/pages/ or one in contracts/web/. A site needs no Docker. Create a fresh service with aivk new NAME --web."
        }
        "P426" => {
            "Check both layouts, votes, disabled grant epochs and keys. Rollback requires the exact original copy. Audit both namespaces before retrying. See aivk teach --repartition."
        }
        "P430" => {
            "The people of a service are in one place, the file of the operator or the database, and the forms say in which. Several kinds of record, owned, share.by, within.field, write.by and public.when need the database. See aivk teach --people."
        }
        "P460" => {
            "If an earlier Kit left the kind without its rules, give the kind another name. Otherwise the records use another answer. Check aivk form access/KIND about.whom. Restore the former answer or make a backup, run the suggested migration (it closes the service), then run aivk grants. Never write nobody just to proceed. If values would be lost, name another owner where possible. Use --expect only if the operator accepts permanent loss."
        }
        "P461" => {
            "The person whom the whole record is about is closed or erased, and it goes with them. If they are erased, nothing is left to hand over: start another record with a key that nobody has used. If they are closed, take them back first, as the message says, or start another one."
        }
        "P462" => {
            "The stored versions have the answers of these forms already. To correct an answer change the form first, then run the command again. aivk grants says whether it is needed."
        }
        "P465" => {
            "The command begins only with the digest of what it prints, so that nobody erases somebody or something that they have not read. The digest stands for who it is and which kinds and fields go or stay. A number or a time in the text can be another one by now, because the service goes on. Run it without --expect, read all of it again and take the digest from its last line. Never pass a digest on that the operator has not read for."
        }
        "P466" => {
            "Nobody can be taken back once the days of erase_days are over, because the list beside the backups can name them by then. Add them as somebody new with aivk people add. There is one exception: the tables of a backup close somebody again whom the operator had taken back since then. If the list does not have them, --undo --list FILE takes them back again. The app says how many days there are: aivk form people/service erase_days=30."
        }
        "P467" => {
            "The list has a line for everybody who is erased: 34 hexadecimal digits, a blank and a day. If it is cut or has something else in it, take the newest whole copy. aivk people erased prints it from the tables, but those of a backup lack whoever was erased after it. If another command has the list, run this again when that one has ended. If it cannot be locked or written, put it on another disk. If nobody was erased yet, there is none, and a restore needs none."
        }
        "P468" => {
            "The list and the tables do not say the same about who is erased. If somebody is back, the tables come from an older backup. Stop the timer that ends erasures, because whoever was taken back after that backup is closed in it. Then run aivk people erase --from FILE, read who that is and begin with --expect, before the service starts. If the list lacks somebody, somebody has taken a line out or this is an older list: print it again with aivk people erased."
        }
        "P469" => {
            "What somebody had is closed for everybody already, and a part of the work is left. Run the same command again, which goes on where the tables say. If somebody reads the database for long, as a backup does, wait until that has ended. If other forms are active, run it with the project that has those, or activate yours first. A row that does not open is named: take it from a backup. If it is one of the table keys, whoever it belongs to is not erased yet."
        }
        "P428" => {
            "Remove each private term at the named place, or rename the file. The number is a line of the operator's list. Never change the list to pass, and never publish what the search refused."
        }
        "P429" => {
            "Stop and ask the operator. Never set AIV_PRIVATE_TERMS yourself. It names a regular UTF-8 file outside every checkout of the repository, with one term of 4 or more characters on each line. The search does not follow symbolic links."
        }
        "P420" => {
            "Check the pure vote, field names, read roles and Draft/Published tag. Keep approved visibility fixed. See aivk teach --access."
        }
        "Q501" => {
            "Check the typed selector, sender login and ticket. For guarded publication omit --on. See aivk teach --dispatch. If a module cannot run in the queue, the compiler is at fault. Report it and keep the source."
        }
        "Q502" => {
            "Verify the ledger and dispatcher bindings. Inspect pending work before retrying. Keep the delivery key stable."
        }
        "S001" => {
            "Validate the required decisions and spelling in product.toml. See aivk teach --spec."
        }
        "S002" => "Use a finding code returned by aivk advise. Try aivk advise --explain ID02.",
        "S003" => {
            "Review each blocking decision with aivk advise --explain CODE. Keep the approved policy fixed."
        }
        "S004" => {
            "Recheck the document profile, change text, role and approved revision. Never replace the pin with an unreviewed digest."
        }
        "P411" => {
            "Run audit --deep with the service login. Use a private 0600 token directory file for protected reads. Never put tokens on the command line."
        }
        "P410" => {
            "Accept Principal and Email and return only Reply. Remove all effects. See aivk teach --privacy."
        }
        "P401" => {
            "Transactions need an approved key reference and dedicated role. See aivk teach --encryption. SQL plans show only the columns of a form, as aivk form visible/books columns=id,title."
        }
        "P402" => {
            "Use the restricted app login for audit and serving. Use a separate deployment login for deploy and migrate. See aivk teach --postgres."
        }
        "P440" => {
            "AIV_PG_KEY_EXCHANGE=hybrid accepts only a key exchange that this server does not have. The operator sets ssl_groups in PostgreSQL or takes the variable away. aivk audit names the key exchange of its connection."
        }
        "P403" => {
            "Resolve key_env from a secret manager. Supply 32 random bytes as 64 hex digits. Never print key material."
        }
        "P404" => {
            "Stop serving on drift. Check the storage format with audit --format-only. Review the installed role, grants, RLS and history against the approved contract. Never auto-grant or silently rewrite data."
        }
        "P405" | "P406" => {
            "Verify which key binding is active. Preserve both keys and the backup until a deep audit passes. Never retry a migration blindly."
        }
        "P407" => {
            "Check deployment permissions and the approved login. If another deployment created the namespace first, retry deployment to read its installed contract and keys. For incompatible storage, keep it intact and choose a new namespace. The Kit does not convert it."
        }
        "P001" => "Check delimiters and commas. Use #(a,b) for tuples and f(x) for calls.",
        "P006" => {
            "Indent pattern -> result rows two spaces under case and align them. Keep each pattern on one line. Move complex arms to helpers."
        }
        "P007" => {
            "Start equations in column 1. Keep a lone expression or case header inline. Indent bindings such as y = x + 1, Boolean rows ending in _ -> result and case arms two spaces. Use direct f(x) calls, x,y |> f g(2) or [a, b] |> html.p for a whole row, constructor fields by name, declarations without parameters by name unless they have effects, True/False. Attach effects to the name before parameters, once in alphabetical order, as in show!Clock,Print text."
        }
        "P008" => {
            "Write a type or constructor without its module when one authorised module declares it. When two declare it, write module.Name at each use. A type of a store always has its module, as in task.Key. A module cannot declare a name that a module in its imports declares. aivk repair rewrites every use in a module at once. Functions always keep their module."
        }
        "T008" => {
            "A type beside equations belongs to its module, and only that module builds one. Call an exported equation that gives one, as the refusal says. If every module may build it, declare the type in a module that holds only types."
        }
        "T009" => {
            "A type beside equations belongs to its module. Another module can hold a value, compare it and pass it on, but not read a field or match a constructor. Call an exported equation that reads it, as the refusal says, or export one."
        }
        "P012" => {
            "A name in a pattern is new and takes any value. To compare with a value, name it in a guard, as in User(id, ..) if id == admin -> result. To bind, choose a name that no parameter, binding, outer pattern or value of the module has."
        }
        "C010" => {
            "aivk skeleton MODULE.FUNCTION needs something that determines the equation: its header, its parameters in contracts/modules/NAME.aivl or a call to it. Name another parameter with --case. aivk skeleton MODULE drafts every equation that the module calls and lacks."
        }
        "P011" => {
            "A ? stands for an expression that is still missing. It checks as the type that its place needs. A program with one never builds, runs or ships. aivk skeleton MODULE.FUNCTION writes the header, one row per alternative and a hole in each."
        }
        "P010" => {
            "Write the type of a parameter only where its equation needs it. Reading a field does, as in across p Point = p.x. Arithmetic does not, as in twice n = n * 2. A new body can change that. fill and compose adjust the header by themselves."
        }
        "P009" => {
            "Write two or more fields by name, as in Order(id, amount: total). A variable with the field's name stands alone. Order(total, id) could mean the names or the places, so give bare names in the declared order, or a label to each value. A pattern skips fields with a final .. and one field stays positional, as in Ok(x). Declare the names too, as in Range(low Int, high Int)."
        }
        "P005" => {
            r#"Aiv has no sigils. Print with print("Hello"), print(f"Hello $name!") print(f"total $n:d") for an Int or a last stage, as in s |> loud print. Trace with trace(value). Fail with Error("missing") for a code or Error(Missing) for a typed payload."#
        }
        "P004" => {
            "Write r@id or r@qty(0) without spaces. Use one literal fallback on the last field. Separate unique object keys with commas, as in #{id:r@id,ok:True}. In f\"$name\", use a String variable with :d for an Int, as in $n:d, or $$ for a dollar. A pipe template takes $0 and $0:d."
        }
        "T004" => {
            "Make the Result the last expression or match both outcomes with case. Error(reason) constructs Error(reason) and never exits early."
        }
        "T003" => {
            "Object fields accept String, Int, Bool or Value. Type unresolved parameters, as in n Int. Wrap a List(Value) with json.array(xs)."
        }
        "P003" => {
            "Close each ( [ and { in the order in which they open. The Kit writes a closer if only one place is right, and otherwise shows the rows. Write name x y = expression on one line. Attach effects to the name, as in show!Print text = print(text). Indent continuation lines for case arms, leading bindings and decisions. One guard per line, then _ -> value. Never nest rows inside a case arm. A pattern for a list has one ..rest, at its end."
        }
        "P002" | "E202" => {
            "Match the approved public contract. Queries cannot write. In equations, omit ! for pure functions and attach effects to the name, as in show!Print text = print(text)."
        }
        "T001" | "T002" => {
            "Compare argument order and result types with the checked interface. Verify every case branch returns the same type. Preview fixes with aivk repair PROJECT. If the message says that a module is not imported, that module lacks the function too. Correct the name, or write and export the function before you import the module."
        }
        "E201" => {
            "An exported function uses an undeclared effect. If intended, attach it to its name, as in show!Print text = print(text). If not, remove the last call of the path in the message. The path starts at the exported function, and its last call is where the effect comes from. If the path ends with the words \"public contract\" or \"conditional store\", that is the call to the function before them. aivk fill changes only the body, so with it, use an operation without that effect."
        }
        "E208" => {
            "An edit gave a private function an effect that its header does not name. The message shows the calls that lead to the effect, and the other functions that now have it. Is the effect intended in all of them? If it is, do nothing: aivk build writes it in the headers. You can also write it there yourself. If not, remove the first of these calls, in which the private function gets the effect. The program is accepted. The Kit asks once, and never about a new function or in aivk single."
        }
        "H016" => {
            "html.inline takes an SVG file of static/ whose address stands in the source. The Kit writes the drawing anew from shapes, gradients, patterns, masks and filters, and refuses everything else, because in a page it could load a file, run code or lead somewhere. Take out what the message names, export the file as plain SVG, or show it with html.img, where a browser gives it no rights."
        }
        "H015" => {
            "Give Look a constructor without fields for each look. Put at most one html.look on each element. The dress of the site is a function Look -> List(Style) without effects. Write each color as # and six hexadecimal digits. The text of a pair needs a contrast of 4.5:1, or what contrast says under [design] in aiv.toml, which belongs to whoever owns the design. See aivk teach --library=colors,style."
        }
        "H014" => {
            "Each kind of record has a form in contracts/access/ and its rule in main of the module with its name. within.field names a field with the key of the record around it. An operation in contracts/web/ takes the context, the input, the old record and the records whose keys these have, and gives the record or a Result. Whoever nobody can let in, nobody can create: a kind has owned, within.field or an owner whom the operator names. See aivk teach --kinds."
        }
        "H013" => {
            "An edit lets more people see a page or a field of it. The message says what changed and who saw it at the last check. Is that intended? If it is, do nothing. If not, undo the edit, or run the command at the end of the message. The program is accepted. The Kit asks once, and never about a new page or a new field."
        }
        "E204" => {
            "The Kit does not know the effects of the function that the message names, so it refuses every call to it. Call another operation. aivk context MODULE lists the operations that a module can call, with their effects."
        }
        "E203" | "E207" => {
            "A function is no value. Call it directly. For each element of a list, name it in map, filter, all, any, find or fold, as in map(xs, f) or map(xs, f(y)). See aivk teach --lists. Only flow.run and protocol.inspect take one too, and it has to be pure."
        }
        "IO01" | "IO02" => {
            "Check the path and permissions. Create projects only in a new directory."
        }
        "R001" => "Inspect the runtime exit and the failing input before retrying.",
        "R011" => {
            "Policy fixes the quantity, selector and routes. Use move invalid CODE short CODE with no route lines."
        }
        "R010" => {
            "Use a dedicated module with one export and a valid transition schema. Ask the owner to resolve invalid policy."
        }
        "R002" | "R009" => {
            "Use one clause per line. Write optional stop CODE if CONDITION (use && and ||), one move and optional set FIELD = EXPRESSION clauses. Use move invalid CODE short CODE if policy fixes the routes. Otherwise use move AMOUNT by SELECTOR invalid CODE short CODE followed by VALUE: SOURCE -> DESTINATION routes."
        }
        "R003" | "R004" => {
            "Use only the named fields and supported operators. Conditions are Boolean. Amount, selector and assignments are Int."
        }
        "R005" => "Use positive decimal error codes. Use a positive literal divisor after %.",
        "R006" | "R007" => {
            "Write VALUE: SOURCE -> DESTINATION. Use each numeric label once and two distinct balance names."
        }
        "R008" => "Set each metadata field at most once. Only move may change balances.",
        "R012" => {
            "aivc compiles to signed 64-bit integers. Use constants up to 9223372036854775807, or keep the function on OTP."
        }
        "R013" => "Check that clang++ can compile C++23 and that the output path is writable.",
        "R014" => {
            "Give the compiled function one row per line with whitespace between all fields. Use signed 64-bit integers."
        }
        "IO03" => {
            "aivk single reads one program of at most 65536 bytes as UTF-8 text. For a larger one make a project with aivk new and put it into src/."
        }
        _ => {
            return crate::advice::repair(code)
                .map(|action| format!("Aiv Kit {VERSION} · {code}\n{action}\n"))
                .ok_or_else(|| {
                    Diagnostic::project(
                        "C001",
                        "Unknown diagnostic. Use a code reported by the Kit.",
                    )
                });
        }
    };
    Ok(format!("Aiv Kit {VERSION} · {code}\n{help}\n"))
}
