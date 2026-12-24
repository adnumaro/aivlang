// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Two versions of one form that began as the same. Git cannot merge a form,
//! because its bytes are no text. Its fields can be: what one side changed is
//! taken, and a list is settled entry by entry, because no list of a form has an
//! order that means something. Anything else is somebody's decision. Then the name stays open, so nothing
//! builds before it is taken, and both values are said.
use super::{Slot, file::Sheet};
use std::collections::BTreeSet;

/// A name with two values, and none that the Kit could choose.
#[derive(Debug, PartialEq)]
pub struct Clash {
    pub name: String,
    pub base: String,
    pub ours: String,
    pub theirs: String,
}

/// What a sheet says about a name, in one word where it says nothing.
const OPEN: &str = "?";
const NOTHING: &str = "nothing";

fn said(sheet: &Sheet, name: &str) -> String {
    let kind = sheet.kind();
    if kind.is_place(name) {
        return match sheet.places().get(name) {
            Some(value) => value.clone().unwrap_or(OPEN.into()),
            None => kind.usual(name).unwrap_or(NOTHING.into()),
        };
    }
    sheet.get(name).unwrap_or(OPEN).into()
}

/// The entries of a list. None for a word that stands for all of them.
fn entries(sheet: &Sheet, name: &str, value: &str) -> Option<BTreeSet<String>> {
    let field = sheet.kind().about(name).filter(|field| field.lists())?;
    match value {
        "any" | OPEN => None,
        "none" => Some(BTreeSet::new()),
        value => {
            let slot = Slot {
                name: name.into(),
                field,
                value: Some(value),
            };
            Some(slot.items().ok()?.into_iter().map(str::to_owned).collect())
        }
    }
}

/// Settle one name, or leave it open and say why.
fn settle(new: &mut Sheet, clashes: &mut Vec<Clash>, sides: [&Sheet; 3], name: &str) {
    let [was, own, other] = sides.map(|sheet| said(sheet, name));
    let of = |value: &str| entries(new, name, value);
    let value = if own == other || other == was {
        Some(own.clone())
    } else if own == was {
        Some(other.clone())
    } else {
        let was = if was == OPEN { Some(BTreeSet::new()) } else { of(&was) };
        match (was, of(&own), of(&other)) {
            // An entry that a side added is in, and one that a side took out is out.
            (Some(was), Some(own), Some(other)) => {
                let kept = |entry: &&String| {
                    let both = own.contains(*entry) && other.contains(*entry);
                    both || !was.contains(*entry)
                };
                let all: Vec<_> = own.union(&other).filter(kept).cloned().collect();
                Some(if all.is_empty() { "none".into() } else { all.join(", ") })
            }
            _ => None,
        }
    };
    let taken = match value.as_deref() {
        None => false,
        Some(NOTHING) => true,
        Some(OPEN) => new.leave(name),
        // Two entries can each be right and not fit into one list.
        Some(value) => new.set(name, value).is_ok(),
    };
    if !taken {
        new.leave(name);
        clashes.push(Clash {
            name: name.into(),
            base: was,
            ours: own,
            theirs: other,
        });
    }
}

/// One form from two. Without a common beginning both sides began with none.
pub fn merge(base: Option<&Sheet>, ours: &Sheet, theirs: &Sheet) -> (Sheet, Vec<Clash>) {
    let kind = ours.kind();
    let blank = Sheet::new(kind);
    let base = base.unwrap_or(&blank);
    let (mut new, mut clashes) = (blank.clone(), Vec::new());
    for field in kind.fields {
        settle(&mut new, &mut clashes, [base, ours, theirs], field.name);
    }
    // A part that nobody has to fill says as much as one that is not there.
    let free = kind.part.fields.iter().all(|field| field.start != OPEN);
    let all = [base, ours, theirs].map(|sheet| sheet.parts().iter());
    let parts: BTreeSet<_> = all.into_iter().flatten().collect();
    for part in parts {
        let mut started = blank.clone();
        started.add(part);
        let names: Vec<_> = started.slots(part).into_iter().map(|s| s.name).collect();
        let [b, o, t] = [base, ours, theirs].map(|sheet| sheet.parts().contains(part));
        if free || o && t {
            let or = |sheet, own| if own { sheet } else { &started };
            let sides = [or(base, b), or(ours, o), or(theirs, t)];
            for name in &names {
                settle(&mut new, &mut clashes, sides, name);
            }
            continue;
        }
        // One side has the part, or none does.
        let holder = if o { ours } else { theirs };
        let changed = |name: &String| b && holder.get(name) != base.get(name);
        if !(o || t) || b && !names.iter().any(changed) {
            continue;
        }
        for name in &names {
            let own = holder.get(name);
            if !changed(name) {
                new.accept(name, own);
                continue;
            }
            // The other side took out what this one changed.
            new.leave(name);
            let own = own.unwrap_or(OPEN).to_owned();
            let gone = "removed".to_owned();
            let (ours, theirs) = if o { (own, gone) } else { (gone, own) };
            clashes.push(Clash {
                name: name.clone(),
                base: said(base, name),
                ours,
                theirs,
            });
        }
    }
    let places = [base, ours, theirs].map(|sheet| sheet.places().keys());
    let places: BTreeSet<_> = places.into_iter().flatten().collect();
    for name in places {
        settle(&mut new, &mut clashes, [base, ours, theirs], name);
    }
    (new, clashes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(values: &[(&str, &str)]) -> Sheet {
        let mut sheet = Sheet::default();
        for (name, value) in values {
            assert!(sheet.set(name, value).is_ok(), "{name}={value}");
        }
        sheet
    }

    fn change(sheet: &Sheet, values: &[(&str, &str)]) -> Sheet {
        let mut sheet = sheet.clone();
        for (name, value) in values {
            assert!(sheet.set(name, value).is_ok(), "{name}={value}");
        }
        sheet
    }

    #[test]
    fn two_versions_of_a_form_become_one() {
        let base = sheet(&[
            ("host", "localhost"),
            ("port", "443"),
            ("keep", "request-id"),
            ("pay.method", "POST"),
            ("pay.accept", "200"),
            ("Order.id", "a.id"),
        ]);
        let ours = change(
            &base,
            &[
                ("port", "8443"),
                ("keep", "request-id, etag"),
                ("find.method", "GET"),
                ("Order.id", "b.id"),
            ],
        );
        let theirs = change(
            &base,
            &[
                ("host", "pay.example.test"),
                ("keep", "x-lag, request-id"),
                ("pay.accept", "201"),
                ("Order.note", "meta.note"),
            ],
        );
        let (new, clashes) = merge(Some(&base), &ours, &theirs);
        assert_eq!(clashes, []);
        for (name, value) in [
            ("host", "pay.example.test"),
            ("port", "8443"),
            ("keep", "etag, request-id, x-lag"),
            ("find.method", "GET"),
            ("pay.accept", "201"),
            ("Order.id", "b.id"),
            ("Order.note", "meta.note"),
        ] {
            assert_eq!(new.get(name), Some(value), "{name}");
        }
        // The side that is called ours says nothing about the result.
        assert!(merge(Some(&base), &theirs, &ours).0 == new);
        assert!(merge(Some(&base), &ours, &ours).0 == ours);
        assert!(merge(Some(&base), &base, &theirs).0 == theirs);
        assert!(merge(Some(&base), &ours, &base).0 == ours);
    }

    #[test]
    fn what_two_sides_decided_stays_open_and_is_named() {
        let base = sheet(&[
            ("port", "443"),
            ("fixed", "x-version \"1\""),
            ("pay.accept", "200, 201"),
            ("Order.id", "a.id"),
        ]);
        let ours = change(
            &base,
            &[
                ("port", "1"),
                ("fixed", "x-version \"2\""),
                ("Order.id", "id"),
            ],
        );
        let theirs = change(
            &base,
            &[
                ("port", "2"),
                ("fixed", "x-version \"3\""),
                ("Order.id", "b.id"),
            ],
        );
        let (new, clashes) = merge(Some(&base), &ours, &theirs);
        let said: Vec<_> = clashes
            .iter()
            .map(|c| [&*c.name, &*c.base, &*c.ours, &*c.theirs])
            .collect();
        assert_eq!(
            said,
            [
                ["port", "443", "1", "2"],
                // One header with two texts is no list.
                [
                    "fixed",
                    "x-version \"1\"",
                    "x-version \"2\"",
                    "x-version \"3\""
                ],
                ["Order.id", "a.id", "id", "b.id"],
            ]
        );
        for [name, ..] in said {
            assert_eq!(new.get(name), None, "{name}");
        }
        // An open name survives the file, and a later merge takes what one side says.
        let bytes = super::super::file::write("shop", &new);
        assert_eq!(super::super::file::read(&bytes), Some(("shop".into(), new.clone())));
        let decided = change(&new, &[("port", "2"), ("fixed", "none"), ("Order.id", "id")]);
        let (again, clashes) = merge(Some(&new), &new, &decided);
        assert!(clashes.is_empty() && again == decided);
    }

    #[test]
    fn a_list_is_settled_entry_by_entry() {
        let base = sheet(&[("pay.method", "POST"), ("pay.refuse", "400, 402")]);
        for (ours, theirs, both) in [
            ("400", "400, 402, 409", "400, 409"),
            ("400", "402", "none"),
            ("none", "400, 402, 409", "409"),
            ("400, 409", "402, 409, 422", "409, 422"),
            ("400, 402", "none", "none"),
        ] {
            let [ours, theirs] = [ours, theirs].map(|own| change(&base, &[("pay.refuse", own)]));
            for sides in [[&ours, &theirs], [&theirs, &ours]] {
                let (new, clashes) = merge(Some(&base), sides[0], sides[1]);
                assert_eq!((new.get("pay.refuse"), clashes.len()), (Some(both), 0));
            }
        }
    }

    #[test]
    fn a_call_that_one_side_took_out() {
        let base = sheet(&[("pay.method", "POST"), ("pay.accept", "200")]);
        let mut without = base.clone();
        assert!(without.remove("pay"));
        let (new, clashes) = merge(Some(&base), &without, &change(&base, &[("port", "1")]));
        assert!(clashes.is_empty() && new.parts().is_empty() && new.get("port") == Some("1"));
        let changed = change(&base, &[("pay.accept", "201")]);
        let (new, clashes) = merge(Some(&base), &without, &changed);
        assert_eq!(new.get("pay.method"), Some("POST"));
        assert_eq!((new.get("pay.accept"), clashes.len()), (None, 1));
        assert_eq!((&*clashes[0].ours, &*clashes[0].theirs), ("removed", "201"));
        // Without a common beginning both sides started with nothing.
        let (new, clashes) = merge(None, &base, &change(&base, &[("port", "1")]));
        assert!(clashes.is_empty() && new == change(&base, &[("port", "1")]));
    }
}
