//! Every place where a closer can stand, tried in one check. Each place gives the equation
//! another text. All of them stand in one program under names of their own, with a hole for the
//! equation itself, so a large project is checked as often as for one place.
use super::{Target, check_rules, corrected::Corrections, mechanical, moved, placed};
use crate::{
    equations::{Closed, declaration, html},
    repair::{Edit, Reading},
    runtime,
};
use aiv_core::type_::printer::Printer;
use std::collections::{BTreeMap, BTreeSet};

/// One text of the equation, by its place in the program that has all of them.
struct Way {
    name: String,
    start: usize,
    /// The row with the closer.
    at: usize,
    reading: Reading,
}

/// The places that give a right equation, each with its row. Nothing if the texts cannot stand
/// side by side, as for a function that takes its types from a form.
pub(super) fn together(
    config: &str,
    done: &Corrections,
    target: Target,
    module: &str,
    places: &[Reading],
) -> Option<Vec<Reading>> {
    let source = done.text.get(module)?;
    let first = places.first()?.edits.first()?.first()?.start;
    let own = declaration(source, first);
    let equation = &source[own.clone()];
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let name = equation.split(|c| !part(c)).next()?;
    let header = equation.lines().next()?;
    let mut text = source.clone();
    let mut closed = Closed::default();
    if !closed.close(&mut text, own.start + header.find('=')? + 1) {
        return None;
    }
    if !text.ends_with('\n') {
        text.push('\n');
    }
    let mut ways = Vec::new();
    for (i, reading) in places.iter().enumerate() {
        let [edits] = reading.edits.as_slice() else {
            return None;
        };
        let edit = edits.first()?;
        let end = edit.start + edit.from.len();
        if edits.len() > 1 || edit.start < own.start || end > own.end {
            return None;
        }
        let other = format!("{name}_way_{i}");
        if source.contains(&other) {
            return None;
        }
        let mut row = equation.to_owned();
        let at = edit.start - own.start;
        row.replace_range(at..end - own.start, &edit.to);
        let start = text.len();
        let at = start + other.len() + at - name.len();
        text.push_str(&other);
        text.push_str(&row[name.len()..]);
        text.push('\n');
        ways.push(Way {
            name: other,
            start,
            at,
            reading: reading.clone(),
        });
    }
    let mut next = done.text.clone();
    next.insert(module.to_owned(), text);
    let mut seen = BTreeSet::new();
    let app = loop {
        let mut error = match check_rules(config, &mut next.clone(), target) {
            Ok(app) => break Some(app),
            Err(mut error) => match error.hidden.take() {
                Some(hidden) => *hidden,
                None if error.code == "P011" => break None,
                None => error,
            },
        };
        let known = next.get(&error.module).map_or("", String::as_str);
        let again = !seen.insert((error.module.clone(), runtime::shape_id(known)));
        if seen.len() > 32 {
            return None;
        }
        if let Some(edits) = mechanical(&error).filter(|_| !again) {
            for edit in edits.to_vec() {
                apply(&mut next, &mut ways, module, &edit);
            }
            continue;
        }
        let elsewhere = (error.module.clone(), error.offset as usize);
        // Each fault takes the text away that it stands in.
        let others = error
            .cause
            .as_mut()
            .map(|cause| std::mem::take(&mut cause.others));
        let all = std::iter::once(error).chain(others.into_iter().flatten());
        let places: Vec<_> = all
            .filter(|error| error.module == module)
            .map(|error| error.offset as usize)
            .collect();
        let mut wrong = false;
        for i in (0..ways.len()).rev() {
            let own = declaration(&next[module], ways[i].start);
            if places.iter().any(|at| own.contains(at) || *at == own.end) {
                wrong = true;
                ways.remove(i);
                let from = next[module][own.clone()].to_owned();
                let edit = Edit {
                    module: module.into(),
                    start: own.start,
                    from,
                    to: String::new(),
                    why: None,
                };
                apply(&mut next, &mut ways, module, &edit);
            }
        }
        // What is wrong somewhere else is wrong with each of them. A hole takes its place.
        let (home, at) = elsewhere;
        if !wrong
            && !next
                .get_mut(&home)
                .is_some_and(|text| closed.close(text, at))
        {
            break None;
        }
    };
    if ways.is_empty() {
        return None;
    }
    // A caller can tell two texts apart only by their types.
    let mut types: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    if let Some(app) = &app {
        let ast = &app.modules[module];
        for (i, way) in ways.iter().enumerate() {
            let mut functions = ast.definitions.functions.iter();
            let fun = functions
                .find(|fun| fun.name.as_ref().is_some_and(|(_, name)| *name == way.name))?;
            let mut printer = Printer::new(&ast.names);
            let takes = fun
                .arguments
                .iter()
                .map(|arg| html::shown(&mut printer, &arg.type_));
            let takes = takes.collect::<Vec<_>>().join(",");
            let shown = format!("{takes}->{}", html::shown(&mut printer, &fun.return_type));
            types.entry(shown).or_default().push(i);
        }
    }
    let mut right: BTreeSet<usize> = (0..ways.len()).collect();
    if types.len() > 1 {
        let faults = |own: &Vec<usize>| {
            let edits = &ways[own[0]].reading.edits[0];
            let placed = placed(config, done, &done.text, target, module, edits, true)?;
            placed.here.is_none().then_some(placed.faults.len())
        };
        let found: Vec<_> = types.values().map(|own| (faults(own), own)).collect();
        let least = found.iter().filter_map(|(faults, _)| *faults).min()?;
        let kept = found
            .into_iter()
            .filter(|(faults, _)| *faults == Some(least));
        right = kept.flat_map(|(_, own)| own.iter().copied()).collect();
    }
    let text = &next[module];
    let ways = ways
        .into_iter()
        .enumerate()
        .filter(|(i, _)| right.contains(i));
    let ways = ways.map(|(_, way)| {
        let row = text.lines().nth(crate::position(text, way.at).0 - 1);
        let row = row.unwrap_or_default().trim();
        let row = row
            .strip_prefix(&way.name)
            .map_or(row.to_owned(), |rest| format!("{name}{rest}"));
        Reading {
            row: Some(row),
            ..way.reading
        }
    });
    Some(ways.collect())
}

fn apply(next: &mut BTreeMap<String, String>, ways: &mut [Way], module: &str, edit: &Edit) {
    let Some(source) = next.get_mut(&edit.module) else {
        return;
    };
    edit.apply(source);
    if edit.module == module {
        for way in ways {
            way.start = moved(way.start, edit);
            way.at = moved(way.at, edit);
        }
    }
}
