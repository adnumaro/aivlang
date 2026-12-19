use crate::{
    Diagnostic, EXT, Effects, MANIFEST, Policy, backend, effects, once, resources, runtime, syntax,
};
use gleam_core::{
    ast::{TypedModule, UntypedModule},
    build::Target,
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    entry: String,
    modules: BTreeMap<String, Policy>,
}

pub struct Checked {
    pub entry: String,
    pub modules: BTreeMap<String, TypedModule>,
    pub effects: Effects,
    pub builtins: BTreeMap<String, TypedModule>,
    pub policies: BTreeMap<String, Policy>,
}

fn valid_name(name: &str) -> bool {
    name.split('/').all(|segment| {
        segment.starts_with(|c: char| c.is_ascii_lowercase())
            && segment
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    })
}

fn scan(
    base: &Path,
    path: &Path,
    sources: &mut BTreeMap<String, String>,
) -> Result<(), Diagnostic> {
    for child in fs::read_dir(path)
        .map_err(|e| Diagnostic::project("A004", format!("{} · {e}", path.display())))?
    {
        let child = child?;
        let kind = child.file_type()?;
        let file = child.path();
        if kind.is_dir() {
            scan(base, &file, sources)?;
            continue;
        }
        if file.file_name().is_some_and(|s| s == ".DS_Store") && kind.is_file() {
            continue;
        }
        if !kind.is_file() || !file.extension().is_some_and(|ext| ext == EXT) {
            return Err(Diagnostic::project(
                "A004",
                format!(
                    "Only .{EXT} source files are allowed in src/. Symbolic links are forbidden · {}",
                    file.display()
                ),
            ));
        }
        let name = file.strip_prefix(base).unwrap().with_extension("");
        let name = name
            .to_str()
            .unwrap_or("")
            .replace(std::path::MAIN_SEPARATOR, "/");
        if !valid_name(&name)
            || name == "aiv"
            || name.starts_with("aiv/")
            || name == "aiv_rt"
            || name == "aiv_entry"
            || name == "gleam"
        {
            return Err(Diagnostic::project(
                "A004",
                format!("Invalid or reserved module name · {}", file.display()),
            ));
        }
        sources.insert(name, fs::read_to_string(&file)?);
    }
    Ok(())
}

pub fn load(root: &Path) -> Result<BTreeMap<String, String>, Diagnostic> {
    let path = root.join("src");
    if !path.is_dir() || path.is_symlink() {
        return Err(Diagnostic::project(
            "A004",
            format!(
                "Source directory {} is missing or is a symbolic link.",
                path.display()
            ),
        ));
    }
    let mut sources = BTreeMap::new();
    scan(&path, &path, &mut sources)?;
    Ok(sources)
}

fn order(parsed: &BTreeMap<String, UntypedModule>) -> Result<Vec<String>, Diagnostic> {
    fn visit(
        name: &str,
        parsed: &BTreeMap<String, UntypedModule>,
        stack: &mut Vec<String>,
        seen: &mut BTreeSet<String>,
        out: &mut Vec<String>,
    ) -> Result<(), Diagnostic> {
        if seen.contains(name) {
            return Ok(());
        }
        stack.push(name.to_owned());
        for (dep, span) in parsed[name].dependencies(Target::Erlang) {
            let dep = dep.as_str();
            if let Some(start) = stack.iter().position(|m| m == dep) {
                let cycle = stack[start..].join(" → ");
                return Err(Diagnostic::at(
                    "A007",
                    name,
                    span.start,
                    format!("Circular dependency · {cycle} → {dep}"),
                ));
            }
            if !parsed.contains_key(dep) {
                return Err(Diagnostic::at(
                    "A005",
                    name,
                    span.start,
                    format!("Module {dep} does not exist."),
                ));
            }
            visit(dep, parsed, stack, seen, out)?;
        }
        stack.pop();
        seen.insert(name.to_owned());
        out.push(name.to_owned());
        Ok(())
    }
    let mut out = vec![];
    let mut seen = BTreeSet::new();
    for name in parsed.keys() {
        visit(name, parsed, &mut vec![], &mut seen, &mut out)?;
    }
    Ok(out)
}

pub fn check(root: &Path, sources: &mut BTreeMap<String, String>) -> Result<Checked, Diagnostic> {
    let file = root.join(MANIFEST);
    let config = fs::read_to_string(&file)
        .map_err(|e| Diagnostic::project("A000", format!("{} · {e}", file.display())))?;
    let Manifest {
        entry,
        modules: mut policies,
    } = toml::from_str(&config)
        .map_err(|e| Diagnostic::project("A000", format!("{MANIFEST} · {e}")))?;
    if let Some(name) = policies.keys().find(|name| name.starts_with("aiv/")) {
        return Err(Diagnostic::project(
            "A005",
            format!("Missing or reserved module · {name}"),
        ));
    }
    let mut stores = resources::expand(&mut policies)?;
    let mut contracts = Effects::new();
    let mut parsed = BTreeMap::new();
    for (name, src) in sources.iter() {
        let policy = policies.get(name).ok_or_else(|| {
            Diagnostic::at(
                "A001",
                name,
                0,
                format!("Module not declared in {MANIFEST}."),
            )
        })?;
        let (lowered, rows) = syntax::lower(name, src)?;
        let ast = backend::parse(name, &lowered)?;
        for (dep, span) in ast.dependencies(Target::Erlang) {
            if !policy.imports.contains(dep.as_str()) {
                return Err(Diagnostic::at(
                    "A002",
                    name,
                    span.start,
                    format!(
                        "Forbidden import · {name} → {dep}. Allowed imports: {:?}",
                        policy.imports
                    ),
                ));
            }
        }
        contracts.extend(rows);
        parsed.insert(name.clone(), ast);
    }
    if policies.values().any(|p| p.imports.contains("aiv/dict")) {
        let name = "aiv/dict";
        let src = include_str!("../runtime/dict.gleam");
        parsed.insert(name.to_string(), backend::parse(name, src)?);
        sources.insert(name.to_string(), src.to_string());
    }
    for (name, src) in runtime::BUILTINS {
        sources.insert(name.to_string(), src.to_string());
        parsed.insert(name.to_string(), backend::parse(name, src)?);
    }
    for resource in &stores {
        let name = format!("{}{resource}", resources::PREFIX);
        let source = resources::source(resource);
        parsed.insert(name.clone(), backend::parse(&name, &source)?);
        sources.insert(name, source);
    }
    if !policies.contains_key(&entry) {
        return Err(Diagnostic::project(
            "A005",
            format!("Entry point {entry} is missing from modules."),
        ));
    }
    for resource in once::install(&mut policies, &mut contracts, &mut stores)? {
        let name = format!("{}{resource}", once::PREFIX);
        let source = once::source(&resource);
        parsed.insert(name.clone(), backend::parse(&name, &source)?);
        sources.insert(name, source);
    }
    for (name, policy) in &policies {
        if !parsed.contains_key(name) {
            return Err(Diagnostic::project(
                "A005",
                format!("Missing or reserved module · {name}"),
            ));
        }
        for dep in &policy.imports {
            if !parsed.contains_key(dep) {
                return Err(Diagnostic::project(
                    "A005",
                    format!("Import grant {name} → {dep} has no target module."),
                ));
            }
        }
        for operation in policy.calls.iter().flatten() {
            let valid = operation.split_once('.').is_some_and(|(target, function)| {
                policy.imports.contains(target)
                    && policies
                        .get(target)
                        .is_some_and(|p| p.exports.contains(function))
            });
            if !valid {
                return Err(Diagnostic::project(
                    "A010",
                    format!("Operation unavailable to {name} in {MANIFEST} · {operation}"),
                ));
            }
        }
    }

    let order = order(&parsed)?;
    // The loader reserves aiv/ for the compiler, including generated stores.
    let (builtins, modules): (BTreeMap<_, _>, BTreeMap<_, _>) =
        backend::infer(&order, parsed, sources)?
            .into_iter()
            .partition(|(name, _)| name.starts_with("aiv/"));
    let effects = effects::analyze(&modules, &policies, &contracts, &stores)?;
    if !modules[&entry].definitions.functions.iter().any(|f| {
        f.name.as_ref().is_some_and(|(_, n)| n == "main")
            && f.publicity.is_public()
            && f.arguments.is_empty()
    }) {
        return Err(Diagnostic::at(
            "A009",
            &entry,
            0,
            "The entry module must export a main() function with no arguments.",
        ));
    }
    Ok(Checked {
        entry,
        modules,
        effects,
        builtins,
        policies,
    })
}
