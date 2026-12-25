//! Resolve the small, closed instruction vocabulary emitted by this compiler.
//! This is an internal representation. User-supplied assembly is never read.
use super::{elf, encode};
use std::collections::{BTreeMap, BTreeSet};

type Sections<'a> = BTreeMap<&'a str, Vec<&'a str>>;

fn sections(source: &str) -> Result<Sections<'_>, String> {
    let mut all = Sections::new();
    let mut current = None;
    for line in source.lines().map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(header) = line.strip_prefix(".section ") {
            let name = header.split_once(',').ok_or("Malformed section")?.0;
            if all.insert(name, vec![]).is_some() {
                return Err(format!("Duplicate section {name}"));
            }
            current = all.get_mut(name);
        } else {
            current
                .as_mut()
                .ok_or("Statement outside section")?
                .push(line);
        }
    }
    Ok(all)
}

// Each function is an independent section. Both calls and tail branches
// retain their destinations. Literal pools are reached via ADRP.
fn reachable(all: &Sections<'_>) -> Result<BTreeSet<String>, String> {
    let mut seen = BTreeSet::new();
    let mut pending = vec![String::from(".text.start")];
    while let Some(node) = pending.pop() {
        if !seen.insert(node.clone()) {
            continue;
        }
        let lines = all
            .get(node.as_str())
            .ok_or_else(|| format!("Missing {node}"))?;
        for &line in lines {
            if let Some(label) = line.strip_prefix("b ").or_else(|| line.strip_prefix("bl ")) {
                if !label.starts_with('.') {
                    pending.push(format!(".text.{label}"));
                }
            } else if let Some((_, label)) =
                line.strip_prefix("adrp ").and_then(|s| s.split_once(','))
                && label.starts_with(".L")
            {
                pending.push(format!(".rodata.{label}"));
            }
        }
    }
    Ok(seen)
}

fn define(labels: &mut BTreeMap<String, u64>, key: &str, address: u64) -> Result<(), String> {
    if labels.insert(key.to_owned(), address).is_some() {
        return Err(format!("Duplicate native label {key}"));
    }
    Ok(())
}

/// The label that a branch goes to.
fn target(line: &str) -> Option<&str> {
    let (op, args) = line.split_once(' ')?;
    (matches!(op, "b" | "bl" | "cbz" | "cbnz") || op.starts_with("b."))
        .then(|| args.rsplit(',').next().unwrap_or(args))
}

/// Say which function is too large, in the names of its source.
fn too_far(line: &str, pc: u64, functions: &BTreeMap<String, u64>) -> String {
    if line.starts_with("b ") || line.starts_with("bl ") {
        return "The program has more than 128 MiB of code, and a call cannot reach further on ARM64."
            .into();
    }
    let symbol = functions
        .iter()
        .filter(|(_, at)| **at <= pc)
        .max_by_key(|(_, at)| **at)
        .map_or("", |(name, _)| name);
    format!(
        "The function {} has more than 1 MiB of code, and a condition cannot skip more than that on ARM64. Divide it into smaller functions.",
        source_name(symbol)
    )
}

/// `aiv_11_shop$ticket_price` is the function price of the module shop/ticket.
fn source_name(symbol: &str) -> String {
    let split = || {
        let (length, rest) = symbol.strip_prefix("aiv_")?.split_once('_')?;
        let (module, name) = rest.split_at_checked(length.parse().ok()?)?;
        let name = name.strip_prefix('_')?;
        let name = name.strip_suffix(".compute").unwrap_or(name);
        Some(format!("{}.{name}", module.replace('$', "/")))
    };
    split().unwrap_or_else(|| symbol.to_owned())
}

pub(super) fn assemble(source: &str) -> Result<Vec<u8>, String> {
    let all = sections(source)?;
    let live = reachable(&all)?;
    let mut labels = BTreeMap::new();
    let mut functions = BTreeMap::new();
    let mut instructions = Vec::new();
    for (&name, lines) in &all {
        if !name.starts_with(".text.") || !live.contains(name) {
            continue;
        }
        for &line in lines {
            if line == ".p2align 2"
                || line.starts_with(".global ")
                || line.starts_with(".type ")
                || line.starts_with(".size ")
            {
                continue;
            }
            if let Some(key) = line.strip_suffix(':') {
                let pc = elf::TEXT + instructions.len() as u64 * 4;
                define(&mut labels, key, pc)?;
                if !key.starts_with('.') {
                    define(&mut functions, key, pc)?;
                }
            } else {
                instructions.push(line);
            }
        }
    }
    let text_bytes = instructions.len() as u64 * 4;
    let base = elf::data_address(text_bytes);
    let mut data = Vec::new();
    for (&name, lines) in &all {
        if !name.starts_with(".rodata.") || !live.contains(name) {
            continue;
        }
        for &line in lines {
            if line == ".p2align 3" {
                data.resize(data.len().next_multiple_of(8), 0);
            } else if let Some((label, n)) = line.split_once(": .quad ") {
                define(&mut labels, label, base + data.len() as u64)?;
                data.extend_from_slice(
                    &n.parse::<u64>()
                        .map_err(|_| "Invalid literal size")?
                        .to_le_bytes(),
                );
            } else if let Some(values) = line.strip_prefix(".byte ") {
                for value in values.split(',') {
                    data.push(value.parse::<u8>().map_err(|_| "Invalid literal byte")?);
                }
            } else {
                return Err(format!("Bad data directive {line}"));
            }
        }
    }
    let zero = elf::bss_address(text_bytes, data.len() as u64);
    let mut bss = 0u64;
    for &line in all.get(".bss.machine").ok_or("Missing machine state")? {
        if line == ".p2align 4" {
            bss = bss.next_multiple_of(16);
        } else if let Some((label, count)) = line.split_once(": .skip ") {
            define(&mut labels, label, zero + bss)?;
            bss = bss
                .checked_add(count.parse::<u64>().map_err(|_| "Invalid reservation")?)
                .ok_or("Invalid BSS layout")?;
        } else {
            return Err(format!("Bad BSS directive {line}"));
        }
    }
    let mut text = Vec::with_capacity(text_bytes as usize);
    for line in instructions {
        let pc = elf::TEXT + text.len() as u64;
        let word = encode::instruction(line, pc, &labels).map_err(|e| {
            let far = target(line).is_some_and(|label| labels.contains_key(label));
            match far {
                true => too_far(line, pc, &functions),
                false => format!("At {pc:#x}, {line} · {e}"),
            }
        })?;
        text.extend_from_slice(&word.to_le_bytes());
    }
    elf::executable(&text, &data, bss, &functions)
}
