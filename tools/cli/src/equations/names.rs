//! Names. A type or constructor is written without its module when
//! exactly one authorised module declares it. A type of a store always has it, because
//! every store has a Key and another one can come later. A value with two or more fields is
//! built and matched by field name. Both rules insert zero-width tokens only, so
//! every later pass sees the tree of a program with every module written out.
use super::{
    Diagnostic, Policy, Spanned, Token, canonical, declarations, foreign, reserved, scan, types,
};
use crate::{
    inputs, once,
    outbound::{self, Destinations},
    project::{self, Held},
    repair::{Edit, Evidence, Known, Reading},
    resources,
};
use aiv_core::{
    ast::{Definition, UntypedModule},
    parse::lexer::make_equation_tokenizer,
    type_::{error::Error, printer},
};
use aiv_transition::form::text_of;
use serde_json::json;
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

// The language declares these. No module qualifies them, so a project name that
// repeats one keeps its module.
const PRELUDE: [&str; 13] = [
    "Ok",
    "Error",
    "True",
    "False",
    "Nil",
    "Int",
    "Float",
    "String",
    "Bool",
    "List",
    "Result",
    "BitArray",
    "UtfCodepoint",
];

/// Whether the language declares this name.
#[cfg(feature = "native")]
pub(crate) fn prelude(name: &str) -> bool {
    PRELUDE.contains(&name)
}

/// Name and written type of each field that has a name.
type Fields = Vec<(String, String)>;
type Names = BTreeMap<String, Fields>;

/// For each application module, the names it writes bare and who declares them.
pub(crate) type Bare = BTreeMap<String, BTreeMap<String, String>>;

/// Public types and constructors of every module that a project authorises, and the
/// modules whose types are private.
#[derive(Default)]
pub(crate) struct Index(
    BTreeMap<String, Names>,
    BTreeMap<String, Mixed>,
    /// The module and name of each record, whose fields any equation can read.
    BTreeSet<(String, String)>,
    /// The types around one value, with the type of that value. A name with two such types
    /// that differ has none.
    BTreeMap<String, Option<String>>,
    /// The parameters of each equation, by its module and its name.
    BTreeMap<(String, String), Vec<Parameter>>,
    /// The source of the store of each kind of record of a service, and of the module with the
    /// type of its key.
    BTreeMap<String, String>,
);

/// A parameter in the head of an equation. It has no name if it is a `_`.
pub(super) struct Parameter {
    pub name: Option<String>,
    /// Where it stands, with its type.
    pub span: Range<usize>,
}

/// The name and the parameters of the equation on this line, after the pass that reads types.
fn head(module: &str, line: &[Spanned]) -> Option<(String, Vec<Parameter>)> {
    let Token::Name { name } = &line[0].1 else {
        return None;
    };
    let end = line.iter().position(|t| t.1 == Token::Equal)?;
    let (line, mut at, mut all) = (&line[..end], super::parameter_start(line), Vec::new());
    while let Some((start, token, _)) = line.get(at) {
        let name = match token {
            Token::Name { name } => Some(name.to_string()),
            Token::DiscardName { .. } => None,
            _ => return None,
        };
        at = super::parameter_end(module, line, at).ok()?;
        let span = *start as usize..line[at - 1].2 as usize;
        all.push(Parameter { name, span });
    }
    Some((name.to_string(), all))
}

/// A module with types and equations.
struct Mixed {
    types: Names,
    equations: Vec<String>,
    exports: bool,
}

impl Mixed {
    /// Nothing outside the module can use an equation that it does not export, so nothing
    /// could give or read a value of its types.
    fn explain(&self, name: &str, path: &str, module: &str) -> String {
        let equations = self.equations.join(", ");
        format!(
            "{name} belongs to {path}, because {path} also holds {equations}. Only a module without equations shares how to build its types. Move {equations} from {path} to {module}."
        )
    }
}

enum Found<'a> {
    /// This module or the language. There is no module to write.
    Here,
    One(&'a str),
    Many(Vec<&'a str>),
    Nowhere,
}

/// Whether this module is a store, whose types are always written behind its name.
fn stored(path: &str) -> bool {
    path.starts_with(resources::PREFIX) || path.starts_with(resources::KEYS)
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn declared(ast: &UntypedModule, private: bool) -> Names {
    let mut names = Names::new();
    for item in &ast.definitions {
        match &item.definition {
            // These are words of the compiler. An application can use them for its own types.
            Definition::CustomType(t)
                if ast.name == super::html::MODULE && super::html::hidden(&t.name) => {}
            // Aiv works out what these functions give, so no source names their types. Words
            // such as Done and Choice belong to the application.
            Definition::CustomType(t)
                if ast.name == super::html::MODULE
                    && super::html::SILENT.iter().any(|(name, _)| t.name == *name) => {}
            Definition::CustomType(t) if private || t.publicity.is_importable() => {
                names.entry(t.name.to_string()).or_default();
                for c in t.constructors.iter().filter(|_| private || !t.opaque) {
                    let fields = c.arguments.iter().map(|field| {
                        let mut ty = Default::default();
                        match ast.name == super::html::MODULE {
                            true => ty = super::html::field(&field.ast).into(),
                            false => field.ast.print(&mut ty),
                        }
                        Some((field.label.as_ref()?.1.to_string(), ty.to_string()))
                    });
                    let fields = fields.collect::<Option<Fields>>().unwrap_or_default();
                    names.insert(c.name.to_string(), fields);
                }
            }
            Definition::TypeAlias(t) if private || t.publicity.is_importable() => {
                names.entry(t.alias.to_string()).or_default();
            }
            _ => {}
        }
    }
    names
}

fn library<'a>(
    path: &str,
    destinations: &Destinations,
    records: &'a BTreeMap<String, String>,
) -> Option<Cow<'a, str>> {
    if let Some(source) = records.get(path) {
        return Some(source.into());
    }
    if let Some((_, source)) = project::library().find(|(name, _)| *name == path) {
        return Some(source.into());
    }
    if let Some(name) = path.strip_prefix(outbound::PREFIX) {
        return Some(outbound::source(name, destinations.get(name)?).into());
    }
    let store = |prefix: &str| {
        path.strip_prefix(prefix)
            .filter(|name| resources::valid_name(name))
    };
    store(resources::PREFIX)
        .map(resources::source)
        .or_else(|| store(once::PREFIX).map(once::source))
        .map(Cow::from)
}

/// aiv.toml authorises modules, and each name selects one of them.
impl Index {
    /// Read declarations only. A type module that does not parse fails here, before
    /// another module could report its names as unknown.
    pub(crate) fn build(
        sources: &BTreeMap<String, String>,
        policies: &BTreeMap<String, Policy>,
        destinations: &Destinations,
        records: &[resources::Record],
    ) -> Result<Self, Diagnostic> {
        let mut index = Self::default();
        let written = |name: &String| policies.get(name).is_none_or(|policy| !policy.generated);
        Held::all(|held| {
            for (name, source) in sources.iter().filter(|(name, _)| written(name)) {
                held.pass(index.read(name, source, policies.get(name)))?;
            }
            Ok(())
        })?;
        for record in records {
            index.lies(record, records)?;
            if let Some((path, source)) = index.shown(record, policies) {
                let keys = format!("{}{}", resources::KEYS, record.name);
                index.5.insert(keys, resources::KEY.into());
                index.5.insert(path, source);
            }
        }
        for path in policies.values().flat_map(|p| &p.imports) {
            // It declares no type.
            if path == crate::base::MODULE {
                index.0.entry(path.clone()).or_default();
                continue;
            }
            if path.starts_with("aiv/")
                && !index.0.contains_key(path)
                && let Some(source) = library(path, destinations, &index.5)
            {
                let ast = crate::backend::parse(path, &source)?;
                let types = declared(&ast, false);
                for item in &ast.definitions {
                    if let Definition::CustomType(t) = &item.definition
                        && matches!(t.constructors.as_slice(), [only] if only.name == t.name)
                    {
                        index.2.insert((path.clone(), t.name.to_string()));
                    }
                }
                index.0.insert(path.clone(), types);
            }
        }
        for record in records {
            index.keeps(record, sources, policies)?;
        }
        Ok(index)
    }

    /// The type of the field with the record around, before a view gets a store with it.
    fn lies(&self, record: &resources::Record, all: &[resources::Record]) -> Result<(), Diagnostic> {
        let own = |(_, name): &&(String, String)| text_of(name) == record.name;
        let Some((home, name)) = self.2.iter().find(own) else { return Ok(()) };
        let fields = self.0.get(home).and_then(|names| names.get(name)).into_iter().flatten();
        let ty = fields.filter(|(field, _)| Some(field) == record.within.as_ref()).map(|(_, ty)| ty).next();
        let kinds = || all.iter().map(|record| record.name.as_str());
        match ty.is_none_or(|ty| ty.strip_suffix(".Key").is_some_and(|kind| kinds().any(|own| own == kind))) {
            true => Ok(()),
            false => {
                let field = record.within.as_deref().unwrap_or_default();
                let others = kinds().filter(|own| *own != record.name).collect::<Vec<_>>();
                Err(resources::apart(&record.name, name, field, &others))
            }
        }
    }

    /// A record keeps no Day yet. The compiler would say so in the module of the store, which no
    /// author has written.
    fn keeps(
        &self,
        record: &resources::Record,
        sources: &BTreeMap<String, String>,
        policies: &BTreeMap<String, Policy>,
    ) -> Result<(), Diagnostic> {
        let days = |home: &String| policies.get(home).is_some_and(|own| own.imports.contains("aiv/day"));
        let own = |(home, name): &&(String, String)| text_of(name) == record.name && days(home);
        let is = |ty: &str| ty.split(|c: char| !c.is_alphanumeric()).any(|word| word == "Day");
        let Some((home, name, field, ty)) = self.2.iter().find(own).and_then(|(home, name)| {
            let mut fields = self.0.get(home)?.get(name)?.iter();
            fields.find(|(_, ty)| is(ty)).map(|(field, ty)| (home, name, field, ty))
        }) else {
            return Ok(());
        };
        // An act with the same field gets the same type.
        let own = self.0.iter().filter(|(path, _)| sources.contains_key(*path));
        let same = own.flat_map(|(_, types)| types).filter(|(other, fields)| {
            *other != name && fields.contains(&(field.clone(), ty.clone()))
        });
        let all: Vec<_> = std::iter::once(name).chain(same.map(|(name, _)| name)).cloned().collect();
        let control = if all.len() > 1 { " Its control is ui.input." } else { "" };
        let tokens = scan(home, &sources[home])?;
        let from = tokens.iter().position(|token| matches!(&token.1, Token::UpName { name: own } if own == name));
        let at = tokens[from.unwrap_or(0)..].iter().find(|token| matches!(&token.1, Token::Name { name } if name == field));
        let why = format!("{field} of {name} is a Day, and a record keeps none yet. Write {field} {} in {}, and the day as text, as in \"2026-12-31\".{control}", ty.replace("Day", "String"), all.join(" and "));
        Err(Diagnostic::at("T001", home, at.map_or(0, |token| token.0), why))
    }

    /// The store with the record of a service: its module and its source.
    fn shown(
        &self,
        record: &resources::Record,
        policies: &BTreeMap<String, Policy>,
    ) -> Option<(String, String)> {
        let own = |(_, name): &&(String, String)| text_of(name) == record.name;
        let (home, name) = self.2.iter().find(own)?;
        let mut modules = Vec::new();
        let mut place = |module: &str| {
            let at = modules.iter().position(|own| own == module);
            let at = at.unwrap_or_else(|| {
                modules.push(module.to_owned());
                modules.len() - 1
            });
            format!("m{at}")
        };
        let imports = policies.get(home).map(|policy| &policy.imports);
        let known = |module: Option<&str>, name: &str| {
            let has = |path: &&String| self.0.get(*path).is_some_and(|own| own.contains_key(name));
            let named = |path: &&String| module.is_none_or(|own| last(path) == own);
            let own = || imports.into_iter().flatten().filter(named);
            // The store of a kind that another one holds the key of has not been read yet.
            let key = module.filter(|_| name == "Key").and_then(|_| own().find(|path| stored(path)));
            if let Some(name) = key.and_then(|path| path.strip_prefix(resources::PREFIX)) {
                return Some(format!("{}{name}", resources::KEYS));
            }
            let mut all = std::iter::once(home).chain(own());
            all.find(has).cloned()
        };
        // Every name of a type with the module that declares it.
        let mut whole = |ty: &str| {
            let word = |c: char| c.is_alphanumeric() || c == '_' || c == '.' || c == '/';
            let mut out = String::new();
            let mut rest = ty;
            while let Some(start) = rest.find(word) {
                out.push_str(&rest[..start]);
                let end = rest[start..]
                    .find(|c| !word(c))
                    .map_or(rest.len(), |end| start + end);
                let whole = &rest[start..end];
                let (module, bare) = whole.rsplit_once('.').map_or((None, whole), |(own, bare)| (Some(own), bare));
                match known(module, bare).filter(|_| !PRELUDE.contains(&bare)) {
                    Some(module) => out.push_str(&format!("{}.{bare}", place(&module))),
                    None => out.push_str(bare),
                }
                rest = &rest[end..];
            }
            out + rest
        };
        let fields = self.0.get(home)?.get(name)?;
        let fields: Fields = fields
            .iter()
            .map(|(field, ty)| (field.clone(), whole(ty)))
            .collect();
        let path = format!("{}{}", resources::PREFIX, record.name);
        Some((path, record.source(&fields, &modules)))
    }

    /// The source of the store with this name.
    pub(crate) fn store(&self, name: &str) -> String {
        let own = self.5.get(&format!("{}{name}", resources::PREFIX));
        own.cloned().unwrap_or_else(|| resources::source(name))
    }

    /// The modules with the type of the key of each kind of record, with their source.
    pub(crate) fn keys(&self) -> impl Iterator<Item = (&String, &String)> {
        self.5.iter().filter(|(path, _)| path.starts_with(resources::KEYS))
    }

    /// The source of this store, if the service has the kind.
    pub(super) fn kept(&self, path: &str) -> Option<&str> {
        self.5.get(path).map(String::as_str)
    }

    /// The declarations of one module.
    fn read(
        &mut self,
        name: &str,
        source: &str,
        policy: Option<&Policy>,
    ) -> Result<(), Diagnostic> {
        let mut tokens = scan(name, source)?;
        foreign::unneeded(name, source, &tokens)?;
        reserved::free(source, &mut tokens);
        let lowered = types::lower(name, source, &tokens)?;
        let lines = declarations(source, &lowered.tokens);
        let own = variants(source, &lines);
        self.2
            .extend(records(&lines).map(|record| (name.to_owned(), record)));
        for (own, inner) in lines.iter().filter_map(|line| around(source, line)) {
            let known = self.3.entry(own).or_insert_with(|| Some(inner.clone()));
            if known.as_ref() != Some(&inner) {
                *known = None;
            }
        }
        for (own, all) in lines.iter().filter_map(|line| head(name, line)) {
            self.4.insert((name.to_owned(), own), all);
        }
        if lowered.data {
            canonical::surface(name, source, &tokens, true, false)?;
            self.0.insert(name.to_owned(), own);
        } else {
            let equations = lines.iter().filter_map(|line| match &line[0].1 {
                Token::Name { name } => Some(name.to_string()),
                _ => None,
            });
            let mixed = Mixed {
                types: own,
                equations: equations.collect(),
                exports: policy.is_some_and(|policy| !policy.exports.is_empty()),
            };
            if mixed.exports {
                // Another module can name these types. It knows no way to build one.
                let types = lines.iter().filter_map(|line| declared_type(line));
                let types = types.map(|name| (name, Fields::new())).collect();
                self.0.insert(name.to_owned(), types);
            }
            self.1.insert(name.to_owned(), mixed);
        }
        Ok(())
    }

    /// A query that reads some fields gets a record of them in domain, unless the
    /// program declares one. Its author names it on the first parameter of the
    /// operation, or in [inputs].
    pub(crate) fn view(
        &mut self,
        module: &str,
        source: &str,
        function: &str,
        selection: &[String],
        inputs: Option<&inputs::ModuleInputs>,
    ) -> Result<(), Diagnostic> {
        let tokens = scan(module, source)?;
        let lines = declarations(source, &tokens);
        let written = lines
            .iter()
            .find(|line| matches!(&line[0].1, Token::Name { name } if name == function))
            .and_then(|line| {
                let mut header = line
                    .iter()
                    .skip(super::parameter_start(line))
                    .take_while(|t| t.1 != Token::Equal);
                header.find_map(|t| match &t.1 {
                    Token::UpName { name } => Some(name.as_str()),
                    _ => None,
                })
            });
        let approved = || Some(inputs?.get(function)?.first()?.ty.as_str());
        let Some(view) = written.or_else(approved) else {
            return Ok(());
        };
        let mixed = self.1.values().any(|own| own.types.contains_key(view));
        if mixed || self.0.values().any(|names| names.contains_key(view)) {
            return Ok(());
        }
        let Some(names) = self.0.get_mut("domain") else {
            return Ok(());
        };
        let fields: Fields = selection
            .iter()
            .map(|label| {
                let known = names.values().flatten().find(|(name, _)| name == label);
                (
                    label.clone(),
                    known.map_or("_".into(), |(_, ty)| ty.clone()),
                )
            })
            .collect();
        names.insert(view.into(), fields);
        self.2.insert(("domain".into(), view.into()));
        Ok(())
    }

    /// The records that have all of these fields, spelled as `module` writes them.
    pub(super) fn owners(
        &self,
        module: &str,
        policy: &Policy,
        fields: &BTreeSet<String>,
    ) -> Vec<String> {
        let empty = Names::new();
        let own = self.1.get(module).map_or(&empty, |mixed| &mixed.types);
        let has = |path: &str, names: &Names| -> Vec<String> {
            let all = |known: &Fields| {
                fields
                    .iter()
                    .all(|f| known.iter().any(|(name, _)| name == f))
            };
            let record = |name: &String| self.2.contains(&(path.to_owned(), name.clone()));
            let found = names
                .iter()
                .filter(|(name, known)| all(known) && record(name));
            found.map(|(name, _)| name.clone()).collect()
        };
        let mut found = has(module, own);
        for path in &policy.imports {
            for name in self
                .0
                .get(path)
                .map(|names| has(path, names))
                .unwrap_or_default()
            {
                match self.find(policy, own, &name) {
                    Found::Many(_) => found.push(format!("{}.{name}", last(path))),
                    Found::One(_) if stored(path) => found.push(format!("{}.{name}", last(path))),
                    Found::One(_) => found.push(name),
                    _ => {}
                }
            }
        }
        found
    }

    /// The module of the equation that a source calls so, and its parameters.
    pub(super) fn parameters<'a>(
        &'a self,
        module: &'a str,
        policy: &'a Policy,
        from: Option<&str>,
        name: &str,
    ) -> Option<(&'a str, &'a [Parameter])> {
        let home = match from {
            None => module,
            Some(from) => policy.imports.iter().find(|path| last(path) == from)?,
        };
        let own = self.4.get(&(home.to_owned(), name.to_owned()))?;
        Some((home, own))
    }

    /// The type of the one value that this type of the project holds.
    pub(super) fn around(&self, ty: &str) -> Option<&str> {
        self.3.get(last_word(ty))?.as_deref()
    }

    /// The fields of a constructor that a module writes, after the pass that puts each name
    /// behind its module.
    pub(super) fn fields(
        &self,
        module: &str,
        policy: &Policy,
        aliases: &BTreeMap<String, (String, u32)>,
        from: Option<&str>,
        name: &str,
    ) -> Option<&Fields> {
        let Some(from) = from else {
            return self.1.get(module)?.types.get(name);
        };
        let named = |path: &&String| match aliases.get(*path) {
            Some((alias, _)) => alias == from,
            None => last(path) == from,
        };
        let mut paths = policy.imports.iter().filter(named);
        paths.find_map(|path| self.0.get(path)?.get(name))
    }

    /// The type module of the project that declares this name.
    pub(super) fn elsewhere(&self, name: &str) -> Option<&str> {
        let declares = |names: &Names| names.contains_key(name);
        let own = self.0.iter().filter(|(path, _)| !path.starts_with("aiv/"));
        own.into_iter()
            .find(|(_, names)| declares(names))
            .map(|(path, _)| path.as_str())
    }

    fn find<'a>(&self, policy: &'a Policy, own: &Names, name: &str) -> Found<'a> {
        if own.contains_key(name) || PRELUDE.contains(&name) {
            return Found::Here;
        }
        let declares = |path: &&str| self.0.get(*path).is_some_and(|n| n.contains_key(name));
        let paths = policy.imports.iter().map(String::as_str).filter(declares);
        // The name alone means a type of a store only if it can mean nothing else.
        let (stores, paths): (Vec<_>, Vec<_>) = paths.partition(|path| stored(path));
        // A type that belongs to its module can be a helper. It hides no shared one.
        let own = |path: &&str| self.1.contains_key(*path);
        let (owned, shared): (Vec<_>, Vec<_>) = paths.into_iter().partition(own);
        let known = [shared, owned, stores];
        let mut paths = known
            .into_iter()
            .find(|all| !all.is_empty())
            .unwrap_or_default();
        match paths.len() {
            0 => Found::Nowhere,
            1 => Found::One(paths.remove(0)),
            _ => Found::Many(paths),
        }
    }

    /// A name as a module writes it that imports only these and declares none itself.
    pub(crate) fn spelled(&self, policy: &Policy, path: &str, name: &str) -> String {
        match self.find(policy, &Names::new(), name) {
            Found::One(owner) if owner == path && !stored(path) => name.into(),
            _ => format!("{}.{name}", last(path)),
        }
    }

    /// The spellings that diagnostics, cards and generated bodies must use.
    pub(crate) fn bare(
        &self,
        parsed: &BTreeMap<String, UntypedModule>,
        policies: &BTreeMap<String, Policy>,
    ) -> Bare {
        let mut bare = Bare::new();
        for (module, ast) in parsed {
            let Some(policy) = policies.get(module) else {
                continue;
            };
            let own = declared(ast, true);
            let names = policy.imports.iter().filter_map(|path| self.0.get(path));
            let names: BTreeSet<_> = names.flat_map(BTreeMap::keys).collect();
            let found = names
                .into_iter()
                .filter_map(|name| match self.find(policy, &own, name) {
                    Found::One(path) if !stored(path) => Some((name.clone(), path.to_owned())),
                    _ => None,
                });
            bare.insert(module.clone(), found.collect());
        }
        bare
    }
}

/// A name in a command argument that a source would write bare.
pub(crate) fn redundant(bare: &Bare, module: &str, text: &str) -> Option<String> {
    let bare = bare.get(module)?;
    let tokens: Vec<_> = make_equation_tokenizer(text).flatten().collect();
    tokens.windows(3).find_map(|window| match window {
        [
            (_, Token::Name { name: q }, _),
            (_, Token::Dot, _),
            (_, Token::UpName { name }, _),
        ] if bare.get(name.as_str()).is_some_and(|p| last(p) == q) => Some(name.to_string()),
        _ => None,
    })
}

/// The words an author of `module` would write for a checked name.
pub(crate) fn written(bare: &Bare, module: &str, path: &str, name: &str) -> String {
    let known = bare.get(module).and_then(|bare| bare.get(name));
    if module == path || known.is_some_and(|owner| owner == path) {
        return name.into();
    }
    format!("{}.{name}", last(path))
}

/// Teach the type printer the same spellings.
pub(crate) fn print(names: &mut printer::Names, bare: &BTreeMap<String, String>) {
    for (name, path) in bare {
        names.named_type_in_scope(path.into(), name.into(), name.into());
        names.named_constructor_in_scope(path.into(), name.into(), name.into());
    }
}

/// Rewrite text that the core printed, such as a missing pattern or a declared type,
/// to the spelling that the parser accepts.
pub(crate) fn respell(text: &str, bare: &BTreeMap<String, String>) -> String {
    use Token::{Colon, Comma, Dot, Name, RightParen, UpName};
    let Ok(tokens) = make_equation_tokenizer(text).collect::<Result<Vec<_>, _>>() else {
        return text.into();
    };
    let mut cuts: Vec<Range<usize>> = Vec::new();
    for (i, (at, token, _)) in tokens.iter().enumerate() {
        match (token, &tokens[i + 1..]) {
            (Name { name: q }, [(_, Dot, _), (up, UpName { name }, _), ..])
                if bare.get(name.as_str()).is_some_and(|p| last(p) == q) =>
            {
                cuts.push(*at as usize..*up as usize);
            }
            // The core prints an unnamed value as `label:`. A bare variable says the same.
            (Name { .. }, [(colon, Colon, after), (_, Comma | RightParen, _), ..]) => {
                cuts.push(*colon as usize..*after as usize);
            }
            _ => {}
        }
    }
    let mut next = text.to_owned();
    for cut in cuts.into_iter().rev() {
        next.replace_range(cut, "");
    }
    next
}

/// Missing patterns are printed during inference, before `print` can name them.
pub(crate) fn respell_patterns(error: &mut Error, bare: &BTreeMap<String, String>) {
    if let Error::InexhaustiveCaseExpression { missing, .. }
    | Error::InexhaustiveLetAssignment { missing, .. } = error
    {
        for text in missing {
            *text = respell(text, bare).into();
        }
    }
}

/// Argument ranges of the call that opens at `open`, or nothing if it never closes.
pub(super) fn arguments(tokens: &[Spanned], open: usize) -> Option<Vec<Range<usize>>> {
    use Token::*;
    if !matches!(tokens.get(open), Some((_, LeftParen, _))) {
        return None;
    }
    let mut depth = 0usize;
    let mut start = open + 1;
    let mut found = Vec::new();
    for (i, (_, token, _)) in tokens.iter().enumerate().skip(open) {
        match token {
            LeftParen | LeftBrace | LeftSquare | LtLt => depth += 1,
            RightParen | RightBrace | RightSquare | GtGt => {
                depth -= 1;
                if depth == 0 {
                    if start < i {
                        found.push(start..i);
                    }
                    return Some(found);
                }
            }
            Comma if depth == 1 => {
                found.push(start..i);
                start = i + 1;
            }
            _ => {}
        }
    }
    None
}

fn ungroup(mut tokens: &[Spanned]) -> &[Spanned] {
    while let [
        (_, Token::LeftParen, _),
        inner @ ..,
        (_, Token::RightParen, _),
    ] = tokens
    {
        tokens = inner;
    }
    tokens
}

fn form(name: &str, fields: &Fields) -> String {
    let fields: Vec<_> = fields.iter().map(|(n, ty)| format!("{n} {ty}")).collect();
    format!("{name}({})", fields.join(", "))
}

/// The types that declare one constructor with their own name.
fn records<'a>(lines: &'a [&[Spanned]]) -> impl Iterator<Item = String> + 'a {
    use Token::*;
    lines.iter().filter_map(|line| {
        let open = line.iter().position(|t| t.1 == LeftBrace)?;
        let start = line.iter().position(|t| t.1 == Type)?;
        let (Some((_, UpName { name }, _)), [(_, UpName { name: only }, _), rest @ ..]) =
            (line.get(start + 1), &line[open + 1..])
        else {
            return None;
        };
        let end = arguments(line, open + 2)?.last()?.end + 1;
        let alone = line.get(end).is_some_and(|t| t.1 == RightBrace);
        (name == only && alone && !rest.is_empty()).then(|| name.to_string())
    })
}

/// A type with one constructor around one value, and the type of that value.
fn around(source: &str, line: &[Spanned]) -> Option<(String, String)> {
    use Token::*;
    let name = declared_type(line)?;
    let open = line.iter().position(|t| t.1 == LeftBrace)?;
    let args = arguments(line, open + 2).filter(|_| matches!(line[open + 1].1, UpName { .. }))?;
    let [only] = &args[..] else { return None };
    let alone = line.get(only.end + 1).is_some_and(|t| t.1 == RightBrace);
    let own = match &line[only.clone()] {
        [(_, Name { .. }, _), (_, Colon, _), own @ ..] => own,
        own => own,
    };
    let ty = source.get(own.first()?.0 as usize..own.last()?.2 as usize)?;
    alone.then(|| (name, ty.to_owned()))
}

fn last_word(ty: &str) -> &str {
    ty.rsplit('.').next().unwrap_or(ty)
}

/// The name of the type that a line declares.
fn declared_type(line: &[Spanned]) -> Option<String> {
    let start = line.iter().position(|t| t.1 == Token::Type)?;
    match line.get(start + 1) {
        Some((_, Token::UpName { name }, _)) if start < 2 => Some(name.to_string()),
        _ => None,
    }
}

/// The types that these lines declare, after the pass that reads declarations.
fn variants(source: &str, lines: &[&[Spanned]]) -> Names {
    use Token::*;
    let mut own = Names::new();
    for whole in lines {
        let line = match whole {
            [(_, Pub, _), line @ ..] => line,
            line => line,
        };
        let [(_, Type, _), (_, UpName { name }, _), rest @ ..] = line else {
            continue;
        };
        own.entry(name.to_string()).or_default();
        let mut i = 0;
        while i < rest.len() {
            let UpName { name } = &rest[i].1 else {
                i += 1;
                continue;
            };
            let args = arguments(rest, i + 1).unwrap_or_default();
            i = args.last().map_or(i + 1, |arg| arg.end);
            let fields = args.iter().filter_map(|arg| match &rest[arg.clone()] {
                [(_, Name { name }, _), (_, Colon, _), first, ..] => {
                    let ty = &source[first.0 as usize..rest[arg.end - 1].2 as usize];
                    Some((name.to_string(), ty.to_owned()))
                }
                _ => None,
            });
            let fields = fields.collect();
            own.insert(name.to_string(), fields);
        }
    }
    own
}

#[derive(Clone, Copy, PartialEq)]
enum Place {
    Type,
    Effect,
    Value,
}

/// Headers and variant declarations hold types, and a header also holds effects.
/// Everything after the first '=' of an equation is a value or a pattern.
fn places(tokens: &[Spanned], lines: &[&[Spanned]]) -> Vec<Place> {
    let mut places = vec![Place::Value; tokens.len()];
    let mut i = 0;
    for line in lines {
        while !std::ptr::eq(&tokens[i], &line[0]) {
            i += 1;
        }
        let end = if matches!(line[0].1, Token::Pub | Token::Type) {
            line.len()
        } else {
            let equal = line.iter().position(|t| t.1 == Token::Equal);
            equal.unwrap_or(line.len())
        };
        places[i..i + end].fill(Place::Type);
        if matches!(line[0].1, Token::Name { .. }) {
            places[i + 1..i + super::parameter_start(line)].fill(Place::Effect);
        }
        i += line.len();
    }
    places
}

/// One refused spelling. `edit` rewrites it without a decision. `owners` lists the
/// modules between which only the author can choose, and `readings` the values.
#[derive(Default)]
struct Issue {
    code: &'static str,
    at: u32,
    message: String,
    edit: Option<Cut>,
    owners: Vec<String>,
    readings: Option<Readings>,
}

type Cut = (Range<usize>, String);

/// The rewrites that let each bare name mean the field of that name, and the ones that let
/// it mean the field at its place.
pub(super) struct Readings {
    fields: Vec<Cut>,
    places: Vec<Cut>,
}

/// What stands in front of a constructor.
#[derive(Clone, PartialEq)]
pub(super) enum Module {
    None,
    /// It is needed, because two modules declare the name.
    Stays,
    /// It has to go, and it shows that the author wrote another syntax.
    Goes(Range<usize>),
    /// Nothing, but the declaration shows that the author wrote another syntax.
    Declared,
}

pub(super) struct Lowered {
    pub tokens: Vec<Spanned>,
    /// Modules whose last segment is shared, with the alias their import needs.
    pub aliases: BTreeMap<String, (String, u32)>,
}

pub(super) fn lower(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    index: &Index,
    policy: &Policy,
    types_only: bool,
) -> Result<Lowered, Diagnostic> {
    use Token::{Dot, Name, NewLine, UpName};
    let mut places = vec![Place::Type; tokens.len()];
    let own = if types_only {
        index.0.get(module).cloned().unwrap_or_default()
    } else {
        let lines = declarations(source, tokens);
        places = self::places(tokens, &lines);
        variants(source, &lines)
    };
    let shared = |path: &str| {
        let same = |other: &&String| last(other) == last(path);
        policy.imports.iter().filter(same).count() > 1
    };
    let mut aliases = BTreeMap::new();
    let mut before: BTreeMap<usize, [Spanned; 2]> = BTreeMap::new();
    let mut issues = Vec::new();
    let mut twice = BTreeSet::new();
    // The module whose equations keep this constructor. Inference knows which ones to call.
    let owned = |name: &str, at: u32, qualifier: Option<&str>, issues: &mut Vec<Issue>| {
        let mixed = policy.imports.iter().find_map(|path| {
            let own = index.1.get(path)?;
            let named = qualifier.is_none_or(|q| last(path) == q);
            (named && own.types.contains_key(name)).then_some((path, own))
        });
        let (path, own) = mixed?;
        if own.exports {
            return Some(path.clone());
        }
        issues.push(Issue {
            code: "P008",
            at,
            message: own.explain(name, path, module),
            ..Issue::default()
        });
        None
    };
    for (i, (at, token, _)) in tokens.iter().enumerate() {
        let UpName { name } = token else { continue };
        if places[i] == Place::Effect {
            continue;
        }
        let mut prior = tokens[..i].iter().rev().filter(|t| t.1 != NewLine);
        let qualifier = match (prior.next(), prior.next()) {
            (Some((_, Dot, _)), Some((start, Name { name }, _))) => Some((*start, name.as_str())),
            (Some((_, Dot, _)), _) => continue,
            _ => None,
        };
        let found = index.find(policy, &own, name);
        let owner = match (qualifier, found) {
            (Some((start, q)), Found::One(path))
                if last(path) == q
                    && !stored(path)
                    && !(places[i] == Place::Value && index.1.contains_key(path)) =>
            {
                issues.push(Issue {
                    code: "P008",
                    at: start,
                    message: format!(
                        "{path} is the only authorised module that declares {name}, so {name} needs no module."
                    ),
                    edit: Some((start as usize..*at as usize, String::new())),
                    ..Issue::default()
                });
                Some(path)
            }
            (Some((_, q)), _) => {
                let declares = |p: &&String| {
                    last(p) == q
                        && index
                            .0
                            .get(*p)
                            .is_some_and(|n| n.contains_key(name.as_str()))
                };
                let Some(path) = policy.imports.iter().find(declares) else {
                    let _ = owned(name, *at, Some(q), &mut issues);
                    continue;
                };
                Some(path.as_str())
            }
            (None, Found::Here) => {
                let declares = |path: &&String| {
                    let names = index.0.get(*path);
                    names.is_some_and(|names| names.contains_key(name.as_str()))
                };
                let shared = |path: &&String| {
                    !index.1.contains_key(*path) && !stored(path) && declares(path)
                };
                // Nothing qualifies a name of this module, so its use could mean either.
                if own.contains_key(name.as_str())
                    && !PRELUDE.contains(&name.as_str())
                    && let Some(path) = policy.imports.iter().find(shared)
                    && twice.insert(name.as_str())
                {
                    issues.push(Issue {
                        code: "P008",
                        at: *at,
                        message: format!(
                            "{name} is declared here and in {path}, so {name} alone has two meanings. Rename this one, or omit it and use the one of {path}."
                        ),
                        ..Issue::default()
                    });
                }
                None
            }
            (None, Found::One(path)) if stored(path) => {
                let long = format!("{}.", last(path));
                issues.push(Issue {
                    code: "P008",
                    at: *at,
                    message: format!("{name} is a type of {path}. Write {long}{name}."),
                    edit: Some((*at as usize..*at as usize, long)),
                    ..Issue::default()
                });
                continue;
            }
            (None, Found::One(path)) => {
                let alias = if shared(path) {
                    let alias = path.replace('/', "_");
                    aliases
                        .entry(path.to_owned())
                        .or_insert((alias.clone(), *at));
                    alias
                } else {
                    last(path).to_owned()
                };
                let alias = Name { name: alias.into() };
                before.insert(i, [(*at, alias, *at), (*at, Dot, *at)]);
                Some(path)
            }
            (None, Found::Many(paths)) => {
                let written: Vec<_> = paths
                    .iter()
                    .map(|p| format!("{}.{name}", last(p)))
                    .collect();
                let unique: BTreeSet<_> = written.iter().collect();
                let repair = if unique.len() == paths.len() {
                    format!("Write {}.", written.join(" or "))
                } else {
                    "They share a last segment, so no spelling tells them apart. Rename one module."
                        .into()
                };
                issues.push(Issue {
                    code: "P008",
                    at: *at,
                    message: format!("{} declare {name}. {repair}", paths.join(" and ")),
                    owners: paths.into_iter().map(str::to_owned).collect(),
                    ..Issue::default()
                });
                continue;
            }
            (None, Found::Nowhere) => {
                // An author reads this name in a message. It means the type of aiv/html only
                // if the program has none.
                let html = super::html::MODULE;
                let read = policy.imports.contains(html) && places[i] == Place::Type;
                let known = |(own, words): &(&str, &str)| own == words && name == own;
                let read = read && super::html::SILENT.iter().any(known);
                let own = match read {
                    true => Some(html.to_owned()),
                    false => owned(name, *at, None, &mut issues),
                };
                if let Some(path) = own {
                    let alias = Name {
                        name: last(&path).into(),
                    };
                    before.insert(i, [(*at, alias, *at), (*at, Dot, *at)]);
                }
                continue;
            }
        };
        let fields = match owner {
            Some(path) => index.0[path].get(name.as_str()),
            None => own.get(name.as_str()),
        };
        match fields.map(Vec::as_slice) {
            Some([(field, _)]) if places[i] == Place::Value => {
                let args = arguments(tokens, i + 1).unwrap_or_default();
                let Some(
                    [
                        (start, Name { name: label }, _),
                        (_, Token::Colon, _),
                        (value, ..),
                        ..,
                    ],
                ) = args.first().map(|arg| &tokens[arg.clone()])
                else {
                    continue;
                };
                if label == field {
                    issues.push(Issue {
                        code: "P009",
                        at: *start,
                        message: format!("The only field of {name} needs no name."),
                        edit: Some((*start as usize..*value as usize, String::new())),
                        ..Issue::default()
                    });
                }
            }
            Some([_, _, ..]) if places[i] == Place::Value => {
                let fields = fields.expect("two fields");
                // The module that this name does without, or the one that it needs.
                let start = qualifier.map(|(start, _)| start);
                let needless = start.filter(|start| {
                    issues
                        .iter()
                        .any(|issue| issue.edit.is_some() && issue.at == *start)
                });
                let module = match (needless, start) {
                    (Some(start), _) => Module::Goes(start as usize..*at as usize),
                    // Aiv asks for this one, so it says nothing about the author.
                    (None, Some(_)) if owner.is_some_and(stored) => Module::None,
                    (None, Some(_)) => Module::Stays,
                    (None, None) => Module::None,
                };
                if let Some(readings) = readings(source, tokens, i, fields, &module) {
                    issues.push(Issue {
                        code: "P009",
                        at: *at,
                        message: two_readings(name, fields),
                        readings: Some(readings),
                        ..Issue::default()
                    });
                    continue;
                }
                let labelled = module == Module::Stays;
                by_name(
                    source,
                    tokens,
                    i,
                    name,
                    fields,
                    labelled,
                    &mut before,
                    &mut issues,
                );
            }
            _ => {}
        }
    }
    issues.sort_by_key(|issue| issue.at);
    if !issues.is_empty() {
        return Err(refuse(module, source, &issues));
    }
    let mut out = Vec::with_capacity(tokens.len() + 2 * before.len());
    for (i, token) in tokens.iter().enumerate() {
        out.extend(before.remove(&i).into_iter().flatten());
        out.push(token.clone());
    }
    Ok(Lowered {
        tokens: out,
        aliases,
    })
}

pub(super) fn two_readings(name: &str, fields: &Fields) -> String {
    format!("These values of {} have two readings.", form(name, fields))
}

/// `Move(to, from)` can mean the fields of these names or the fields at these places. The
/// second reading fits if every value has a place of its own, and its author can have meant
/// it if something says so: a module in front, a `_` in a place, or a value for every field.
pub(super) fn readings(
    source: &str,
    tokens: &[Spanned],
    i: usize,
    fields: &Fields,
    module: &Module,
) -> Option<Readings> {
    use Token::{Colon, DiscardName, DotDot, Name};
    enum Value<'a> {
        Bare(&'a str),
        Skip,
        Labelled(&'a str),
        Open,
    }
    let args = arguments(tokens, i + 1)?;
    let has = |label: &str| fields.iter().any(|(field, _)| field == label);
    let values: Option<Vec<_>> = args
        .iter()
        .map(|arg| match &tokens[arg.clone()] {
            [(_, Name { name }, _)] if has(name) => Some(Value::Bare(name)),
            [(_, DiscardName { .. }, _)] => Some(Value::Skip),
            [(_, DotDot, _)] => Some(Value::Open),
            [(_, Name { name }, _), (_, Colon, _), _, ..] if has(name) => {
                Some(Value::Labelled(name))
            }
            _ => None,
        })
        .collect();
    let values = values?;
    // The field that each value without a label would take by its place.
    let place = |k: usize| fields.get(k).map(|(field, _)| field.as_str());
    let mut taken = BTreeSet::new();
    let (mut moved, mut skipped, mut open) = (false, false, false);
    for (k, value) in values.iter().enumerate() {
        let field = match value {
            Value::Bare(name) => {
                moved |= place(k) != Some(name);
                place(k)?
            }
            Value::Skip => {
                skipped = true;
                place(k)?
            }
            Value::Labelled(name) => name,
            Value::Open => {
                open = true;
                continue;
            }
        };
        if !taken.insert(field) {
            return None;
        }
    }
    let named: Vec<_> = values
        .iter()
        .filter_map(|value| match value {
            Value::Bare(name) | Value::Labelled(name) => Some(*name),
            _ => None,
        })
        .collect();
    // Without a value for each field, or `..`, neither reading is a program.
    let full = open || values.len() == fields.len();
    let whole = !open && !skipped;
    let twice = named.iter().collect::<BTreeSet<_>>().len() < named.len();
    if !moved || twice || !full || *module == Module::None && !skipped && !whole {
        return None;
    }
    let text =
        |arg: &Range<usize>| &source[tokens[arg.start].0 as usize..tokens[arg.end - 1].2 as usize];
    let inside = tokens[args[0].start].0 as usize..tokens[args[args.len() - 1].end - 1].2 as usize;
    let between = match args.get(1) {
        Some(next) => &source[tokens[args[0].end - 1].2 as usize..tokens[next.start].0 as usize],
        None => ", ",
    };
    let finish = |mut parts: Vec<String>| {
        if !whole {
            parts.push("..".into());
        }
        let mut cuts = vec![(inside.clone(), parts.join(between))];
        if let Module::Goes(module) = module {
            cuts.push((module.clone(), String::new()));
        }
        cuts
    };
    // A module that stays in front keeps the question open, so a label answers it. Where the
    // label says nothing, P009 takes it away again.
    let stays = *module == Module::Stays;
    let kept = || values.iter().zip(&args);
    let mut by_field: Vec<(usize, String)> = kept()
        .filter_map(|(value, arg)| {
            let (name, text) = match value {
                Value::Bare(name) if stays && !whole => (name, format!("{name}: {name}")),
                Value::Bare(name) | Value::Labelled(name) => (name, text(arg).to_owned()),
                _ => return None,
            };
            let at = fields.iter().position(|(field, _)| field == name)?;
            Some((at, text))
        })
        .collect();
    if whole {
        by_field.sort_by_key(|(at, _)| *at);
    }
    let by_place = kept()
        .enumerate()
        .filter_map(|(k, (value, arg))| match value {
            Value::Bare(name) if place(k) == Some(name) && !(stays && !whole) => {
                Some(text(arg).to_owned())
            }
            Value::Bare(name) => Some(format!("{}: {name}", place(k)?)),
            Value::Labelled(_) => Some(text(arg).to_owned()),
            _ => None,
        });
    Some(Readings {
        fields: finish(by_field.into_iter().map(|(_, text)| text).collect()),
        places: finish(by_place.collect()),
    })
}

/// A swap of two values must not compile, so position never carries meaning. After a
/// module that stays, a label can repeat its name to say that the field is meant.
#[allow(clippy::too_many_arguments)]
fn by_name(
    source: &str,
    tokens: &[Spanned],
    i: usize,
    name: &str,
    fields: &Fields,
    labelled: bool,
    before: &mut BTreeMap<usize, [Spanned; 2]>,
    issues: &mut Vec<Issue>,
) {
    use Token::{Colon, DiscardName, DotDot, LeftParen, Name};
    let known = |label: &str| fields.iter().any(|(field, _)| field == label);
    let mut refuse = |at: u32, why: String, edit: Option<(Range<usize>, String)>| {
        issues.push(Issue {
            code: "P009",
            at,
            message: if edit.is_some() {
                why
            } else {
                format!("Write each field of {} by name. {why}", form(name, fields))
            },
            edit,
            ..Issue::default()
        });
    };
    let Some(args) = arguments(tokens, i + 1) else {
        // An unclosed call belongs to the parser.
        if !matches!(tokens.get(i + 1), Some((_, LeftParen, _))) {
            refuse(tokens[i].0, format!("{name} alone is not a value."), None);
        }
        return;
    };
    // An underscore says that a field does not matter. So does `..`, once for all.
    let skipped = |range: &Range<usize>| {
        matches!(
            &tokens[range.clone()],
            [(_, DiscardName { .. }, _)]
                | [
                    (_, Name { .. }, _),
                    (_, Colon, _),
                    (_, DiscardName { .. }, _)
                ]
        )
    };
    let open = args.iter().any(|arg| tokens[arg.start].1 == DotDot);
    // Without the underscores nobody could tell which field a bare value meant.
    let placed = args.iter().any(|arg| match &tokens[arg.clone()] {
        [(_, Name { name }, _)] => !known(name),
        [(_, Name { .. } | DiscardName { .. }, _), (_, Colon, _), ..] => false,
        [(_, DotDot | DiscardName { .. }, _), ..] => false,
        _ => true,
    });
    let skips = !placed && args.iter().any(skipped);
    let start = |arg: &Range<usize>| tokens[arg.start].0 as usize;
    for (k, arg) in args
        .iter()
        .enumerate()
        .filter(|(_, arg)| skips && skipped(arg))
    {
        let end = tokens[arg.end - 1].2 as usize;
        let change = match args.get(k + 1) {
            Some(next) => (start(arg)..start(next), String::new()),
            None => (start(arg)..end, "..".to_owned()),
        };
        refuse(
            start(arg) as u32,
            "End a pattern with .. to skip fields.".into(),
            Some(change),
        );
    }
    if let Some(last) = args.last().filter(|last| skips && !open && !skipped(last)) {
        let end = tokens[last.end - 1].2 as usize;
        let why = "End a pattern with .. to skip fields.";
        refuse(end as u32, why.into(), Some((end..end, ", ..".into())));
    }
    let at_home = |field: &str, k: usize| fields.get(k).is_some_and(|(own, _)| own == field);
    // Without the underscores a name stands in another place. A module that stays in front
    // would then ask which field it means, so say it here.
    for (k, arg) in args.iter().enumerate().filter(|_| labelled && skips) {
        let place = args[..k].iter().filter(|arg| !skipped(arg)).count();
        if let [(at, Name { name }, end)] = &tokens[arg.clone()]
            && known(name)
            && !at_home(name, place)
        {
            let why = "After a module, a name that leaves its place names its field.";
            let change = (*at as usize..*end as usize, format!("{name}: {name}"));
            refuse(*at, why.into(), Some(change));
        }
    }
    let mut seen = BTreeSet::new();
    let mut rest = skips;
    // Each value as the row needs it, with the place of its field.
    let mut written: Vec<(Option<usize>, String)> = Vec::new();
    let mut needless: Vec<(Range<usize>, &str)> = Vec::new();
    let end = |arg: &Range<usize>| tokens[arg.end - 1].2 as usize;
    let inside = args
        .first()
        .zip(args.last())
        .map(|(first, last)| start(first)..end(last));
    for (k, range) in args.into_iter().enumerate() {
        if skipped(&range) {
            continue;
        }
        let mut text = source[start(&range)..end(&range)].to_owned();
        let arg = &tokens[range.clone()];
        let Some(&(at, ..)) = arg.first() else {
            continue;
        };
        let label = match arg {
            [(_, DotDot, _), ..] => {
                rest = true;
                continue;
            }
            [(_, name @ Name { name: field }, _)] if known(field) => {
                before.insert(range.start, [(at, name.clone(), at), (at, Colon, at)]);
                field
            }
            [(_, Name { name: field }, _), (_, Colon, after), value @ ..] if known(field) => {
                match ungroup(value) {
                    [(_, Name { name: value_name }, _)] if value_name != field => {}
                    [(_, Name { .. }, _)] if labelled && open && !at_home(field, k) => {}
                    [] | [(_, Name { .. }, _)] => {
                        let end = value.last().map_or(*after, |t| t.2);
                        needless.push((at as usize..end as usize, field.as_str()));
                        text = field.to_string();
                    }
                    _ => {}
                }
                field
            }
            [(_, Name { name: field }, _), (_, Colon, _), ..] => {
                refuse(at, format!("It has no field {field}."), None);
                return;
            }
            _ => {
                let why = "Use field: value, or only a variable that has the field's name.";
                refuse(at, why.into(), None);
                return;
            }
        };
        if !seen.insert(label.as_str()) {
            refuse(at, format!("{label} occurs twice."), None);
            return;
        }
        written.push((fields.iter().position(|(own, _)| own == label), text));
    }
    let missing: Vec<_> = fields
        .iter()
        .map(|(field, _)| field.as_str())
        .filter(|field| !seen.contains(field))
        .collect();
    if !rest && !missing.is_empty() {
        refuse(
            tokens[i].0,
            format!(
                "Missing {}. Only a pattern can end with .. to skip fields.",
                missing.join(", ")
            ),
            None,
        );
    }
    let why = |field: &str| {
        format!("A variable with the name of its field needs no label. Write {field} once.")
    };
    // Without its label a name in another place could mean the field there. The labels say
    // which one is meant, so the values go to their places in the same rewrite.
    let moved = !rest && !written.is_sorted_by_key(|(place, _)| *place);
    if let (Some((at, field)), true, Some(inside)) = (needless.first(), moved, inside) {
        written.sort_by_key(|(place, _)| *place);
        let values: Vec<_> = written.into_iter().map(|(_, text)| text).collect();
        refuse(
            at.start as u32,
            why(field),
            Some((inside, values.join(", "))),
        );
        return;
    }
    for (at, field) in needless {
        refuse(at.start as u32, why(field), Some((at, field.to_owned())));
    }
}

/// Both rows for constructors whose bare names have two readings.
pub(super) fn ask<'a>(
    module: &str,
    source: &str,
    at: u32,
    message: String,
    asked: impl Iterator<Item = &'a Readings> + Clone,
    note: Option<(Cut, String)>,
) -> Diagnostic {
    let reading = |says: &str, cuts: fn(&Readings) -> &Vec<Cut>| {
        let mut cuts: Vec<Cut> = asked.clone().flat_map(cuts).cloned().collect();
        cuts.extend(note.iter().map(|(cut, _)| cut.clone()));
        let edits = cuts.into_iter().map(|(range, to)| Edit {
            module: module.into(),
            start: range.start,
            from: source[range].into(),
            to,
            why: None,
        });
        Reading {
            says: says.into(),
            edits: vec![edits.collect()],
            note: note.as_ref().map(|(_, note)| note.clone()),
            otherwise: "give each value its field, as in field: value.".into(),
            row: None,
        }
    };
    let readings = vec![
        reading("For the fields of these names", |readings| &readings.fields),
        reading("For the fields at these places", |readings| {
            &readings.places
        }),
    ];
    Diagnostic::at("P009", module, at, message).because(Evidence::Readings(readings))
}

/// Report the first refusal. Its repair covers every one of the same kind in this
/// module, because one new declaration can affect all of them at once.
fn refuse(module: &str, source: &str, issues: &[Issue]) -> Diagnostic {
    // A rewrite beside a question would take away what shows that there is one.
    if let Some(issue) = issues.iter().find(|issue| issue.readings.is_some()) {
        let row = |at: u32| source[..at as usize].matches('\n').count();
        let here = issues.iter().filter(|other| row(other.at) == row(issue.at));
        let asked = here.filter_map(|issue| issue.readings.as_ref());
        return ask(module, source, issue.at, issue.message.clone(), asked, None);
    }
    let first = &issues[0];
    let report = Diagnostic::at(first.code, module, first.at, first.message.clone());
    let edit = |range: Range<usize>, to: String| Edit {
        module: module.into(),
        start: range.start,
        from: source[range].into(),
        to,
        why: None,
    };
    // Apply from the end, so that earlier offsets stay valid.
    let alike = issues.iter().rev().filter(|issue| issue.code == first.code);
    let known = match first.edit.is_some() {
        true => Known::Yes,
        false => Known::No,
    };
    let options: Vec<(String, Vec<Edit>)> = if first.edit.is_some() {
        let edits: Vec<_> = alike.filter_map(|issue| issue.edit.clone()).collect();
        // A value inside a rewrite that moves it comes up again in the next check.
        let inner = |(at, _): &Cut| {
            let wider = |(other, _): &Cut| {
                let holds = other.start <= at.start && at.end <= other.end;
                // What is added at an end of another rewrite stands beside it.
                let beside = at.is_empty() && (at.start == other.start || at.end == other.end);
                other != at && holds && !beside
            };
            edits.iter().any(wider)
        };
        let edits = edits.iter().filter(|cut| !inner(cut)).cloned();
        vec![(String::new(), edits.map(|(at, to)| edit(at, to)).collect())]
    } else {
        let owners = first.owners.iter();
        owners
            .map(|owner| {
                let clashes = alike.clone().filter(|issue| issue.owners.contains(owner));
                let edits = clashes.map(|issue| {
                    let at = issue.at as usize;
                    edit(at..at, format!("{}.", last(owner)))
                });
                (owner.clone(), edits.collect())
            })
            .collect()
    };
    if options.is_empty() {
        return report.expects(json!({"here":first.message}));
    }
    let contract = if first.owners.is_empty() {
        json!({"here":first.message})
    } else {
        json!({"declared_by":first.owners})
    };
    report.because(Evidence::Edits {
        contract,
        options,
        known,
    })
}

#[cfg(test)]
mod tests;
