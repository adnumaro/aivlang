//! Internal ABI: one word per value, arguments in x0..x15, result in x0.
//! Stack slots never move within a function. Tail calls release the frame.
//! The only foreign boundary in the output is Linux's syscall instruction.
use aiv_transition::show::{Message};
use super::{Checked, Diagnostic, Result};
use crate::backend;
use aiv_core::{
    analyse::Inferred,
    ast::{
        BinOp, BitArrayOption, Constant, Pattern, Statement, TypedClauseGuard as Guard, TypedExpr as E,
        TypedPattern, TypedStatement,
    },
    type_::{ModuleValueConstructor as MC, Type, ValueConstructorVariant as VC},
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

macro_rules! op {
    ($c:expr, $($arg:tt)*) => {writeln!(&mut $c.code,$($arg)*).unwrap()};
}

fn error(message: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("N003", message)
}

fn byte_pattern() -> Diagnostic {
    error("ARM64 matches the bytes of a text against at most 64 literals from 0 to 255 or `_`, then an optional `_:bytes`.")
}

fn symbol(rt: bool, module: &str, name: &str) -> String {
    // Module names can have path separators. The encoded length prevents
    // collisions between module/function splits.
    let m = module.replace('/', "$");
    let prefix = if rt { "rt" } else { "aiv" };
    format!("{prefix}_{}_{m}_{name}", m.len())
}

fn kind(t: &Type, wide: bool) -> Result<u32> {
    if t.is_float() {
        // Every binary64 value is finite, and OTP tells -0.0 from 0.0. So equal
        // means the same bits.
        return Ok(if wide { 0 } else { 4 });
    }
    if t.is_string() {
        return Ok(1);
    }
    if t.is_int() || t.is_bool() || t.is_nil() {
        return Ok(0);
    }
    if let Some((m, n, args)) = t.named_type_information()
        && m == "gleam"
        && n == "List"
        && args.len() == 1
    {
        return Ok(10 + kind(&args[0], wide)?);
    }
    if let Some((m, n)) = t.named_type_name() {
        if m == "aiv/json" && n == "Value" {
            return Ok(2);
        }
        if m != "gleam" && !m.is_empty() {
            return Ok(3);
        }
    }
    Err(error(format!(
        "No native equality representation for {t:?}"
    )))
}

fn decode_string(source: &str) -> Result<String> {
    let mut chars = source.chars();
    let mut decoded = String::new();
    while let Some(c) = chars.next() {
        if c != '\\' {
            decoded.push(c);
            continue;
        }
        let c = match chars.next() {
            Some('n') => '\n',
            Some('t') => '\t',
            Some('r') => '\r',
            Some('f') => '\x0c',
            Some('"') => '"',
            Some('\\') => '\\',
            Some('u') if chars.next() == Some('{') => {
                let hex = chars.by_ref().take_while(|c| *c != '}').collect::<String>();
                u32::from_str_radix(&hex, 16)
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or_else(|| error("Invalid Unicode scalar"))?
            }
            _ => return Err(error("Unsupported string escape")),
        };
        decoded.push(c);
    }
    Ok(decoded)
}

const PATTERN_FORM: &str =
    "Unsupported ARM64 pattern form in matches(). Use a supported pattern or build for OTP.";
const PATTERN_ESCAPE: &str = "Unsupported ARM64 pattern escape in matches(). Use an explicit character class or build for OTP.";

// Accept the forms of docs/research/arm64.md#supported-patterns and no other,
// after Aiv string decoding. runtime/native/pattern.aivl reads the same list, so
// a literal is refused here exactly when a computed pattern would stop there.
fn check_pattern(pattern: &str) -> std::result::Result<(), &'static str> {
    if pattern.len() > 1024 {
        return Ok(()); // Both targets answer False before parsing.
    }
    let mut rest = pattern.strip_prefix("(?i)").unwrap_or(pattern).chars();
    let (mut depth, mut states) = (0, 1);
    while let Some(c) = rest.next() {
        // A group already counted its own state at the opening parenthesis.
        let single = match c {
            '(' => {
                let text = rest.as_str();
                if text.starts_with("?:") {
                    rest = text[2..].chars();
                } else if text.starts_with(['?', '*']) {
                    return Err(
                        "Unsupported ARM64 group prefix in matches(). Use OTP for lookaround or other group extensions.",
                    );
                }
                depth += 1;
                if depth > 32 {
                    return Err("ARM64 matches() supports at most 32 nested groups.");
                }
                states += 1;
                continue;
            }
            '|' | '^' | '$' => {
                states += 1;
                continue;
            }
            ')' if depth > 0 => {
                depth -= 1;
                false
            }
            ')' | '?' | '*' | '+' | '{' | '}' | ']' => return Err(PATTERN_FORM),
            '[' => {
                check_class(&mut rest)?;
                true
            }
            '\\' if rest.as_str().starts_with(['A', 'b', 'z']) => {
                rest.next();
                states += 1;
                continue;
            }
            '\\' if rest.as_str().starts_with('d') => rest.next().is_some(),
            '\\' => escaped(&mut rest).map(|_| true)?,
            _ => true,
        };
        let text = rest.as_str();
        states += if single && text.starts_with('{') {
            let (bounds, after) = text[1..].split_once('}').ok_or(PATTERN_FORM)?;
            let (low, high) = bounds.split_once(',').unwrap_or((bounds, bounds));
            let count = |digits: &str| {
                (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| digits.parse().unwrap_or(usize::MAX))
                    .ok_or(PATTERN_FORM)
            };
            let (low, high) = (count(low)?, count(high)?);
            if high < low {
                return Err(PATTERN_FORM);
            }
            if high > 128 {
                return Err("ARM64 matches() supports at most 128 repetitions.");
            }
            rest = after.chars();
            low + 2 * (high - low)
        } else if text.starts_with(['?', '*', '+']) {
            rest.next();
            1 + usize::from(single)
        } else {
            usize::from(single)
        };
    }
    if depth > 0 {
        return Err(PATTERN_FORM);
    }
    if states > 2048 {
        return Err("ARM64 matches() supports at most 2048 pattern states.");
    }
    Ok(())
}

fn check_class(rest: &mut std::str::Chars) -> std::result::Result<(), &'static str> {
    let text = rest.as_str();
    let mut empty = true;
    if text.starts_with('^') {
        rest.next();
    }
    loop {
        let first = match rest.next().ok_or(PATTERN_FORM)? {
            ']' => {
                // [:x:], [.x.] and [=x=] are errors in PCRE, not sets of characters.
                let body = &text[..text.len() - rest.as_str().len() - 1];
                let named = [':', '.', '=']
                    .iter()
                    .any(|c| body.len() > 1 && body.starts_with(*c) && body.ends_with(*c));
                return if empty || named {
                    Err(PATTERN_FORM)
                } else {
                    Ok(())
                };
            }
            '[' => return Err(PATTERN_FORM),
            '\\' if rest.as_str().starts_with('d') => {
                rest.next();
                None // A digit class cannot be a range endpoint.
            }
            '\\' => Some(escaped(rest)?),
            c => Some(c),
        };
        empty = false;
        let text = rest.as_str();
        if text.len() > 1 && text.starts_with('-') && !text.starts_with("-]") {
            rest.next();
            let last = match rest.next().ok_or(PATTERN_FORM)? {
                '[' => return Err(PATTERN_FORM),
                '\\' => escaped(rest)?,
                c => c,
            };
            if first.is_none_or(|first| last < first) {
                return Err(PATTERN_FORM);
            }
            if !last.is_ascii() {
                return Err(
                    "ARM64 matches() supports only ASCII ranges. List the characters explicitly or build for OTP.",
                );
            }
        }
    }
}

fn escaped(rest: &mut std::str::Chars) -> std::result::Result<char, &'static str> {
    match rest.next().ok_or(PATTERN_ESCAPE)? {
        'n' => Ok('\n'),
        'r' => Ok('\r'),
        't' => Ok('\t'),
        c if c == ' ' || c.is_ascii_punctuation() && c != '_' => Ok(c),
        _ => Err(PATTERN_ESCAPE),
    }
}

const BOOT: &str = r#"
.section .bss.machine,"aw",@nobits
.p2align 4
aiv_stack: .skip 16
aiv_heap: .skip 134217728
.section .text.start,"ax",@progbits
.global _start
.type _start,%function
_start:
mov x9,sp
adrp x10,aiv_stack
str x9,[x10,:lo12:aiv_stack]
bl rt_3_mem_main
"#;

pub(super) fn program(app: &Checked, lib: &Checked) -> Result<String> {
    // A program with the Machine grant cannot run on OTP and keeps binary32.
    // Every other one gets the Float of OTP.
    let wide = !app
        .policies
        .values()
        .any(|policy| policy.grants.contains("Machine"));
    // A program with that grant can also reset the memory under a value, so it keeps none.
    // Neither does the runtime, where a name without parameters can read the machine.
    let mut kept = BTreeSet::new();
    for (name, ast) in app.modules.iter().filter(|_| wide) {
        let values = backend::values(ast, &app.effects);
        kept.extend(values.iter().map(|value| symbol(false, name, value)));
    }
    // Two words for each value tell whether it is there and hold it. Three more are for the
    // time while it is computed. They have its name, the value that needed it and the one that
    // it needs. The runtime (mem.aivl) links them, so it can name a circle as aiv_value.erl does.
    let places: String = kept
        .iter()
        .map(|label| {
            format!("{label}.known: .skip 8\n{label}.kept: .skip 8\n{label}.open: .skip 24\n")
        })
        .collect();
    let mut assembly = BOOT.replace("aiv_heap: .skip", &format!("{places}aiv_heap: .skip"));
    let main = app.modules[&app.entry]
        .definitions
        .functions
        .iter()
        .find(|f| f.name.as_ref().is_some_and(|(_, n)| n == "main"))
        .ok_or_else(|| error("Missing entry"))?;
    writeln!(assembly, "bl {}", symbol(false, &app.entry, "main")).unwrap();
    // Only a program that talks to the machine has a status of its own. Any other ends with 0
    // whatever main gives, as on OTP.
    if wide || !main.return_type.is_int() {
        // A program can end with the text that it printed.
        if !wide && !main.return_type.is_nil() && !main.return_type.is_string() {
            return Err(error("With the grant Machine, main() returns Int (exit status) or Nil."));
        }
        assembly.push_str("mov x0,#0\n");
    }
    assembly.push_str("b rt_3_mem_halt\n.Lbad:\nmov x0,#122\nb rt_3_mem_halt\n");
    assembly.push_str(".Loverflow:\nb rt_3_mem_overflow\n");
    // Kept by the layout pass only for programs that call these reductions.
    for mixed in [false, true] {
        let mut kernel = Code::default();
        kernel.dot_function(mixed);
        assembly.push_str(&kernel.code);
    }
    let mut serial = 0;
    for (rt, project) in [(true, lib), (false, app)] {
        for (module, ast) in &project.modules {
            let ast = &*crate::loops::direct(ast);
            if !ast.definitions.constants.is_empty() {
                return Err(error("Module constants require explicit native support."));
            }
            for fun in &ast.definitions.functions {
                let (_, name) = fun
                    .name
                    .as_ref()
                    .ok_or_else(|| error("Anonymous function"))?;
                let label = symbol(rt, module, name);
                let mut c = Code {
                    module,
                    rt,
                    wide,
                    skip: None,
                    code: String::new(),
                    literals: String::new(),
                    serial,
                    slots: 0,
                    high: 0,
                    vars: BTreeMap::new(),
                };
                if fun.arguments.len() > 16 {
                    return Err(error(format!(
                        "{module}.{name} has more than 16 parameters"
                    )));
                }
                for (i, arg) in fun.arguments.iter().enumerate() {
                    let slot = c.save(i);
                    if let Some(var) = arg.names.get_variable_name() {
                        c.vars.insert(var.to_string(), slot);
                    }
                }
                c.body(&fun.body, true).map_err(|mut e| {
                    e.message = format!("{module}.{name} · {}", e.message).into();
                    e
                })?;
                let label = if kept.contains(&label) {
                    let first = c.label();
                    let mut own = Code {
                        serial: c.serial,
                        ..Code::default()
                    };
                    own.literal(&format!("{module}.{name}"))?;
                    c.serial = own.serial;
                    let (own, literal) = (own.code, own.literals);
                    let open = format!("adrp x0,{label}.open\nadd x0,x0,:lo12:{label}.open");
                    writeln!(assembly,".section .text.{label},\"ax\",@progbits\n.p2align 2\n.global {label}\n.type {label},%function\n{label}:\nadrp x9,{label}.known\nldr x10,[x9,:lo12:{label}.known]\ncbz x10,{first}\nadrp x9,{label}.kept\nldr x0,[x9,:lo12:{label}.kept]\nret\n{first}:\nstp x29,x30,[sp,#-16]!\nmov x29,sp\n{own}mov x1,x0\n{open}\nbl rt_3_mem_open\nbl {label}.compute\nadrp x9,{label}.kept\nstr x0,[x9,:lo12:{label}.kept]\nadrp x9,{label}.known\nmov x10,#1\nstr x10,[x9,:lo12:{label}.known]\n{open}\nbl rt_3_mem_close\nadrp x9,{label}.kept\nldr x0,[x9,:lo12:{label}.kept]\nldp x29,x30,[sp],#16\nret\n.size {label},.-{label}\n{literal}").unwrap();
                    format!("{label}.compute")
                } else {
                    label
                };
                // A conditional branch reaches 1 MiB and `b` 128. So a check that fails goes to
                // the end of its own function first.
                let mut stops = String::new();
                for place in [".Lbad", ".Loverflow"] {
                    if c.code.contains(place) {
                        let near = c.label();
                        c.code = c.code.replace(place, &near);
                        writeln!(stops, "{near}:\nb {place}").unwrap();
                    }
                }
                let size = (c.high * 8).next_multiple_of(16);
                if size > 4080 {
                    return Err(error(format!("Stack frame too large in {module}.{name}")));
                }
                writeln!(assembly,".section .text.{label},\"ax\",@progbits\n.p2align 2\n.global {label}\n.type {label},%function\n{label}:\nstp x29,x30,[sp,#-16]!\nmov x29,sp\nsub sp,sp,#{size}\n{}mov sp,x29\nldp x29,x30,[sp],#16\nret\n{stops}.size {label},.-{label}\n{}",c.code,c.literals).unwrap();
                serial = c.serial;
            }
        }
    }
    Ok(assembly)
}

#[derive(Default)]
struct Code<'a> {
    module: &'a str,
    rt: bool,
    /// Float is binary64 and follows OTP.
    wide: bool,
    /// Inside a guard, the next clause. An error there is a guard that fails.
    skip: Option<String>,
    code: String,
    literals: String,
    serial: usize,
    slots: usize,
    high: usize,
    vars: BTreeMap<String, usize>,
}

impl Code<'_> {
    fn label(&mut self) -> String {
        self.serial += 1;
        format!(".L{}", self.serial)
    }
    fn save(&mut self, reg: usize) -> usize {
        let slot = self.slots * 8;
        self.slots += 1;
        self.high = self.high.max(self.slots);
        op!(self, "str x{reg},[sp,#{slot}]");
        slot
    }
    fn load(&mut self, reg: usize, slot: usize) {
        op!(self, "ldr x{reg},[sp,#{slot}]");
    }
    fn var(&mut self, key: &str) -> Result<()> {
        let offset = *self
            .vars
            .get(key)
            .ok_or_else(|| error(format!("Unknown binding {key}")))?;
        self.load(0, offset);
        Ok(())
    }
    fn call(&mut self, label: &str, tail: bool) {
        if tail {
            op!(self, "mov sp,x29\nldp x29,x30,[sp],#16\nb {label}");
        } else {
            op!(self, "bl {label}");
        }
    }
    fn number(&mut self, value: &str) -> Result<()> {
        let n = value
            .parse::<i64>()
            .map_err(|_| error("Literal out of range for signed 64-bit Int"))?
            as u64;
        op!(self, "movz x0,#{}", n & 65535);
        for shift in [16, 32, 48] {
            let word = (n >> shift) & 65535;
            if word != 0 {
                op!(self, "movk x0,#{word},lsl #{shift}");
            }
        }
        Ok(())
    }
    fn decimal(&mut self, value: &str) -> Result<()> {
        let value = value.replace('_', "");
        if self.wide {
            // The type checker has refused a literal out of range.
            let value = value
                .parse::<f64>()
                .map_err(|_| error("Invalid Float literal"))?;
            return self.number(&(value.to_bits() as i64).to_string());
        }
        let value = value
            .parse::<f32>()
            .map_err(|_| error("Invalid Float literal"))?;
        if !value.is_finite() {
            return Err(error("Float literal exceeds binary32 range"));
        }
        self.number(&value.to_bits().to_string())
    }
    fn literal(&mut self, value: &str) -> Result<()> {
        let bytes = decode_string(value)?.into_bytes();
        let name = self.label();
        writeln!(
            self.literals,
            ".section .rodata.{name},\"a\",@progbits\n.p2align 3\n{name}: .quad {}",
            bytes.len()
        )
        .unwrap();
        for chunk in bytes.chunks(32) {
            writeln!(
                self.literals,
                ".byte {}",
                chunk
                    .iter()
                    .map(u8::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            )
            .unwrap();
        }
        self.literals.push_str(".byte 0\n");
        op!(self, "adrp x0,{name}\nadd x0,x0,:lo12:{name}");
        Ok(())
    }
    fn body(&mut self, stmts: &[TypedStatement], tail: bool) -> Result<()> {
        let vars = self.vars.clone();
        let base = self.slots;
        for (i, s) in stmts.iter().enumerate() {
            match s {
                Statement::Expression(e) => self.expr(e, tail && i + 1 == stmts.len())?,
                Statement::Assignment(a) => {
                    self.expr(&a.value, false)?;
                    let slot = self.save(0);
                    self.pattern(&a.pattern, slot, ".Lbad")?;
                }
                _ => return Err(error("Unsupported native statement")),
            }
        }
        self.vars = vars;
        self.slots = base;
        Ok(())
    }
    fn arg(&mut self, e: &E) -> Result<usize> {
        self.expr(e, false)?;
        Ok(self.save(0))
    }
    fn expr(&mut self, e: &E, tail: bool) -> Result<()> {
        let base = self.slots;
        match e {
            E::Int { int_value, .. } => self.number(&int_value.to_string())?,
            E::Float { value, .. } => self.decimal(value)?,
            E::String { value, .. } => self.literal(value)?,
            // The bytes of a text are the text itself: a length and UTF-8.
            E::BitArray { segments, .. }
                if matches!(&segments[..], [text] if text.value.type_().is_string()
                    && matches!(text.options[..], [] | [BitArrayOption::Utf8 { .. }])) =>
            {
                self.expr(&segments[0].value, tail)?
            }
            E::Var {
                name, constructor, ..
            } if constructor.variant.is_local_variable() => self.var(name)?,
            E::Var { .. } | E::ModuleSelect { .. } => self.construct(e, &[])?,
            E::Block { statements, .. } => self.body(statements, tail)?,
            E::Pipeline {
                first_value,
                assignments,
                finally,
                ..
            } => {
                let vars = self.vars.clone();
                for a in std::iter::once(first_value).chain(assignments.iter().map(|(a, _)| a)) {
                    let slot = self.arg(&a.value)?;
                    self.vars.insert(a.name.to_string(), slot);
                }
                self.expr(finally, tail)?;
                self.vars = vars;
            }
            E::Call { fun, arguments, .. } => {
                let args: Vec<_> = arguments.iter().map(|arg| &arg.value).collect();
                match crate::effects::function_name(fun) {
                    Some(key) => self.invoke(&key, &args, tail)?,
                    None => self.construct(fun, &args)?,
                }
            }
            E::RecordUpdate {
                constructor,
                arguments,
                updated_record,
                updated_record_assigned_name,
                ..
            } => {
                let vars = self.vars.clone();
                if let Some(name) = updated_record_assigned_name {
                    let slot = self.arg(updated_record)?;
                    self.vars.insert(name.to_string(), slot);
                }
                self.construct(
                    constructor,
                    &arguments.iter().map(|arg| &arg.value).collect::<Vec<_>>(),
                )?;
                self.vars = vars;
            }
            E::RecordAccess { index, record, .. } | E::PositionalAccess { index, record, .. } => {
                self.expr(record, false)?;
                op!(self, "ldr x0,[x0,#{}]", 16 + index * 8);
            }
            E::TupleIndex { index, tuple, .. } => {
                self.expr(tuple, false)?;
                op!(self, "ldr x0,[x0,#{}]", index * 8);
            }
            E::Tuple { elements, .. } => {
                let values = elements
                    .iter()
                    .map(|x| self.arg(x))
                    .collect::<Result<Vec<_>>>()?;
                self.allocate(&values, None)?;
            }
            E::List {
                elements,
                tail: rest,
                ..
            } => {
                let elements = elements
                    .iter()
                    .map(|x| self.arg(x))
                    .collect::<Result<Vec<_>>>()?;
                if let Some(rest) = rest {
                    self.expr(rest, false)?;
                } else {
                    op!(self, "mov x0,#0");
                }
                for item in elements.into_iter().rev() {
                    let last = self.save(0);
                    self.allocate(&[item, last], None)?;
                    self.slots -= 1;
                }
            }
            E::NegateBool { value, .. } => {
                self.expr(value, false)?;
                op!(self, "eor x0,x0,#1");
            }
            E::NegateInt { value, .. } => {
                self.expr(value, false)?;
                op!(self, "negs x0,x0\nb.vs .Loverflow");
            }
            E::BinOp {
                operator: BinOp::DivFloat,
                left,
                right,
                ..
            } if self.wide => self.divide(left, right)?,
            E::BinOp {
                operator,
                left,
                right,
                ..
            } => {
                self.expr(left, false)?;
                let saved = self.begin(*operator);
                self.expr(right, tail && matches!(operator, BinOp::And | BinOp::Or))?;
                self.end(*operator, &left.type_(), saved, tail)?;
            }
            E::Case {
                subjects, clauses, ..
            } => {
                let done = self.label();
                let slots = subjects
                    .iter()
                    .map(|s| self.arg(s))
                    .collect::<Result<Vec<_>>>()?;
                let start = self.slots;
                let scope = self.vars.clone();
                for clause in clauses {
                    for group in
                        std::iter::once(&clause.pattern).chain(&clause.alternative_patterns)
                    {
                        let next = self.label();
                        self.vars = scope.clone();
                        self.slots = start;
                        if group.len() != slots.len() {
                            return Err(error("Case arity mismatch"));
                        }
                        for (p, s) in group.iter().zip(&slots) {
                            self.pattern(p, *s, &next)?;
                        }
                        if let Some(g) = &clause.guard {
                            self.skip = Some(next.clone());
                            let held = self.guard(g);
                            self.skip = None;
                            held?;
                            op!(self, "cbz x0,{next}");
                        }
                        self.expr(&clause.then, tail)?;
                        op!(self, "b {done}\n{next}:");
                    }
                }
                self.vars = scope;
                op!(self, "b .Lbad\n{done}:");
            }
            _ => {
                return Err(error(format!(
                    "Unsupported native expression at byte {}",
                    e.location().start
                )));
            }
        }
        self.slots = base;
        Ok(())
    }

    fn allocate(&mut self, values: &[usize], meta: Option<(u16, &[u32])>) -> Result<()> {
        let n = values.len();
        let size = if meta.is_some() { 16 + n * 16 } else { n * 8 };
        self.number(&size.to_string())?;
        self.call("rt_3_mem_alloc", false);
        if let Some((tag, kinds)) = meta {
            op!(self, "mov x1,#{tag}\nmov x2,#{n}\nstp x1,x2,[x0]");
            for (i, k) in kinds.iter().enumerate() {
                op!(self, "mov x1,#{k}\nstr x1,[x0,#{}]", 16 + 8 * (n + i));
            }
        }
        let start = if meta.is_some() { 16 } else { 0 };
        for (i, slot) in values.iter().enumerate() {
            self.load(1, *slot);
            op!(self, "str x1,[x0,#{}]", start + i * 8);
        }
        Ok(())
    }

    fn construct(&mut self, fun: &E, args: &[&E]) -> Result<()> {
        let (tag, name, arity) = match fun {
            E::Var { constructor, .. } => match &constructor.variant {
                VC::Record {
                    variant_index,
                    name,
                    arity,
                    ..
                } => (*variant_index, name, *arity),
                _ => return Err(error("Expected a concrete constructor")),
            },
            E::ModuleSelect {
                constructor:
                    MC::Record {
                        variant_index,
                        name,
                        arity,
                        ..
                    },
                ..
            } => (*variant_index, name, *arity),
            _ => return Err(error("Unsupported constructor")),
        };
        if arity as usize != args.len() {
            return Err(error("Partial constructor application"));
        }
        if fun.type_().is_bool() || fun.type_().is_nil() {
            return self.number(if name == "True" { "1" } else { "0" });
        }
        let mut values = Vec::new();
        let mut kinds = Vec::new();
        for arg in args {
            values.push(self.arg(arg)?);
            kinds.push(kind(&arg.type_(), self.wide)?);
        }
        self.allocate(&values, Some((tag, &kinds)))
    }

    fn invoke(&mut self, key: &str, args: &[&E], tail: bool) -> Result<()> {
        if args.len() > 16 {
            return Err(error("Too many register arguments"));
        }
        let (module, name) = key
            .split_once('.')
            .ok_or_else(|| error("Unresolved direct call"))?;
        let slots = args
            .iter()
            .map(|arg| self.arg(arg))
            .collect::<Result<Vec<_>>>()?;
        for (i, slot) in slots.iter().enumerate() {
            self.load(i, *slot);
        }
        let label = match module {
            "aiv/machine" | "aiv/internal/machine" => {
                if name == "weighted_sum64" {
                    self.weighted_sum64();
                    return Ok(());
                }
                if name == "dot_f32"
                    && matches!(args[2], E::Int { int_value, .. } if int_value.to_string()=="64")
                {
                    self.vector_block(false, 4);
                    // Same rounding and signed-zero behavior as adding to the
                    // initial accumulator in the general dot-product path.
                    op!(self, "movi v22.4s,#0\nfadd s0,s22,s0\nfmov w0,s0");
                    return Ok(());
                }
                if matches!(name, "bf16_block" | "f32_block" | "f32_block64") {
                    self.vector_block(
                        name == "bf16_block",
                        if name == "f32_block64" { 4 } else { 8 },
                    );
                    op!(self, "fmov w0,s0");
                    return Ok(());
                }
                let inline = match name {
                    "f32" => Some("ldr w0,[x0]"),
                    "bf16" => Some("ldrh w0,[x0]\nlsl w0,w0,#16"),
                    "put_f32" => Some("str w1,[x0]\nmov w0,w1"),
                    "to_bits" | "from_bits" => Some("mov w0,w0"),
                    "float" => Some("scvtf s0,x0\nfmov w0,s0"),
                    "trunc" => Some("fmov s0,w0\nfcvtzs x0,s0"),
                    "sqrt" => Some("fmov s0,w0\nfsqrt s0,s0\nfmov w0,s0"),
                    "ptr" | "str" => Some(""),
                    "load" => Some("ldr x0,[x0]"),
                    "store" => Some("str x1,[x0]\nmov x0,x1"),
                    "byte" => Some("ldrb w0,[x0]"),
                    "put" => Some("strb w1,[x0]\nmov x0,x1"),
                    "base" => Some("adrp x0,aiv_heap\nadd x0,x0,:lo12:aiv_heap"),
                    "stack" => Some("adrp x0,aiv_stack\nldr x0,[x0,:lo12:aiv_stack]"),
                    "sys" => Some(
                        "mov x8,x0\nmov x0,x1\nmov x1,x2\nmov x2,x3\nmov x3,x4\nmov x4,x5\nmov x5,x6\nsvc #0",
                    ),
                    _ => None,
                };
                if let Some(line) = inline {
                    op!(self, "{line}");
                    return Ok(());
                }
                match name {
                    "mark" | "reset" | "alloc" | "copy" => symbol(true, "mem", name),
                    "parse" | "dump" => symbol(true, "codec", name),
                    "dot_f32" | "dot_bf16" => symbol(true, "numeric", name),
                    _ => return Err(error(format!("Unsupported operation {key}"))),
                }
            }
            "aiv/console" if name == "println" => symbol(true, "mem", "println"),
            "aiv/console" if name == "print" => {
                self.call(&symbol(true, "mem", "println"), false);
                self.load(0, slots[0]);
                return Ok(());
            }
            "aiv/list" if name == "length" => symbol(true, "mem", "length"),
            "aiv/text" if name == "bytes" => {
                // A checked String starts with its UTF-8 byte count.
                op!(self, "ldr x0,[x0]");
                return Ok(());
            }
            "aiv/json" | "aiv/text" => match name {
                "value" => {
                    let t = args[0].type_();
                    if t.is_string() {
                        symbol(true, "codec", "str")
                    } else if t.is_int() {
                        symbol(true, "codec", "num")
                    } else if t.is_bool() {
                        symbol(true, "codec", "flag")
                    } else {
                        return Ok(());
                    }
                }
                "matches" => {
                    if let E::String {
                        value, location, ..
                    } = args[1]
                        && let Err(message) = check_pattern(&decode_string(value)?)
                    {
                        return Err(Diagnostic::at("N005", self.module, location.start, message));
                    }
                    // Pattern matching has no escaping references.
                    self.call("rt_3_mem_mark", false);
                    let mark = self.save(0);
                    self.load(0, slots[0]);
                    self.load(1, slots[1]);
                    self.call("rt_7_pattern_matches", false);
                    let flag = self.save(0);
                    self.load(0, mark);
                    self.call("rt_3_mem_reset", false);
                    self.load(0, flag);
                    return Ok(());
                }
                "decimal" => {
                    return Err(error(
                        "Decimal JSON values are unavailable on the freestanding target",
                    ));
                }
                "length" => symbol(true, "codec", "units_of_string"),
                _ => symbol(true, "codec", name),
            },
            // A slot such as $0:d writes a number as JSON does.
            "aiv/$template" if name == "decimal" => {
                self.call(&symbol(true, "codec", "num"), false);
                symbol(true, "codec", "dump")
            }
            _ if module.starts_with("aiv/") => {
                return Err(error(format!("No freestanding implementation of {key}")));
            }
            _ => symbol(self.rt, module, name),
        };
        self.call(&label, tail);
        Ok(())
    }

    // x0/x1 are the input cursors, x2 is the number of remaining elements.
    // Accumulate complete 128-element reductions in s22 without spilling or
    // branching through an Aiv function prologue between adjacent blocks.
    // A tail call passes any partial block and its running sum to Aiv.
    fn dot_function(&mut self, mixed: bool) {
        let kind = if mixed { "bf16" } else { "f32" };
        let label = symbol(true, "numeric", &format!("dot_{kind}"));
        let tail = symbol(true, "numeric", &format!("{kind}_tail"));
        op!(
            self,
            ".section .text.{label},\"ax\",@progbits\n.p2align 2\n.global {label}\n.type {label},%function\n{label}:"
        );
        op!(
            self,
            "movi v22.4s,#0\ncmp x2,#128\nb.lt .L{kind}_tail\n.L{kind}_loop:"
        );
        self.vector_block(mixed, 8);
        let left_bytes = if mixed { 256 } else { 512 };
        op!(
            self,
            "fadd s22,s22,s0\nadd x0,x0,#{left_bytes}\nadd x1,x1,#512\nsub x2,x2,#128"
        );
        op!(self, "cmp x2,#128\nb.ge .L{kind}_loop\n.L{kind}_tail:");
        op!(
            self,
            "cbz x2,.L{kind}_done\nfmov w3,s22\nb {tail}\n.L{kind}_done:\nfmov w0,s22\nret\n.size {label},.-{label}"
        );
    }

    // One FP32 weight per strided row, 64 independent columns. Keep all
    // column sums in registers until the last row, including when dst aliases
    // the input. Preserve sequential rounding with separate FMUL and FADD.
    fn weighted_sum64(&mut self) {
        let next = self.label();
        let done = self.label();
        for i in 0..16 {
            op!(self, "movi v{i}.4s,#0");
        }
        op!(
            self,
            "cmp x4,#0\nb.le {done}\n{next}:\nldr w5,[x1]\ndup v16.4s,w5"
        );
        for i in 0..8 {
            op!(self, "ldp q17,q18,[x2,#{}]", i * 32);
            op!(self, "fmul v17.4s,v17.4s,v16.4s\nfmul v18.4s,v18.4s,v16.4s");
            for j in 0..2 {
                let dst = 2 * i + j;
                op!(self, "fadd v{dst}.4s,v{dst}.4s,v{}.4s", 17 + j);
            }
        }
        op!(
            self,
            "add x1,x1,#4\nadds x2,x2,x3\nsub x4,x4,#1\ncbnz x4,{next}\n{done}:"
        );
        for i in 0..8 {
            op!(self, "stp q{},q{},[x0,#{}]", 2 * i, 2 * i + 1, i * 32);
        }
    }

    // A fixed-width NEON reduction into s0. BF16 is expanded by shifting its raw
    // 16-bit lanes into the high halves of FP32, even on pre-BF16 CPUs.
    fn vector_block(&mut self, mixed: bool, groups: usize) {
        for i in 0..4 {
            op!(self, "movi v{i}.4s,#0");
        }
        for i in 0..groups {
            if mixed {
                op!(self, "ldp q16,q17,[x0,#{}]", 32 * i);
                for j in 0..2 {
                    op!(
                        self,
                        "shll v{}.4s,v{}.4h,#16\nshll2 v{}.4s,v{}.8h,#16",
                        4 + 2 * j,
                        16 + j,
                        5 + 2 * j,
                        16 + j
                    );
                }
            } else {
                op!(
                    self,
                    "ldp q4,q5,[x0,#{}]\nldp q6,q7,[x0,#{}]",
                    64 * i,
                    64 * i + 32
                );
            }
            op!(
                self,
                "ldp q18,q19,[x1,#{}]\nldp q20,q21,[x1,#{}]",
                64 * i,
                64 * i + 32
            );
            for j in 0..4 {
                op!(self, "fmla v{j}.4s,v{}.4s,v{}.4s", 4 + j, 18 + j);
            }
        }
        op!(
            self,
            "fadd v0.4s,v0.4s,v1.4s\nfadd v2.4s,v2.4s,v3.4s\nfadd v0.4s,v0.4s,v2.4s\nfaddp v0.4s,v0.4s,v0.4s\nfaddp s0,v0.2s"
        );
    }

    // x0 and x1 hold finite binary64 values. OTP raises an error for a result
    // that is not finite, and the difference of such a result with itself is NaN.
    fn float(&mut self, ins: &str) {
        let fail = self.skip.as_deref().unwrap_or(".Loverflow");
        op!(
            self,
            "fmov d0,x0\nfmov d1,x1\n{ins} d0,d0,d1\nfsub d1,d0,d0\nfcmp d1,d1\nb.vs {fail}\nfmov x0,d0"
        );
    }

    // Outside a guard x/0.0 is the zero itself, and 0.0 for a literal of either
    // sign. OTP then evaluates the left side only if it might have an effect.
    fn divide(&mut self, left: &E, right: &E) -> Result<()> {
        let done = self.label();
        let left_first = if left.is_pure_value_constructor() {
            None
        } else {
            Some(self.arg(left)?)
        };
        if right.is_zero_compile_time_number() {
            return self.number("0");
        }
        self.expr(right, false)?;
        op!(self, "adds x2,x0,x0\nb.eq {done}");
        let divisor = self.save(0);
        match left_first {
            Some(slot) => self.load(0, slot),
            None => self.expr(left, false)?,
        }
        self.load(1, divisor);
        self.float("fdiv");
        op!(self, "{done}:");
        Ok(())
    }

    fn begin(&mut self, operator: BinOp) -> (usize, String) {
        let done = self.label();
        let offset = match operator {
            BinOp::And => {
                op!(self, "cbz x0,{done}");
                0
            }
            BinOp::Or => {
                op!(self, "cbnz x0,{done}");
                0
            }
            _ => self.save(0),
        };
        (offset, done)
    }
    fn end(
        &mut self,
        operator: BinOp,
        t: &Type,
        (slot, done): (usize, String),
        tail: bool,
    ) -> Result<()> {
        use BinOp::*;
        if matches!(operator, And | Or) {
            op!(self, "{done}:");
            return Ok(());
        }
        op!(self, "mov x1,x0");
        self.load(0, slot);
        match operator {
            AddInt => op!(self, "adds x0,x0,x1\nb.vs .Loverflow"),
            SubInt => op!(self, "subs x0,x0,x1\nb.vs .Loverflow"),
            MultInt => op!(
                self,
                "smulh x2,x0,x1\nmul x0,x0,x1\ncmp x2,x0,asr #63\nb.ne .Loverflow"
            ),
            DivInt => {
                op!(
                    self,
                    "cmn x1,#1\nb.ne {done}\nnegs xzr,x0\nb.vs .Loverflow\n{done}:\nsdiv x0,x0,x1"
                );
            }
            RemainderInt => op!(
                self,
                "sdiv x2,x0,x1\nmsub x0,x2,x1,x0\ncmp x1,#0\ncsel x0,xzr,x0,eq"
            ),
            Concatenate => self.call("rt_3_mem_join", tail),
            AddFloat | SubFloat | MultFloat | DivFloat => {
                let ins = match operator {
                    AddFloat => "fadd",
                    SubFloat => "fsub",
                    MultFloat => "fmul",
                    _ => "fdiv",
                };
                if self.wide {
                    // Only the division of a guard gets here. `divide` has the others.
                    let zero = operator == DivFloat;
                    if zero {
                        op!(self, "adds x2,x1,x1\nb.eq {done}");
                    }
                    self.float(ins);
                    if zero {
                        let end = self.label();
                        op!(self, "b {end}\n{done}:\nmov x0,x1\n{end}:");
                    }
                    return Ok(());
                }
                op!(self, "fmov s0,w0\nfmov s1,w1\n{ins} s0,s0,s1\nfmov w0,s0");
            }
            LtFloat | LtEqFloat | GtFloat | GtEqFloat => {
                let cond = match operator {
                    LtFloat => "mi",
                    LtEqFloat => "ls",
                    GtFloat => "gt",
                    _ => "ge",
                };
                if self.wide {
                    op!(self, "fmov d0,x0\nfmov d1,x1\nfcmp d0,d1\ncset x0,{cond}");
                } else {
                    op!(self, "fmov s0,w0\nfmov s1,w1\nfcmp s0,s1\ncset x0,{cond}");
                }
            }
            Eq | NotEq if t.is_float() && !self.wide => {
                let cond = if operator == Eq { "eq" } else { "ne" };
                op!(self, "fmov s0,w0\nfmov s1,w1\nfcmp s0,s1\ncset x0,{cond}");
            }
            Eq | NotEq => {
                let k = kind(t, self.wide)?;
                if k == 0 {
                    op!(self, "cmp x0,x1\ncset x0,eq");
                } else {
                    op!(self, "mov x2,#{k}");
                    self.call("rt_7_compare_equal", tail && operator == Eq);
                }
                if operator == NotEq {
                    op!(self, "eor x0,x0,#1");
                }
            }
            LtInt | LtEqInt | GtInt | GtEqInt => {
                let cond = match operator {
                    LtInt => "lt",
                    LtEqInt => "le",
                    GtInt => "gt",
                    _ => "ge",
                };
                op!(self, "cmp x0,x1\ncset x0,{cond}");
            }
            _ => return Err(error("Operator has no native implementation")),
        }
        Ok(())
    }

    fn guard(&mut self, g: &Guard) -> Result<()> {
        let base = self.slots;
        match g {
            Guard::Block { value, .. } => self.guard(value)?,
            Guard::Var { name, .. } => self.var(name)?,
            Guard::BinaryOperator {
                left,
                right,
                operator,
                ..
            } => {
                // As in `divide`, a zero that is written out has no sign.
                if self.wide
                    && *operator == BinOp::DivFloat
                    && matches!(&**right, Guard::Constant(Constant::Float { float_value, .. }) if float_value.value() == 0.0)
                {
                    return self.number("0");
                }
                self.guard(left)?;
                let saved = self.begin(*operator);
                self.guard(right)?;
                self.end(*operator, &left.type_(), saved, false)?;
            }
            Guard::Not { expression, .. } => {
                self.guard(expression)?;
                op!(self, "eor x0,x0,#1");
            }
            Guard::FieldAccess {
                container,
                index: Some(index),
                ..
            } => {
                self.guard(container)?;
                op!(self, "ldr x0,[x0,#{}]", 16 + *index * 8);
            }
            Guard::Constant(c) => match c {
                Constant::Int { int_value, .. } => self.number(&int_value.to_string())?,
                Constant::Float { value, .. } => self.decimal(value)?,
                Constant::String { value, .. } => self.literal(value)?,
                Constant::Record { name, type_, .. } if type_.is_bool() => {
                    self.number(if name == "True" { "1" } else { "0" })?
                }
                _ => return Err(error("Unsupported constant in guard")),
            },
            _ => return Err(error("Unsupported native guard")),
        }
        self.slots = base;
        Ok(())
    }

    fn pattern(&mut self, p: &TypedPattern, slot: usize, next: &str) -> Result<()> {
        match p {
            Pattern::Variable { name, .. } => {
                self.vars.insert(name.to_string(), slot);
            }
            Pattern::Discard { .. } => {}
            Pattern::Int { int_value, .. } => {
                self.number(&int_value.to_string())?;
                self.load(1, slot);
                op!(self, "cmp x0,x1\nb.ne {next}");
            }
            Pattern::Float { value, .. } => {
                self.decimal(value)?;
                self.load(1, slot);
                if self.wide {
                    op!(self, "cmp x0,x1\nb.ne {next}");
                } else {
                    op!(self, "fmov s0,w0\nfmov s1,w1\nfcmp s0,s1\nb.ne {next}");
                }
            }
            Pattern::String { value, .. } => {
                self.literal(value)?;
                self.load(1, slot);
                self.call("rt_7_compare_same_text", false);
                op!(self, "cbz x0,{next}");
            }
            Pattern::BitArray { segments, .. } => {
                let (open, bytes) = match segments.split_last() {
                    Some((last, first))
                        if last.value.is_discard()
                            && matches!(last.options[..], [BitArrayOption::Bytes { .. }]) =>
                    {
                        (true, first)
                    }
                    _ => (false, &segments[..]),
                };
                let short = if open { "lt" } else { "ne" };
                self.load(1, slot);
                op!(self, "ldr x2,[x1]\ncmp x2,#{}\nb.{short} {next}", bytes.len());
                for (i, byte) in bytes.iter().enumerate() {
                    match &*byte.value {
                        _ if !byte.options.is_empty() || i > 63 => return Err(byte_pattern()),
                        Pattern::Discard { .. } => {}
                        Pattern::Int { int_value, .. } => {
                            let value: u8 =
                                int_value.to_string().parse().map_err(|_| byte_pattern())?;
                            op!(self, "ldrb w0,[x1,#{}]\ncmp x0,#{value}\nb.ne {next}", 8 + i);
                        }
                        _ => return Err(byte_pattern()),
                    }
                }
            }
            Pattern::StringPrefix {
                left_side_string,
                left_side_assignment,
                right_side_assignment,
                ..
            } => {
                self.literal(left_side_string)?;
                if let Some(alias) = left_side_assignment {
                    let prefix = self.save(0);
                    self.vars.insert(alias.name.to_string(), prefix);
                }
                let suffix = right_side_assignment.assigned_name();
                self.load(1, slot);
                // Zero signals a miss. A match returns a string pointer,
                // with no need to copy the tail for a discard.
                op!(self, "mov x2,#{}", u8::from(suffix.is_some()));
                self.call("rt_7_compare_prefix", false);
                op!(self, "cbz x0,{next}");
                if let Some(name) = suffix {
                    let rest = self.save(0);
                    self.vars.insert(name.to_string(), rest);
                }
            }
            Pattern::Constructor {
                type_,
                name,
                constructor: Inferred::Known(c),
                arguments,
                ..
            } => {
                self.load(0, slot);
                if type_.is_bool() || type_.is_nil() {
                    let fail = if name == "True" { "cbz" } else { "cbnz" };
                    op!(self, "{fail} x0,{next}");
                } else {
                    op!(
                        self,
                        "ldr x1,[x0]\nmov x2,#{}\ncmp x1,x2\nb.ne {next}",
                        c.constructor_index
                    );
                    for (i, arg) in arguments.iter().enumerate() {
                        self.load(0, slot);
                        op!(self, "ldr x0,[x0,#{}]", 16 + 8 * i);
                        let sub = self.save(0);
                        self.pattern(&arg.value, sub, next)?;
                    }
                }
            }
            Pattern::List { elements, tail, .. } => {
                let mut cell = slot;
                for element in elements {
                    self.load(0, cell);
                    op!(self, "cbz x0,{next}\nldp x0,x1,[x0]");
                    let head = self.save(0);
                    cell = self.save(1);
                    self.pattern(element, head, next)?;
                }
                if let Some(rest) = tail {
                    self.pattern(&rest.pattern, cell, next)?;
                } else {
                    self.load(0, cell);
                    op!(self, "cbnz x0,{next}");
                }
            }
            Pattern::Tuple { elements, .. } => {
                for (i, item) in elements.iter().enumerate() {
                    self.load(0, slot);
                    op!(self, "ldr x0,[x0,#{}]", i * 8);
                    let field = self.save(0);
                    self.pattern(item, field, next)?;
                }
            }
            _ => return Err(error("Unsupported native pattern")),
        }
        Ok(())
    }
}
