//! `aivk people erase`: what an erasure takes and leaves, closing somebody, taking them back, and the
//! end. The host does all of it in the database, because only the host has the keys. The Kit asks the
//! operator, and keeps the list that lies beside the backups.
use super::*;
use crate::kinds::Kind;
use std::io::Write;

/// Whom the operator means: a name, or KIND=KEY for a record that stands for somebody.
fn whom_named(whom: &str) -> Result<()> {
    match whom.split_once('=') {
        None => person_name(whom),
        Some((kind, key)) => {
            person_name(key)?;
            match aiv_transition::form::find(&format!("access/{kind}")) {
                Some(_) => Ok(()),
                None => Err(people_needed("Name a person, or a record that stands for one by its kind and its key, as client=KEY.")),
            }
        }
    }
}

pub(super) fn unconfirmed() -> Diagnostic {
    Diagnostic::project(
        "P407",
        "The host did not confirm this step. Look at the key, at the deployment login and whether PostgreSQL answers, and run the command again. Every step can run twice.",
    )
}

/// The list of everybody who is erased, a line for each: the holder, which is a number, and the day. It has
/// no name. It lies beside the backups, because nothing in the tables says that a newer row was there.
struct List<'a> {
    path: &'a Path,
    text: String,
    lines: BTreeMap<String, String>,
}

impl<'a> List<'a> {
    fn line(line: &str) -> Option<(&str, &str)> {
        let (holder, day) = line.split_once(' ')?;
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        let sort = holder.starts_with("02") || holder.starts_with("03");
        let digits = |b: (usize, u8)| if matches!(b.0, 4 | 7) { b.1 == b'-' } else { b.1.is_ascii_digit() };
        (holder.len() == 34 && sort && holder.bytes().all(hex) && day.len() == 10 && day.bytes().enumerate().all(digits)).then_some((holder, day))
    }

    fn read(path: &'a Path) -> Result<Self> {
        let refuse = |why: String| Diagnostic::project("P467", shown!["Nothing was changed. The list ", Name(&path.display().to_string()), " ", Name(&why)]);
        let mut text = fs::read_to_string(path).map_err(|e| refuse(format!("cannot be read: {e}.")))?;
        // A command that somebody stopped can have left the beginning of a line. It destroys nothing before
        // the whole line is there.
        let whole = text.rfind('\n').map_or(0, |at| at + 1);
        if Self::line(&text[whole..]).is_none() {
            text.truncate(whole);
        }
        let mut lines = BTreeMap::new();
        for (at, line) in text.lines().enumerate().filter(|(_, line)| !line.is_empty()) {
            let (holder, day) = Self::line(line).ok_or_else(|| {
                refuse(format!("has something else in line {}. Every line has 34 hexadecimal digits, a blank and a day, as aivk people erased prints them.", at + 1))
            })?;
            lines.insert(holder.to_owned(), day.to_owned());
        }
        Ok(Self { path, text, lines })
    }

    /// Add whoever is not in it yet. The lines are on the disk when this returns.
    fn add(&mut self, all: &[(String, String)]) -> Result<()> {
        let new: Vec<_> = all.iter().filter(|(holder, _)| !self.lines.contains_key(holder)).cloned().collect();
        let end = if self.text.is_empty() || self.text.ends_with('\n') { "" } else { "\n" };
        if new.is_empty() && end.is_empty() {
            return Ok(());
        }
        let more = end.to_owned() + &new.iter().map(|(holder, day)| format!("{holder} {day}\n")).collect::<String>();
        let write = || {
            let mut file = fs::OpenOptions::new().create(true).write(true).truncate(false).open(self.path)?;
            // What a stopped command has left behind the last whole line goes.
            file.set_len(self.text.len() as u64)?;
            std::io::Seek::seek(&mut file, std::io::SeekFrom::End(0))?;
            file.write_all(more.as_bytes())?;
            file.sync_all()?;
            let folder = self.path.parent().filter(|own| !own.as_os_str().is_empty()).unwrap_or(Path::new("."));
            fs::File::open(folder)?.sync_all()
        };
        write().map_err(|e: std::io::Error| {
            Diagnostic::project("P467", shown!["Nobody was erased. The list ", Name(&self.path.display().to_string()), " cannot be written: ", Name(&e.to_string()), "."])
        })?;
        self.text += &more;
        self.lines.extend(new);
        Ok(())
    }
}

/// Everybody who is closed or erased, as the host says it.
struct Gone {
    holder: String,
    state: String,
    day: String,
}

fn gone(app: &Checked, program: &Path, ns: &str, admin: bool) -> Result<Vec<Gone>> {
    let mut all = Vec::new();
    let failed = || Diagnostic::project("P404", "Nobody knows who is closed or erased, because the table keys did not open as a whole. Check the key and the login.");
    each(app, program, &["--people-gone", ns, url_name(admin)], admin, failed, |row| {
        let text = |name: &str| row[name].as_str().unwrap_or_default().to_owned();
        all.push(Gone { holder: text("holder"), state: text("state"), day: text("day") });
    })?;
    Ok(all)
}

/// What the audit says about erasures, without a name.
pub(super) fn counted(app: &Checked, program: &Path, ns: &str) -> Result<Erasures> {
    let all = gone(app, program, ns, false)?;
    let of = |state: &str| all.iter().filter(|one| one.state == state).count();
    Ok(Erasures { closed: of("closed"), overdue: of("due"), unfinished: of("left"), erased: of("erased") })
}

pub(crate) struct Erasures {
    pub closed: usize,
    /// Their time is over, and nobody has ended it.
    pub overdue: usize,
    /// They are erased, and the rest of the command is still to do.
    pub unfinished: usize,
    pub erased: usize,
}

/// A moment as a sentence has it: 2027-01-05T00:00:17Z is 2027-01-05 00:00 UTC. It is never later than the real one.
fn moment(at: &str) -> String {
    match (at.get(..10), at.get(11..16)) {
        (Some(day), Some(time)) => format!("{day} {time} UTC"),
        _ => at.to_owned(),
    }
}

/// What an erasure takes and leaves, a text for each line, and what the digest for `--expect` stands for:
/// who it is, which kinds and fields go or stay, whose records are left without an owner, and for how many
/// days somebody can undo it. The numbers and the moments are other ones a minute later on a service that
/// runs, and an operator who can never begin would take the digest without reading.
fn told(app: &Checked, whom: &str, all: &Value) -> (Vec<String>, String) {
    let number = |of: &Value| of.as_i64().unwrap_or_default();
    let (mut lines, mut stands) = (Vec::new(), vec![format!("holder {}", all["holder"].as_str().unwrap_or_default())]);
    for other in all["others"].as_array().into_iter().flatten() {
        let (other, until) = (other[0].as_str().unwrap_or_default(), moment(other[1].as_str().unwrap_or_default()));
        lines.push(format!("Somebody else who was called {whom} is closed until {until}, with the number {other}. This is about whoever has the name now"));
    }
    lines.push(format!("An erasure of {whom} takes:"));
    let kind = |name: &str| app.kinds.iter().find(|own| own.name == name);
    let person = all["tokens"].is_number();
    for own in all["kinds"].as_array().into_iter().flatten() {
        let name = own["kind"].as_str().unwrap_or_default();
        let in_versions = |of: &Value| format!("in {}", many(number(of), "version"));
        if number(&own["whole"][0]) > 0 {
            lines.push(format!("  {name} · {}, {}", many(number(&own["whole"][0]), "whole record"), in_versions(&own["whole"][1])));
            stands.push(format!("{name} whole"));
        }
        let fields: Vec<_> = own["fields"][0].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if !fields.is_empty() {
            let rest = match kind(name).filter(|_| own["known"] == true) {
                Some(own) if own.goes(&fields) => "Somebody else has the rest by now, and it stays".into(),
                Some(own) => stays(own, &fields),
                None => "No form knows this type of the kind any more".into(),
            };
            lines.push(format!("  {name} · {} in {}, {}. {rest}", fields.join(", "), many(number(&own["fields"][1]), "record"), in_versions(&own["fields"][2])));
            stands.push(format!("{name} {}. {rest}", fields.join(", ")));
        }
        if number(&own["bare"]) > 0 {
            lines.push(format!("  {name} · nothing that anybody reads, but {} without a field {}", if own["bare"] == 1 { "a piece" } else { "pieces" }, in_versions(&own["bare"])));
        }
    }
    if person {
        lines.push(format!("  their name, {} and {}", many(number(&all["tokens"]), "token"), many(number(&all["roles"]), "role") + " on records of others"));
    } else if all["kinds"].as_array().is_none_or(Vec::is_empty) {
        lines.push("  nothing that a record has".into());
    }
    let owns: Vec<_> = all["owns"].as_array().into_iter().flatten().collect();
    if !owns.is_empty() {
        lines.push("It leaves without an owner:".into());
        for own in owns {
            let (name, count) = (own[0].as_str(), number(&own[1]));
            let own = name.and_then(kind);
            // Whoever has a role on a record around one is an editor there at most.
            let frozen = own.is_some_and(|own| own.write == "owner");
            let started = own.is_some_and(|own| own.within.is_none() && own.owned().is_none());
            let rest = match (started, frozen) {
                (true, true) => "aivk people own gives each one a new one, and until then nobody can change it, because only its owner does",
                (true, false) => "aivk people own gives each one a new one",
                (false, true) => "Nobody can change them any more, because only their owner does, and no command gives them another one",
                (false, false) => "No command gives them another one",
            };
            let name = name.unwrap_or("a kind that no form knows any more");
            lines.push(format!("  {name} · {}. {rest}", many(count, "record")));
            // An operator starts these, so their number is no other one by itself.
            stands.push(format!("{name} without an owner{}. {rest}", if started { format!(", {count}") } else { String::new() }));
        }
    }
    lines.push("No erasure reaches:".into());
    lines.push(format!("  what others wrote about {whom} in a field that is about nobody or about somebody else"));
    lines.push(format!("  what somebody typed about {whom} into a request that did not store it, if the record is not about {whom}"));
    if person {
        lines.push(format!("  what was about {whom} in a record that has another owner by now, because it is about that one since then"));
    }
    lines.push("  the same person as another holder. Somebody with an account and a record that stands for them are two, and each is erased by its own name".into());
    lines.push("  that the records were there: their kind, their key, when each version was written and about how large it is".into());
    lines.push("  what a browser still shows, what this terminal has printed and what somebody has copied".into());
    lines.push(format!("  the backups, the log of PostgreSQL and every copy of its files from before. {}", match all["backups"].as_str() {
        Some(at) => format!("If somebody runs aivk people erase --due at the moment below, the last backup from before ends at {}", moment(at)),
        None => "Nobody has said how long the backups live: write backup_days under [postgres] in aiv.toml".into(),
    }));
    if number(&all["unread"]) > 0 {
        lines.push(format!("{} not open, so nobody knows whether anything here is in them. aivk audit --deep names them", match number(&all["unread"]) {
            1 => "1 version does".into(),
            count => format!("{count} versions do"),
        }));
    }
    let days = app.rows.as_ref().map_or(0, |rows| rows.days.0);
    stands.push(format!("{days} days"));
    lines.push(format!("Once it begins, nobody gets anything of theirs. {}", match days {
        0 => "Nobody can undo it, because erase_days is 0. aivk people erase --due ends it".into(),
        _ => format!("If you begin now, aivk people erase {whom} --undo takes them back until {}. After that aivk people erase --due ends it", moment(all["ends"].as_str().unwrap_or_default())),
    }));
    (lines, stands.join("\n"))
}

fn stays(own: &Kind, going: &[&str]) -> String {
    let left: Vec<_> = own.fields.keys().map(String::as_str).filter(|field| !going.contains(field)).collect();
    match &left[..] {
        [] => "Nothing else is in it".into(),
        [one] => format!("{one} stays"),
        [all @ .., last] => format!("{} and {last} stay", all.join(", ")),
    }
}

impl Target {
    /// Ask the host, which says why if it does nothing.
    fn asked(&self, app: &Checked, program: &Path, args: &[&str], input: Option<&str>) -> Result<std::result::Result<Value, (String, Value)>> {
        let bytes = host_input(program, contract(app)?.0, args, mode(app), input)?;
        let told: Value = serde_json::from_slice(&bytes).map_err(|_| unconfirmed())?;
        Ok(match told["refused"].as_str() {
            Some(why) => Err((why.to_owned(), told["more"].clone())),
            None => Ok(told),
        })
    }

    /// Without `expect` this only says what it takes and what it leaves. With the digest of these lines
    /// nobody gets anything of theirs from here on.
    pub(crate) fn erase(&self, app: &Checked, whom: &str, expect: Option<&str>) -> Result<()> {
        whom_named(whom)?;
        with_people(app)?;
        let (days, backups) = app.rows.as_ref().map_or((0, None), |rows| rows.days);
        let (days, backups) = (days.to_string(), backups.map(|days| days.to_string()).unwrap_or_default());
        self.execute(app, true, |program, plan, own, _| {
            opened(own)?;
            let refuse = |(why, more): (String, Value)| {
                let more = more.as_str().unwrap_or_default();
                match why.as_str() {
                    "nobody" if whom.contains('=') => people_needed(format!("Nothing was changed. No record {whom} stands for a person here.")),
                    "nobody" => people_needed(format!("Nothing was changed. Nobody here is called {whom}. aivk people list prints the names, also of whoever is closed.")),
                    "ends" => people_needed(format!("Nothing was changed. {whom} is closed already, and aivk people erase --due erases them from {} on.", moment(more))),
                    "erased" => people_needed(format!("Nothing was changed. {whom} was erased on {more}.")),
                    "lost" => damaged(&[more], "P404", "Nothing was changed. Somebody has changed the table keys, and this row does not open or says somebody else. Take it from a backup:"),
                    _ => changed(whom),
                }
            };
            let all = self.asked(app, program, &["--people-look", plan.namespace, whom, &days, &backups], None)?.map_err(refuse)?;
            let (lines, stands) = told(app, whom, &all);
            let holder = all["holder"].as_str().ok_or_else(unconfirmed)?;
            let digest = runtime::shape_id(&format!("aiv/erase\n{}\n{stands}", plan.namespace));
            match expect {
                None => {
                    lines.into_iter().for_each(|line| show::say((&Message::from(line)).into()));
                    show::whole(shown!["Nothing has changed yet. To begin: aivk people erase ", Name(whom), " PROJECT --postgres ", Name(plan.namespace), " --expect ", Name(&digest)]);
                    return Ok(());
                }
                Some(expect) if expect == digest => {}
                Some(_) => return Err(changed(whom)),
            }
            let done = self.asked(app, program, &["--people-close", plan.namespace, whom, holder, &days], None)?.map_err(refuse)?;
            let ends = done["ends"].as_str().ok_or_else(unconfirmed)?;
            show::json(&json!({"ok":true,"namespace":plan.namespace,"closed":whom,"ends":ends,"note":format!(
                "Nobody gets anything of theirs any more, and their tokens are gone. What others change keeps what is about them. {}aivk people erase --due PROJECT --postgres {} --list FILE erases them from {} on.",
                if days == "0" { String::new() } else { format!("Until {} aivk people erase {whom} --undo takes them back. ", moment(ends)) }, plan.namespace, moment(ends)
            )}));
            Ok(())
        })
    }

    /// Somebody who is closed has everything again, but for their tokens.
    pub(crate) fn undo(&self, app: &Checked, whom: &str, called: Option<&str>) -> Result<()> {
        whom_named(whom)?;
        called.map(person_name).transpose()?;
        with_people(app)?;
        self.execute(app, true, |program, plan, own, _| {
            opened(own)?;
            let done = self.asked(app, program, &["--people-undo", plan.namespace, whom, called.unwrap_or_default()], None)?;
            let done = done.map_err(|(why, more)| {
                let text = more.as_str().unwrap_or_default();
                match why.as_str() {
                    "nobody" => people_needed(format!("Nothing was changed. Nobody who is closed here was called {whom}. aivk people list says who is closed.")),
                    "open" => people_needed(format!("Nothing was changed. {whom} is not closed.")),
                    "several" => {
                        let all = more.as_array().into_iter().flatten().filter_map(|one| Some(format!("{} until {}", one[0].as_str()?, moment(one[1].as_str()?))));
                        people_needed(format!("Nothing was changed. Several people who are closed were called {whom}. Give the number of the one that you mean in the place of the name: {}.", all.collect::<Vec<_>>().join(", ")))
                    }
                    "taken" => people_needed(format!("Nothing was changed. Somebody else here is called {text} by now. Give {whom} another name: aivk people erase {whom} --undo --name NEW")),
                    "over" => Diagnostic::project("P466", format!(
                        "Nothing was changed. {whom} could be taken back until {}. From then on the list beside the backups can name them, and the next restore would erase them again.", moment(text)
                    )),
                    "erased" => Diagnostic::project("P466", format!("Nothing was changed. {whom} was erased on {text}, and nobody can undo that.")),
                    "lost" => damaged(&[text], "P404", "Nothing was changed. Somebody has changed the table keys, and this row does not open or says somebody else. Take it from a backup:"),
                    _ => changed(whom),
                }
            })?;
            let name = done["back"].as_str().ok_or_else(unconfirmed)?;
            let mut report = json!({"ok":true,"namespace":plan.namespace,"back":name});
            if !whom.contains('=') {
                let roles = done["roles"].as_i64().unwrap_or_default();
                report["roles"] = json!(roles);
                report["note"] = json!(format!(
                    "Everything of theirs is there again, but for their tokens. Give them a new one with aivk people add {name}.{}",
                    match roles {
                        0 => String::new(),
                        _ => format!(" {} on records of others {} in force again. If an owner took one away meanwhile, it is back too, because nobody could name them. Whoever owns the record takes it away again.", many(roles, "role"), if roles == 1 { "is" } else { "are" }),
                    }
                ));
            }
            show::json(&report);
            Ok(())
        })
    }

    /// The end for everybody whose time is over, and for whoever an earlier command has not finished. Each of
    /// them stands in the list before anything is destroyed.
    pub(crate) fn erase_due(&self, app: &Checked, list: &Path) -> Result<()> {
        with_people(app)?;
        self.execute(app, true, |program, plan, own, _| {
            opened(own)?;
            // Everybody who is erased gets a line again if this file lacks them, because it can be another one.
            let all: Vec<_> = gone(app, program, plan.namespace, true)?.into_iter().filter(|one| one.state != "closed").collect();
            let mut own = if list.exists() { List::read(list)? } else { List { path: list, text: String::new(), lines: BTreeMap::new() } };
            own.add(&all.iter().map(|one| (one.holder.clone(), one.day.clone())).collect::<Vec<_>>())?;
            let ends = all.into_iter().filter(|one| one.state != "erased").map(|one| (own.lines[&one.holder].clone(), one.holder));
            self.ended(app, program, plan, "due", &ends.map(|(day, holder)| (holder, day)).collect::<Vec<_>>())
        })
    }

    /// The same for everybody in the list, whatever the tables say about them. They come from a backup.
    pub(crate) fn erase_again(&self, app: &Checked, list: &Path) -> Result<()> {
        with_people(app)?;
        let all: Vec<_> = List::read(list)?.lines.into_iter().collect();
        self.execute(app, true, |program, plan, own, _| {
            opened(own)?;
            self.ended(app, program, plan, "again", &all)
        })
    }

    fn ended(&self, app: &Checked, program: &Path, plan: &Plan<'_>, mode: &str, all: &[(String, String)]) -> Result<()> {
        let mut report = json!({"ok":true,"namespace":plan.namespace,"erased":0});
        if all.is_empty() {
            show::json(&report);
            return Ok(());
        }
        let input: String = all.iter().map(|(holder, day)| format!("{holder} {day}\n")).collect();
        let done = self.asked(app, program, &["--people-end", plan.namespace, mode], Some(&input))?;
        let done = done.map_err(|(why, more)| match why.as_str() {
            "busy" => Diagnostic::project("P469", "Nobody was erased. Somebody reads the tables of this namespace for longer, such as a backup, and no request can wait for that. Run the command again when it has ended."),
            "lost" => damaged(&[more.as_str().unwrap_or_default()], "P404", "Nobody was erased. This row does not open. Take it from a backup:"),
            _ => people_needed("Nobody was erased. Something about these people has changed at this moment. Run the command again."),
        })?;
        for name in ["erased", "versions", "missing"] {
            report[name] = done[name].clone();
        }
        let rows = |name: &str| done[name].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect::<Vec<_>>();
        let left = done["left"].as_i64().unwrap_or_default();
        report["ok"] = json!(left == 0);
        if let Some(waited) = done["waited"].as_i64() {
            report["requests_waited_ms"] = json!(waited);
        }
        report["note"] = json!("Nobody opens anything of theirs any more, with whatever key. The old versions of a record are gone from the files of the database only when PostgreSQL writes their pages again. The log of PostgreSQL, every copy of its files and every backup from before still have them.");
        show::json(&report);
        let (lost, unread) = (rows("lost"), rows("unread"));
        let named: Vec<_> = lost.iter().chain(&unread).map(String::as_str).collect();
        if left > 0 && done["waited"] == "busy" {
            return Err(Diagnostic::project("P469", format!(
                "Their keys are destroyed, and one step is left for {}: the file of the table keys still has the old rows, because somebody reads the database for longer, such as a backup. Run the command again when it has ended.",
                many(left, "holder")
            )));
        }
        match (named.is_empty(), left) {
            (true, _) => Ok(()),
            (_, 0) => Err(damaged(&named, "P469", "Everybody is erased, and no key opens anything of theirs. These rows do not open for anybody, so nobody knows whether they still have a piece of somebody. Take each one from a backup if you need it:")),
            _ => Err(damaged(&named, "P469", "Their keys are destroyed. These rows still have a piece of somebody who is erased, and cannot be written again, because another piece does not open. Take each one from a backup and run the command again:")),
        }
    }

    /// The list from the tables, for whoever has lost the file.
    pub(crate) fn erased(&self, app: &Checked) -> Result<()> {
        with_people(app)?;
        self.execute(app, true, |program, plan, own, _| {
            opened(own)?;
            for one in gone(app, program, plan.namespace, true)?.iter().filter(|one| matches!(one.state.as_str(), "left" | "erased")) {
                show::say(shown![Name(&one.holder), " ", Name(&one.day)]);
            }
            Ok(())
        })
    }
}

fn changed(whom: &str) -> Diagnostic {
    Diagnostic::project("P465", format!(
        "Nothing was changed. What an erasure of {whom} takes and leaves is something else than you have read: another kind of record, another field or somebody else. Run the command without --expect and read it again."
    ))
}

/// What the list beside the backups says that the tables do not, and the other way round.
pub(super) fn compared(app: &Checked, program: &Path, db: &mut Client, plan: &Plan<'_>, list: &Path) -> Result<()> {
    let list = List::read(list)?;
    let all: BTreeMap<_, _> = gone(app, program, plan.namespace, false)?.into_iter().map(|one| (one.holder, one.state)).collect();
    let erased = |holder: &String| all.get(holder).is_some_and(|state| matches!(state.as_str(), "left" | "erased"));
    let open: Vec<_> = list.lines.keys().filter(|holder| !erased(holder)).cloned().collect();
    // Whoever came after the backup is in neither.
    let back = db_policy::holders(db, plan, &open).map_err(|e| Diagnostic::project("P404", e))?;
    if !back.is_empty() {
        return Err(Diagnostic::project("P468", format!(
            "{} of this list {} not erased in these tables. They come from a backup from before, or the command that erases has not ended. Run aivk people erase --from FILE PROJECT --postgres {}, after a restore before the service starts.",
            many(back.len() as i64, "holder"), if back.len() == 1 { "is" } else { "are" }, plan.namespace
        )));
    }
    let missing = all.iter().filter(|(holder, state)| matches!(state.as_str(), "left" | "erased") && !list.lines.contains_key(*holder)).count();
    if missing > 0 {
        return Err(Diagnostic::project("P468", format!(
            "{} erased, and this list does not have {}. After a restore they would be back. aivk people erased PROJECT --postgres {} prints the whole list.",
            if missing == 1 { "1 holder is".into() } else { format!("{missing} holders are") }, if missing == 1 { "it" } else { "them" }, plan.namespace
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::List;
    use std::fs;

    const ANA: &str = "02000102030405060708090a0b0c0d0e0f";
    const BOB: &str = "03000102030405060708090a0b0c0d0e0f";

    /// A command can stop at any byte of the list. The next one finds whole lines only, and adds nobody twice.
    #[test]
    fn a_list_that_was_cut_goes_on_with_whole_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("erased.txt");
        let line = |holder: &str, day: &str| format!("{holder} {day}\n");
        let whole = line(ANA, "2027-01-04") + &line(BOB, "2027-01-05");
        for cut in 0..=whole.len() {
            fs::write(&path, &whole[..cut]).unwrap();
            let mut list = List::read(&path).ok().unwrap();
            // Without its end a line can still be whole.
            let had = [ANA, BOB].iter().enumerate().filter(|(at, _)| cut + 1 >= 46 * (at + 1)).count();
            assert_eq!(list.lines.len(), had, "{cut}");
            let all = [(ANA.to_owned(), "2027-01-04".to_owned()), (BOB.to_owned(), "2027-01-05".to_owned())];
            list.add(&all).ok().unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), whole, "{cut}");
            list.add(&all).ok().unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), whole, "{cut}");
        }
        // Anything else is no line of it, wherever it stands.
        for odd in ["ana 2027-01-04", &ANA[1..], &format!("{ANA} 2027-1-4"), &format!("{ANA}  2027-01-04"), &format!("01{} 2027-01-04", &ANA[2..]), &format!("{} 2027-01-04", ANA.to_uppercase())] {
            fs::write(&path, format!("{}{odd}\n{}", line(BOB, "2027-01-04"), line(ANA, "2027-01-04"))).unwrap();
            assert!(List::read(&path).is_err_and(|e| e.code == "P467"), "{odd}");
        }
        assert!(List::read(&dir.path().join("none")).is_err_and(|e| e.code == "P467"));
    }
}
