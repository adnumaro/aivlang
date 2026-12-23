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
use std::fmt::Write;
use std::path::Path;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const PRINT_SIGIL: &str = "~p(String)->Nil\n";
const TRACE_SIGIL: &str = "~t(a)->a\n";
const TRACE: &str = "trace(a)->a\n";
const TEMPLATE: &str = "name,n |> f\"$0 $1:d\" builds a String, and stages such as print can follow. Inputs and tuple indices start at zero. Use :d only and always for Int.\n";

pub const BOOTSTRAP: &str = "Keep the edition, policy and tests fixed. Use `aivk teach MODULE.FUNCTION` for rules and `aivk discover MODULE.FUNCTION --from arg` for calls. Pipe the body to `aivk fill MODULE.FUNCTION` before editing. Use `aivk teach --error CODE` for failures. Test with `aivk check`, `aivk run` and, for a rule about who may act, `aivk check-rule --cases FILE`.\n";

// Define each selector and its example together. Clap validates the entire
// request before we print anything, even when only the last filter is invalid.
macro_rules! topics {
    ($($name:ident => $sample:literal,)+ ; $($group:ident {
        $($choice:ident => $example:literal),+ $(,)?
    }),+ $(,)?) => {
        #[derive(clap::Args)]
        #[group(id = "topic", multiple = true, conflicts_with_all = ["bootstrap", "operation", "gleam", "reference"])]
        pub struct Topic {
            /// Show the candidate syntax or render the selected lessons for edition 5.
            #[arg(long)]
            pub edition5: bool,
            $(#[arg(long, num_args = 0, default_missing_value = "true", action = clap::ArgAction::Append)]
              $name: Vec<bool>,)+
            $(#[arg(long, value_parser = [$(stringify!($choice)),+], num_args = 0..=1, require_equals = true,
                default_missing_values = [$(stringify!($choice)),+], value_delimiter = ',')]
              $group: Vec<String>,)+
        }
        impl Topic {
            pub fn samples(&self, matches: &clap::ArgMatches) -> Option<String> {
                let mut selected = Vec::new();
                let positions = |id| matches.indices_of(id).into_iter().flatten();
                $(for i in positions(stringify!($name)) {
                    selected.push((i, $sample));
                })+
                $(for (i, choice) in positions(stringify!($group)).zip(&self.$group) {
                    selected.push((i, match choice.as_str() { $(stringify!($choice) => $example,)+ _ => unreachable!("validated filter") }));
                })+
                if selected.is_empty() {
                    return self.edition5.then(|| EDITION5.to_string());
                }
                selected.sort_by_key(|(i, _)| *i);
                let mut seen = std::collections::BTreeSet::new();
                let mut card = String::new();
                for (_, sample) in selected {
                    if seen.insert(sample) {
                        writeln!(card, "{sample}").unwrap();
                    }
                }
                Some(card)
            }
        }
        /// An Edition 5 project reads the rules of its edition before the topics.
        pub fn intro(edition: Option<u8>) -> String {
            let topics = concat!($("--", stringify!($name), " ",)+
                $("--", stringify!($group), "[=", stringify!($($choice),+), "] ",)+
                "MODULE.FUNCTION --error CODE\n").replace(", ",",");
            if edition != Some(5) {
                return topics;
            }
            // Every author pays for these lines at every start. A program shows what no
            // refusal can, and the topics need no dashes to be read.
            let topics = topics.replace("--", "");
            let topics: Vec<_> = topics
                .split_whitespace()
                .map(|topic| match topic.split_once('[') {
                    Some((name, _)) if name != "records" => name,
                    _ => topic,
                })
                .collect();
            format!("{FIRST}aivk teach --TOPIC: {}\n", topics.join(" "))
        }
    };
}

/// The first lines that an Edition 5 author reads. A test runs this program.
const FIRST: &str = r#"Order(id String, stage Stage)
Stage = Paid | Held(Int)
main!Print = Order(id: "a7", stage: Held(3)) |> label print
label o Order = case o.stage
  Held(days) if days > 2 -> o.id <> f" late by $days:d days"
  _ -> o.id
ratio a b =
  b == 0 -> Error("zero")
  _ -> Ok(a / b)
aivk skeleton MODULE drafts missing equations
"#;

pub(crate) const EDITION5: &str = "Opt in with edition = 5 or aivk single --edition 5. Write a type or constructor without its module unless two modules declare it. Declare a record as Order(id String, amount Int) and alternatives as Stage = Paid | Held(String). A module without equations shares them. Beside equations, only that module builds one or looks inside, and others hold it and pass it on. Build two or more fields by name, as in Order(id, amount: total). A declaration without parameters is a value, used by name. With effects it keeps (). Use f(x) for one call and x,y |> first second print for two or more. print(text) prints a String and gives it back. trace(value) gives the value back and logs its place, never the value. let s = \"Aiv\" |> print binds and prints. Fail with Error(\"code\") or Error(reason). A type follows its name after a space, also on an equation parameter, as in size n Int = n. Write it only where the equation needs it, as to read a field. Keep [inputs] unchanged.\nIn a pipe, name,n |> f\"$0 ($1:d)\" builds a String. Stages can follow, as in name,n |> f\"$0 ($1:d)\" print. Number inputs and tuple elements from zero. Use $1.1 for String and $1.1:d for Int. Reference every input. Each runs once in order. Any f string takes $name for a String, $name:d for an Int and $$ for a dollar, as in print(f\"total $n:d\").\n";

// Only compiler-owned, static lesson lines reach this formatter.
fn edition5_lesson(sample: &str) -> String {
    let mut lesson = String::new();
    let card = &mut lesson;
    for line in sample.lines() {
        if line == "twice x =" {
            card.push_str("main!Print =\n  let s = \"Aiv\" |> print\n  print(s)\n");
        }
        let line = match line {
            "edition=4" => "edition=5",
            "[access] # edition 4" => "[access] # edition 5",
            "main key next:domain.Item prior = tx.Commit" => {
                "main key next domain.Item prior = tx.Commit"
            }
            "main viewer:privacy.Principal email:privacy.Email = privacy.reply(viewer,email)" => {
                "main viewer privacy.Principal email privacy.Email = privacy.reply(viewer,email)"
            }
            "Requires aiv/privacy in the manifest. Owner only. privacy.deny() refuses. No effects." => {
                "Requires aiv/privacy in the manifest. Owner only. privacy.deny refuses. No effects."
            }
            "main key next:domain.Item prior =" => "main key next domain.Item prior =",
            "add view:domain.View body:domain.View =" => "add view domain.View body domain.View =",
            "Last expression sets return type. Ending in ~p(s) returns Nil." => {
                "Last expression sets return type. print(s) returns s, also at the end of a chain."
            }
            "Whole RHS. One |> for 2+ stages. First takes all inputs. Later f or round(2) takes prior value first, then literals or variables. Optional final ~p." => {
                "Whole result. One |> for 2+ stages. First takes all inputs. Later f or round(2) takes prior value first, then literals or variables. print and constructors with one field are stages too."
            }
            "identity x:String = x" => "identity x String = x",
            r#"show name!Print = ~p"Hello $name!""# => {
                "show name!Print = print(f\"Hello $name!\")\ncount n!Print = print(f\"$n:d items\")"
            }
            "result n:Int s:String = #{ok:True,count:n,label:s}" => {
                "result n Int s String = #{ok:True,count:n,label:s}"
            }
            "Signal = Idle | Sample(Int)" => {
                "Signal = Idle | Sample(Int) | Span(low Int, high Int)\nOrder(id String, total Int)"
            }
            "main r:json.Value = r" => "main r json.Value = r",
            "sum xs n:Int = case xs" => "sum xs n = case xs",
            "total xs n:Int = case xs" => "total xs n = case xs",
            r#"  json.kind(raw) == "array" && json.size(raw) > 0 -> sum(json.items(raw),0)"# => {
                r#"  json.kind(raw) == "array" && json.size(raw) > 0 -> raw |> json.items sum(0)"#
            }
            _ => line,
        };
        if let Some(rest) = line.strip_prefix("Edition 4") {
            writeln!(card, "Edition 5{rest}").unwrap();
        } else if line.starts_with("aivk new app ") {
            writeln!(card, "{line} --edition 5").unwrap();
        } else {
            writeln!(card, "{line}").unwrap();
        }
    }
    lesson
}

topics! {
    layout => "Start snake_case equations in column 1. Keep a lone expression or case header on the = line. Indent let bindings and their result, Boolean rows and case arms two spaces. No comments, explicit imports or block braces.",
    function => "add x y = x + y",
    discover => "aivk discover MODULE.FUNCTION --from arg.field | --args arg,Int --to Bool. none = no authorized match.",
    repair => "aivk repair PROJECT lists each diagnostic with its expected contract and one action. ok:false and exit 1 mean the project still fails, as in check. On repair, run aivk repair PROJECT --base BASE --apply ID to write that edit and print the next preview. On decide, edit the sources. Never edit aiv.toml. Ask its operator for a missing entry.",
    vote => "Start with main. Imports implicit. Use this body shape, && || !, no if:\n  let ok = case prior\n    Error(Nil) -> next.n == 1\n    Ok(old) -> old.n < next.n\n  key == \"\" -> tx.Reject(\"key\")\n  !ok -> tx.Reject(\"order\")\n  _ -> tx.Commit",
    access => "[access] # edition 4\npublish='status'\nminimum=2\nmember=['status','title']\neditor=['content']\nsql_plaintext=['status']\nOwner writes. Omitted fields owner only. Publish by id, key, version, publish:true.",
    document => "[document]\n# Review read roles. status_exp exposes status to SQL.\ntitle='member'\ncontent='editor'\nstatus='member'\nstatus_exp=true\nlocal_inbox=true\nnonempty_title=true\nnonempty_content=true\n# Nonempty accepts spaces. To reject whitespace-only values:\n# reject_blank=['title','content']",
    transaction => "main key next:domain.Item prior = tx.Commit\nError(Nil) = absent. Return tx.Reject(reason) to refuse.",
    entity => "infra/entities.aivl\nentity Document\n  id Id\n  title String(160) Exp\n  body String PII\nExp = SQL plaintext. PII and unmarked data omitted. PII classifies only. No private storage, access rules or audit.",
    spec => "product.toml\nrequirement='Publish reviewed drafts.'\n[publication]\nminimum=2\ndistinct=true\ncurrent=true\nauthor_vote=false\ndelivery='inbox'\nReview decisions with aivk advise . --strict.",
    identity => "[identity]\nprovider='oidc'\nlogin='provider'\naccount_key='issuer_subject'\nlink='never'\nemail='omit'\npurpose='none'\npassword='none'\ngeneric_errors=true\nrate_limit=true\nDescribe decisions only. Never include credentials.",
    protocol => "Requires aiv/protocol in the manifest. let t = protocol.begin(next) then resolve each path once with protocol.commit(t) or protocol.cancel(t, \"reason\"). Borrow locally with protocol.borrow(t).",
    transfer => "let owner = t moves a live protocol handle. Use only owner next. Loans and requests follow their owner. No containers, helper transfers or return.",
    dispatch => "aivk dispatch PROJECT --postgres NS. Use --install ROLE once as operator. Without access, add --on status=Published. --status checks the local inbox without staging or delivering.",
    ids => "id Id = UUIDv7. id Id(UUID) = UUIDv4. id Id(Incremental) = BIGINT identity. owner UserId references entity User. IDs are visible.",
    columns => "String String(n) Bool Bytes Int16 Int32 Int64 or Draft | Published. One optional suffix, Exp for SQL plaintext or PII for omitted personal data. n counts Unicode characters.",
    provision => "aivk provision PROJECT --postgres NS. Deployment owner only. One stdin line {\"id\":\"r1\",\"key\":\"alice\",\"version\":0,\"value\":{\"email\":\"a@example.invalid\"}} then EOF.",
    privacy => "main viewer:privacy.Principal email:privacy.Email = privacy.reply(viewer,email)\nRequires aiv/privacy in the manifest. Owner only. privacy.deny() refuses. No effects.",
    encryption => "[encryption]\ncipher='aes-256-gcm'\nkey_id='v1'\nkey_env='AIV_SECRET'\n[postgres]\nrole='aiv_service'",
    postgres => "Inject AIV_DATABASE_URL for the service or AIV_ADMIN_DATABASE_URL for deployment. postgresql://USER:$PASSWORD@db.example.org:5432/DB\nDNS requires AIV_PG_CA_FILE=/absolute/ca.pem. TLS verifies that name. No URL options. Without CA only 127.0.0.1 or localhost.",
    audit => "aivk audit PROJECT --postgres NS --json. --deep verifies history. --active checks AIV_IDENTITY_FILE against enabled grants.",
    crypto => "aivk inspect PROJECT --crypto. Local provider and frame checks with a disposable key. Use audit --deep for stored data.",
    evidence => "aivk evidence PROJECT --out FILE [--require-base BASE] [--postgres NS] [--profile soc2]. Keep stdout separately. aivk evidence --verify FILE --sha256 PIN. A point check only.",
    witness => "aivk witness MODULE.FUNCTION PROJECT --against BASE [--expect FILE]. Public pure Bool result, 0-8 Bool or finite enum inputs, at most 256 rows. Keep signature and policy fixed.",
    rule => r#"aivk check-rule PROJECT --cases FILE --against APPROVED
[{"operation":"project.edit","cases":[{"name":"another editor","actor":"bo","author":"ana","given":{"context":{"now":1},"parent":{"open":true},"old":{"title":"A"},"input":{"title":"B"}},"expect":null}]}]
Someone other than the rule's author writes FILE from the request. expect is the stored value or null for a refusal. On create omit author and old. For a Bool function add "actor":"who.name","author":"expense.author" beside operation, use its parameter names in given and expect true or false.
For each operation with both identities, include one action allowed for one actor and refused for another, one of them its author. The Kit removes and inverts each actor comparison and fails if no case notices. Every record operation that receives an identity needs cases. APPROVED is a separate copy. A changed setting or a deleted actor comparison fails, except a new operation with cases. Every other difference from APPROVED needs a case that the approved rule and the new one decide differently."#,
    decide => "aivk decide POLICY.toml or aivk decide MODULE.FUNCTION --from BASE --expect REVIEW.json. Keep --invariants FILE fixed. --brief counts only. Controller retains full preview. --revision PIN --output NEW or --revision PIN --verify TREE.",
    policy => "operation='visible'\ninputs=['role:Role','paused:Bool']\nallow=[{role='Editor',paused=false}]\ndefault=false\n[types]\nRole=['Guest','Editor']",
    invariants => "Separate TOML for decide --invariants FILE. Omitted inputs match all.\nmust_deny=[{paused=true}]\nmust_allow=[{role='Editor',paused=false}]",
    expect => r#"Reviewer JSON for witness --expect FILE. {"baseline_base":"TICKET_BASE","operation":"main.allow","parameters":["owner","member"],"allow":[[false,true]],"deny":[]}. Every listed row must flip in that direction. All others must stay unchanged."#,
    grants => "Operator only. Read grants.epoch from audit. Set AIV_IDENTITY_FILE to the reviewed 0600 file. aivk grants PROJECT --postgres NS --expect N. Add --disable to deny all.",
    migrate => "Back up first. Stop writers. Supply old and new keys. aivk migrate PROJECT --postgres NS --from OLD.toml. Audit --deep before restart.",
    call => "add(2,3)",
    pipe => "main!Print = [1,2],0 |> sum label ~p\nWhole RHS. One |> for 2+ stages. First takes all inputs. Later f or round(2) takes prior value first, then literals or variables. Optional final ~p.",
    starter => "aivk new app --web\naivk prepare app\naivk dev app\nFresh local PostgreSQL via Docker. Read url, owner and member from stdout. Stop resets data.",
    ui => "aivk new app --ui\naivk prepare app --plan\naivk inspect app --web\n[web.ui] view: member projection -> ui.Node, update: (same projection, form) -> same projection. Pure. Import aiv/ui. One guarded PostgreSQL resource, HTTPS only. shared=true lets editors submit matching String fields. Shared views stream committed edits and UTF-16 cursors, and restore encrypted drafts in the same authenticated tab. Declare multiline=[\"body\"] for ui.Area. Optional row=\"screen.row\", a member projection -> ui.Node of text, meters and boxes, lists readable records at the web base in pages of 20. Layout adapts automatically. Optional compatibility=\"modern\" adds CSS container queries to the baseline layout. Preview from the checkout with just editor app.",
    bundle => "aivk bundle app --out dist\ndist/app.escript --check\nUse a new directory. Ship app.escript to compatible OTP. Supply secrets only at runtime.",
    collection => "[web]\ncollection=true\nGET /base?limit=20&after=KEY. Existing readable keys and versions only. Follow next until null. Requires new grant approval. Lists: --related. Rooms: --collaborate. Independent revisions: --documents.",
    related => r#"[web]
collection=true
[web.collections.flows]
limit=64
[web.collections.nodes]
limit=128
write='editor'
refs={flow='flows'}

Extend an existing web service in a new namespace. Use List records with id: String. Reference fields: String or Result(String,Nil). Writers need read access. Default writer: owner. PUT the full project first.
POST /base/{key}/changes
{"id":"r1","version":1,"changes":[{"collection":"nodes","remove":"a"}]}
Use the current project version. One complete put or remove per item. All references must resolve after the batch. GET /base/{key}/nodes?flow=main or /base/{key}/flows/main/references."#,
    shards => r#"[web] # with documents
shards=['east','west']
One owner per project. Use a fresh namespace. Deploy and activate grants separately on each AIV_SHARD. Serve with AIV_DATABASE_URL_EAST and AIV_DATABASE_URL_WEST. Predict initial placement with aivk placement PATH --postgres NS --key ID. For online moves see --rebalance."#,
    rebalance => r#"[web] # with shards, fresh namespace
rebalance=true
aivk rebalance PATH --postgres NS --watch-seconds 30
Use the same service URLs, key and directory as serve. Omit --watch-seconds for one pass. Balances grant counts. Rerun after interruption. Never promote a stale copy."#,
    repartition => r#"Stop writers. Back up the aggregate. Disable grants on SOURCE. Keep its receipts.
aivk repartition AGGREGATE DOCUMENTS --postgres SOURCE --into FRESH --expect DISABLED_EPOCH
Audit both before activating only one. Roll back an unchanged split with the same command using current disabled epochs and --rollback --expect-documents EPOCH. One PostgreSQL primary."#,
    documents => r#"aiv.toml (+ --encryption)
edition=4
[access]
member=['flows','nodes','sheets']
[web]
service='project'
base='/projects'
collection=true
documents=['flows','sheets']
collaborate=['flows']
[web.collections.flows]
limit=64
write='editor'
[web.collections.nodes]
limit=128
write='editor'
refs={flow='flows',speaker='sheets'}
[web.collections.sheets]
limit=64
write='editor'

Use a new namespace. Each root item has its own version. Each list item has id: String. A single required reference to a root determines ownership. With several, set within='flow' on the child list. Use identical roles inside each document. Keep optional links like speaker: Result(String, Nil) in refs.
PUT /projects/demo once as owner at version 0 with metadata only. Omit lists. main checks metadata plus one document at a time. Other lists are empty.
POST /projects/demo/flows/main/changes
{"id":"create","version":0,"changes":[{"collection":"flows","put":{"id":"main","name":"Opening"}},{"collection":"nodes","put":{"id":"a","flow":"main","text":"Hello","speaker":null}}]}
GET the document before editing. On 409 reload just that document. GET /projects/demo/sheets/captain/references lists visible links from other documents. See examples/documents and aivk inspect --web."#,
    collaborate => r#"aiv.toml (+ --encryption)
edition=4
[access]
member=['flows','scenes','nodes']
[web]
service='project'
base='/projects'
collection=true
collaborate=['flows','scenes']
[web.collections.flows]
limit=64
write='editor'
[web.collections.scenes]
limit=64
write='editor'
[web.collections.nodes]
limit=64
write='editor'
refs={flow='flows'}

Use List records with id: String. Rooms apply to selected lists. Partial edits apply to all writable lists. Omit owned, publish and Exp.
aivk dev examples/narrative prints owner, editor and member config paths. First PUT the full project as owner at version 0.
GET /projects/{key}/flows/{item}/presence for an existing flow. Readers can POST {"session":"tab1","cursor":{"x":1,"y":2}} there. Use a distinct session per tab and integer coordinates or a null cursor. Renew before 15s. POST {"session":"tab1","leave":true} to exit.
GET /projects/{key}/flows/{item}/events streams SSE snapshots of key, version, self and peers. Reread the project when version changes.
POST /projects/{key}/changes
{"id":"r1","version":1,"changes":[{"collection":"nodes","edit":"a","set":{"text":"Hello"}}]}
Use the project version. Rebasing up to 16 revisions requires a batch of edits only and unchanged fields throughout. On 409 reread and reconcile. 403 means denied."#,
    beam => "Edition 4 console. Import aiv/external/decimal or aiv/external/gleam_string in aiv.toml. Grant External and declare !External. decimal.add(String,String), gleam_string.reverse(String), gleam_string.uppercase(String) return Result(String,Nil). [external] policy defaults to strict. No @external or arbitrary BEAM packages.",
    outbound => "[outbound.shop] # edition 4, operator approval\nhost='shop.example.com'\ntimeout_ms=3000\nmax_bytes=16384\nsecret_env='SHOP_TOKEN'\nbody='form' # default json\nfixed={api-version='2026-11-01'}\nkeep=['request-id']\nerror='Problem'\n[outbound.shop.types]\nStatus=['paid','failed']\nOrder=['id:String','status:Status','note:String?@meta.note','lines:List(Line)']\nLine=['units:Int']\nProblem=['code:String@error.code']\n[outbound.shop.calls.place]\nmethod='POST'\npath='/v1/orders'\nheaders={idempotency-key='key'}\ninputs=['key:String','sku:String@meta.sku']\nreply='Order'\nrefuse=[402]\nGrant Http<shop> to one module and declare !Http<shop>. shop.place(key,sku) returns outbound.Outcome(shop.Order,shop.Problem):\n  outbound.Answered(order, kept)\n  outbound.Refused(status, problem, kept)\n  outbound.Unsent(_) nothing left the host\n  outbound.Unknown(_, _) it may have happened\nEverything undeclared is Unknown. Name its row. The host never retries.\nRecord replies in samples/shop.toml:\n[place.paid]\nexpect='Answered' # or Refused, Unknown\nstatus=200\nbody='{\"id\":\"o1\",\"status\":\"paid\",\"lines\":[]}'\naivk check reads each reply with the host's client and reports the first place that disagrees (N104). An operator reviews them with aivk inspect --samples and states them in [outbound.shop].",
    queue => "[dispatch] # with outbound, encryption, postgres\non='stage=Pending'\nsend={call='shop.place',key='key',request='order.place',settle='order.placed'}\nlookup={call='shop.search',key='delivery',request='order.search',settle='order.found'} # optional, GET\ndeadline_seconds=86400\nrequest: (String,T)->shop.PlaceInput. settle: (T,outbound.Outcome(shop.Order,shop.Problem))->T. Both pure. T is the record of main. key names the String input where the host writes the delivery's own key.\naivk dispatch PROJECT --postgres NS --install ROLE once, then without --install for each pass. An unknown delivery is never sent again. The lookup settles it, or it is escalated after the deadline. settle must leave the selected tag. Only the current revision is sent.\nWarning: a new selector, call, dispatch key or record type needs a new queue. It skips older commits, because an earlier queue may have sent them. --include-history sends them again.",
    web => "[web]\nservice='task'\nbase='/tasks'\nqueries.estimate=['effort','status']\nEdition 4. Pure (generated member view,request)->reply or Result(reply,reason). Public records. Keep [access].\naivk inspect --web",
    service => r#"aiv.toml (+ --encryption)
edition=4
[web]
service='item'
base='/items'
queries.add=['n']
[access]
member=['n'] # Use approved fields. Omitted=owner. Owner writes. No write key.
src/domain.aivl
pub type Item { Item(n: Int, note: String) }
pub type Issue { Issue(field: String) }
src/item.aivl
main key next:domain.Item prior =
  let ok = case prior
    Error(Nil) -> True
    Ok(old) -> old.n < next.n && next == domain.Item(..old, n: next.n)
  !ok -> tx.Reject("order")
  _ -> tx.Commit
add view:domain.View body:domain.View =
  body.n < 0 -> ~e(domain.Issue("n"))
  _ -> Ok(domain.View(view.n + body.n))"#,
    print => r#"show name!Print = ~p"Hello $name!""#,
    trace => "run x!Trace = ~t(x)",
    failure => r#"fail = ~e"missing""#,
    constructor => "aivk discover MODULE.FUNCTION --name domain.Error\n~e(domain.Error(\"Username\",\"reserved\"))",
    payload => "Issue = Missing | Invalid(String)\nparse s =\n  s == \"\" -> ~e(Missing)\n  s == \"?\" -> ~e(Invalid(s))\n  _ -> Ok(s)",
    returns => "Last expression sets return type. Ending in ~p(s) returns Nil.",
    boolean => "flag b =\n  b -> False\n  _ -> True",
    parameter => "identity x:String = x",
    bind => "twice x =\n  let y = x + 1\n  y * 2",
    variant => "Signal = Idle | Sample(Int)",
    effect => "log s!Print = ~p(s)",
    string => r#"greet name = f"Hello, $name!""#,
    presence => r#"json.has(r,"id") is True even for null."#,
    object => r#"result n:Int s:String = #{ok:True,count:n,label:s}"#,
    logic => "x != 0 && (x < 2 || x >= 5)",
    matches => r#"json.matches(s,"\\A[a-z]+\\z")"#,
    kind => r#"json.kind(v) == "array""#,
    size => "json.size(r@items)",
    items => "json.items(r@items) converts json.Value to List(json.Value). Pattern match lists. json.size and json.kind need raw JSON.",
    single => r#"main!Print = ~p"ok""#,
    worker => "main r:json.Value = r",
    decode => r#"text v k = v,k |> json.get json.text("")
number v k = v,k |> json.get json.integer(-1)
Use json.get for dynamic keys and v@key for literal fields. Missing yields null. text and integer use strict defaults."#,
    array => r#"main req =
  let raw = req@rows
  json.kind(raw) == "array" && json.size(raw) > 0 -> sum(json.items(raw),0)
  _ -> #{error:"empty"}
sum xs n:Int = case xs
  [] -> #{total:n}
  [x, ..rest] -> step(rest,n,x@value(-1))
step rest n v =
  v < 0 -> #{error:"invalid"}
  _ -> sum(rest,n+v)"#,
    batch => r#"main r = r@rows |> json.items total(0)
total xs n:Int = case xs
  [] -> #{total:n}
  [x, ..rest] -> step(rest,n,x@value(-1))
step rest n v =
  v < 0 -> #{error:"invalid"}
  _ -> total(rest,n+v)"#,
    fallback => r#"r@key is json.Value, missing becomes null. Only r@key(-1) Int, r@key("") String, r@key(False) Bool allow literal defaults on missing/wrong type. No coercion, [] or null defaults."#,
    matching => "first xs = case xs\n  [] -> 0\n  [x, .._] -> x",
    branch => "Use exhaustive case for patterns. One aligned pattern -> result per line. Move complex arms to helpers.",
    ;
    conditions {
        guard => "abs n =\n  n < 0 -> 0 - n\n  _ -> n",
        case => "bit n = case n\n  0 -> False\n  _ -> True",
    },
    loops {
        tail => "advance n limit =\n  n < limit -> advance(n+1,limit)\n  _ -> n",
        list => "sum xs total = case xs\n  [] -> total\n  [x, ..rest] -> sum(rest,total+x)",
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
    },
    records {
        start => "aivk new app --records\naivk prepare app\naivk dev app\nDocker, temporary PostgreSQL. Read url, owner, editor and member from stdout. Stop resets data.",
        types => r#"[web.records.tasks]
create='project.create'
write='editor'
capacity='quota'
update={edit='project.edit',approve='project.approve'}
Edition 4, explicit modules, [access], web.base only. Export pure create(ctx,parent,input) and edit(ctx,parent,old,input) returning Result(Task,Nil). Use public records. Parent matches main. Writer reads parent and tasks. quota is a parent Int."#,
        context => r#"pub type Review { Review(now: Int, actor: String, author: String) }
Select only needed context fields. actor, author, key are String. now, created, position are Int. For creator edits use ctx.actor == ctx.author. For independent approval use ctx.actor != ctx.author. Keep context out of client input. inspect --web may infer x-aiv-requires. Absence means unknown."#,
        capacity => "capacity='quota' counts child records against parent Int quota. Add units='weight' to sum the stored child Int weight (0..2^63-1) after each whole batch. A weighted layout requires a fresh namespace.",
        clock => "ctx.now is Unix seconds, fixed per batch. For an isolated fixture set test_clock=true under [web.records.tasks], activate its own grants and serve with AIV_TEST_RECORD_TIME=64800. Omit both settings in production.",
        request => r#"POST /projects/{key}/tasks {"id":"a","input":{"title":"First"}}
GET /projects/{key}/tasks/{record}
POST /projects/{key}/tasks/{record}/edit {"id":"b","version":1,"input":{"title":"Second"}}
Copy the returned key as a string. Retry with the identical ID and payload. Parent and child share IDs per actor and project."#,
        batch => r#"POST /projects/{key}/tasks {"id":"a","items":[{"title":"First"},{"title":"Next"}]}
POST /projects/{key}/tasks/edit {"id":"b","items":[{"key":"7","version":1,"input":{"title":"Edited"}}]}
One atomic operation for 1–512 items. Update each key once. Use returned keys and current child versions."#,
        evolve => r#"Extend [web.records.tasks]
nullable=['note']
defaults={priority=3}
Add note: Result(String, Nil) and priority: Int to Task. Supply both in new constructors. Activate the new policy with grants. Keep every previously adopted addition and default."#,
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
    } else if app.edition == 5 {
        "\nEdition 5 body only. A declaration without parameters is a value. With effects write ().\n"
    } else {
        "\nBody only.\n"
    });
    let fun = app.modules[module]
        .definitions
        .functions
        .iter()
        .find(|f| f.name.as_ref().is_some_and(|(_, n)| n == name))
        .expect("checked function");
    if equation {
        if app.edition == 5 {
            text.push_str(TEMPLATE);
        }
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
                let mark = if app.edition == 5 { ' ' } else { ':' };
                writeln!(text, "{field}{mark}{}", compact(&printer.print_type(ty))).unwrap();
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
                        (app.edition == 5)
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
        // Generated sigil callees have zero-width spans, so written_calls
        // omits them. Show only direct uses, never a helper's permissions.
        let calls = crate::describe::calls(fun);
        if calls.contains("aiv/console.println") {
            text.push_str(PRINT_SIGIL);
        }
        if calls.contains("aiv/observe.tap") {
            text.push_str(TRACE_SIGIL);
        }
        if calls.contains("aiv/observe.trace") {
            text.push_str(TRACE);
        }
    }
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
            let sig = if app.edition == 5 && info.effects.is_empty() {
                sig.strip_prefix("()").unwrap_or(sig)
            } else {
                sig
            };
            writeln!(text, "{spelling}{}", compact(sig)).unwrap();
        }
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
    let (app, config) = if is_gleam {
        *sources = project::load_sources(root, gleam::EXT)?;
        let config = gleam::config(root)?;
        let beside = operation::beside(root, true)?;
        (operation::check(&config, true, sources, &beside)?, config)
    } else {
        let config = project::config(root)?;
        if let Some(schema) = project::contract(&config, op)?.1 {
            return Ok(schema.lesson(op));
        }
        *sources = project::load(root)?;
        let beside = project::Beside::read(root)?;
        (
            project::check_open(&config, &mut sources.clone(), &beside)?,
            config,
        )
    };
    checked_card(&app, op, &config, is_gleam, reference, sources)
}

pub(crate) fn checked_card(
    app: &project::Checked,
    op: &str,
    config: &str,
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
        .ok_or_else(|| Diagnostic::project("C002", "Unknown application module."))?;
    let signature = operation::signature(app, module, name, source)?;
    if !reference {
        return scoped(app, op, &signature, is_gleam);
    }
    let braces = "Group with braces, never parentheses.";
    let (language, grouping) = if is_gleam {
        ("Gleam with Aiv policy".to_string(), braces)
    } else {
        let edition = project::contract(config, op)?.0;
        (
            format!("Aiv edition {edition}"),
            if edition >= 2 {
                "Parentheses can group expressions."
            } else {
                braces
            },
        )
    };
    let row = &app.effects[op];
    let mut text = format!("# {language} · Kit {VERSION} · {op}\n");
    if app.edition == 5 {
        text.push_str("Use a declaration without parameters by name. With effects write (). Write f(x) for one call or x,y |> f g print for two or more.\n");
    }
    let equation = matches!(&signature, operation::Signature::Equation(_));
    let fields = if app.edition == 5 {
        "Name constructor fields and use"
    } else {
        "Use positional constructors and"
    };
    if equation && app.edition == 5 {
        text.push_str(TEMPLATE);
    }
    match signature {
        operation::Signature::Equation(header) if app.canonical => writeln!(
            text,
            "Checked signature · {header}\nBody only. Preserve types. No leading =, comments or declarations. Optional let bindings, then one expression or Boolean rows. {fields} aligned case arms. Indent two spaces per level. Whole chains take one line, as in x,y |> f g. First matching row wins. End with a fallback.\n```\nn < 0 -> 0\n_ -> n\n```"
        ),
        operation::Signature::Equation(header) => writeln!(
            text,
            "Checked signature · {header}\nReturn only a single expression or decision rows. No comment, declaration or leading =. Indent continuation lines. Preserve all function types. {grouping} No closures. First match wins. End with a fallback.\n```\nn < 0 -> 0\n_ -> n\n```"
        ),
        operation::Signature::Function(header) => writeln!(
            text,
            "{header}\nReturn only the body. Use Gleam expressions. {grouping} Use let for bindings, #(a, b) for tuples and case n {{ 0 -> 1 _ -> n }} for branches. Last expression returns. No closures or new imports."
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
                text.push_str(if app.edition == 5 { TRACE } else { TRACE_SIGIL });
            }
            "aiv/tx" if app.edition == 5 => {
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
            if app.canonical && symbol == "aiv/console.println" {
                text.push_str(PRINT_SIGIL);
                continue;
            }
            if symbol == "aiv/console.print" {
                text.push_str("print(String)->String\n");
                continue;
            }
            if dep == "aiv/json" {
                // Use the spelling in scope once. Retain the checked type and
                // argument order, including unqualified or renamed imports.
                let signature = info.signature.strip_prefix("fn").unwrap_or(&info.signature);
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
    Ok(text)
}

// Edition 5 forms that dropping a module name cannot produce.
const BY_NAME: &[(&str, &str)] = &[
    (
        "a row Unknown(_, _)",
        "a row Unknown(..), or outbound.Unknown(..) when another module declares Unknown",
    ),
    ("Unknown(_, _)", "Unknown(..)"),
    ("Answered(order, kept)", "Answered(reply: order, kept)"),
    (
        "Refused(status, problem, kept)",
        "Refused(status, refusal: problem, kept)",
    ),
    (
        r#"domain.Error("Username","reserved")"#,
        r#"domain.Error(field: "Username", reason: "reserved")"#,
    ),
    (
        "positional constructors, True/False",
        "constructor fields by name, declarations without parameters by name unless they have effects, True/False",
    ),
    (
        r#"Print literals with ~p"Hello $name!" and variables with ~p(s). Trace with ~t(value). Use ~e"missing" for a code and ~e(Missing) for a typed payload."#,
        r#"Edition 5 has no sigils. Print with print("Hello"), print(f"Hello $name!") print(f"total $n:d") for an Int or a last stage, as in s |> loud print. Trace with trace(value). Fail with Error("missing") for a code or Error(Missing) for a typed payload."#,
    ),
    (", True/False and ~p, ~t, ~e", ", True/False"),
    (r#"~e"missing""#, r#"Error("missing")"#),
    (r#"~p"ok""#, r#"print("ok")"#),
    ("sum label ~p", "sum label print"),
    ("~p(", "print("),
    ("~t(", "trace("),
    ("~e(", "Error("),
    ("as in n:Int", "as in n Int"),
    (
        "or $$ for a dollar.",
        "with :d for an Int, as in $n:d, or $$ for a dollar. A pipe template takes $0 and $0:d.",
    ),
    (
        "pub type Item { Item(n: Int, note: String) }",
        "Item(n Int, note String)",
    ),
    (
        "pub type Issue { Issue(field: String) }",
        "Issue(field String)",
    ),
    (
        "pub type Review { Review(now: Int, actor: String, author: String) }",
        "Review(now Int, actor String, author String)",
    ),
    ("id: String", "id String"),
    (
        "Add note: Result(String, Nil) and priority: Int to Task.",
        "Add note Result(String, Nil) and priority Int to Task.",
    ),
    (
        "speaker: Result(String, Nil)",
        "speaker Result(String, Nil)",
    ),
    ("edition=4", "edition=5"),
    ("dition 4", "dition 5"),
];

/// Lessons are written for Edition 4. An Edition 5 project reads its own spelling.
/// A name that the language also declares keeps its module, as in `domain.Error`.
pub fn spelled(card: &str, edition: Option<u8>) -> String {
    if edition != Some(5) {
        return card.into();
    }
    let card = edition5_lesson(card);
    let mut out = String::with_capacity(card.len());
    for (i, piece) in card.split('.').enumerate() {
        if i > 0 {
            let head = out.trim_end_matches(|c: char| c.is_ascii_lowercase());
            let qualifier = &out[head.len()..];
            let member = piece.starts_with(|c: char| c.is_ascii_uppercase())
                && piece[1..].starts_with(|c: char| c.is_ascii_lowercase());
            // [inputs] names a type with its module in the manifest of every edition.
            if member
                && !matches!(qualifier, "" | "module")
                && !piece.starts_with("Error")
                && !head.ends_with(['.', '/'])
            {
                out.truncate(head.len());
            } else {
                out.push('.');
            }
        }
        out.push_str(piece);
    }
    for (old, new) in BY_NAME {
        out = out.replace(old, new);
    }
    out
}

/// Hints are fixed compiler text. Never splice source or product prose into a lesson.
pub fn hint(code: &str, message: &str) -> Option<&'static str> {
    // Edition 5 prints the type without its module.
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
        "P007" => {
            Some("Keep the project edition. See aivk teach --error P007 for canonical syntax.")
        }
        "P008" => Some("See aivk teach --error P008 and aivk repair PROJECT."),
        "P009" => Some(
            "See aivk teach --error P009. aivk discover MODULE.FUNCTION --name Name prints the fields.",
        ),
        "P012" => Some("See aivk teach --error P012."),
        "P010" => Some("aivk repair PROJECT removes every one. See aivk teach --error P010."),
        "D002" => {
            Some("Match the ordered input contract in aiv.toml. See aivk teach --error D002.")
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
        "D001" => Some("Check the operation, parameter and required call in the intent contract."),
        "T001"
            if message.contains("List(#(String, Value))")
                && message.contains("List(#(String, Bool))") =>
        {
            Some(
                "Each field in json.obj needs a JSON value. Use json.flag(b) to wrap a Bool. json.bool(v,False) reads one.",
            )
        }
        "T001" if message.contains("    Value\n") && message.contains("    List(") => Some(
            "json.size takes a JSON value. For a list use xs == [] to test emptiness or json.array(xs) to wrap it.",
        ),
        _ => None,
    }
}

pub fn repair(code: &str) -> Result<String, Diagnostic> {
    let help = match code {
        "T006" => {
            "A call to itself gets the same values that led to it, so it takes the same row again and never ends. Pass the tail of the list, as in [x, ..rest] -> x + sum(rest), or change the number that a row compares. The check looks at pure equations and only refuses what cannot end."
        }
        "T005" => {
            "Match the outcome with case and a row outbound.Unknown(_, _), pass it to a parameter declared as outbound.Outcome(reply, refusal), or return it, on every path. A timeout or an unexpected reply can follow a request that worked. Never treat it as a failure and never send it again. Bind the outcome after the decisions that do not need it."
        }
        "N101" | "N102" | "N103" => {
            "See aivk teach --outbound. Only an operator approves a destination, template or grant. Do not add one to satisfy a call. Supply the named credential in the host environment."
        }
        "N104" => {
            "Never edit or remove a sample. Make [outbound.name.types] match: move a field with name:Type@path or extend the closed set. Use ? only if another sample has the field. For a request, correct the input's place, path or header. An operator approves the file with aivk inspect --samples."
        }
        "N201" => {
            "See aivk teach --queue. Name an approved call and two exported pure operations for send and for the optional lookup. Match the types in the message. Keep the voter pure and omit [access] and [web]."
        }
        "X101" => {
            "Use [external] policy = \"strict\", \"warn\" or \"skip\". Package identities and checksums are fixed by the Kit."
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
            "Use aivk teach --beam. Only edition 4 console programs with approved imports and External grants can link these adapters."
        }
        "X106" => {
            "Run aivk prepare PROJECT to install missing adapters in the trusted Kit. Never load a project-supplied BEAM."
        }
        "X107" => {
            "Run aivk prepare PROJECT --plan. Check the trusted Kit directory and required build tools. Repair an invalid installation separately before retrying."
        }
        "A000" | "A001" | "A004" | "A005" => {
            "Check edition, source names and manifest declarations. Aiv uses .aivl and checked Gleam uses .gleam."
        }
        "A002" | "A010" | "E301" => {
            "Use an allowed operation from aivk context MODULE. Keep grants and call restrictions fixed."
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
        "C001" | "C002" => {
            "Use aivk inspect --json to identify a public application function. Use its full module path."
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
            "The source, contract or Kit changed after the preview. Run aivk repair PROJECT again and choose from the new base. Nothing was written."
        }
        "F002" => {
            "Use an id printed by aivk repair PROJECT with the same base. Each id applies once. On decide, edit the sources yourself."
        }
        "F003" => {
            "Another process holds the project directory, usually another aivk repair. Nothing was written. Wait for it to end, then preview again."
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
            "Match each parameter by name and order in [inputs]. Use name:module.Type with a granted, unambiguous module and a concrete nominal type. Omit redundant annotations. Keep the approved contract fixed."
        }
        "D003" => {
            "aivk discover MODULE.FUNCTION --from arg.field or --args arg,Int --to Bool. none means no authorized match."
        }
        "D004" => {
            "Edition 4 · main key next:domain.Item prior = tx.Commit or tx.Reject(reason). Use a public labelled record. Key is String. Prior is Ok(old) or Error(Nil) when absent."
        }
        "D005" => {
            "Validate each snapshot locally. Check product.toml and decision.json if present. A failed comparison requires full review."
        }
        "D001" => {
            "Check intent in aiv.toml against the approved specification. Name an existing module.function and supply at least one property. Match params to parameter names and via to a required direct call. Give goal and each parameter a nonempty single line of at most 240 characters. Review stale properties with the owner before changing policy."
        }
        "J001" => {
            "Use a separate pure edition 4 client with main(), local imports and no grants. Keep services, adapters, infrastructure and secrets outside the client."
        }
        "J002" => {
            "Bound integer literals, inputs and intermediate results to ±9007199254740991 for JavaScript. Use BEAM for unrestricted integers."
        }
        "N001" => {
            "Use decimal constants up to 9223372036854775807 or choose BEAM for larger integers."
        }
        "N002" => "Check that clang++ can compile C++23 and that the output path is writable.",
        "N003" => {
            "Supply one row per line with whitespace between all fields. Use signed 64-bit integers."
        }
        "N004" => {
            "Inspect the failing input. Native execution rejects overflowing intermediates. Use BEAM for unrestricted integers."
        }
        "N005" => {
            "Check the pattern in json.matches or text.matches. ARM64 accepts ASCII ranges, ordinary groups, (?:...) and a leading (?i). Use OTP for lookaround and other unsupported pattern syntax."
        }
        "N006" => {
            "Read details.differences. Each row names a case and what each target did with it. A case that stops on both targets is listed too, because no answer was compared. Keep the rule on OTP, or change it until both agree: bound integers to signed 64 bits, avoid Float comparisons near binary32 precision and use pattern syntax that ARM64 implements."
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
            "Begin once on the current proposal with let t = protocol.begin(next). Return a bound vote."
        }
        "L002" => {
            "Bind each handle directly with let. Keep it local. Pass the inspected value to helpers."
        }
        "L003" => {
            "Use only the current binding after a move. Resolve each handle once. After reopening a view, request a new ticket from that view."
        }
        "L004" => {
            "Finish each handle on every branch. Commit or cancel the vote and close each view."
        }
        "L005" => "Keep the handle owner pure. Move effects outside its function.",
        "H001" => {
            "Map each query to an exported pure operation on a member view and request. Return a public record or Result(reply,reason). Keep one guarded /resource base. See aivk teach --web, --collaborate or --documents."
        }
        "H002" => {
            "Use a view containing only member-readable fields with their original types. Keep access policy fixed."
        }
        "H003" => {
            "Use [web] service with distinct queries and no entry, modules or post. Preserve the approved access policy. See aivk teach --service."
        }
        "H004" => {
            "Owner writes are built in. Remove access.write only if this matches the requirement. List approved read roles in [access]. Omitted fields are owner-only."
        }
        "H005" => {
            "Edition 4 web.service generates a fresh domain record per query. Name it on the first parameter. Keep the approved field list fixed. See aivk teach --service."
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
            "Select an operation listed in [web.records] or an exported pure Bool function, both outside generated transitions."
        }
        "K003" => {
            "Compare the acting identity directly with the author using == or !=. A let name, a record field or a named function also works. Keep the actor out of lists and text functions."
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
            "Check OTP, its native provider and support for the selected cipher. Keep the approved storage policy fixed. Retry inspect --crypto."
        }
        "P424" => {
            "Use a running local Docker engine with a Unix socket and the PostgreSQL 19 image. Retry aivk dev. Keep deployment credentials separate."
        }
        "P425" => {
            "Run aivk dev on one guarded [web] project with the server Kit. Create a fresh project with aivk new NAME --web."
        }
        "P426" => {
            "Check both layouts, votes, disabled grant epochs and keys. Rollback requires the exact original copy. Audit both namespaces before retrying. See aivk teach --repartition."
        }
        "P427" => {
            "Restore approved member, editor and owner lists in edition 4. Each field occurs once. Check sql_plaintext separately. Do not mix with access.read."
        }
        "P420" => {
            "Check the pure vote, field names, read roles and Draft/Published tag. Keep approved visibility fixed. See aivk teach --access."
        }
        "Q501" => {
            "Check the typed selector, sender login and ticket. For guarded publication omit --on. See aivk teach --dispatch."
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
            "Accept privacy.Principal and privacy.Email and return only privacy.Reply. Remove all effects. See aivk teach --privacy."
        }
        "P401" => {
            "Transactions need an approved key reference and dedicated role. See aivk teach --encryption. Existing SQL plans require explicit per-column visibility."
        }
        "P402" => {
            "Use the restricted app login for audit and serving. Use a separate deployment login for deploy and migrate. See aivk teach --postgres."
        }
        "P403" => {
            "Resolve key_env from a secret manager. Supply 32 random bytes as 64 hex digits. Never print key material."
        }
        "P404" => {
            "Stop serving on drift. Review the installed role, grants, RLS and history against the approved contract. Never auto-grant or silently rewrite data."
        }
        "P405" | "P406" => {
            "Verify which key binding is active. Preserve both keys and the backup until a deep audit passes. Never retry a migration blindly."
        }
        "P407" => {
            "Check deployment permissions and the approved login. Existing plaintext needs an explicit offline import."
        }
        "P001" => {
            "Check delimiters and commas. Use #(a,b) for tuples and f(x) for calls. Try aivk suggest on an Aiv project."
        }
        "P006" => {
            "Indent pattern -> result rows two spaces under case and align them. Keep each pattern on one line. Move complex arms to helpers."
        }
        "P007" => {
            "Edition 4 starts equations in column 1. Keep a lone expression or case header inline. Indent let, Boolean rows ending in _ -> result and case arms two spaces. Use direct f(x) calls, x,y |> f g(2) for whole chains, positional constructors, True/False and ~p, ~t, ~e. List effects once, in alphabetical order, as in main!Print,Read."
        }
        "P008" => {
            "Edition 5 writes a type or constructor without its module when one authorised module declares it. When two declare it, write module.Name at each use. A module cannot declare a name that a module in its imports declares. aivk repair rewrites every use in a module at once. Functions always keep their module."
        }
        "T008" => {
            "A type beside equations belongs to its module, and only that module builds one. Call an exported equation that gives one, as the refusal says. If every module may build it, declare the type in a module that holds only types."
        }
        "T009" => {
            "A type beside equations belongs to its module. Another module can hold a value, compare it and pass it on, but not read a field or match a constructor. Call an exported equation that reads it, as the refusal says, or export one."
        }
        "P012" => {
            "A name in a pattern is new and takes any value. To compare with a value, name it in a guard, as in User(id, ..) if id == admin -> result. To bind, choose a name that no parameter, let, outer pattern or value of the module has."
        }
        "C010" => {
            "aivk skeleton MODULE.FUNCTION needs an Edition 5 project and something that determines the equation: its header, its inputs in aiv.toml or a call to it. Name another parameter with --case. aivk skeleton MODULE drafts every equation that the module calls and lacks."
        }
        "P011" => {
            "A ? stands for an expression that is still missing. It checks as the type that its place needs. A program with one never builds, runs or ships. aivk skeleton MODULE.FUNCTION writes the header, one row per alternative and a hole in each."
        }
        "P010" => {
            "Edition 5 writes the type of a parameter only where its equation needs it. Reading a field does, as in across p Point = p.x. Arithmetic does not, as in twice n = n * 2. A new body can change that. fill and compose adjust the header by themselves."
        }
        "P009" => {
            "Edition 5 writes two or more fields by name, in any order, as in Order(id, amount: total). A variable with the field's name stands alone. A pattern skips fields with a final .. and one field stays positional, as in Ok(x). Declare the names too, as in Range(low Int, high Int)."
        }
        "P005" => {
            r#"Print literals with ~p"Hello $name!" and variables with ~p(s). Trace with ~t(value). Use ~e"missing" for a code and ~e(domain.Missing) for a typed payload."#
        }
        "P004" => {
            "Write r@id or r@qty(0) without spaces. Use one literal fallback on the last field. Separate unique object keys with commas, as in #{id:r@id,ok:True}. In f\"$name\", use a String variable or $$ for a dollar."
        }
        "T004" => {
            "Make the Result the last expression or match both outcomes with case. ~e(reason) constructs Error(reason) and never exits early."
        }
        "T003" => {
            "Object fields accept String, Int, Bool or json.Value. Type unresolved parameters, as in n:Int. Wrap a List(json.Value) with json.array(xs)."
        }
        "P003" => {
            "Write name x y = expression on one line. Indent continuation lines for case arms, leading let bindings and decisions. One guard per line, then _ -> value. Never nest rows inside a case arm."
        }
        "P002" | "E202" | "E205" => {
            "Match the approved public contract. Queries cannot write. In equations, omit ! for pure functions and attach required effects to the header, as in main!Print = ~p\"ok\"."
        }
        "T001" | "T002" => {
            "Compare argument order and result types with the checked interface. Verify every case branch returns the same type. Preview fixes with aivk repair PROJECT."
        }
        "E201" | "E204" => {
            "Follow the diagnostic call path to the disallowed effect. Keep the contract fixed and choose an approved operation."
        }
        "E203" | "E207" => {
            "Prefer direct calls. Keep callbacks within the checked flow.run or protocol.inspect forms and verify purity."
        }
        "IO01" | "IO02" => {
            "Check the path and permissions. Create projects only in a new directory."
        }
        "R001" => "Inspect the runtime exit and the failing input before retrying.",
        "R011" => {
            "Policy fixes the quantity, selector and routes. Use move invalid CODE short CODE with no route lines."
        }
        "R010" => {
            "Use a dedicated module with one export, edition 2 and a valid transition schema. Ask the owner to resolve invalid policy."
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
