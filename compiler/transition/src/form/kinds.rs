// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! What each form of a project holds, except that of a service outside. A field
//! that grants something starts as a hole, or with the value that grants least. One
//! that starts with more tells whoever approves the form what that is (`saying`).
//!
//! A file holds the names and the values and nothing about what they mean. So the
//! meaning of a field never changes under its name: a change of meaning is a new
//! name. Its words for a reader can change at any time.
use super::*;

const TRUTH: &str = "false | true";

/// A text in quotes, a whole number or a truth value.
fn literal(text: &str) -> bool {
    let quoted = text.strip_prefix('"').and_then(|text| text.strip_suffix('"'));
    let number = || text.parse::<i64>().is_ok_and(|n| n.to_string() == text);
    matches!(text, "true" | "false")
        || quoted.is_some_and(|text| !text.contains(['"', '\\']))
        || number()
}

/// A state of a set of them, or a truth value.
fn state(text: &str) -> bool {
    matches!(text, "true" | "false") || nominal(text)
}

/// About whom the records of a kind are.
pub const WHOM: &str = "about.whom";
const ABOUT: &str = "Write one of the words, or a field with the key of a record that stands for a person, as client.";

/// One optional line. It is absent from the file and the approval until somebody sets it.
pub const DEADLINE: &str = "deadline.at";

pub fn deadline(text: &str) -> Option<[&str; 4]> {
    let (field, rest) = text.split_once('.')?;
    let (from, rest) = rest.split_once(',')?;
    let (ends, to) = rest.split_once(',')?;
    (own_name(field) && nominal(from) && own_name(ends) && nominal(to)).then_some([field, from, ends, to])
}

/// Who may read each field of the record that a program decides about.
pub static ACCESS: Kind = Kind {
    folder: "access",
    about: "who may read each field of a kind of record, who may change it, in which record it lies and whom it is about",
    fields: &[
        field(
            "publish.field",
            "field | none",
            NONE,
            Take::One(own_name),
            "Name a field whose type has the states Draft and Published and no other.",
        )
        .told(
            "The field that a publication changes. With it the service has the route publish, and nobody else writes Published.",
            "status",
        ),
        field("publish.minimum", "1..64 | none", NONE, Take::Number, "It goes with publish.field.").told(
            "How many editors have to approve the exact version before it can be published. Its author and the owner do not count.",
            "2",
        ),
        field(
            "sql.plaintext",
            "field, .. | none",
            NONE,
            Take::Each(own_name),
            "Name fields that hold a text, a number, a truth value or one of a set of states.",
        )
        .told(
            "The fields that the database holds as they are, so that a report can read them. Every other field is encrypted.",
            "status",
        ),
        field("share.by", "none | editor | owner", NONE, Take::Word, "").told(
            "The lowest role that may give a record to other people and take it back. With it the service has the route people. An owner gives the roles editor and member, and an editor gives member. The people of such a service are in the database.",
            "owner",
        ),
        field(
            "within.field",
            "field | none",
            NONE,
            Take::One(own_name),
            "Name a field that holds the key of another record, as shop for a field shop shop.Key.",
        )
        .told(
            "The field with the key of the record in which this one lies. Whoever has a role there has it here too, and an owner there is an editor here. A record stays in the one in which it was created.",
            "shop",
        ),
        field("name.field", "field | none", NONE, Take::One(own_name), "Name a field of the record that is a String.").told(
            "The field with a name for people, for an address such as /post/first/. No two records in the same one have the same name, and a record can get another one. A view finds it with named. An empty text is no name.",
            "slug",
        ),
        field("write.by", "owner | editor", "owner", Take::Word, "").told(
            "The lowest role that may change this record. It is also the role in the record above that may create one, unless owned in the form of web lets each person create their own.",
            "editor",
        ),
        field(
            "public.when",
            "field.State, .. | none",
            NONE,
            Take::Each(|text| text.split_once('.').is_some_and(|(field, value)| own_name(field) && state(value))),
            "Write a field and the state that it has to have, as status.Published.",
        )
        .told(
            "What a record has to say before its public fields are for everybody. Until then only people with a role in it read them.",
            "status.Published",
        ),
    ],
    places: &[
        field("read", "owner | editor | member | public", "", Take::Word, "").told(
            "The lowest role that may read this field of the record. The owner reads everything. A field that nobody mentions is for the owner alone. With public, a page shows the field also to somebody who has not signed in.",
            "member",
        ),
        // A service whose people stand in a file erases nobody, so only another one has this line
        // (`lower`). It starts without a value, because a wrong nobody never shows.
        field(WHOM, "owner | nobody | itself | above | field", "", Take::One(own_name), ABOUT).told(
            "Whom these records are about. When somebody is erased, what is about them goes and everything else stays. owner is who owns the record, above who owns the record around it, and itself a person without an account for whom the record stands, such as a client. A field with the key of such a record names that person. nobody keeps the record.",
            "owner",
        ),
        field("about", "owner | nobody | itself | above | field", "", Take::One(own_name), ABOUT).told(
            "The same for one field, if it differs from about.whom. The field can go while the record stays, so its type is Result(T, Nil).",
            "owner",
        ),
        field(
            DEADLINE,
            "field.State,ends,Next | none",
            NONE,
            Take::One(|text| deadline(text).is_some()),
            "Give the state, the field of type Result(Int, Nil) and the next state, as state.Held,ends,Available.",
        )
        .told(
            "When the time in the field is reached, the state changes and the field clears. Without a time the state lasts until somebody changes it.",
            "state.Held,ends,Available",
        ),
    ],
    placed: |name| match name.split_once('.') {
        None => own_name(name).then_some(0),
        Some(("about", "whom")) => Some(1),
        Some(("deadline", "at")) => Some(3),
        Some((field, "about")) => own_name(field).then_some(2),
        _ => None,
    },
    said: |sheet, name| match name {
        // Without a line nobody has said it.
        WHOM | DEADLINE => Some(NONE.into()),
        name if name.contains('.') => sheet.get(WHOM).map(str::to_owned),
        _ => Some("owner".into()),
    },
    fits: |sheet| {
        let given = |name: &str| sheet.get(name) != Some(NONE);
        // A record that goes with somebody goes whole, so there is one way to say that a part stays.
        let stays = |(name, at): &(&String, &Option<String>)| name.ends_with(".about") && at.as_deref() == Some("nobody");
        if let Some((name, _)) = sheet.places().iter().find(stays)
            && sheet.get(WHOM).is_some()
        {
            let why = "The record goes with somebody, and then nothing of it stays. If this field has to stay, give about.whom=nobody and name each field that goes, as address.about=owner.";
            return vec![problem("U018", 0, name, why)];
        }
        match (given("publish.field"), given("publish.minimum")) {
            (true, false) => vec![problem("U018", 0, "publish.minimum", "Give the number of approvals with publish.field, or neither of them.")],
            (false, true) => vec![problem("U018", 0, "publish.field", "Name the field that a publication changes with publish.minimum, or give neither of them.")],
            _ => {
                let states = sheet.get("public.when").unwrap_or(NONE).split(',');
                let mut fields: Vec<_> = states.filter_map(|one| one.trim().split_once('.')).map(|(field, _)| field).collect();
                let all = fields.len();
                fields.sort_unstable();
                fields.dedup();
                match fields.len() == all {
                    true => Vec::new(),
                    false => vec![problem("U018", 0, "public.when", "Name each field once. A record has to say all of them.")],
                }
            }
        }
    },
    ..PLAIN
};

/// A field with what hands it on: an operation or a rule by its function, a page or an act. The
/// rule of a record Page is page.main, and the name of a page begins with a capital letter.
fn way(name: &str) -> bool {
    let own = |by: &str| callee(by) || by.strip_prefix("page.").or(by.strip_prefix("act.")).is_some_and(nominal);
    name.split_once('.').is_some_and(|(field, by)| own_name(field) && own(by))
}

/// How much somebody learns if it is not the value.
pub const BIT: &str = " (one yes or no)";

/// What stands behind a field that keeps a copy when the person is erased whom the first one is about.
pub const LEFT: &str = " after an erasure";

/// Somebody who learns a field, in the words of `aivk walk`, or a field that keeps a copy of it, as
/// order.note after an erasure. No other text is one, so no line of this form can hold a sentence.
fn learner(text: &str) -> bool {
    if let Some(copy) = text.strip_suffix(LEFT) {
        return copy.split_once('.').is_some_and(|(kind, field)| own_name(kind) && own_name(field));
    }
    let who = text.strip_suffix(BIT).unwrap_or(text);
    let of = ["members", "editors", "the owner"].iter().find_map(|role| who.strip_prefix(role));
    let record = |of: &str| of.is_empty() || [" of the ", " of another "].iter().any(|word| of.strip_prefix(word).is_some_and(own_name));
    matches!(who, "everybody" | "everybody who has signed in" | "another site" | "several sites")
        || of.is_some_and(record)
        || origin(&who.replacen("http://", "https://", 1))
}

/// Who learns a field that the form of access keeps from them, and where a copy of it stays when somebody
/// is erased. Nobody decides that here: the program does it, and the Kit writes down what it has seen. So
/// a change of the program that tells somebody more, or keeps more, is a change of a contract.
pub static LEARNS: Kind = Kind {
    folder: "learns",
    about: "who learns a field that they may not read, because the program tells them. Only the Kit writes it",
    places: &[
        field("who", "reader, ..", "", Take::Each(learner), "aivk walk writes it.").told(
            "Who learns the field in front, by the page, the act, the operation or the rule behind it. The form of access does not let them read it. A field such as order.note after an erasure keeps a copy of it when the person is erased whom the field in front is about.",
            "editors, members",
        ),
    ],
    placed: |name| way(name).then_some(0),
    ..PLAIN
};

/// The address of a kind of record, which is the name of the form.
pub static WEB: Kind = Kind {
    folder: "web",
    about: "what people do with a kind of record, and its address, which is the name of the form",
    fields: &[
        field(
            "record",
            "record | none",
            NONE,
            Take::One(own_name),
            "Name a form in contracts/access/, as product for access/product.",
        )
        .told(
            "The kind of record that this form is about. A service with one kind needs no name here.",
            "product",
        ),
        field("list", TRUTH, "false", Take::Word, "").told(
            "true lets a person list the records that they may read. Without it they have to know a key.",
            "true",
        ),
        field("first", "oldest | newest", "oldest", Take::Word, "").told(
            "Which record a list begins with. The order is the one in which they were created.",
            "newest",
        ),
        field("owned", "1..1000000 | none", NONE, Take::Number, "It goes with list=true.").told(
            "Each person creates records of their own, up to this number, and owns them. Nobody else sees them unless they have a role in the record above, share.by lets somebody share one, or a field is public.",
            "2",
        ),
        field(
            "create",
            "module.function | none",
            NONE,
            Take::One(operation),
            "It is an exported pure function that gives the record, or a Result(RECORD, Nil) if it can refuse, or a Result(RECORD, String) with the reason.",
        )
        .told(
            "The operation that builds a new record from what a person asks. It gets the input, the records that the input names and, if it asks, a context. With it nobody can send a whole record of their own.",
            "order.place",
        ),
        field(
            "update",
            "name module.function, .. | none",
            NONE,
            Take::Pairs(|name| own_name(name) && !matches!(name, "create" | "change" | "people"), operation),
            "Write a name for the operation and an exported pure function that gets the record and gives it as it is then, or a Result of it if it can refuse.",
        )
        .told(
            "The operations that change a record. With them nobody can replace one in another way.",
            "send order.send, cancel order.cancel",
        ),
    ],
    fits: |sheet| {
        if sheet.get("owned") != Some(NONE) && sheet.get("list") == Some("false") {
            let why = "Give list=true with it. A person finds their own records in the list.";
            return vec![problem("U018", 0, "owned", why)];
        }
        Vec::new()
    },
    ..PLAIN
};

/// A question that a member may ask about one record.
pub static QUERIES: Kind = Kind {
    folder: "queries",
    about: "one route that answers a question about a record",
    fields: &[
        field(
            "operation",
            "module.function",
            "?",
            Take::One(operation),
            "It is an exported pure function (view, request) -> answer, or -> Result(answer, reason).",
        )
        .told("The function that answers.", "page.length"),
        field(
            "reads",
            "field, ..",
            "?",
            Take::Each(own_name),
            "Name fields that a member may read.",
        )
        .told(
            "The fields of the record that the function gets, and no other. The Kit makes the type of its first parameter from them. If the program declares that type itself, it has exactly these fields.",
            "title",
        ),
        field(
            "record",
            "record | none",
            NONE,
            Take::One(own_name),
            "Name a form in contracts/access/, as product for access/product.",
        )
        .told(
            "The kind of record that the question is about. A service with one kind needs no name here.",
            "product",
        ),
    ],
    named: |name| short(name) && !matches!(name, "main" | "publish" | "people"),
    ..PLAIN
};

/// A list of the record that has rows of its own.
pub static COLLECTIONS: Kind = Kind {
    folder: "collections",
    about: "a list of the record whose items people edit one by one",
    fields: &[
        field("limit", "1..256", "?", Take::Number, "").told("How many items the list holds at most.", "64"),
        field("write", "owner | editor", "owner", Take::Word, "").told("The lowest role that may change an item.", "editor"),
        field(
            "refs",
            "field list, .. | none",
            NONE,
            Take::Pairs(own_name, own_name),
            "Write a field of the item and the list whose id it holds, as team teams.",
        )
        .told(
            "The fields of an item that hold the id of an item of another list. The service refuses an id that is not there.",
            "plan plans, team teams",
        ),
        field("within", "field | none", NONE, Take::One(own_name), "Name a field from refs.").told(
            "The reference to the document that owns the item, if several could.",
            "plan",
        ),
        field("document", TRUTH, "false", Take::Word, "").told(
            "true gives each item a version of its own, with everything that lies within it.",
            "true",
        ),
        field("rooms", TRUTH, "false", Take::Word, "").told(
            "true lets the people who look at one item see each other.",
            "true",
        ),
    ],
    ..PLAIN
};

/// Child records that only the operations of the program create and change.
pub static RECORDS: Kind = Kind {
    folder: "records",
    about: "child records that operations of the program create and change",
    fields: &[
        field(
            "create",
            "module.function",
            "?",
            Take::One(operation),
            "It is an exported pure function (context, parent, input) -> Result(item, Nil).",
        )
        .told("The operation that makes a record.", "project.create"),
        field("write", "owner | editor", "owner", Take::Word, "").told("The lowest role that may use the operations.", "editor"),
        field(
            "update",
            "name module.function, .. | none",
            NONE,
            Take::Pairs(|name| own_name(name) && name != "create", operation),
            "Write the name of the route and an exported pure function (context, parent, item, input) -> Result(item, Nil).",
        )
        .told("The operations that change a record.", "approve project.approve, edit project.edit"),
        field("capacity", "field | none", NONE, Take::One(own_name), "Name a field of the parent that is an Int.").told(
            "The field of the parent that says how many records it can have.",
            "quota",
        ),
        field("units", "field | none", NONE, Take::One(own_name), "Name a field of the record that is an Int. It goes with capacity.").told(
            "The field of a record that says how much of the capacity it takes. Without it each record takes one.",
            "seats",
        ),
        field("nullable", "field, .. | none", NONE, Take::Each(own_name), "Name fields whose type is Result(T, Nil).").told(
            "Fields that stored records do not have yet. They read as Error(Nil).",
            "due",
        ),
        field(
            "defaults",
            "field value, .. | none",
            NONE,
            Take::Pairs(own_name, literal),
            "Write a number, true, false or a text in quotes.",
        )
        .told("The value of a field that stored records do not have yet.", "effort 1, tag \"none\""),
        field("test_clock", TRUTH, "false", Take::Word, "").told(
            "true takes the time from AIV_TEST_RECORD_TIME, for a test on a database of its own. A real service has false.",
            "false",
        ),
    ],
    fits: |sheet| match (sheet.get("units"), sheet.get("capacity")) {
        (Some(units), Some(NONE)) if units != NONE => {
            vec![problem("U018", 0, "units", "Name the capacity of the parent with it.")]
        }
        _ => Vec::new(),
    },
    ..PLAIN
};

/// A name as src/ has it, with its folders. Every module that the Kit accepts has a form.
pub fn module(name: &str) -> bool {
    name.len() <= 400 && valid_name(name)
}

/// A function of a module.
fn function(name: &str) -> bool {
    name.len() <= 200 && own_name(name)
}

/// A function of another module, or of one of the Kit.
fn callee(name: &str) -> bool {
    name.split_once('.').is_some_and(|(own, name)| module(own) && function(name))
}

/// An effect as a header writes it, as Print or Http<shop>.
fn effect(name: &str) -> bool {
    let (own, of) = match name.strip_suffix('>').and_then(|name| name.split_once('<')) {
        Some((own, of)) => (own, service_name(of)),
        None => (name, true),
    };
    of && nominal(own)
}

/// A sentence for a reader, as goal takes it.
fn spoken(text: &str) -> bool {
    !text.trim().is_empty() && text.chars().count() <= 240
}

fn sentence(text: &str) -> bool {
    let own = text.strip_prefix('"').and_then(|text| text.strip_suffix('"'));
    own.is_some_and(|text| !text.contains('"') && spoken(text))
}

/// What one module of the project may do. A file under src/ without a form may do
/// nothing, and the Kit refuses it.
pub static MODULES: Kind = Kind {
    folder: "modules",
    about: "what one module of src/ may use and do, and what others may use of it",
    fields: &[
        shown(field(
            "exports",
            "function, .. | none",
            "?",
            Take::Each(function),
            "Name functions of this module.",
        ))
        .told(
            "The functions that other modules, a host or a test can use. The module in which the program starts exports main.",
            "main, bill",
        ),
        field(
            "imports",
            "module, .. | none",
            NONE,
            Take::Each(module),
            "Name modules as they lie under src/, or modules of the Kit, as aiv/json.",
        )
        .told(
            "The modules that this one can use. A module of the Kit that does something, as aiv/console, needs an effect in grants too.",
            "aiv/console, price",
        ),
        field(
            "calls",
            "module.function, .. | none | any",
            NONE,
            Take::Each(callee),
            "Name functions that another module of the project exports.",
        )
        .told(
            "The functions of other modules of the project that this one may call. any stands for each one that they export. A module of the Kit needs no entry, except aiv/once.",
            "price.total",
        ),
        field(
            "grants",
            "Effect, .. | none",
            NONE,
            Take::Each(effect),
            "Name effects as a header does, as Print or Http<shop>.",
        )
        .told(
            "What the functions of this module may do besides giving a value. They are Print, Trace, Clock, Abort, Read, Write, External and Machine, and Http<service>, Read<store> and Write<store> for one by its name.",
            "Print",
        ),
        field("advisories", "strict | warn | skip", "strict", Take::Word, "").told(
            "What a published warning about a Gleam or Elixir package does: strict refuses the program, warn prints it and skip does not look. It goes with the effect External.",
            "strict",
        ),
    ],
    part: Part {
        fields: &[
            field(
                "via",
                "module.function | print | trace | none",
                NONE,
                Take::One(|name| callee(name) || matches!(name, "print" | "trace")),
                "Name a function with its module, also for one of this module.",
            ).told(
                "A function that this one has to call directly, so that nobody computes the same in another way.",
                "main.total",
            ),
            shown(field("goal", "sentence | none", NONE, Take::Text, "Write one sentence of at most 240 characters without a quotation mark.")).told(
                "What the function is for. Whoever writes its body reads this.",
                "Write the amount that a group pays",
            ),
            shown(field(
                "params",
                "name \"sentence\", .. | none",
                NONE,
                Take::Pairs(own_name, sentence),
                "Write the name of each parameter and what it is in quotation marks.",
            ))
            .told("What each parameter means.", "seats \"people in the group\""),
            field(
                "effects",
                "Effect, .. | none",
                NONE,
                Take::Each(effect),
                "Name effects as grants has them. Only an exported function has some.",
            )
            .told(
                "What an exported function of a Gleam source does. The Kit works out the effects of an Aiv function by itself, and there it stays none.",
                "Print",
            ),
        ],
        named: own_name,
        word: "function",
        example: "bill.goal",
    },
    beside: &["aivl"],
    named: module,
    fits: |sheet| {
        let external = |own: &str| own.split(", ").any(|effect| effect == "External");
        let loose = sheet.get("advisories") != Some("strict");
        match loose && !sheet.get("grants").is_some_and(external) {
            true => vec![problem("U018", 0, "advisories", "It goes with the effect External, and grants does not have it.")],
            false => Vec::new(),
        }
    },
    ..PLAIN
};

/// A field that grants nothing, so nobody has to approve it.
const fn shown(mut field: Field) -> Field {
    field.sealed = false;
    field
}

/// A function that moves amounts between balances. The types beside the form say
/// which numbers it knows, so the form only says what they are.
pub static TRANSITIONS: Kind = Kind {
    folder: "transitions",
    // The language of a transition keeps some words, as `test`, for itself.
    named: |name| module(name) && !name.split('/').any(crate::lexer::reserved),
    about: "which numbers a function may move between balances, for the module of that name",
    fields: &[
        field(
            "balances",
            "field, .. | none",
            "?",
            Take::Each(service_name),
            "Name fields of State. A balance is never below zero, and what leaves one goes into another.",
        )
        .told(
            "The balances among the fields of State. The function sets every other field of State itself.",
            "free, held",
        ),
        field("amount", "input | none", NONE, Take::One(service_name), "Name an input. It goes with by and routes.").told(
            "The input with the amount that moves. With it the contract fixes the move, and the function only refuses one or sets the other fields.",
            "qty",
        ),
        field("by", "input | none", NONE, Take::One(service_name), "Name an input. It goes with amount and routes.").told(
            "The input that chooses the route.",
            "action",
        ),
        field(
            "routes",
            "number balance->balance, .. | none",
            NONE,
            Take::Pairs(whole_number, route),
            "Write the value of the input in `by` and the two balances. It goes with amount and by.",
        )
        .told("From which balance to which other one the amount moves.", "1 free->held, 2 held->free"),
    ],
    beside: &["aivl"],
    fits: |sheet| {
        let own = ["amount", "by", "routes"];
        let given = |name: &&str| sheet.get(name) != Some(NONE);
        let missing = own.iter().find(|name| !given(name));
        match missing.filter(|_| own.iter().any(|name| given(&name))) {
            Some(name) => vec![problem("U018", 0, name, "Give amount, by and routes together, or none of them.")],
            None => Vec::new(),
        }
    },
    ..PLAIN
};

fn whole_number(text: &str) -> bool {
    text.parse::<u32>().is_ok_and(|n| n.to_string() == text)
}

fn route(text: &str) -> bool {
    text.split_once("->").is_some_and(|(from, to)| service_name(from) && service_name(to) && from != to)
}

/// The parts of the path of a page: a word that stays, or the name of a field. Nothing if
/// it is none. A path ends with a slash, and somebody can leave it out.
pub fn segments(path: &str) -> Option<Vec<(&str, bool)>> {
    let own = path.strip_prefix('/')?;
    let own = own.strip_suffix('/').unwrap_or(own);
    if own.is_empty() && path != "/" {
        return None;
    }
    if own.is_empty() {
        return Some(Vec::new());
    }
    let fixed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_.".contains(c);
    let one = |part: &'_ str| {
        let field = part.strip_prefix('{').and_then(|part| part.strip_suffix('}'));
        // A browser takes . and .. out of a path.
        let word = !part.trim_matches('.').is_empty() && part.chars().all(fixed);
        field.map_or(word, own_name)
    };
    let all = own.split('/').map(|part| {
        one(part).then(|| (part.trim_matches(['{', '}']), part.starts_with('{')))
    });
    let all: Vec<_> = all.collect::<Option<_>>()?;
    let mut names: Vec<_> = all.iter().filter(|(_, field)| *field).collect();
    names.sort_unstable();
    names.windows(2).all(|two| two[0] != two[1]).then_some(all)
}

/// A constructor without fields, a text in quotes, a whole number or a truth value.
fn start(text: &str) -> bool {
    text == NONE || nominal(text) || literal(text)
}

/// Minutes in the units that a reader knows, as 1 day and 1 hour.
fn lasting(minutes: &str) -> String {
    let minutes: u32 = minutes.parse().unwrap_or(0);
    let units = [(minutes / 1440, "day"), (minutes / 60 % 24, "hour"), (minutes % 60, "minute")];
    let own = units.into_iter().filter(|(count, _)| *count > 0);
    let own = own.map(|(count, unit)| format!("{count} {unit}{}", if count == 1 { "" } else { "s" }));
    own.collect::<Vec<_>>().join(" and ")
}

/// Another site as a browser and a header write it: https:// and a name, and a port that is not
/// the usual one.
pub fn origin(text: &str) -> bool {
    let own = text.strip_prefix("https://").unwrap_or_default();
    let (host, port) = own.split_once(':').unwrap_or((own, "1"));
    let port = port.parse::<u16>().is_ok_and(|n| ![0, 443].contains(&n) && n.to_string() == port);
    dns_name(host) && port
}

/// The pages of a program, for the module whose type `Page` lists them.
pub static PAGES: Kind = Kind {
    folder: "pages",
    named: module,
    about: "the address of each page, for the module whose type Page lists them",
    fields: &[
        field(
            "view",
            "module.function",
            "?",
            Take::One(callee),
            "It is an exported function page -> Html, or -> Result(Html, Nil).",
        )
        .told(
            "The function that gives each page. It has a row for every page of the type. With a Result it can say that a page with these values does not exist.",
            "site.view",
        ),
        field(
            "write",
            "module.value | none",
            NONE,
            Take::One(callee),
            "It is an exported value without effects, and a List(Page).",
        )
        .told(
            "The values of the pages with fields that aivk build writes as files. A page without fields needs no entry.",
            "site.posts",
        ),
        field(
            "missing",
            "module.value | none",
            NONE,
            Take::One(callee),
            "It is exported, takes nothing and gives an Html.",
        )
        .told(
            "What a person sees at an address that leads to no page. aivk build writes it as 404.html, which hosts of files give with that status.",
            "site.missing",
        ),
        field(
            "failed",
            "module.value | none",
            NONE,
            Take::One(callee),
            "It is an exported value without effects, and an Html.",
        )
        .told(
            "What a person sees when the view of a page stops or takes too long. The host builds it when it starts. Without it the answer is only the number and the phrase of HTTP.",
            "site.failed",
        ),
        field(
            "sign_in",
            "module.value | none",
            NONE,
            Take::One(callee),
            "It is an exported function page -> Html.",
        )
        .told(
            "What somebody sees who has not signed in and asks for a page with a record of the service. It gets the page that they asked for. Only such a page needs it.",
            "site.sign_in",
        ),
        field(
            "session_minutes",
            "1..576000",
            "720",
            Take::Number,
            "576000 minutes are 400 days, and browsers keep no cookie longer. So this limit is theirs and not one of Aiv.",
        )
        .told(
            "How many minutes a browser stays signed in to a service. After that the person signs in again, however often they came back. A shorter time also ends the sessions that are older than it.",
            "15",
        )
        .saying(|minutes| format!("a person signs in again {} after they did, however often they come back", lasting(minutes))),
        field(
            "img",
            "https://site, .. | none",
            NONE,
            Take::Each(origin),
            "Write https:// and the name of the site in lowercase, with its port if that is not 443. A path, a * and http:// are not accepted.",
        )
        .told(
            "The other sites whose images a page can show, with html.img or html.icon. As soon as somebody opens the page, each of these sites can learn whatever the program writes into the address of an image, also what only that person may read. With none, a page shows the images of its own site alone.",
            "https://pictures.example",
        ),
    ],
    part: Part {
        fields: &[
            field(
                "path",
                "/word/{field}/",
                "?",
                Take::One(|path| segments(path).is_some()),
                "Write / for the first page. A word has lowercase letters, digits, - _ and . and {field} fills a whole part with a field of the page.",
            )
            .told(
                "The address of the page. It names every field that is not in state, each once. It stays if somebody renames the page in the type.",
                "/blog/{slug}/",
            ),
            field(
                "state",
                "field start, .. | none",
                NONE,
                Take::Pairs(own_name, start),
                "Write the name of a field and its value at the start: a number, a text in quotes, true, false, a constructor as Due, or none for a Result or a List.",
            )
            .told(
                "The fields that say in which state the page is, such as a filter. They stand in the query, and one with its start value is left out.",
                "sort Due, page 1",
            ),
        ],
        named: nominal,
        word: "page",
        example: "Post.path",
    },
    ..PLAIN
};

/// The styles of a site, for the module whose type `Look` names them.
pub static LOOKS: Kind = Kind {
    folder: "looks",
    named: module,
    about: "the style of each Look of the site",
    fields: &[field(
        "dress",
        "module.function",
        "?",
        Take::One(callee),
        "It is an exported function Look -> List(Style) without effects.",
    )
    .told(
        "The Kit asks this function for every Look and measures the contrast of each pair of colors.",
        "brand.dress",
    )],
    ..PLAIN
};

/// What people can ask of a program, for the module whose type `Act` lists it.
pub static ACTS: Kind = Kind {
    folder: "acts",
    named: module,
    about: "what each act of a person does and what they read after it, for the module whose type Act lists them",
    fields: &[
        field(
            "done",
            "module.function",
            "?",
            Take::One(callee),
            "It is an exported function (act, key String, page) -> html.Done.",
        )
        .told(
            "The page that a person goes to after each act, and what they read there. The key is the one of the record that the act changed or made, and page is the one with the form.",
            "site.done",
        ),
        field(
            "refused",
            "module.function | none",
            NONE,
            Take::One(callee),
            "It is an exported function (act, why Result(String, Nil), page) -> html.Refusal.",
        )
        .told(
            "What a person reads when the service refuses an act. It gets the text of the Reject of the rule, or Error(Nil) if something else refused. It cannot change the decision. It goes with an act that has does.",
            "site.refused",
        ),
        field(
            "say",
            "module.function",
            "?",
            Take::One(callee),
            "It is an exported function (trouble, page) -> String without effects.",
        )
        .told(
            "The words for what the Kit finds wrong in a form, such as an empty field, for a page that is out of date, for a form that was sent before and for an answer that never arrives. It has a row for each Trouble of aiv/html.",
            "site.say",
        ),
    ],
    part: Part {
        fields: &[
            field(
                "does",
                "record.operation",
                "?",
                Take::One(callee),
                "Write the name of a record and what the service does with one, as task.change.",
            )
            .told(
                "What the service does with the record: change, create or publish, or an operation of the form in contracts/records/. The service decides as it does for its JSON address, so who may do it is in the form of the record. An act that changes nothing has no row.",
                "task.change",
            ),
        ],
        named: nominal,
        word: "act",
        example: "Rename.does",
    },
    ..PLAIN
};

/// What a service says about all of its people, if they are in the database. Without this form every
/// field has the value that it starts with.
pub static PEOPLE: Kind = Kind {
    folder: "people",
    about: "what a service says about all of its people, if they are in the database",
    fields: &[
        field("erase_days", "0..36500", "7", Take::Number, "36500 days are 100 years. With 0 nobody can undo an erasure.")
            .told(
                "How many days an operator can take somebody back after aivk people erase. Nobody gets anything of theirs meanwhile. After that they are erased, and nobody can undo it.",
                "30",
            )
            .saying(|days| match days {
                "0" => "nobody can undo an erasure".into(),
                days => format!("an operator can undo an erasure for {days} day{}", if days == "1" { "" } else { "s" }),
            }),
    ],
    ..PLAIN
};

/// The columns of a table that SQL shows as they are.
pub static VISIBLE: Kind = Kind {
    folder: "visible",
    about: "the columns of a table of infra/ that the database holds in plain text",
    fields: &[
        field("columns", "column, ..", "?", Take::Each(own_name), "Name every column of the table. There is no wildcard.").told(
            "A table of infra/storage.toml is not encrypted, and this names what anybody with the database can read.",
            "id, title",
        ),
    ],
    ..PLAIN
};

/// The calls that wait in the database until something sends them.
pub static QUEUE: Kind = Kind {
    folder: "queue",
    about: "the calls that a record asks for, one for each state",
    fields: &[
        field(
            "on",
            "field",
            "?",
            Take::One(own_name),
            "Name a field of the record whose type is a set of states.",
        )
        .told(
            "The field that says what a record waits for. A record waits for one call at a time.",
            "stage",
        ),
        field(
            "deadline_seconds",
            "1..2592000",
            "?",
            Take::Number,
            "After it a person takes over a delivery that nobody knows anything about.",
        )
        .told(
            "How long the lookup may ask about an unknown delivery before a person has to look.",
            "86400",
        ),
        field(
            "people",
            "State, .. | none",
            NONE,
            Take::Each(nominal),
            "Name states of the field in `on`. Every other one records an outcome, and only the queue writes it.",
        )
        .told(
            "The states that a person may write in a service with roles, with the one that asks for the call. Without roles every client is trusted, and it stays none.",
            "Draft, Pending",
        ),
    ],
    part: Part {
        fields: &[
            field(
                "send",
                "service.call",
                "?",
                Take::One(operation),
                "Name a call of a form in contracts/outbound.",
            )
            .told(
                "The call that a record in this state asks for. One decision sends it once at most.",
                "gateway.charge",
            ),
            field(
                "key",
                "input",
                "?",
                Take::One(own_name),
                "Name an input of the call that is a text.",
            )
            .told(
                "The input in which the host puts the key of the delivery. The provider sees by it that two requests are one.",
                "key",
            ),
            field("request", "module.function", "?", Take::One(operation), "It is a pure function of the project.").told(
                "The function that builds the request from the key and the record: (String, Payment) -> ChargeInput.",
                "adapter.charge",
            ),
            field("settle", "module.function", "?", Take::One(operation), "It is a pure function of the project.").told(
                "The function that says what the record is after the outcome: (Payment, Outcome(Charge, Problem)) -> Payment.",
                "adapter.charged",
            ),
            field(
                "lookup",
                "service.call | none",
                NONE,
                Take::One(operation),
                "Name a call with GET, which changes nothing.",
            )
            .told(
                "A call that asks the provider about a delivery of which nobody knows the outcome. Each pass makes it until there is an answer.",
                "gateway.search",
            ),
            field("lookup_key", "input | none", NONE, Take::One(own_name), "Name an input of the lookup that is a text.").told(
                "The input of the lookup in which the host puts the key of the delivery.",
                "delivery",
            ),
            field("lookup_request", "module.function | none", NONE, Take::One(operation), "It is a pure function of the project.").told(
                "The function that builds the request of the lookup.",
                "adapter.search",
            ),
            field("lookup_settle", "module.function | none", NONE, Take::One(operation), "It is a pure function of the project.").told(
                "The function that says what the record is after the answer to the lookup.",
                "adapter.found",
            ),
        ],
        named: nominal,
        word: "state",
        example: "Pending.send",
    },
    fits: |sheet| {
        let mut found = Vec::new();
        for state in sheet.parts() {
            let own = |field: &str| sheet.get(&format!("{state}.{field}"));
            let asks = own("lookup") != Some(NONE);
            for field in ["lookup_key", "lookup_request", "lookup_settle"] {
                if asks != (own(field) != Some(NONE)) {
                    let name = format!("{state}.{field}");
                    let why = format!("Give lookup, lookup_key, lookup_request and lookup_settle together, or none of them. {state}.lookup is {}.", own("lookup").unwrap_or("open"));
                    found.push(problem("U018", 0, &name, why));
                }
            }
        }
        found
    },
    ..PLAIN
};
