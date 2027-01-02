//! The texts that the source writes for an address or for a class. Nobody sees a link that
//! leads nowhere or an element without its style, so each of them has to be known before the
//! program runs. A text comes from a literal, through names, parameters, `case` and `<>`.
use super::{
    DIR, Files, Looks, Word, HTML, MODULE, Segment, Site, binary, named, reach::function, split,
};
use crate::{
    Diagnostic, effects::{function_name, is_constructor}, equations::words::respelled, loops, project::Checked,
};
use aiv_core::{
    ast::{
        BinOp, Pattern, Statement, TypedAssignment, TypedExpr, TypedFunction,
        visit::{self, Visit},
    },
    strings::{convert_string_escape_chars, to_snake_case},
    type_::ValueConstructorVariant,
};
use src_span::SrcSpan;
use std::collections::{BTreeMap, BTreeSet};

/// One text, and each literal in it: how long the text is up to its end, and its place.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Text {
    text: String,
    parts: Vec<(usize, String, u32)>,
}

impl Text {
    /// The literal that writes this byte.
    fn place(&self, at: usize) -> (&str, u32) {
        let part = self
            .parts
            .iter()
            .find(|(end, ..)| at < *end)
            .or(self.parts.last());
        part.map_or(("", 0), |(_, module, at)| (module, *at))
    }

    /// The byte itself in the source, if nothing before it in its literal has a \\.
    fn byte(&self, at: usize) -> (&str, u32) {
        let before = self.parts.iter().map(|(end, ..)| *end).filter(|end| *end <= at);
        let (module, start) = self.place(at);
        // The literal begins with a quote.
        let own = at - before.max().unwrap_or_default();
        (module, start + 1 + own as u32)
    }
}

/// Where a text comes from that the source does not write.
struct Data {
    module: String,
    at: u32,
}

type Texts = Result<BTreeSet<Text>, Data>;

/// An element of a list, with the module and the function that write it.
type Item<'a> = (&'a str, &'a TypedFunction, &'a TypedExpr);

/// More texts than this for one place are data.
const MOST: usize = 256;

/// One call, with the function around it.
struct Call<'a> {
    module: &'a str,
    owner: &'a TypedFunction,
    arguments: Vec<&'a TypedExpr>,
    at: SrcSpan,
}

/// Every call of the program by the function that it calls, and every name with its value.
#[derive(Default)]
struct Calls<'a> {
    calls: BTreeMap<String, Vec<Call<'a>>>,
    names: BTreeMap<(&'a str, u32), &'a TypedExpr>,
    /// The element that a form such as `map` gives, with the list that it goes through.
    elements: BTreeMap<(&'a str, u32), &'a TypedExpr>,
    owner: Option<(&'a str, &'a TypedFunction)>,
}

impl<'a> Visit<'a> for Calls<'a> {
    fn visit_typed_expr(&mut self, expr: &'a TypedExpr) {
        if let TypedExpr::Call {
            fun,
            arguments,
            location,
            ..
        } = expr
            && let (Some(name), Some((module, owner))) = (function_name(fun), self.owner)
        {
            // Every form takes the list first and gives the element first, except fold, where
            // the result so far comes before it.
            if let (Some(form), [list, .., last]) = (loops::form(&name), &arguments[..])
                && let TypedExpr::Fn { arguments, .. } = &last.value
                && let Some(element) = arguments.get(usize::from(form == "fold"))
            {
                self.elements
                    .insert((module, element.location.start), &list.value);
            }
            let arguments = arguments.iter().map(|arg| &arg.value).collect();
            self.calls.entry(name).or_default().push(Call {
                module,
                owner,
                arguments,
                at: *location,
            });
        }
        visit::visit_typed_expr(self, expr);
    }

    fn visit_typed_assignment(&mut self, assignment: &'a TypedAssignment) {
        if let (Pattern::Variable { location, .. }, Some((module, _))) =
            (&assignment.pattern, self.owner)
        {
            self.names
                .insert((module, location.start), &assignment.value);
        }
        visit::visit_typed_assignment(self, assignment);
    }
}

struct Flow<'a> {
    app: &'a Checked,
    all: Calls<'a>,
}

impl<'a> Flow<'a> {
    fn new(app: &'a Checked) -> Self {
        let mut all = Calls::default();
        for (module, ast) in &app.modules {
            for fun in &ast.definitions.functions {
                all.owner = Some((module, fun));
                fun.body
                    .iter()
                    .for_each(|statement| all.visit_typed_statement(statement));
            }
        }
        Flow { app, all }
    }

    fn calls(&self, name: &str) -> &[Call<'a>] {
        self.all.calls.get(name).map_or(&[], Vec::as_slice)
    }

    /// The Erlang term of a value that the source writes out, here or behind a name.
    fn term(&self, module: &str, expr: &TypedExpr) -> Option<String> {
        let all = |values: &mut dyn Iterator<Item = &TypedExpr>| {
            let all = values.map(|one| self.term(module, one));
            Some(all.collect::<Option<Vec<_>>>()?.join(","))
        };
        match expr {
            TypedExpr::String { value, .. } => Some(binary(&convert_string_escape_chars(value))),
            TypedExpr::Int { int_value, .. } => Some(int_value.to_string()),
            TypedExpr::NegateInt { value, .. } => Some(format!("-{}", self.term(module, value)?)),
            TypedExpr::List { elements, tail: None, .. } => {
                Some(format!("[{}]", all(&mut elements.iter())?))
            }
            TypedExpr::Call { fun, arguments, .. } if is_constructor(fun) => {
                let values = all(&mut arguments.iter().map(|arg| &arg.value))?;
                Some(format!("{{{},{values}}}", self.term(module, fun)?))
            }
            TypedExpr::Call { fun, arguments, .. } if arguments.is_empty() => {
                let name = function_name(fun)?;
                match function(self.app, &name)?.body.last()? {
                    Statement::Expression(last) => self.term(name.split_once('.')?.0, last),
                    _ => None,
                }
            }
            TypedExpr::ModuleSelect { label, .. } if is_constructor(expr) => {
                Some(format!("'{}'", to_snake_case(label)))
            }
            TypedExpr::Var { constructor, .. } => match &constructor.variant {
                ValueConstructorVariant::Record { name, .. } => {
                    Some(format!("'{}'", to_snake_case(name)))
                }
                ValueConstructorVariant::LocalVariable { location, .. } => {
                    self.term(module, self.all.names.get(&(module, location.start))?)
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// The elements of a list that the source writes, here or behind a name, with those of
    /// each list that it puts between them.
    fn items(
        &self,
        module: &'a str,
        owner: &'a TypedFunction,
        list: &'a TypedExpr,
    ) -> Option<Vec<Item<'a>>> {
        let more = |list: &'a TypedExpr| self.items(module, owner, list);
        match list {
            TypedExpr::List { elements, tail, .. } => {
                let mut all: Vec<_> = elements.iter().map(|one| (module, owner, one)).collect();
                if let Some(tail) = tail {
                    all.extend(more(tail)?);
                }
                Some(all)
            }
            TypedExpr::Call { fun, arguments, .. }
                if function_name(fun).is_some_and(|name| loops::joins(&name)) =>
            {
                let lists = arguments.iter().map(|arg| more(&arg.value));
                Some(lists.collect::<Option<Vec<_>>>()?.concat())
            }
            TypedExpr::Var { constructor, .. } => {
                let ValueConstructorVariant::LocalVariable { location, .. } = &constructor.variant
                else {
                    return None;
                };
                self.items(
                    module,
                    owner,
                    self.all.names.get(&(module, location.start))?,
                )
            }
            TypedExpr::Call { fun, arguments, .. } if arguments.is_empty() => {
                let name = function_name(fun)?;
                let called = function(self.app, &name)?;
                let (module, _) = self.app.modules.get_key_value(name.split_once('.')?.0)?;
                match called.body.last()? {
                    Statement::Expression(last) => self.items(module, called, last),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Every text that this expression can give. `seen` holds what is being read already:
    /// a function that calls itself adds nothing to its own texts.
    fn texts(
        &self,
        module: &str,
        owner: &TypedFunction,
        expr: &TypedExpr,
        seen: &mut BTreeSet<(String, u32)>,
    ) -> Texts {
        let data = || {
            Err(Data {
                module: module.into(),
                at: expr.location().start,
            })
        };
        let joined = |all: &mut dyn Iterator<Item = Texts>| {
            let mut found = BTreeSet::new();
            for one in all {
                found.extend(one?);
            }
            Ok(found)
        };
        match expr {
            TypedExpr::String {
                value, location, ..
            } => {
                let text = convert_string_escape_chars(value).to_string();
                let parts = vec![(text.len(), module.into(), location.start)];
                Ok(BTreeSet::from([Text { text, parts }]))
            }
            TypedExpr::Block { statements, .. } => match statements.last() {
                Statement::Expression(last) => self.texts(module, owner, last, seen),
                _ => data(),
            },
            TypedExpr::Case { clauses, .. } => joined(
                &mut clauses
                    .iter()
                    .map(|clause| self.texts(module, owner, &clause.then, seen)),
            ),
            TypedExpr::BinOp {
                operator: BinOp::Concatenate,
                left,
                right,
                ..
            } => {
                let (left, right) = (
                    self.texts(module, owner, left, seen)?,
                    self.texts(module, owner, right, seen)?,
                );
                if left.len() * right.len() > MOST {
                    return data();
                }
                let pair = |(one, other): (&Text, &Text)| {
                    let later = other
                        .parts
                        .iter()
                        .map(|(end, module, at)| (one.text.len() + end, module.clone(), *at));
                    Text {
                        text: format!("{}{}", one.text, other.text),
                        parts: one.parts.iter().cloned().chain(later).collect(),
                    }
                };
                let pairs = left
                    .iter()
                    .flat_map(|one| right.iter().map(move |other| (one, other)));
                Ok(pairs.map(pair).collect())
            }
            TypedExpr::Var { constructor, .. } => {
                let ValueConstructorVariant::LocalVariable { location, .. } = &constructor.variant
                else {
                    return data();
                };
                let at = location.start;
                if let Some(value) = self.all.names.get(&(module, at)) {
                    return self.texts(module, owner, value, seen);
                }
                if let Some(list) = self.all.elements.get(&(module, at)) {
                    let Some(items) = self.items(module, owner, list) else {
                        return data();
                    };
                    return joined(
                        &mut items
                            .into_iter()
                            .map(|(module, owner, one)| self.texts(module, owner, one, seen)),
                    );
                }
                let Some(place) = owner
                    .arguments
                    .iter()
                    .position(|arg| arg.location.start == at)
                else {
                    return data();
                };
                let Some((_, name)) = &owner.name else {
                    return data();
                };
                if !seen.insert((module.into(), at)) {
                    return Ok(BTreeSet::new());
                }
                let calls = self.calls(&format!("{module}.{name}")).iter();
                let found = joined(&mut calls.map(|call| match call.arguments.get(place) {
                    Some(value) => self.texts(call.module, call.owner, value, seen),
                    None => data(),
                }));
                seen.remove(&(module.into(), at));
                found
            }
            TypedExpr::Call { fun, arguments, .. } => {
                let name = function_name(fun);
                // An address stands for the text that it was made of.
                if name.as_deref() == Some(&format!("{MODULE}.written")) {
                    return self.texts(module, owner, &arguments[0].value, seen);
                }
                let Some((own, called)) = name
                    .as_deref()
                    .and_then(|name| Some((name.split_once('.')?.0, function(self.app, name)?)))
                else {
                    return data();
                };
                let Some(Statement::Expression(last)) = called.body.last() else {
                    return data();
                };
                if !seen.insert((own.into(), called.location.start)) {
                    return Ok(BTreeSet::new());
                }
                let found = self.texts(own, called, last, seen);
                seen.remove(&(own.into(), called.location.start));
                found
            }
            _ => data(),
        }
    }
}

/// Whether the source has anything here to check.
fn uses_html(app: &Checked) -> bool {
    app.builtins.contains_key(HTML)
}

/// The equation with the data, as somebody in `module` calls it. A line would be the one of
/// the corrected text and not of the file.
fn place(app: &Checked, data: &Data, module: &str) -> String {
    let functions = app.modules.get(&data.module);
    let functions = functions.iter().flat_map(|own| &own.definitions.functions);
    let around =
        functions.filter(|own| own.location.start <= data.at && data.at < own.end_position);
    let name = around
        .last()
        .and_then(|own| Some(own.name.as_ref()?.1.to_string()));
    let name = name.unwrap_or_default();
    match data.module == module {
        true => name,
        false => format!("{}.{name}", data.module),
    }
}

/// The one meaning of an address that has another spelling: the address of a page is a value of
/// that page, and `html.path` is for names that come from data.
pub(crate) fn meant(
    app: &Checked,
    site: Option<&Site>,
    sources: &BTreeMap<String, String>,
) -> Result<(), Diagnostic> {
    if !uses_html(app) {
        return Ok(());
    }
    let flow = Flow::new(app);
    let page = |module: &str, segments: &[Segment]| named(app, site?, module, segments);
    let link = "A link to a page of this program is a value of its type.";
    for call in flow.calls(&format!("{MODULE}.written")) {
        let [TypedExpr::String { value, location, .. }] = call.arguments[..] else {
            continue;
        };
        let (path, id) = value.split_once('#').unwrap_or((value, ""));
        let Some((_, Some(page))) = split(path).and_then(|all| page(call.module, &all)) else {
            continue;
        };
        let to = match id {
            "" => page,
            id => format!("html.at({page}, \"{id}\")"),
        };
        let range = location.start as usize..location.end as usize;
        let source = &sources[call.module];
        let change = vec![(range.clone(), to)];
        return Err(respelled("H008", call.module, source, range.start, link, change).known());
    }
    for call in flow.calls(&format!("{HTML}.path")) {
        let [TypedExpr::List { elements, tail: None, .. }] = call.arguments[..] else {
            continue;
        };
        let source = &sources[call.module];
        let range = call.at.start as usize..call.at.end as usize;
        // A stage of a chain has its list in another place.
        if !source[range.clone()].starts_with("html.path(") {
            continue;
        }
        let segment = |one: &TypedExpr| match one {
            TypedExpr::String { value, .. } => {
                let plain = !value.trim_matches('.').is_empty()
                    && !value.contains(['/', '?', '#', '%', '\\', '"']);
                plain.then(|| Segment::Word(value.to_string()))
            }
            one => {
                let at = one.location();
                let text = &source[at.start as usize..at.end as usize];
                Some(Segment::Data(text.into()))
            }
        };
        let segments = elements.iter().map(segment);
        let Some(segments) = segments.collect::<Option<Vec<_>>>() else {
            continue;
        };
        let words = segments.iter().map(|one| match one {
            Segment::Word(word) => Some(word.as_str()),
            Segment::Data(_) => None,
        });
        let words: Option<Vec<_>> = words.collect();
        let (why, to) = match (page(call.module, &segments), words) {
            (Some((_, Some(page))), _) => (link, page),
            (Some((name, None)), _) => {
                let why = format!(
                    "This is the address of the page {name}. Write the page itself, {name}(...), and give each field its own value."
                );
                return Err(Diagnostic::at("H008", call.module, call.at.start, why));
            }
            (None, Some(words)) => (
                "An address that stands in the source is one text. html.path is for a name that comes from data.",
                format!("\"/{}\"", words.join("/")),
            ),
            (None, None) => continue,
        };
        let change = vec![(range.clone(), to)];
        return Err(respelled("H008", call.module, source, range.start, why, change).known());
    }
    Ok(())
}

/// A page that the source links and writes out whole, as an Erlang term, with its place.
pub(crate) struct Link {
    pub(crate) page: String,
    pub(crate) module: String,
    pub(crate) at: u32,
}

pub(crate) fn links(app: &Checked) -> Vec<Link> {
    let flow = Flow::new(app);
    let link = |call: &Call| {
        Some(Link {
            page: flow.term(call.module, call.arguments.first()?)?,
            module: call.module.into(),
            at: call.at.start,
        })
    };
    let calls = flow.calls(&format!("{MODULE}.address"));
    calls.iter().filter_map(link).collect()
}

/// Each address of the source that names a file, with the file and the place in it. Any
/// other address is good as it stands.
pub(crate) fn addresses(
    app: &Checked,
    files: &Files,
) -> Result<BTreeMap<String, (String, String)>, Diagnostic> {
    let mut found = BTreeMap::new();
    if !uses_html(app) {
        return Ok(found);
    }
    files.check(&super::bases(app))?;
    let flow = Flow::new(app);
    // Another website reads this address, and it does not know the one of the site.
    for call in flow.calls(&format!("{HTML}.preview")) {
        let short = match flow.texts(
            call.module,
            call.owner,
            call.arguments[0],
            &mut BTreeSet::new(),
        ) {
            Ok(texts) => {
                let short = texts.iter().find(|text| !text.text.starts_with("https://"));
                short
                    .map(|text| text.place(0))
                    .map(|(module, at)| (module.to_owned(), at))
            }
            // A page and these two functions never give a whole one.
            Err(data) => {
                let made = [
                    format!("{MODULE}.address"),
                    format!("{HTML}.path"),
                    format!("{HTML}.fragment"),
                ];
                let mut made = made.iter().flat_map(|name| flow.calls(name));
                let own = made.any(|own| own.module == data.module && own.at.start == data.at);
                own.then_some((data.module, data.at))
            }
        };
        let Some((module, at)) = short else {
            continue;
        };
        let why = "Another website reads the image of html.preview, and it takes only a whole address. Write the one that the image has on the internet, as \"https://example.org/boat.png\".";
        return Err(Diagnostic::at("H008", &module, at, why));
    }
    for call in flow.calls(&format!("{MODULE}.written")) {
        let refuse = |why: String| Err(Diagnostic::at("H008", call.module, call.at.start, why));
        let texts = match flow.texts(
            call.module,
            call.owner,
            call.arguments[0],
            &mut BTreeSet::new(),
        ) {
            Ok(texts) => texts,
            Err(data) => {
                return refuse(format!(
                    "This address comes from data in {}, so nobody knows yet whether it is one. Give it to html.url, whose Result says so, and match it with case, Ok(address) and Error(_). For the name of a file that people bring, write html.path([\"uploads\", name]).",
                    place(app, &data, call.module)
                ));
            }
        };
        for text in texts {
            let address = match address(&text.text, files) {
                Ok(address) => address,
                Err(why) => {
                    let (module, at) = text.place(0);
                    let segments = split(text.text.split('#').next().unwrap_or_default());
                    let page = app.pages.as_ref().zip(segments);
                    let page = page.and_then(|(site, all)| named(app, site, module, &all)?.1);
                    let why = page.map_or(why, |page| {
                        format!(
                            "{} is the address of a page. Write the page itself in its place, {page}.",
                            aiv_transition::form::quote(&text.text)
                        )
                    });
                    return Err(Diagnostic::at("H008", module, at, why));
                }
            };
            if let Some((name, id)) = address {
                let place = (name.to_owned(), id.to_owned());
                found.insert(text.text, place);
            }
        }
    }
    // Nobody would see why the host keeps a browser from an image of another site.
    for call in ["img", "icon"].iter().flat_map(|name| flow.calls(&format!("{HTML}.{name}"))) {
        let texts = flow.texts(call.module, call.owner, call.arguments[0], &mut BTreeSet::new());
        for text in texts.into_iter().flatten() {
            if let Some(why) = app.pages.as_ref().and_then(|site| site.unlisted(&text.text)) {
                let (module, at) = text.place(0);
                return Err(Diagnostic::at("H008", module, at, why));
            }
        }
    }
    // A stylesheet of somebody else could change what a page says, so a host lets no browser
    // load one. Nobody would see why the page has no style.
    for call in flow.calls(&format!("{HTML}.stylesheet")) {
        let texts = flow.texts(call.module, call.owner, call.arguments[0], &mut BTreeSet::new());
        for text in texts.into_iter().flatten() {
            if !text.text.starts_with('/') {
                let (module, at) = text.place(0);
                let shown = aiv_transition::form::quote(&text.text).to_string();
                let why = format!(
                    "{shown} is a stylesheet of another site, and a page loads only its own. Put the file in {DIR}/ and write its address, as \"/site.css\"."
                );
                return Err(Diagnostic::at("H008", module, at, why));
            }
        }
    }
    Ok(found)
}

/// Only sheets reachable from a local form need a separate version. For a
/// computed choice prepare every candidate. The renderer selects the actual one.
pub(crate) fn local_styles(app: &Checked, files: &mut Files) -> Result<(), Diagnostic> {
    if !uses_html(app) || files.read_from().1.is_empty() {
        return Ok(());
    }
    let flow = Flow::new(app);
    if flow.calls(&format!("{HTML}.local_form")).is_empty() {
        return Ok(());
    }
    let local = app.pages.as_ref().map(|site| super::reach::local_sheets(app, site));
    let sheets = files.read_from().1;
    let mut names = BTreeSet::new();
    for call in flow.calls(&format!("{HTML}.stylesheet")) {
        if local.as_ref().is_some_and(|at| !at.contains(&(call.module.to_owned(), call.at.start))) {
            continue;
        }
        let Ok(texts) = flow.texts(call.module, call.owner, call.arguments[0], &mut BTreeSet::new()) else {
            names.extend(sheets.keys().cloned());
            break;
        };
        for text in texts {
            if let Some((name, _)) = app.addresses.get(&text.text)
                && sheets.contains_key(name)
            {
                names.insert(name.clone());
            }
        }
    }
    files.prepare_local(&names)
}

/// The files that stand in a page itself. The Kit reads each of them here, so the source has to
/// name it.
pub(crate) fn drawings(app: &Checked, files: &mut Files) -> Result<(), Diagnostic> {
    if !uses_html(app) {
        return Ok(());
    }
    let flow = Flow::new(app);
    for call in flow.calls(&format!("{HTML}.inline")) {
        let texts = flow.texts(call.module, call.owner, call.arguments[0], &mut BTreeSet::new());
        let texts = texts.map_err(|data| {
            Diagnostic::at("H016", call.module, call.at.start, format!(
                "This address comes from data in {}, and html.inline takes only a file of {DIR}/ that the source names, because the Kit reads and checks the drawing before the program runs. Write \"/boat.svg\", or html.img for a file that data names.",
                place(app, &data, call.module)
            ))
        })?;
        for text in texts {
            let name = text.text.strip_prefix('/').filter(|name| files.names.contains(*name) && name.to_ascii_lowercase().ends_with(".svg"));
            let read = match name {
                Some(name) => files.draw(name),
                None => Err(format!(
                    "{} is no SVG file of {DIR}/. html.inline puts the drawing of such a file into the page, as html.inline(\"/boat.svg\", Alt(\"A boat\"), []). Write html.img for any other image.",
                    aiv_transition::form::quote(&text.text)
                )),
            };
            read.map_err(|why| {
                let (module, at) = text.place(0);
                Diagnostic::at("H016", module, at, why)
            })?;
        }
    }
    files.drawn()
}

/// The file that an address names and the place in it, or nothing if it needs neither.
fn address<'a>(text: &'a str, files: &Files) -> Result<Option<(&'a str, &'a str)>, String> {
    let shown = |text: &str| aiv_transition::form::quote(text).to_string();
    let plain = |text: &str| {
        text.chars()
            .all(|c| !c.is_ascii_control() && !"\" <>\\^`{|}".contains(c))
    };
    if let Some(id) = text.strip_prefix('#') {
        return match !id.is_empty() && plain(id) {
            true => Ok(None),
            false => Err("Write the id of an element after #, as \"#prices\".".into()),
        };
    }
    if let Some(own) = text.strip_prefix('/').filter(|own| !own.starts_with('/')) {
        let (name, id) = own.split_once('#').unwrap_or((own, ""));
        if files.names.contains(name) && plain(id) {
            return Ok(Some((name, id)));
        }
        let last = |name: &str| name.rsplit('/').next().unwrap_or_default().to_owned();
        let near: Vec<_> = files
            .names
            .iter()
            .filter(|own| last(own) == last(name))
            .collect();
        let near = match near[..] {
            [only] => format!(
                " {} has the same name at the end.",
                shown(&format!("/{only}"))
            ),
            _ => String::new(),
        };
        return Err(format!(
            "{} is no page and no file of this program.{near} Put the file at {DIR}{}, or write a value of the type Page for a page.",
            shown(text),
            shown(&format!("/{name}")).trim_matches('"')
        ));
    }
    let (scheme, rest) = text.split_once(':').unwrap_or(("", text));
    let host = |rest: &str| {
        let own = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let (name, port) = own.split_once(':').unwrap_or((own, "1"));
        let label = |label: &str| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || !c.is_ascii())
        };
        port.parse::<u16>().is_ok()
            && name.split('.').all(label)
            && (name.contains('.') || name == "localhost")
    };
    let person = |rest: &str| {
        let own = rest.split('?').next().unwrap_or_default();
        own.split(',').all(|own| {
            own.split_once('@')
                .is_some_and(|(name, at)| !name.is_empty() && host(at) && !at.contains(['/', '#']))
        })
    };
    let phone = |rest: &str| {
        let own = rest.strip_prefix('+').unwrap_or(rest);
        own.contains(|c: char| c.is_ascii_digit())
            && own
                .chars()
                .all(|c| c.is_ascii_digit() || "-.()".contains(c))
    };
    let good = plain(text)
        && match scheme {
            "https" | "http" => rest.strip_prefix("//").is_some_and(host),
            "mailto" => person(rest),
            "tel" => phone(rest),
            _ => false,
        };
    if good {
        return Ok(None);
    }
    let how = match (scheme, rest) {
        ("", rest) if files.names.contains(rest) => format!("Write \"/{rest}\" for the file."),
        ("", rest) if plain(text) && person(rest) => format!("Write \"mailto:{rest}\"."),
        ("", rest) if plain(text) && host(rest) => format!("Write \"https://{rest}\"."),
        _ => format!(
            "An address in the source starts with https://, http://, mailto: or tel:, with / for a file of {DIR}/, or with # for a place in the page."
        ),
    };
    Err(format!("{} is no address. {how}", shown(text)))
}

/// Every class that the source writes stands in a rule of a stylesheet that a page loads, and
/// such a stylesheet reads every value. The judge looks at each page by itself.
pub(crate) fn classes(app: &Checked, files: &Files) -> Result<(), Diagnostic> {
    if !uses_html(app) {
        return Ok(());
    }
    let flow = Flow::new(app);
    let calls = |name: &str| flow.calls(&format!("{HTML}.{name}")).iter();
    let values = calls("data").map(|call| (call, true));
    let calls: Vec<_> = calls("class").map(|call| (call, false)).chain(values).collect();
    if calls.is_empty() {
        return Ok(());
    }
    let looks = files.looks();
    let loaded = loaded(&flow, &looks);
    for (call, value) in calls {
        let texts = match flow.texts(
            call.module,
            call.owner,
            call.arguments[0],
            &mut BTreeSet::new(),
        ) {
            Ok(texts) => texts,
            Err(data) if value => {
                return Err(Diagnostic::at(
                    "H009",
                    call.module,
                    call.at.start,
                    format!(
                        "The name of this value comes from data in {}, so nobody can tell whether a stylesheet reads it. Write the name as a text, as in html.data(\"part\", share). The value itself can come from data.",
                        place(app, &data, call.module)
                    ),
                ));
            }
            Err(data) => {
                return Err(Diagnostic::at(
                    "H009",
                    call.module,
                    call.at.start,
                    format!(
                        "This class comes from data in {}, so nobody can tell whether a stylesheet has it. Choose it with case and write a text in each row, as in case language, \"sql\" -> \"language-sql\" and _ -> \"language\".",
                        place(app, &data, call.module)
                    ),
                ));
            }
        };
        for text in texts {
            let good = |name: &str| {
                let own = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
                !name.is_empty() && name.chars().all(own)
            };
            let mut names = text.text.split_ascii_whitespace();
            let own = |name: &&str| name.starts_with(if value { "aiv" } else { "aiv-" });
            if let Some(name) = names.find(own) {
                let (module, at) = text.place(name.as_ptr() as usize - text.text.as_ptr() as usize);
                let why = format!(
                    "The names that begin with aiv belong to the Kit. Give {} another one.",
                    aiv_transition::form::quote(name)
                );
                return Err(Diagnostic::at("H009", module, at, why));
            }
            if value && !good(&text.text) {
                let (module, at) = text.place(0);
                let why = format!(
                    "{} is no name for a value. A name has lowercase letters, digits and -, as in html.data(\"part\", share).",
                    aiv_transition::form::quote(&text.text)
                );
                return Err(Diagnostic::at("H009", module, at, why));
            }
            for name in text.text.split_ascii_whitespace() {
                let word = if value { Word::Data(name) } else { Word::Class(name) };
                if let Some(why) = looks.missing(&word, &loaded, false) {
                    let at = name.as_ptr() as usize - text.text.as_ptr() as usize;
                    let (module, at) = text.place(at);
                    return Err(Diagnostic::at("H009", module, at, why));
                }
            }
        }
    }
    Ok(())
}

/// A path of a drawing that a browser can draw. Another character ends it there, and nobody sees
/// why a part of the icon is missing.
pub(crate) fn shapes(app: &Checked) -> Result<(), Diagnostic> {
    if !uses_html(app) {
        return Ok(());
    }
    let flow = Flow::new(app);
    for call in flow.calls(&format!("{HTML}.shape")) {
        let texts = flow.texts(call.module, call.owner, call.arguments[0], &mut BTreeSet::new());
        // aiv/html checks one that comes from data.
        for text in texts.into_iter().flatten() {
            let known = |c: char| PATH.contains(c) || c.is_ascii_digit();
            let start = text.text.len() - text.text.trim_start_matches(' ').len();
            let refuse = |at: usize, why: String| {
                let (module, at) = text.byte(at);
                Err(Diagnostic::at("H009", module, at, why))
            };
            if let Some((at, other)) = text.text.char_indices().find(|(_, c)| !known(*c)) {
                let other = aiv_transition::form::quote(&other.to_string()).to_string();
                return refuse(at, format!(
                    "{other} is no character of a path, so a browser draws nothing from there on. A path has the letters M L H V C S Q T A Z in both cases, numbers, commas and spaces, as in html.shape(\"M3 9h12\")."
                ));
            }
            if !text.text[start..].starts_with(['M', 'm']) {
                return refuse(start, "This path draws nothing, because a path begins with M and the place where it starts, as in html.shape(\"M3 9h12\").".into());
            }
        }
    }
    Ok(())
}

/// What a path has beside digits. `draws` of aiv/html has the same.
const PATH: &str = "MmZzLlHhVvCcSsQqTtAaeE.,+- ";

/// The stylesheets that the program names for a page. If the address of one comes from data, it
/// can be any.
fn loaded<'a>(flow: &Flow, looks: &'a Looks) -> BTreeSet<&'a str> {
    let mut found = BTreeSet::new();
    for call in flow.calls(&format!("{HTML}.stylesheet")) {
        let Ok(texts) = flow.texts(call.module, call.owner, call.arguments[0], &mut BTreeSet::new())
        else {
            return looks.0.keys().map(String::as_str).collect();
        };
        found.extend(texts.iter().filter_map(|text| looks.named(&text.text)));
    }
    found
}
