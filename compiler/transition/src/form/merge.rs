// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Two versions of one form that began as the same. Git cannot merge a form,
//! because its bytes are no text. Its fields can be: what one side changed is
//! taken, and a list is settled entry by entry, because no list of a form has an
//! order that means something. In a list of pairs the first word is the entry, so a
//! side that takes it out and a side that changes it do not agree. Neither do two
//! values that began with none. Anything else is somebody's decision. Then the name
//! stays open, so nothing builds before it is taken, and both values are said.
use super::{Slot, file::Sheet};
use std::collections::{BTreeMap, BTreeSet};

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
            None => kind.usual(sheet, name).unwrap_or(NOTHING.into()),
        };
    }
    sheet.get(name).unwrap_or(OPEN).into()
}

/// The entries of a list, each under what names it: the first word of a pair, or all
/// of it. None for a word that stands for every one.
fn entries(sheet: &Sheet, name: &str, value: &str) -> Option<BTreeMap<String, String>> {
    let field = sheet.kind().about(name).filter(|field| field.lists())?;
    match value {
        "any" | OPEN => None,
        "none" | NOTHING => Some(BTreeMap::new()),
        value => {
            let slot = Slot {
                name: name.into(),
                field,
                value: Some(value),
            };
            let key = |item: &str| match field.pairs() {
                true => item.split(' ').next().unwrap_or(item).to_owned(),
                false => item.to_owned(),
            };
            Some(slot.items().ok()?.into_iter().map(|item| (key(item), item.to_owned())).collect())
        }
    }
}

/// What two sides made of one value. None if each changed it in its own way.
fn either<T: PartialEq>(was: T, own: T, other: T) -> Option<T> {
    match () {
        _ if own == other || other == was => Some(own),
        _ if own == was => Some(other),
        _ => None,
    }
}

/// A list from two, or none if they do not agree on one of its entries.
fn joined(sides: [&BTreeMap<String, String>; 3]) -> Option<String> {
    let keys: BTreeSet<_> = sides.iter().flat_map(|side| side.keys()).collect();
    let mut all = Vec::new();
    for key in keys {
        let [was, own, other] = sides.map(|side| side.get(key));
        all.extend(either(was, own, other)?.cloned());
    }
    Some(if all.is_empty() { "none".into() } else { all.join(", ") })
}

/// Settle one name, or leave it open and say why. Without a common beginning nobody
/// said anything before.
fn settle(new: &mut Sheet, clashes: &mut Vec<Clash>, sides: [Option<&Sheet>; 3], name: &str) {
    // Only the Kit writes such a list, from what the program does. So nobody has to choose, and a
    // side that does not have it says that nobody was in it.
    let found = new.kind().is_place(name) && new.kind().about(name).is_some_and(|field| field.lists());
    let blank = if found { NOTHING } else { OPEN };
    let [was, own, other] = sides.map(|sheet| sheet.map_or(blank.into(), |sheet| said(sheet, name)));
    let of = |value: &str| entries(new, name, value);
    let value = either(&was, &own, &other).cloned().or_else(|| match (was.as_str(), own.as_str(), other.as_str()) {
        // A name that says nothing gives way to one that says something.
        (OPEN, NOTHING, value) | (OPEN, value, NOTHING) => Some(value.to_owned()),
        _ => joined([&of(&was)?, &of(&own)?, &of(&other)?]),
    });
    let taken = match value.as_deref() {
        None => false,
        Some(NOTHING) => true,
        Some("none") if found => true,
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

/// One form from two. Without a common beginning each value that both give is a
/// decision of both.
pub fn merge(before: Option<&Sheet>, ours: &Sheet, theirs: &Sheet) -> (Sheet, Vec<Clash>) {
    let kind = ours.kind();
    let blank = Sheet::new(kind);
    let base = before.unwrap_or(&blank);
    let (mut new, mut clashes) = (blank.clone(), Vec::new());
    for field in kind.fields {
        settle(&mut new, &mut clashes, [before, Some(ours), Some(theirs)], field.name);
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
        if o && t || free && before.is_some() {
            let or = |sheet, own| Some(if own { sheet } else { &started });
            let sides = [before.and_then(|base| or(base, b)), or(ours, o), or(theirs, t)];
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
        settle(&mut new, &mut clashes, [before, Some(ours), Some(theirs)], name);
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

    /// Two sides that began with nothing, or that say two things about one pair.
    #[test]
    fn what_no_side_can_settle_alone_waits_for_somebody() {
        let form = |whole: &str, values: &[(&str, &str)]| {
            let mut sheet = Sheet::new(crate::form::find(whole).unwrap().0);
            for (name, value) in values {
                assert!(sheet.set(name, value).is_ok(), "{name}={value}");
            }
            sheet
        };
        let records = |update: &str| form("records/a", &[("create", "p.create"), ("update", update)]);
        let base = records("approve p.approve, edit p.edit");
        for (ours, theirs, both) in [
            ("edit p.edit", "approve p.all, edit p.edit", None),
            ("approve p.one, edit p.edit", "approve p.two, edit p.edit", None),
            ("edit p.edit", "approve p.approve, edit p.all", Some("edit p.all")),
            ("none", "none", Some("none")),
            (
                "add p.add, approve p.approve, edit p.edit",
                "approve p.all, edit p.edit",
                Some("add p.add, approve p.all, edit p.edit"),
            ),
        ] {
            let [ours, theirs] = [ours, theirs].map(records);
            for sides in [[&ours, &theirs], [&theirs, &ours]] {
                let (new, clashes) = merge(Some(&base), sides[0], sides[1]);
                assert_eq!((new.get("update"), clashes.len()), (both, usize::from(both.is_none())));
            }
        }
        // Each branch added the form. What only one of them opened or named is no clash.
        let module = |calls: &str, more: &[(&str, &str)]| {
            form("modules/a", &[&[("exports", "none"), ("calls", calls)], more].concat())
        };
        let (new, clashes) = merge(None, &module("none", &[]), &module("any", &[("f.goal", "Pay")]));
        let said: Vec<_> = clashes.iter().map(|c| [&*c.name, &*c.base, &*c.ours, &*c.theirs]).collect();
        assert_eq!(said, [["calls", "?", "none", "any"]]);
        assert_eq!((new.get("calls"), new.get("f.goal")), (None, Some("Pay")));
        let access = |role: &str| form("access/a", &[("title", role)]);
        let (new, clashes) = merge(None, &access("editor"), &access("member"));
        assert_eq!((new.get("title"), clashes.len()), (None, 1));
        let (_, clashes) = merge(None, &form("access/a", &[]), &access("member"));
        assert_eq!(clashes.len(), 1, "a field that nobody names is for the owner");
        // A field without a line of its own is about whomever the record is about, on each side.
        let base = form("access/a", &[("about.whom", "nobody")]);
        let ours = form("access/a", &[("about.whom", "owner")]);
        for (theirs, line, left) in [("owner", None, 0), ("above", None, 1)] {
            let theirs = form("access/a", &[("about.whom", "nobody"), ("phone.about", theirs)]);
            for sides in [[&ours, &theirs], [&theirs, &ours]] {
                let (new, clashes) = merge(Some(&base), sides[0], sides[1]);
                assert_eq!((new.get("about.whom"), new.get("phone.about"), clashes.len()), (Some("owner"), line, left));
            }
        }
    }

    /// Nobody decides who learns something. The Kit finds it again in the merged program, and until
    /// then every reader stays whom one side has added.
    #[test]
    fn who_learns_something_waits_for_nobody() {
        let form = |values: &[Option<(&str, &str)>]| {
            let mut sheet = Sheet::new(&crate::form::LEARNS);
            for (name, value) in values.iter().flatten() {
                assert!(sheet.set(name, value).is_ok(), "{name}={value}");
            }
            sheet
        };
        let one = |who: Option<&'static str>| form(&[who.map(|who| ("notes.act.Change", who))]);
        for (base, ours, theirs, both) in [
            (Some("editors"), Some("editors, members"), None, Some("members")),
            (Some("editors, members"), Some("editors"), Some("members"), None),
            (Some("members (one yes or no)"), Some("members"), Some("members (one yes or no), everybody"), Some("everybody, members")),
            (None, Some("editors"), Some("https://map.example"), Some("editors, https://map.example")),
            (Some("editors"), None, None, None),
        ] {
            let [base, ours, theirs] = [base, ours, theirs].map(one);
            for sides in [[&ours, &theirs], [&theirs, &ours]] {
                let (new, clashes) = merge(Some(&base), sides[0], sides[1]);
                assert_eq!((new.get("notes.act.Change"), clashes.len()), (both, 0));
                assert!(new == one(both));
            }
        }
        // Each branch has added the form, with a line of its own and one that both have.
        let (ours, theirs) = (Some(("notes.task.main", "members")), Some(("title.page.One", "everybody")));
        let (new, clashes) = merge(None, &form(&[ours, Some(("memo.act.Keep", "editors"))]), &form(&[theirs, Some(("memo.act.Keep", "members"))]));
        assert!(clashes.is_empty() && new == form(&[ours, theirs, Some(("memo.act.Keep", "editors, members"))]));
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
