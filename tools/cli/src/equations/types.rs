//! Aiv declares a type by its name. `Order(id String, total Int)` is a record
//! and `Stage = Paid | Held(String)` lists alternatives. A name followed by its type
//! means "has this type", here and in the header of an equation. This pass reads
//! every older spelling too. It refuses each one with the line that replaces it, and
//! turns the accepted form into the tokens of the core.
use super::{
    Diagnostic, Spanned, Token, declarations, foreign,
    names::{self, Module},
    words::{Change, reading, respelled},
};
use crate::{
    repair::{Evidence, Why},
    syntax,
};
use aiv_transition::show::Message;
use std::collections::{BTreeMap, BTreeSet};

const DECLARED: &str = "A type is declared by its name alone.";
const TYPED: &str = "A type follows its name after a space.";
const HEADER: &str = "Parameters follow the name, separated by spaces.";
const EFFECTS: &str = "Effects stand right after the name, as in say!Print text.";
const ROW: &str = "List each effect once, in alphabetical order, with commas.";
const CALL: &str = "Only the header of a function names its effects.";

// Words that introduce a type elsewhere. No equation can have a type as its first
// parameter, so they stay free as names.
const HEADS: [&str; 8] = [
    "record", "struct", "data", "enum", "newtype", "set", "class", "union",
];

const BUILT_IN: [&str; 9] = [
    "Int",
    "Float",
    "String",
    "Bool",
    "List",
    "Result",
    "Nil",
    "BitArray",
    "UtfCodepoint",
];

// Words that introduce a function elsewhere.
const WORDS: [&str; 6] = ["pure", "command", "def", "fun", "func", "function"];

struct Field<'a> {
    label: Option<&'a Spanned>,
    ty: &'a [&'a Spanned],
}

struct Constructor<'a> {
    name: &'a Spanned,
    fields: Vec<Field<'a>>,
}

struct Declared<'a> {
    name: &'a Spanned,
    parameters: Vec<&'a Spanned>,
    constructors: Vec<Constructor<'a>>,
}

struct Reader<'a> {
    module: &'a str,
    source: &'a str,
    tokens: &'a [&'a Spanned],
    i: usize,
    /// The first part that is spelled another way.
    slip: Option<(u32, &'static str)>,
}

fn word(token: &Spanned) -> &str {
    match &token.1 {
        Token::Name { name } | Token::UpName { name } | Token::DiscardName { name } => name,
        _ => "",
    }
}

fn typed(tokens: &[&Spanned]) -> bool {
    use Token::*;
    match tokens {
        [(_, UpName { .. } | Hash | Fn | LeftSquare, _), ..] => true,
        [(_, Name { .. }, _), (_, Dot, _), ..] => true,
        _ => false,
    }
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a [&'a Spanned] {
        &self.tokens[self.i..]
    }

    fn at(&self) -> u32 {
        let end = self.tokens.last().map_or(0, |t| t.2);
        self.rest().first().map_or(end, |t| t.0)
    }

    fn error(&self, code: &str, at: u32, message: impl Into<Message>) -> Diagnostic {
        Diagnostic::at(code, self.module, at, message)
    }

    fn slip(&mut self, why: &'static str) {
        let at = self.at();
        self.slip.get_or_insert((at, why));
    }

    fn eat(&mut self, token: &Token) -> bool {
        let found = self.rest().first().is_some_and(|t| t.1 == *token);
        self.i += usize::from(found);
        found
    }

    /// Skip a token that the canonical form does not have.
    fn drop(&mut self, token: &Token, why: &'static str) -> bool {
        let found = self.rest().first().is_some_and(|t| t.1 == *token);
        if found {
            self.slip(why);
            self.i += 1;
        }
        found
    }

    fn text(&self, tokens: &[&Spanned]) -> String {
        let (Some(first), Some(last)) = (tokens.first(), tokens.last()) else {
            return String::new();
        };
        let text = &self.source[first.0 as usize..last.2 as usize];
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn ty(&mut self) -> Result<&'a [&'a Spanned], Diagnostic> {
        use Token::*;
        let start = self.i;
        let mut arguments = false;
        match self.rest() {
            [(_, Name { .. }, _), (_, Dot, _), (_, UpName { .. }, _), ..] => {
                self.i += 3;
                arguments = matches!(self.rest(), [(_, LeftParen, _), ..]);
            }
            [(_, UpName { .. }, _), ..] => {
                self.i += 1;
                arguments = matches!(self.rest(), [(_, LeftParen, _), ..]);
            }
            [(_, Name { .. }, _), ..] => self.i += 1,
            [(_, Hash | Fn, _), (_, LeftParen, _), ..] => {
                self.i += 1;
                arguments = true;
            }
            [(_, LeftSquare, _), ..] => {}
            _ => {
                let message = "Expected a type, such as String, List(Order) or #(Int, String).";
                return Err(self.error("P003", self.at(), message));
            }
        }
        if let [(at, Less | LeftSquare, _), ..] = self.rest() {
            let message = "Write the arguments of a type in parentheses, as in List(String).";
            return Err(match foreign::arguments(self.source, *at as usize) {
                Some(changes) => {
                    let at = *at as usize;
                    respelled("P003", self.module, self.source, at, message, changes).known()
                }
                None => self.error("P003", *at, message),
            });
        }
        if arguments {
            self.i += 1;
            while !self.eat(&RightParen) {
                self.ty()?;
                let closes = matches!(self.rest(), [(_, RightParen, _), ..]);
                if !closes && !self.eat(&Comma) {
                    let message = "Expected ',' or ')' after a type.";
                    return Err(self.error("P003", self.at(), message));
                }
            }
        }
        if self.tokens[start].1 == Fn {
            if !self.eat(&RArrow) {
                let message = "A function type ends in its result, as in fn(Int) -> Bool.";
                return Err(self.error("P003", self.at(), message));
            }
            self.ty()?;
        }
        Ok(&self.tokens[start..self.i])
    }

    /// One field: `name Type`, or only a type.
    fn field(&mut self) -> Result<Field<'a>, Diagnostic> {
        use Token::*;
        let label = match self.rest() {
            [label @ (_, Name { .. }, _), (_, Colon, _), ..] => Some(*label),
            [label @ (_, Name { .. }, _), next @ ..]
                if typed(next) || matches!(next, [(_, Name { .. }, _), ..]) =>
            {
                Some(*label)
            }
            _ => None,
        };
        if label.is_some() {
            self.i += 1;
            while self.drop(&Colon, TYPED) {}
        }
        let ty = self.ty()?;
        Ok(Field { label, ty })
    }

    /// Fields after an opening parenthesis, or after the brace of another language.
    fn fields(&mut self) -> Result<Vec<Field<'a>>, Diagnostic> {
        use Token::*;
        let mut fields = Vec::new();
        if matches!(self.rest(), [(_, RightParen, _), ..]) {
            self.slip("An alternative without fields has no parentheses.");
        }
        while !self.eat(&RightParen) && !self.eat(&RightBrace) {
            fields.push(self.field()?);
            match self.rest() {
                [(_, RightParen | RightBrace, _), ..] => {}
                [(_, Comma, _), (_, RightParen | RightBrace, _), ..] => {
                    self.drop(&Comma, "Omit the trailing comma.");
                }
                [(_, Comma, _), ..] => self.i += 1,
                // `items List Order` can only mean a type with its argument.
                [next @ (_, UpName { .. }, _), ..] => {
                    let kind = word(self.tokens[self.i - 1]);
                    let message = format!(
                        "Write the argument of a type in parentheses, as in {kind}({}).",
                        word(next)
                    );
                    return Err(self.error("P003", next.0, message));
                }
                [(_, Name { .. } | Hash | Fn, _), ..] => {
                    self.slip("Separate fields with commas.");
                }
                _ => {
                    let message = "Expected ',' or ')' after a type.";
                    return Err(self.error("P003", self.at(), message));
                }
            }
        }
        Ok(fields)
    }

    fn declaration(&mut self) -> Result<Declared<'a>, Diagnostic> {
        use Token::*;
        while let Some(token) = self.rest().first()
            && !matches!(token.1, UpName { .. })
        {
            if token.1 == Opaque {
                let message =
                    "There is no opaque type. A type is private when it stands beside equations.";
                return Err(self.error("P007", token.0, message));
            }
            self.slip(DECLARED);
            self.i += 1;
        }
        let name = self.rest()[0];
        self.i += 1;
        let mut parameters = Vec::new();
        if let [(_, LeftParen, _), ..] = self.rest() {
            let close = self.rest().iter().position(|t| t.1 == RightParen);
            let inside = close.map_or(&[][..], |close| &self.rest()[1..close]);
            let after = close.and_then(|close| self.rest().get(close + 1));
            let names = inside.split(|t| t.1 == Comma);
            let variables = !inside.is_empty()
                && names.clone().all(|v| matches!(v, [(_, Name { .. }, _)]))
                && matches!(after, Some((_, Equal | LeftBrace, _)));
            if variables {
                parameters = names.map(|v| v[0]).collect();
                self.i += inside.len() + 2;
            } else {
                self.i += 1;
                let fields = self.fields()?;
                if !self.rest().is_empty() {
                    let message = format!(
                        "A record ends after its fields. List alternatives after =, as in {} = Paid | Held(String).",
                        word(name)
                    );
                    return Err(self.error("P003", self.at(), message));
                }
                let constructors = vec![Constructor { name, fields }];
                return Ok(Declared {
                    name,
                    parameters,
                    constructors,
                });
            }
        }
        let equal = self.eat(&Equal);
        if !equal {
            self.slip(DECLARED);
        }
        let mut braces = false;
        loop {
            let brace = self.drop(&LeftBrace, DECLARED);
            braces |= brace;
            if !brace && !self.drop(&Vbar, "Omit the first |.") {
                break;
            }
        }
        // Constructors side by side, and whether a bar separates any others.
        let mut seams = Vec::new();
        let mut bars = false;
        let mut spans = Vec::new();
        let mut constructors = Vec::new();
        let mut fields = Vec::new();
        while let Some(token) = self.rest().first() {
            match token.1 {
                RightBrace if self.i + 1 == self.tokens.len() => self.i += 1,
                UpName { .. } if fields.is_empty() => {
                    let start = self.i;
                    self.i += 1;
                    let fields = match self.eat(&LeftParen) || self.drop(&LeftBrace, DECLARED) {
                        true => self.fields()?,
                        false => vec![],
                    };
                    constructors.push(Constructor {
                        name: *token,
                        fields,
                    });
                    spans.push(start..self.i);
                    match self.rest() {
                        [] | [(_, RightBrace, _)] => {}
                        [(_, Vbar, _), _, ..] => {
                            bars = true;
                            self.i += 1;
                        }
                        [(_, Comma | Vbar, _), ..] => {
                            self.slip("Separate alternatives with |.");
                            self.i += 1;
                        }
                        [(_, UpName { .. }, _), ..] => {
                            self.slip("Separate alternatives with |.");
                            seams.push(constructors.len());
                        }
                        _ => {}
                    }
                }
                LeftParen if constructors.is_empty() && fields.is_empty() => {
                    self.slip(DECLARED);
                    self.i += 1;
                    fields = self.fields()?;
                }
                Name { .. } if constructors.is_empty() => {
                    self.slip(DECLARED);
                    fields.push(self.field()?);
                    self.eat(&Comma);
                }
                _ => {
                    let message = format!(
                        "Declare a record as {0}(id String, total Int) and alternatives as {0} = Paid | Held(String).",
                        word(name)
                    );
                    return Err(self.error("P003", token.0, message));
                }
            }
        }
        // `pub type Stage { Paid Held }` lists alternatives. Elsewhere `Round Paid` is
        // as often a value of type Paid inside Round.
        if !seams.is_empty() && (bars || !braces) {
            constructors = self.side_by_side(name, &parameters, constructors, &seams, &spans)?;
        }
        if constructors.is_empty() {
            if equal && fields.is_empty() {
                let message = format!(
                    "List the alternatives, as in {} = Paid | Held(String).",
                    word(name)
                );
                return Err(self.error("P003", self.at(), message));
            }
            constructors.push(Constructor { name, fields });
        } else if let [only] = constructors.as_slice()
            && parameters.is_empty()
            && !only.fields.is_empty()
            && word(only.name) == word(name)
        {
            self.slip
                .get_or_insert((only.name.0, "A record writes its name once."));
        }
        Ok(Declared {
            name,
            parameters,
            constructors,
        })
    }

    /// Whether a row of this module declares the type.
    fn declared(&self, name: &str) -> bool {
        self.source.lines().any(|row| {
            let row = row.trim_start_matches("pub ").trim_start_matches("type ");
            let rest = row.strip_prefix(name);
            rest.is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
        })
    }

    /// Read constructors side by side as a value with its type, if nothing else fits.
    /// If both readings fit, only the author can choose.
    fn side_by_side(
        &self,
        name: &'a Spanned,
        parameters: &[&'a Spanned],
        constructors: Vec<Constructor<'a>>,
        seams: &[usize],
        spans: &[std::ops::Range<usize>],
    ) -> Result<Vec<Constructor<'a>>, Diagnostic> {
        let built_in = |c: &Constructor| BUILT_IN.contains(&word(c.name));
        let mut held: Vec<Constructor> = Vec::new();
        let mut certain = true;
        for (i, constructor) in constructors.iter().enumerate() {
            let after = i > 0 && seams.contains(&i);
            // A value with fields already has its types.
            let fits = after && constructors[i - 1].fields.is_empty()
                || after && {
                    let last = held.last().expect("a constructor");
                    last.fields.iter().all(|field| field.label.is_none())
                        && !std::ptr::eq(last.name, constructors[i - 1].name)
                };
            if fits {
                certain &= built_in(constructor);
                let ty = &self.tokens[spans[i].clone()];
                let last = held.last_mut().expect("a constructor");
                last.fields.push(Field { label: None, ty });
            } else {
                let fields = constructor.fields.iter();
                let fields = fields.map(|f| Field {
                    label: f.label,
                    ty: f.ty,
                });
                held.push(Constructor {
                    name: constructor.name,
                    fields: fields.collect(),
                });
            }
        }
        if held.len() == constructors.len() {
            return Ok(constructors);
        }
        if certain {
            return Ok(held);
        }
        let render = |constructors| {
            let parameters = parameters.to_vec();
            self.render(&Declared {
                name,
                parameters,
                constructors,
            })
        };
        let first = seams[0];
        let (outer, inner) = (
            word(constructors[first - 1].name),
            word(constructors[first].name),
        );
        let last = self.tokens[self.tokens.len() - 1].2 as usize;
        let row = |says: String, text| {
            let change = (self.tokens[0].0 as usize..last, text);
            let otherwise = "put | between two alternatives.";
            reading(
                self.module,
                self.source,
                says,
                vec![vec![change]],
                otherwise,
            )
        };
        let readings = vec![
            row(format!("For {inner} inside {outer}"), render(held)),
            row("For two alternatives".into(), render(constructors)),
        ];
        let message = format!("{outer} {inner} has two readings.");
        let asks = self.error("P003", self.tokens[spans[first].start].0, message);
        Err(asks.because(Evidence::Readings(readings)))
    }

    fn render(&self, declared: &Declared) -> String {
        let constructor = |c: &Constructor| {
            let fields: Vec<_> = c
                .fields
                .iter()
                .map(|field| match field.label {
                    Some(label) => format!("{} {}", word(label), self.text(field.ty)),
                    None => self.text(field.ty),
                })
                .collect();
            match fields.as_slice() {
                [] => word(c.name).to_owned(),
                fields => format!("{}({})", word(c.name), fields.join(", ")),
            }
        };
        let parts: Vec<_> = declared.constructors.iter().map(constructor).collect();
        let parts = parts.join(" | ");
        let name = word(declared.name);
        let parameters: Vec<_> = declared.parameters.iter().map(|p| word(p)).collect();
        let record = matches!(declared.constructors.as_slice(), [only]
            if word(only.name) == name && !only.fields.is_empty());
        match parameters.as_slice() {
            [] if record => parts,
            [] => format!("{name} = {parts}"),
            parameters => format!("{name}({}) = {parts}", parameters.join(", ")),
        }
    }

    /// Rules that only the author can settle.
    fn check(&mut self, declared: &mut Declared<'a>, public: bool) -> Result<(), Diagnostic> {
        for c in &declared.constructors {
            let (at, name) = (c.name.0, word(c.name));
            if matches!(name, "True" | "False") {
                return Err(self.error("P003", at, "Boolean constructors are reserved."));
            }
            let lone = declared.constructors.len() == 1 && c.fields.is_empty();
            let known = BUILT_IN.contains(&name) || lone && self.declared(name);
            if known && word(declared.name) != name {
                let mut wrapped = name.to_owned();
                if !c.fields.is_empty() {
                    let types: Vec<_> = c.fields.iter().map(|f| self.text(f.ty)).collect();
                    wrapped += &format!("({})", types.join(", "));
                }
                let message = format!(
                    "A type has no second name. Use {wrapped} itself, or wrap it as {}({wrapped}).",
                    word(declared.name)
                );
                return Err(self.error("P003", at, message));
            }
            if !public && matches!(name, "Ok" | "Error") {
                let message = "A private Ok or Error would hide the outcome of a Result. Choose another name.";
                return Err(self.error("P003", at, message));
            }
            if c.fields.len() > 1 && c.fields.iter().any(|field| field.label.is_none()) {
                let message = format!(
                    "{name} has {} fields. Name each one in its declaration, as in {name}(low Int, high Int). Then give each value its field, as in {name}(low: 1, high: 2).",
                    c.fields.len()
                );
                return Err(self.error("P009", at, message));
            }
        }
        // A lower-case type stands for any type. The declaration lists it.
        let known: BTreeSet<_> = declared.parameters.iter().map(|p| word(p)).collect();
        let types = declared.constructors.iter().flat_map(|c| &c.fields);
        let mut missing: Vec<&Spanned> = Vec::new();
        for ty in types.map(|field| field.ty) {
            for (i, token) in ty.iter().enumerate() {
                let variable = matches!(token.1, Token::Name { .. })
                    && !matches!(ty.get(i + 1), Some((_, Token::Dot, _)));
                let seen = known.contains(word(token)) || missing.iter().any(|t| t.1 == token.1);
                if variable && !seen {
                    missing.push(token);
                }
            }
        }
        if let Some(name) = missing.iter().find(|t| word(t).len() > 1) {
            let message = format!(
                "{} is not a type. A type starts with a capital letter, as in total Int.",
                word(name)
            );
            return Err(self.error("P003", name.0, message));
        }
        if let Some(first) = missing.first() {
            let why = "List each type variable after the name of the type.";
            self.slip.get_or_insert((first.0, why));
            declared.parameters.extend(missing);
        }
        Ok(())
    }

    /// The effects of a header, and its other tokens. An effect means the same between two
    /// parameters or after the last one, so each list moves to the name.
    fn effect_list(
        &mut self,
        function: &Spanned,
    ) -> Result<(String, Vec<&'a Spanned>), Diagnostic> {
        let header = self.tokens;
        let (mut row, mut others) = (Vec::new(), Vec::new());
        let mut i = 0;
        while let Some(token) = header.get(i) {
            let len = super::effect_len(header[i..].iter().copied());
            if len == 0 {
                others.push(*token);
                i += 1;
                continue;
            }
            let list = &header[i..i + len];
            let Some(own) = effects(self.source, list) else {
                return Err(self.error("P003", token.0, "Expected an effect name after !."));
            };
            // `who!Print Person` lacks a comma, or Person is the type of who.
            let bare = matches!(
                others.last(),
                Some((_, Token::Name { .. } | Token::DiscardName { .. }, _))
            );
            let next = list.windows(2).find(|pair| {
                let after = matches!(pair[0].1, Token::UpName { .. } | Token::Greater);
                after && matches!(pair[1].1, Token::UpName { .. })
            });
            if let Some(pair) = next.filter(|_| bare) {
                let (name, ty) = (word(others[others.len() - 1]), word(pair[1]));
                let message = format!(
                    "{ty} can be an effect or the type of {name}. Separate effects with commas, as in {}{own}, or write the type after its parameter, as in {name} {ty}.",
                    word(function)
                );
                return Err(self.error("P003", pair[1].0, message));
            }
            let written = &self.source[token.0 as usize..list[len - 1].2 as usize];
            if i > 0 || token.0 != function.2 {
                self.slip.get_or_insert((token.0, EFFECTS));
            } else if written != own {
                self.slip.get_or_insert((token.0, ROW));
            }
            row.extend_from_slice(list);
            i += len;
        }
        Ok((effects(self.source, &row).unwrap_or_default(), others))
    }

    /// The names and types of an equation header.
    fn header(&mut self) -> Result<Vec<Field<'a>>, Diagnostic> {
        use Token::*;
        let mut fields = Vec::new();
        while let Some(token) = self.rest().first() {
            match token.1 {
                LeftParen | RightParen | Comma => {
                    self.slip(HEADER);
                    self.i += 1;
                }
                RArrow => {
                    self.slip("The type of the result is inferred.");
                    self.i += 1;
                    self.ty()?;
                }
                Name { .. } | DiscardName { .. } => {
                    self.i += 1;
                    let mut colon = false;
                    while self.drop(&Colon, TYPED) {
                        colon = true;
                    }
                    let mut ty: &[&Spanned] = &[];
                    if colon || typed(self.rest()) {
                        if self.at() == token.2 {
                            self.slip(TYPED);
                        }
                        ty = self.ty()?;
                    }
                    // A lone type variable says nothing about the parameter.
                    if let [(_, Name { .. }, _)] = ty {
                        ty = &[];
                    }
                    let label = Some(*token);
                    fields.push(Field { label, ty });
                }
                UpName { .. } | Hash | Fn | LeftSquare => {
                    let message = "A type follows the name of its parameter, as in total n Int.";
                    // `seat (String, Int)` is a tuple without its sign.
                    let open = self.i.checked_sub(1).map(|i| self.tokens[i]);
                    let pair = open.filter(|t| t.1 == LeftParen && !fields.is_empty());
                    return Err(match pair.map(|t| t.0 as usize) {
                        Some(at) => {
                            let why = "A tuple starts with #, as in #(String, Int).";
                            let change = vec![(at..at, "#".into())];
                            respelled("P003", self.module, self.source, at, why, change).known()
                        }
                        None => self.error("P003", token.0, message),
                    });
                }
                _ => {
                    let message = "Expected the name of a parameter.";
                    return Err(self.error("P003", token.0, message));
                }
            }
        }
        Ok(fields)
    }
}

/// The effects of a header, once each, in alphabetical order.
fn effects(source: &str, tokens: &[&Spanned]) -> Option<std::string::String> {
    use Token::*;
    let mut names = BTreeSet::new();
    let mut i = 0;
    while i < tokens.len() {
        let start = i;
        i += 1;
        match tokens[start].1 {
            Bang | Comma | LeftBrace | RightBrace => continue,
            UpName { .. } => {}
            _ => return None,
        }
        if matches!(tokens.get(i), Some((_, Less, _))) {
            i += tokens[i..].iter().position(|t| t.1 == Greater)? + 1;
        }
        let text = &source[tokens[start].0 as usize..tokens[i - 1].2 as usize];
        names.insert(text.split_whitespace().collect::<std::string::String>());
    }
    let names: Vec<_> = names.into_iter().collect();
    (!names.is_empty()).then(|| format!("!{}", names.join(",")))
}

/// The same question for a text that can be too broken for tokens.
pub(crate) fn head(text: &str) -> bool {
    let mut words = text
        .split(|c: char| !c.is_alphanumeric())
        .skip_while(|word| matches!(*word, "pub" | "opaque" | "type") || HEADS.contains(word));
    words
        .next()
        .is_some_and(|word| word.starts_with(|c: char| c.is_uppercase()))
}

fn declares(line: &[Spanned]) -> bool {
    let mut words = line.iter().map(|t| &t.1).skip_while(|t| match t {
        Token::Pub | Token::Opaque | Token::Type => true,
        Token::Name { name } => HEADS.contains(&name.as_str()),
        _ => false,
    });
    matches!(words.next(), Some(Token::UpName { .. }))
}

pub(super) struct Lowered {
    pub tokens: Vec<Spanned>,
    /// A module that holds only types publishes all of them.
    pub data: bool,
}

/// A source that starts like another language. It holds no equation to read.
fn ordinary(tokens: &[Spanned]) -> bool {
    use Token::*;
    let mut code = tokens.iter().map(|t| &t.1).filter(|t| {
        !matches!(
            t,
            NewLine | CommentNormal | CommentModule | CommentDoc { .. }
        )
    });
    match code.next() {
        Some(UpName { .. }) => false,
        Some(Name { name }) => {
            matches!(name.as_str(), "pure" | "query" | "command")
                && matches!(code.next(), Some(Name { .. }))
                && matches!(code.next(), Some(LeftParen))
        }
        _ => true,
    }
}

pub(super) fn lower(module: &str, source: &str, tokens: &[Spanned]) -> Result<Lowered, Diagnostic> {
    use Token::*;
    super::reserved::refuse(module, source, tokens)?;
    let lines = declarations(source, tokens);
    let data = match lines.first() {
        Some(first) if declares(first) => lines.iter().all(|line| declares(line)),
        _ => ordinary(tokens),
    };
    let mut out = Vec::with_capacity(tokens.len());
    let mut changes = Vec::new();
    // Why each place changes.
    let mut whys = BTreeMap::new();
    // The constructors whose declaration has another spelling, and how it changes.
    let mut old = Vec::new();
    let mut first = None;
    let mut copied = 0;
    let mut i = 0;
    for line in lines {
        while !std::ptr::eq(&tokens[i], &line[0]) {
            i += 1;
        }
        let code = |t: &&Spanned| !matches!(t.1, NewLine | CommentNormal | CommentDoc { .. });
        let written: Vec<_> = line.iter().filter(code).collect();
        let parameters;
        let mut reader = Reader {
            module,
            source,
            tokens: &written,
            i: 0,
            slip: None,
        };
        let (start, end) = (line[0].0, line[line.len() - 1].2);
        if declares(line) {
            let mut declared = reader.declaration()?;
            reader.check(&mut declared, data)?;
            if let Some(slip) = reader.slip {
                first.get_or_insert(slip);
                let change = (start as usize..end as usize, reader.render(&declared));
                old.extend(declared.constructors.iter().map(|c| {
                    let fields = c.fields.iter().filter_map(|field| {
                        Some((word(field.label?).to_owned(), reader.text(field.ty)))
                    });
                    (word(c.name).to_owned(), fields.collect(), change.clone())
                }));
                whys.insert(start as usize, slip.1);
                changes.push(change);
            }
            out.extend_from_slice(&tokens[copied..i]);
            emit(&declared, data, (start, end), &mut out);
            copied = i + line.len();
            continue;
        }
        let from = written.iter().enumerate().position(|(i, t)| match &t.1 {
            Pub | Fn | Let | Const => false,
            // `pub pure main() { 0 }` and `def main():` put a word before the name.
            Name { name } if WORDS.contains(&name.as_str()) => !matches!(
                written[i + 1..],
                [(_, Name { .. }, _), (_, LeftParen, _), ..]
            ),
            _ => true,
        });
        let stop = written.iter().position(|t| t.1 == Equal);
        // `fn f(x: Int) -> Int { ... }` lacks the = of its body.
        let brace = written
            .iter()
            .enumerate()
            .position(|(i, t)| t.1 == LeftBrace && i > 0 && written[i - 1].1 != Bang);
        let braced = brace.filter(|brace| stop.is_none_or(|stop| *brace < stop));
        let stop = braced.or(stop);
        if let (Some(from), Some(stop)) = (from, stop)
            && from < stop
            && let Name { name } = &written[from].1
        {
            if from > 0 {
                reader.slip("An equation starts with its name.");
            }
            reader.tokens = &written[from + 1..stop];
            let list;
            (list, parameters) = reader.effect_list(written[from])?;
            reader.tokens = &parameters;
            let fields = reader.header()?;
            let inside = |sign: &&&Spanned| {
                let mut types = fields.iter().map(|field| field.ty);
                sign.1 == Bang
                    && types.any(
                        |ty| matches!(ty, [first, .., last] if (first.0..last.0).contains(&sign.0)),
                    )
            };
            if let Some(sign) = written[..stop].iter().find(inside) {
                let message = format!(
                    "An effect cannot stand inside a type. Write it after the name, as in {name}{list}."
                );
                return Err(reader.error("P003", sign.0, message));
            }
            if braced.is_some() {
                reader.slip("An equation has = before its body.");
            }
            if let Some(slip) = reader.slip {
                let mut text = format!("{name}{list}");
                for Field { label, ty } in &fields {
                    text += &format!(" {}", label.map_or("", word));
                    if !ty.is_empty() {
                        text += &format!(" {}", reader.text(ty));
                    }
                }
                if braced.is_some() {
                    text += " =";
                }
                first.get_or_insert(slip);
                whys.insert(start as usize, slip.1);
                changes.push((start as usize..written[stop - 1].2 as usize, text));
            }
            // `say!Print("Ada")` repeats what the header of say declares.
            let body = line.partition_point(|t| t.0 < written[stop].0);
            for place in body..line.len() {
                let [
                    (_, Name { name }, end),
                    (sign, Bang, _),
                    (_, UpName { name: own }, last),
                    rest @ ..,
                ] = &line[place..]
                else {
                    continue;
                };
                if !syntax::effect(own) {
                    continue;
                }
                let (last, rest) = match rest {
                    [
                        (_, Less, _),
                        (_, Name { .. }, _),
                        (_, Greater, last),
                        rest @ ..,
                    ] => (last, rest),
                    _ => (last, rest),
                };
                // After a comma, the name of an effect can also be a value of the program.
                if matches!(rest, [(_, Comma, _), (_, UpName { name }, _), ..] if syntax::effect(name))
                {
                    return Err(reader.error(
                        "P003",
                        *sign,
                        format!("{CALL} Write {name} without them."),
                    ));
                }
                first.get_or_insert((*sign, CALL));
                whys.insert(*end as usize, CALL);
                changes.push((*end as usize..*last as usize, "".into()));
            }
            for ty in fields.iter().filter_map(|field| field.ty.first()) {
                let next = line.iter().position(|t| std::ptr::eq(t, *ty));
                let next = i + next.expect("a token of this line");
                out.extend_from_slice(&tokens[copied..next]);
                out.push((ty.0, Colon, ty.0));
                copied = next;
            }
        }
    }
    if let Some(question) = placed(module, source, tokens, &old) {
        return Err(question);
    }
    if let Some((at, why)) = first {
        let refused = respelled("P007", module, source, at as usize, why, changes);
        // One refusal holds them all, and the build names each reason.
        let mut edits = super::known_edits(&refused);
        for edit in &mut edits {
            edit.why = whys.get(&edit.start).map(|why| Why::fixed(why));
        }
        let refused = refused.with_edits(edits);
        // The body can give another result than its header says.
        return Err(match results(module, source).is_empty() {
            true => refused.known(),
            false => refused.likely(),
        });
    }
    out.extend_from_slice(&tokens[copied..]);
    Ok(Lowered { tokens: out, data })
}

/// An author who declares a type in another spelling can give its values by place too. After
/// the declaration is rewritten, nothing would show it, so ask before.
fn placed(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    old: &[(
        std::string::String,
        Vec<(std::string::String, std::string::String)>,
        Change,
    )],
) -> Option<Diagnostic> {
    for (name, fields, change) in old.iter().filter(|(_, fields, _)| fields.len() > 1) {
        for (i, token) in tokens.iter().enumerate() {
            let free = !matches!(i.checked_sub(1).map(|i| &tokens[i].1), Some(Token::Dot));
            if word(token) != name || !free || change.0.contains(&(token.0 as usize)) {
                continue;
            }
            let Some(readings) = names::readings(source, tokens, i, fields, &Module::Declared)
            else {
                continue;
            };
            let note = format!("and declare it as {}.", change.1);
            let asked = std::iter::once(&readings);
            return Some(names::ask(
                module,
                source,
                token.0,
                names::two_readings(name, fields),
                asked,
                Some((change.clone(), note)),
            ));
        }
    }
    None
}

/// The type declarations of a module, and every other token.
pub(super) fn split(source: &str, tokens: &[Spanned]) -> (Vec<Vec<Spanned>>, Vec<Spanned>) {
    let mut types = Vec::new();
    let mut rest = Vec::with_capacity(tokens.len());
    let mut copied = 0;
    let mut i = 0;
    for line in declarations(source, tokens)
        .into_iter()
        .filter(|line| declares(line))
    {
        while !std::ptr::eq(&tokens[i], &line[0]) {
            i += 1;
        }
        rest.extend_from_slice(&tokens[copied..i]);
        copied = i + line.len();
        types.push(line.to_vec());
    }
    rest.extend_from_slice(&tokens[copied..]);
    (types, rest)
}

/// The declaration in the tokens of the core. What the author did not write has no width.
fn emit(declared: &Declared, public: bool, (start, end): (u32, u32), out: &mut Vec<Spanned>) {
    use Token::*;
    let after = declared.name.2;
    if public {
        out.push((start, Pub, start));
    }
    out.extend([(start, Type, start), declared.name.clone()]);
    if !declared.parameters.is_empty() {
        out.push((after, LeftParen, after));
        for parameter in &declared.parameters {
            out.extend([(*parameter).clone(), (parameter.2, Comma, parameter.2)]);
        }
        out.push((after, RightParen, after));
    }
    out.push((after, LeftBrace, after));
    for constructor in &declared.constructors {
        out.push(constructor.name.clone());
        let at = constructor.name.2;
        if constructor.fields.is_empty() {
            continue;
        }
        out.push((at, LeftParen, at));
        for (i, field) in constructor.fields.iter().enumerate() {
            let at = field.ty[0].0;
            if i > 0 {
                out.push((at, Comma, at));
            }
            if let Some(label) = field.label {
                out.extend([label.clone(), (at, Colon, at)]);
            }
            out.extend(field.ty.iter().map(|t| (*t).clone()));
        }
        let at = constructor
            .fields
            .last()
            .map_or(at, |f| f.ty[f.ty.len() - 1].2);
        out.push((at, RightParen, at));
    }
    out.push((end, RightBrace, end));
}

/// The result type that a header writes, which Aiv infers. Its author expects it.
pub(crate) fn results(
    module: &str,
    source: &str,
) -> Vec<(std::string::String, std::string::String)> {
    use Token::*;
    let Ok(mut tokens) = super::scan(module, source) else {
        return vec![];
    };
    super::reserved::free(source, &mut tokens);
    let lines = declarations(source, &tokens);
    let found = lines.iter().filter_map(|line| {
        let name = line
            .iter()
            .find(|t| !matches!(t.1, Pub | Fn | Let | Const))?;
        let (_, Name { name }, _) = name else {
            return None;
        };
        let equal = line.iter().position(|t| matches!(t.1, Equal | LeftBrace))?;
        let arrow = line[..equal].iter().rposition(|t| t.1 == RArrow)?;
        // fn(Int) -> Bool is the type of a parameter.
        let depth = line[..arrow].iter().fold(0i32, |depth, t| match t.1 {
            LeftParen => depth + 1,
            RightParen => depth - 1,
            _ => depth,
        });
        // An effect can stand after the type.
        let end = line[arrow..equal].iter().position(|t| t.1 == Bang);
        let end = end.map_or(equal, |end| arrow + end);
        let (first, last) = (line.get(arrow + 1)?, &line[end - 1]);
        let ty = source.get(first.0 as usize..last.2 as usize)?;
        (depth == 0).then(|| (name.to_string(), ty.to_owned()))
    });
    found.collect()
}
