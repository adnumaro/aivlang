//! What is wrong in a page for a person who hears it or uses a keyboard. Each finding is
//! certain from the page alone and names its repair in the words of aiv/html. What a style
//! can change, such as contrast or whether a part shows, is not here.
use super::tree::{DEPTH, Node, Page, collapsed, quoted};
use crate::pages::{Looks, Site, Word};
use std::collections::{BTreeSet, HashMap, HashSet, hash_map::Entry};

pub(crate) struct Finding<'a> {
    pub code: &'static str,
    /// What is wrong, the same for every page.
    pub rule: &'static str,
    pub place: Option<(&'a str, u32)>,
    pub message: String,
}

/// The elements that hold what a person typed, opened or plays. aiv/html has the first two and the
/// last three, and each other one counts from the day on which it has a row in `Page::roles`.
const STATE: &str = "details dialog video audio input select textarea";

/// What a control can ask about the person, in the words of the HTML standard.
const PURPOSES: &str = "off on name honorific-prefix given-name additional-name family-name honorific-suffix nickname username organization-title organization street-address address-line1 address-line2 address-line3 address-level4 address-level3 address-level2 address-level1 country country-name postal-code language bday bday-day bday-month bday-year sex url photo tel tel-country-code tel-national tel-area-code tel-local tel-extension email impp one-time-code transaction-currency transaction-amount";

/// The hidden values that the Kit writes itself.
const KIT: &str = "Act Version Once Back";

/// The languages with a code of two letters in ISO 639-1.
const LANGUAGES: &str = "aa ab ae af ak am an ar as av ay az ba be bg bi bm bn bo br bs ca ce ch co cr cs cu cv cy da de dv dz ee el en eo es et eu fa ff fi fj fo fr fy ga gd gl gn gu gv ha he hi ho hr ht hu hy hz ia id ie ig ii ik io is it iu ja jv ka kg ki kj kk kl km kn ko kr ks ku kv kw ky la lb lg li ln lo lt lu lv mg mh mi mk ml mn mr ms mt my na nb nd ne ng nl nn no nr nv ny oc oj om or os pa pi pl ps pt qu rm rn ro ru rw sa sc sd se sg sh si sk sl sm sn so sq sr ss st su sv sw ta te tg th ti tk tl tn to tr ts tt tw ty ug uk ur uz ve vi vo wa wo xh yi yo za zh zu";

/// Whether a tag has the form of BCP 47 and starts with a language that exists. A code of
/// three letters can be any of thousands, so only its form counts.
fn language(tag: &str) -> bool {
    let first = tag
        .split('-')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let part = |part: &str| {
        (1..=8).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
    };
    let known = match first.len() {
        2 => LANGUAGES.split(' ').any(|code| code == first),
        3 => first.bytes().all(|byte| byte.is_ascii_lowercase()),
        _ => false,
    };
    known && tag.split('-').all(part)
}

/// Whether a text says nothing. Spaces and characters without a shape leave no word.
fn blank(text: &str) -> bool {
    let shapeless = |c| matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    text.chars().all(|c| c.is_whitespace() || shapeless(c))
}

/// A name in a message. The start of a long one is enough to find it.
fn named(text: &str) -> String {
    let text = collapsed(text);
    match text.char_indices().nth(60) {
        Some((end, _)) => quoted(&format!("{}…", &text[..end])),
        None => quoted(&text),
    }
}

/// The text of an address without its escapes, or the address if they hold no text.
pub(crate) fn decoded(text: &str) -> String {
    let (bytes, mut out, mut at) = (text.as_bytes(), Vec::new(), 0);
    while at < bytes.len() {
        let code = text.get(at + 1..at + 3).filter(|_| bytes[at] == b'%');
        match code.and_then(|code| u8::from_str_radix(code, 16).ok()) {
            Some(byte) => (out.push(byte), at += 3).1,
            None => (out.push(bytes[at]), at += 1).1,
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// `site` is the one of the page, whose contract lists the other sites with images for it, and
/// `looks` says what each stylesheet of the project has a rule for.
pub(crate) fn judge<'a>(
    page: &Page<'a>,
    site: Option<&Site>,
    looks: Option<&Looks>,
) -> Vec<Finding<'a>> {
    let mut judge = Judge {
        page,
        found: Vec::new(),
    };
    // Another tree than that of the browser would be judged from here on.
    if judge.depth() {
        judge.document();
        judge.headings();
        judge.links();
        judge.forms();
        judge.parts();
        judge.names();
        judge.toggles();
        judge.landmarks();
        judge.kept(STATE);
        judge.images(site);
        judge.labels();
        looks.into_iter().for_each(|looks| judge.looks(looks));
    }
    judge.found
}

/// What each button does, by the part that it stands in and its words, and whether somebody has
/// heard about two of them.
type Buttons<'a> = HashMap<(usize, String), (Vec<(&'a str, &'a str)>, bool)>;

const EMPTY_SUMMARY: &str =
    "This html.summary has no text, so nobody hears what it opens. Put html.text into it.";

/// A checkbox for a Boolean has its own id, even inside a group.
fn is_choice(node: &Node<'_>) -> bool {
    node.role == "radio" || node.role == "checkbox" && node.get("id").is_none()
}

/// An id used by a control or a name has to identify one part of the whole page, including
/// the ids the Kit gives to fields and their notes.
fn unique_id(page: &Page<'_>, id: &str) -> Option<usize> {
    let mut parts = page.nodes.iter().enumerate().filter(|(_, node)| node.get("id") == Some(id));
    let (at, _) = parts.next()?;
    parts.next().is_none().then_some(at)
}

/// Whether this fieldset is a field with its choices. One with a legend only holds fields together.
fn offers(page: &Page<'_>, at: usize) -> bool {
    page.nodes[at].tag == "fieldset"
        && page.children(at).next().is_none_or(|first| page.nodes[first].tag != "legend")
}

/// A choice belongs to the nearest fieldset. Walk through wrappers and skip
/// the whole of each nested group, which gets its own check.
fn group_choices(page: &Page<'_>, at: usize) -> Vec<usize> {
    let mut choices = Vec::new();
    let mut next = at + 1;
    while next < page.nodes[at].end {
        let part = &page.nodes[next];
        if offers(page, next) {
            next = part.end;
            continue;
        }
        if is_choice(part) {
            choices.push(next);
        }
        next += 1;
    }
    choices
}

struct Judge<'p, 'a> {
    page: &'p Page<'a>,
    found: Vec<Finding<'a>>,
}

impl<'a> Judge<'_, 'a> {
    fn say(&mut self, code: &'static str, rule: &'static str, at: usize, message: String) {
        // A part without a list, such as a line break, has the place of what holds it.
        let mut at = at;
        while self.page.nodes[at].place.is_none() && at > 0 {
            at = self.page.nodes[at].parent;
        }
        let place = self.page.nodes[at].place;
        self.found.push(Finding {
            code,
            rule,
            place,
            message,
        });
    }

    fn each(&self, tags: &'static str) -> Vec<usize> {
        let nodes = self.page.nodes.iter().enumerate();
        let wanted = |node: &Node| tags.split(' ').any(|tag| tag == node.tag);
        nodes
            .filter(|(_, node)| wanted(node))
            .map(|(at, _)| at)
            .collect()
    }

    fn depth(&mut self) -> bool {
        let Some(at) = self.page.cut() else {
            return true;
        };
        let tag = self.page.nodes[at].tag;
        self.say("Y001", "depth", at, format!(
            "html.{tag} is element {} in a chain of parts inside parts. A browser keeps {DEPTH} and puts the rest somewhere else. Take wrappers out, or show only the first levels of the data and link to the others."
        , self.page.nodes[at].depth));
        false
    }

    /// The title and the languages.
    fn document(&mut self) {
        let main = self.page.find("main").unwrap_or_default();
        if blank(&self.page.title()) {
            self.say("Y001", "title", main, "The page has a blank title. Say in title: of Html what this page has that the others have not.".into());
        }
        let own = self.page.lang();
        if !language(own) {
            self.say("Y001", "language", main, format!("lang: of Html is {} and names no language. Write the code of the language of the page, such as \"en\" or \"pt-BR\".", quoted(own)));
        }
        for at in 1..self.page.nodes.len() {
            if let Some(tag) = self.page.nodes[at].get("lang").filter(|tag| !language(tag)) {
                let message = format!(
                    "html.lang({}) names no language. Write the code of the language of this part, such as \"en\" or \"pt-BR\".",
                    quoted(tag)
                );
                self.say("Y001", "language", at, message);
            }
        }
    }

    fn headings(&mut self) {
        let mut first: Option<String> = None;
        let mut before: Option<(usize, String)> = None;
        for at in self.each("h1 h2 h3 h4 h5 h6") {
            let tag = self.page.nodes[at].tag;
            let level = usize::from(tag.as_bytes()[1] - b'0');
            let name = self.page.name(at);
            if blank(&name) {
                self.say("Y002", "empty-heading", at, format!("html.{tag} has no text, and a screen reader stops at it. Give it a text or take it out."));
                if level == 1 {
                    first.get_or_insert_default();
                }
                continue;
            }
            if level == 1 {
                if let Some(first) = &first {
                    self.say("Y002", "second-h1", at, format!("html.h1 {} is the second html.h1, after {}. One says what the page is about. Write html.h2 here.", named(&name), named(first)));
                }
                first.get_or_insert_with(|| name.clone());
            }
            if let Some((above, other)) = &before
                && level > above + 1
            {
                let fits = above + 1;
                self.say("Y002", "skipped-heading", at, format!("html.{tag} {} comes after html.h{above} {}, so a level is missing between them. Write html.h{fits} here.", named(&name), named(other)));
            }
            before = Some((level, name));
        }
        if first.is_none() {
            let main = self.page.find("main").unwrap_or_default();
            self.say(
                "Y002",
                "no-h1",
                main,
                "The page has no html.h1. Put one in main: that says what the page is about."
                    .into(),
            );
        }
    }

    fn links(&mut self) {
        let ids: HashSet<&str> = self
            .page
            .nodes
            .iter()
            .filter_map(|node| node.get("id"))
            .collect();
        // Nobody has the links of two popovers in one list.
        let mut seen: HashMap<(usize, String), (&str, bool)> = HashMap::new();
        for at in self.each("a") {
            let page = self.page;
            let to = page.nodes[at].get("href").unwrap_or_default();
            if let Some(id) = to.strip_prefix('#').map(decoded)
                && !id.is_empty()
                && !id.eq_ignore_ascii_case("top")
                && !ids.contains(&*id)
            {
                self.say("Y003", "fragment", at, format!("The link {} leads to {}, and no part of the page has that id. Put html.id({}) in the list of the part that it means.", named(&page.name(at)), quoted(to), quoted(&id)));
            }
            let name = page.name(at);
            if blank(&name) {
                let whole = page.words(at);
                let message = match blank(&whole) {
                    true => format!(
                        "The link to {} has no text, so a screen reader reads its address. Put html.text in html.a, or an html.img whose Alt says where it leads.",
                        named(to)
                    ),
                    false => format!(
                        "The link to {} has no name, because browsers leave out the text of an html.article, html.figure or html.header inside a link. Put html.a inside that part, around the words that name it, such as its heading.",
                        named(to)
                    ),
                };
                self.say("Y003", "empty-link", at, message);
                continue;
            }
            // Once for each text, also in a table with a link in each row.
            let key = (page.around(at), name.clone());
            match seen.get_mut(&key) {
                None => drop(seen.insert(key, (to, false))),
                Some((other, said)) if *other != to && !*said => {
                    *said = true;
                    let other = *other;
                    self.say("Y003", "same-link-text", at, format!("Two links say {} and lead to {} and {}. In a list of links nobody can tell them apart. Put in each text what the link is about, such as the name of the item.", named(&name), named(other), named(to)));
                }
                Some(_) => {}
            }
        }
    }

    /// Every form by itself, and the buttons of all of them together.
    fn forms(&mut self) {
        let page = self.page;
        let mut buttons = Buttons::new();
        for form in self.each("form") {
            let of = |tag: &'static str| {
                page.inside(form)
                    .filter(move |at| page.nodes[*at].tag == tag)
            };
            let get = |at: usize, name: &str| page.nodes[at].get(name).unwrap_or_default();
            let hidden: Vec<_> = of("input")
                .filter(|at| get(*at, "type") == "hidden")
                .map(|at| {
                    (
                        at,
                        page.nodes[at].get("name").unwrap_or_default(),
                        page.nodes[at].get("value").unwrap_or_default(),
                    )
                })
                .collect();
            let post = get(form, "method") == "post";
            let kit = |name: &str| KIT.split(' ').any(|own| own == name);
            for (_, name, _) in hidden
                .iter()
                .filter(|(_, name, value)| post && !kit(name) && blank(value))
            {
                self.say("Y012", "empty-value", form, format!("The field {name} of this form is empty and has no control, so the form can only be refused. Give {name} a value where the act is written, or a control in the function of the form. If it may be empty, make it a Result(String, Nil)."));
            }
            // One that opens or closes something sends nothing, and neither does one that clears.
            let sends = |at: &usize| !matches!(get(*at, "type"), "button" | "reset");
            let local = page.nodes[form].local();
            let own: Vec<_> = of("button").filter(sends).collect();
            let chooses = |at: &usize| page.nodes[*at].get("name").is_some();
            if own.is_empty() {
                self.say("Y012", "no-button", form, "This form has no button, so somebody without a keyboard cannot send it. Put html.submit(\"...\") at its end.".into());
            }
            if local {
                self.local(form);
            } else if let Some(reset) = of("button").find(|at| get(*at, "type") == "reset") {
                self.say("Y029", "reset-elsewhere", reset, "html.reset puts a local form back as it was. This form asks something, and nobody gets back what the button clears. Take it out, or write a link to the page as it was.".into());
            }
            if let Some(plain) = own
                .iter()
                .find(|at| !local && own.iter().any(&chooses) && !chooses(at))
            {
                self.say("Y012", "two-ways", *plain, format!("The button {} sends the form without a value for the field that its other buttons fill. Write html.choose for this one too, or give the field a control.", named(&page.name(*plain))));
            }
            self.controls(form);
            // A reset has to say what it does too, even though it sends nothing.
            for button in of("button").filter(|at| get(*at, "type") != "button") {
                let name = page.name(button);
                if blank(&name) {
                    self.say("Y011", "empty-button", button, "This button has no text, so nobody hears what it does. Put html.text into it.".into());
                    continue;
                }
                if !post || !sends(&button) {
                    continue;
                }
                let mut asks: Vec<_> = hidden
                    .iter()
                    .filter(|(_, name, _)| !matches!(*name, "Version" | "Once"))
                    .map(|(_, name, value)| (*name, *value))
                    .collect();
                asks.push((
                    page.nodes[button].get("name").unwrap_or_default(),
                    page.nodes[button].get("value").unwrap_or_default(),
                ));
                self.told_apart(&mut buttons, button, name, asks, "ask");
            }
        }
        self.boxes(&mut buttons);
    }

    /// A form that stays in the browser. The page proves it: the form has no address, no button of it
    /// has one, and no dialog is around it, which the browser would close in its place. Nobody
    /// answers, so each field that can be wrong has its words beside it.
    fn local(&mut self, form: usize) {
        let page = self.page;
        let mut around = page.nodes[form].parent;
        while around > 0 && page.nodes[around].tag != "dialog" {
            around = page.nodes[around].parent;
        }
        if around > 0 {
            self.say("Y029", "local-in-dialog", form, "A browser closes the html.dialog around this html.local_form when somebody submits it, so nobody sees what it says about a field. Put the form beside the dialog, or into an html.popover or html.details.".into());
        }
        for at in std::iter::once(form).chain(page.inside(form)) {
            let node = &page.nodes[at];
            let address = ["action", "formaction", "formmethod", "formtarget"].into_iter().find(|name| node.get(name).is_some());
            if let Some(address) = address {
                self.say("Y029", "local-address", at, format!("This html.{} of a local form has {address}, so what somebody types would leave the browser. A local form asks nobody. Write html.form for one that does.", if at == form { "local_form" } else { "submit" }));
            }
            match (node.tag, node.get("type"), node.get("name")) {
                ("input", Some("hidden"), Some(field)) => {
                    let why = match node.get("value") {
                        None | Some("") => "has no control, so nobody can fill it in",
                        _ => "has a value and no control, and nobody gets the value",
                    };
                    self.say("Y029", "local-value", form, format!("The field {field} of this html.local_form {why}. Give it a control, or take the field out of the type."));
                }
                ("button", _, Some(field)) => {
                    self.say("Y029", "local-choose", at, format!("html.choose gives the field {field} a value and sends the form, and a local form is not sent. Write html.radios for this field."));
                }
                ("textarea", _, Some(field)) if node.get("required").is_some() => {
                    self.say("Y029", "local-spaces", at, format!("A browser takes an html.textarea with nothing but spaces for one that is filled in. Write html.input for {field}, or make it a Result(String, Nil), which can stay empty."));
                }
                _ => {}
            }
            let refuses = node.get("required").is_some() || node.get("pattern").is_some() || matches!(node.get("type"), Some("email" | "url" | "date"));
            let field = match node.tag {
                "input" | "select" => node.get("name").filter(|_| refuses && node.role != "radio"),
                "fieldset" if node.get("aria-required").is_some() => group_choices(page, at).first().and_then(|one| page.nodes[*one].get("name")),
                _ => None,
            };
            if let Some(field) = field {
                let id = format!("{}-error", node.get("id").unwrap_or_default());
                let linked = node.get("aria-describedby").is_some_and(|ids| ids.split_ascii_whitespace().any(|one| one == id));
                let says = linked && unique_id(page, &id).is_some_and(|place| {
                    (form + 1..page.nodes[form].end).contains(&place)
                        && page.inside(place).any(|part| page.nodes[part].tag.is_empty() && !blank(page.nodes[part].text))
                });
                if !says {
                    self.say("Y029", "local-silent", at, format!("The browser refuses a wrong {field}, and this form does not say why. Write the words behind the control, as in html.error_for({field}, [html.class(\"error\"), html.text(\"Enter your {field}.\")]), and show them with a rule such as input:user-invalid + .error {{ display: block }}."));
                }
            }
        }
    }

    /// The parts that take their name from another one.
    fn names(&mut self) {
        let page = self.page;
        for at in 0..page.nodes.len() {
            let node = &page.nodes[at];
            let Some(id) = node.get("aria-labelledby") else { continue };
            if !matches!(node.role, "region" | "form" | "article" | "banner" | "contentinfo") || node.get("aria-label").is_some() {
                self.say("Y007", "no-named-part", at, format!("html.named_by({}) names nothing here. It goes in the list of an html.section, an html.article, a form, or the html.header or html.footer of the page. An html.nav, an html.aside and an html.group take their name first.", quoted(id)));
            } else if blank(id) || id.chars().any(char::is_whitespace) {
                self.say("Y007", "named-by-id", at, format!("html.named_by({}) needs one id without spaces. Give the heading an id such as html.id(\"news\") and write html.named_by(\"news\").", quoted(id)));
            } else if blank(&page.name(at)) {
                self.say("Y007", "named-by-nothing", at, format!("html.named_by({0}) takes its words from the part with that id, and none of this page has it with a text. Put html.id({0}) in the list of the heading of this part.", quoted(id)));
            } else if unique_id(page, id).is_none() {
                self.say("Y007", "named-by-many", at, format!("More than one part of the page has the id of html.named_by({}). Give the heading an id of its own.", quoted(id)));
            }
        }
    }

    /// Once for each text, among the buttons that a person can meet in one list.
    fn told_apart(
        &mut self,
        buttons: &mut Buttons<'a>,
        at: usize,
        name: String,
        does: Vec<(&'a str, &'a str)>,
        verb: &str,
    ) {
        match buttons.entry((self.page.around(at), name)) {
            Entry::Vacant(new) => drop(new.insert((does, false))),
            Entry::Occupied(mut old) => {
                let (other, said) = old.get_mut();
                if *other == does || std::mem::replace(said, true) {
                    return;
                }
                let name = named(&old.key().1);
                self.say("Y003", "same-button-text", at, format!("Two buttons say {name} and {verb} different things. In a list of buttons nobody can tell them apart. Put in each text what it is about, such as the name of the item."));
            }
        }
    }

    /// The popovers and the dialogs, and the buttons that open and close them.
    fn boxes(&mut self, buttons: &mut Buttons<'a>) {
        let page = self.page;
        let closes = |at: usize| page.nodes[at].get("popovertargetaction").is_some();
        for button in self.each("button") {
            if page.nodes[button].get("type") != Some("button") {
                continue;
            }
            let name = page.name(button);
            if blank(&name) {
                let (rule, message) = match closes(button) {
                    true => (
                        "empty-close",
                        "This html.close has no text, so nobody hears what it does. Put html.text into it.",
                    ),
                    false => ("empty-summary", EMPTY_SUMMARY),
                };
                self.say("Y011", rule, button, message.into());
                continue;
            }
            if closes(button) {
                continue;
            }
            // The button stands right before what it opens.
            let own = page.nodes[button].end;
            let shown = page.inside(own).filter_map(|at| {
                let node = &page.nodes[at];
                match node.tag {
                    "" => Some(("", node.text)),
                    "a" => Some(("to", node.get("href")?)),
                    "input" => Some((node.get("name")?, node.get("value")?)),
                    _ => None,
                }
            });
            let shown = shown.filter(|(name, _)| !matches!(*name, "Version" | "Once"));
            self.told_apart(buttons, button, name, shown.collect(), "open");
        }
        for at in (0..page.nodes.len()).filter(|at| page.nodes[*at].opens()) {
            let node = &page.nodes[at];
            let what = if node.tag == "div" {
                "popover"
            } else {
                node.tag
            };
            if page.children(at).next().is_none() {
                self.say("Y008", "empty-box", at, format!("This html.{what} is empty, so its button opens nothing. Put into its list what it shows, or leave it out when there is nothing."));
            } else if node.tag == "dialog"
                && !page
                    .inside(at)
                    .any(|own| closes(own) && page.around(own) == at)
            {
                self.say("Y012", "no-close", at, "This html.dialog has no html.close, so somebody without a keyboard may not get out of it. Put html.close(\"...\") in its list.".into());
            }
        }
    }

    /// The controls of a form: their words, their choices and the field that each one fills.
    fn controls(&mut self, form: usize) {
        let page = self.page;
        let (mut names, mut fields) = (HashMap::new(), HashMap::new());
        let own = page.nodes[form].get("id").unwrap_or_default();
        let mut places = HashSet::new();
        for at in page.inside(form) {
            let node = &page.nodes[at];
            let made = node.get("id").and_then(|id| id.strip_prefix(own));
            let made = made.filter(|id| id.ends_with("-hint") || id.ends_with("-error"));
            let place = made.or(node.get("for").filter(|_| node.tag == "label"));
            if place.is_some_and(|place| !places.insert(place)) {
                let what = match made {
                    Some(id) if id.ends_with("-hint") => "hint",
                    Some(_) => "error",
                    None => "label",
                };
                self.say("Y012", "two-places", at, format!("Two places of this form show the {what} of one field, so a person hears it twice or gets the wrong one. Take one html.{what}_for out. A control of aiv/ui has one already."));
            }
            let group = offers(page, at);
            let choice = is_choice(node);
            let control = matches!(
                node.role,
                "textbox" | "date" | "combobox" | "checkbox" | "radio"
            );
            if !group && !control {
                continue;
            }
            let options = match node.tag {
                "fieldset" if group => group_choices(page, at),
                "select" => page
                    .inside(at)
                    .filter(|part| {
                        let option = &page.nodes[*part];
                        option.tag == "option" && option.get("value") != Some("")
                    })
                    .collect(),
                _ => Vec::new(),
            };
            let field = match group {
                true => options.first().and_then(|part| page.nodes[*part].get("name")),
                false => node.get("name").filter(|_| !choice),
            };
            if let Some(field) = field
                && fields.insert(field, at).is_some()
            {
                self.say("Y012", "two-controls", at, format!("Two controls of this form fill the field {field}, and a form sends one value for it. Take one out."));
                // A browser gives both labels to the first one.
                continue;
            }
            let name = page.name(at);
            let place = |what: &str| {
                format!(
                    "Write the control of aiv/ui, which shows it, or put html.{what}_for({}, []) beside this one.",
                    field.unwrap_or("title")
                )
            };
            // Only aiv/html writes these two, for the words that have no place in the form.
            if node.get("aria-label").is_some() && !group && node.get("placeholder").is_none() {
                self.say("Y011", "unseen-label", at, format!("The label {} of this control shows nowhere, so whoever sees the page does not know what it asks for. {}", named(&name), place("label")));
            }
            if let Some(hint) = node.get("aria-description") {
                self.say("Y011", "unseen-hint", at, format!("The hint {} shows nowhere, so only a person who hears the page gets it. {}", named(hint), place("hint")));
            }
            if blank(&name) && group {
                self.say("Y011", "empty-label", at, format!("Nothing shows the label of these choices, so nobody knows what they are for. Write html.radios and html.checkboxes as ui.radios and ui.checkboxes, or put html.label_for({}, []) in the list. A label from data can be blank too.", field.unwrap_or("title")));
            } else if blank(&name) {
                let what = if choice {
                    "One of the choices"
                } else {
                    "A control"
                };
                self.say("Y011", "empty-label", at, format!("{what} of this form has no words, so nobody knows what it asks for. Give it a label, or a text for each choice."));
            } else if !choice && names.insert(name.clone(), at).is_some() {
                self.say("Y011", "same-label", at, format!("Two controls of this form have the label {}. Say in each what it asks for.", named(&name)));
            }
            // The Kit writes the one of a secret.
            if let Some(purpose) = node
                .get("autocomplete")
                .filter(|_| node.get("type") != Some("password"))
            {
                let known = |word: &str| PURPOSES.split(' ').any(|own| own == word);
                let words: Vec<_> = purpose.split(' ').collect();
                let before = |word: &&str| {
                    matches!(*word, "shipping" | "billing" | "home" | "work" | "mobile")
                        || word.starts_with("section-")
                };
                let good = words
                    .split_last()
                    .is_some_and(|(last, first)| known(last) && first.iter().all(before));
                if !good {
                    self.say("Y011", "purpose", at, format!("html.autocomplete({}) names nothing that a browser can fill in. Write one of the words of the HTML standard, as \"email\", \"name\", \"tel\" or \"postal-code\".", quoted(purpose)));
                }
            }
            if group || node.tag == "select" {
                let labels = options.into_iter().map(|part| page.name(part)).collect();
                self.choices(at, &name, labels);
            }
        }
    }

    fn choices(&mut self, at: usize, name: &str, all: Vec<String>) {
        let page = self.page;
        if all.is_empty() {
            self.say("Y011", "no-choices", at, format!("{} has nothing to choose from. When there are no choices, write a sentence in its place, as html.p(\"There is nobody to choose yet\").", named(name)));
        }
        let mut seen = HashSet::new();
        if let Some(twice) = all
            .iter()
            .find(|text| !blank(text) && !seen.insert(text.as_str()))
        {
            self.say(
                "Y011",
                "same-choice",
                at,
                format!(
                    "Two choices of {} say {}. Say in each what makes it different.",
                    named(name),
                    named(twice)
                ),
            );
        }
        if page.nodes[at].tag == "select" && all.iter().any(|text| blank(text)) {
            self.say(
                "Y011",
                "empty-label",
                at,
                format!(
                    "One of the choices of {} has no words. Give each html.option a text.",
                    named(name)
                ),
            );
        }
    }

    /// A native toggle does not have a form to check its name and target.
    fn toggles(&mut self) {
        let mut seen = false;
        for at in self.each("input") {
            let node = &self.page.nodes[at];
            if !node.toggle() {
                continue;
            }
            if std::mem::replace(&mut seen, true) {
                self.say("Y028", "another-toggle", at, "A page can have one html.toggle. Keep one so both states can be checked.".into());
                continue;
            }
            if blank(&self.page.name(at)) {
                self.say("Y011", "empty-label", at, "Give html.toggle a visible label.".into());
            }
            if self.page.inside(node.parent).any(|part| self.page.nodes[part].tag == "progress") {
                self.say("Y028", "toggle-label", at, "Move html.progress out of the label of html.toggle. A label can only name one control.".into());
            }
            let id = node.get("id").unwrap_or_default();
            let target = node.get("aria-controls").unwrap_or_default();
            if blank(id) || blank(target) || id == target || id.chars().chain(target.chars()).any(char::is_whitespace)
                || unique_id(self.page, id).is_none() || unique_id(self.page, target).is_none()
            {
                self.say("Y028", "toggle-target", at, "Give html.toggle its own ID and the ID of another part on the same page. Each ID must occur once and contain no spaces.".into());
            } else if self.page.nodes.iter().enumerate().any(|(part, own)| own.get("id") == Some(target) && (part..own.end).contains(&at)) {
                self.say("Y028", "toggle-inside", at, format!("The part {} holds this html.toggle, so a rule that hides the part hides the box too, and nobody can untick it. Name a part beside the box, such as the list below it.", quoted(target)));
            }
        }
    }

    /// Images, ids, lists, tables and figures, each by itself.
    fn parts(&mut self) {
        let page = self.page;
        let mut ids: HashMap<&str, usize> = HashMap::new();
        for at in 0..page.nodes.len() {
            let node = &page.nodes[at];
            // The Kit makes these of the id of the form, and the form says it once.
            let made = |id: &str| {
                let mut around = node.parent;
                while around > 0 && page.nodes[around].tag != "form" {
                    around = page.nodes[around].parent;
                }
                let form = page.nodes[around].get("id").filter(|_| around > 0);
                form.is_some_and(|form| {
                    id.strip_prefix(form)
                        .is_some_and(|rest| rest.starts_with('-'))
                })
            };
            if let Some(id) = node.get("id").filter(|id| !made(id)) {
                if node.tag == "form" && ids.contains_key(id) {
                    self.say("Y005", "same-form", at, format!("Two forms of this page have the id {}, because they ask the same and nothing around them says which is which. What somebody typed into one could end in the other. Put each into a part with an html.id from its data, as html.li([html.id(task.key), ...]).", quoted(id)));
                } else if ids.contains_key(id)
                    && node.opens()
                    && (id.starts_with("popover:") || id.starts_with("dialog:"))
                {
                    let what = if node.tag == "div" {
                        "popover"
                    } else {
                        node.tag
                    };
                    self.say("Y005", "same-box", at, format!("Two html.{what} of this page hold the same, so the button of the second one opens the first. Write it once, or put an html.id in the list of each."));
                } else if let Some(first) = ids.get(id) {
                    let other = page.nodes[*first].tag;
                    self.say("Y005", "same-id", at, format!("html.id({}) stands on two parts, an html.{other} and this html.{}. A link to it finds only the first. Give each its own id, from its data if a list builds them.", quoted(id), node.tag));
                } else {
                    ids.insert(id, at);
                }
            }
            match node.tag {
                "img"
                    if node.get("alt") != Some("")
                        && blank(node.get("alt").unwrap_or_default()) =>
                {
                    self.say("Y004", "blank-alt", at, format!("The Alt of the image {} is blank. Say what the image shows, or write Decoration if it adds nothing.", named(node.get("src").unwrap_or_default())));
                }
                "svg" if node.role == "image" && blank(&page.name(at)) => {
                    self.say("Y004", "blank-alt", at, "The Alt of this html.svg is blank. Say what the drawing shows, or write Decoration if it adds nothing.".into());
                }
                "svg" if node.get("loading").is_some() => {
                    self.say("Y004", "lazy-drawing", at, "html.lazy waits with a file until somebody scrolls to it, and an html.inline is in the page already. Take html.lazy out.".into());
                }
                "legend" if page.inside(at).all(|part| blank(page.nodes[part].text)) => {
                    self.say("Y011", "empty-legend", at, "This html.legend has no text, so nobody knows what the fields are for. Put html.text into it, or take the html.fieldset away.".into());
                }
                "progress" if blank(&page.name(at)) => {
                    self.say("Y011", "empty-label", at, "This html.progress has no words, so nobody knows what it is so much of. Give it a name, as in html.progress(\"Berths taken\", 62, 100).".into());
                }
                "ul" | "ol" | "dl" if page.children(at).next().is_none() => {
                    self.say("Y008", "empty-list", at, format!("html.{} is empty, so nobody can tell whether there is nothing or something is missing. When the list has no items, write a sentence in its place, as html.p(\"No results\").", node.tag));
                }
                "dl" => self.terms(at),
                "figcaption" => {
                    let mut others = page
                        .children(node.parent)
                        .filter(|other| page.nodes[*other].tag == "figcaption");
                    if others.next() != Some(at) {
                        self.say("Y008", "second-caption", at, format!("html.figcaption {} is the second one of its html.figure. Put both texts in one.", named(&page.words(at))));
                    }
                }
                "table" => self.table(at),
                "summary" if blank(&page.name(at)) => {
                    self.say("Y011", "empty-summary", at, EMPTY_SUMMARY.into());
                }
                _ => {}
            }
        }
    }

    /// An image that no browser shows, because the host allows it none of that site. Only here an
    /// address from data has its text.
    fn images(&mut self, site: Option<&Site>) {
        let main = self.page.find("main").unwrap_or_default();
        for at in self.each("img link") {
            let node = &self.page.nodes[at];
            // What is in the head has no place of its own.
            let (at, address) = match node.get("rel") {
                Some("icon") => (main, node.get("href")),
                _ => (at, node.get("src")),
            };
            if let Some(why) = site.zip(address).and_then(|(site, to)| site.unlisted(to)) {
                self.say("H008", "other-site", at, why);
            }
        }
    }

    /// Whoever hears a button or a link gets at least the words that it shows.
    fn labels(&mut self) {
        for at in self.each("a button summary") {
            let (page, node) = (self.page, &self.page.nodes[at]);
            let Some(label) = node.get("aria-label") else {
                continue;
            };
            let shown = page.words(at);
            let (heard, seen) = (label.to_lowercase(), shown.to_lowercase());
            let mut words = seen
                .split(|c: char| !c.is_alphanumeric())
                .filter(|word| !word.is_empty());
            if words.all(|word| heard.contains(word)) {
                continue;
            }
            let what = if node.tag == "a" { "link" } else { "button" };
            self.say("Y011", "other-words", at, format!("This {what} shows {} and a person who hears it gets {}. Put every word that it shows into html.label, and add what is missing, as in html.label(\"Rename Boat\") for \"Rename\".", named(&shown), named(label)));
        }
    }

    /// A class or a value that no stylesheet of this page knows, once for each.
    fn looks(&mut self, looks: &Looks) {
        let page = self.page;
        let sheet = |node: &&Node| node.get("rel") == Some("stylesheet");
        let sheets = page.nodes.iter().filter(sheet);
        let loaded: BTreeSet<_> = sheets
            .filter_map(|node| looks.named(node.get("href")?))
            .collect();
        let loaded_dress = looks.loads_dress(&loaded);
        let mut checked = HashSet::new();
        let mut seen = HashSet::new();
        for (at, node) in page.nodes.iter().enumerate() {
            let mut marks = node.looks();
            if let Some(first) = marks.next() {
                let look = |name: &str| aiv_core::strings::to_upper_camel_case(&name.replace('-', "_"));
                if !loaded_dress && checked.is_empty() {
                    self.say("H009", "no-dress", at, format!("This page uses html.look({}) but does not load the generated stylesheet. Put html.stylesheet(\"/look.css\") into head of Html or import it in a stylesheet of this page.", look(first)));
                }
                for name in node.looks().filter(|name| checked.insert(*name)) {
                    if loaded_dress && !looks.dresses(name) {
                        self.say("H009", "empty-look", at, format!("This page uses html.look({}) but its dress gives no styles for aiv-look-{name}. Give it a nonempty list in the dress or remove the call.", look(name)));
                    }
                }
                if let Some(second) = marks.next() {
                    let (first, second) = (look(first), look(second));
                    let why = if first == second {
                        format!("This part has html.look({first}) twice. Remove the second call.")
                    } else {
                        format!("This part has two looks, {first} and {second}. Keep one, or give their combination a name in Look and a row in dress.")
                    };
                    self.say("H015", "two-looks", at, why);
                }
            }
            for name in node.classes().filter(|name| seen.insert(*name)) {
                if let Some(why) = looks.missing(&Word::Class(name), &loaded, true) {
                    self.say("H009", "no-rule", at, why);
                }
            }
            for name in node.values() {
                if let Some(why) = looks.missing(&Word::Data(name), &loaded, true)
                    && seen.insert(name)
                {
                    self.say("H009", "no-rule", at, why);
                }
            }
        }
    }

    fn terms(&mut self, list: usize) {
        let page = self.page;
        let mut before = "";
        let mut term = list;
        for at in page
            .children(list)
            .filter(|at| !page.nodes[*at].tag.is_empty())
        {
            let tag = page.nodes[at].tag;
            if tag == "dd" && before.is_empty() {
                self.say("Y008", "no-term", at, format!("html.dd {} has no html.dt before it, so it describes nothing. Put html.dt with the term before it.", named(&page.words(at))));
            }
            if tag == "dt" {
                term = at
            }
            before = tag;
        }
        if before == "dt" {
            self.say("Y008", "no-description", term, format!("html.dt {} has no html.dd after it. Put html.dd with what the term means after it.", named(&page.words(term))));
        }
    }

    /// How many columns or rows a cell goes over. A browser reads no number above `most`.
    fn span(&self, cell: usize, name: &str, most: usize) -> usize {
        let count = self.page.nodes[cell].get(name);
        count.map_or(1, |count| count.parse().unwrap_or(most).min(most))
    }

    /// How many columns each row of a group fills, with the cells that reach into it from above.
    fn widths(&self, group: usize) -> Vec<usize> {
        // For each column the first row in which it is free again.
        let mut free: Vec<usize> = Vec::new();
        let rows = self.page.children(group).enumerate().map(|(row, at)| {
            let mut column = 0;
            for cell in self.page.children(at) {
                while free.get(column).is_some_and(|first| *first > row) {
                    column += 1;
                }
                let end = column + self.span(cell, "colspan", 1000);
                free.resize(free.len().max(end), 0);
                free[column..end].fill(row + self.span(cell, "rowspan", 65534));
                column = end;
            }
            let last = free.iter().rposition(|first| *first > row);
            last.map_or(0, |last| last + 1)
        });
        rows.collect()
    }

    fn table(&mut self, table: usize) {
        let page = self.page;
        let tag = |at: usize| page.nodes[at].tag;
        let (mut wide, mut heads, mut data) = (None, false, false);
        let mut before = "";
        for part in page.children(table) {
            let own = tag(part);
            let order = |tag: &str| {
                ["", "caption", "thead", "tbody", "tfoot"]
                    .iter()
                    .position(|one| *one == tag)
            };
            if own == before && own != "tbody" {
                self.say("Y006", "second-group", part, format!("html.table has a second html.{own}, and it takes one. Put what is in both in one."));
            } else if order(own) < order(before) {
                self.say("Y006", "table-order", part, format!("html.{own} stands after html.{before}, so what a person hears first depends on the browser. html.table takes html.caption, html.thead, html.tbody and html.tfoot in this order."));
            }
            before = own;
            if own == "caption" {
                continue;
            }
            for (row, width) in page.children(part).zip(self.widths(part)) {
                let cells: Vec<_> = page.children(row).collect();
                let named = cells.iter().filter(|cell| tag(**cell) == "th").count();
                heads |= named > 0;
                data |= tag(part) != "thead";
                let first = *wide.get_or_insert(width);
                if width != first {
                    self.say("Y006", "uneven-rows", row, format!("The number of columns in this html.tr is {width} and in the first one of the table {first}, so cells stand under the wrong column. Give each row {first}. An empty cell is html.td([])."));
                }
                // The data of a row can stand in a cell from above.
                let own = cells.iter().map(|cell| self.span(*cell, "colspan", 1000));
                let whole = named == cells.len() && own.sum::<usize>() == width;
                if whole && named > 0 && tag(part) != "thead" {
                    self.say("Y006", "heads-in-body", row, format!("Every cell of this html.tr is html.th, and the row stands in html.{}. Put it in html.thead if it names the columns, or write html.td for what is data.", tag(part)));
                }
                for cell in cells {
                    if tag(cell) == "th" && blank(&page.name(cell)) {
                        self.say("Y006", "empty-th", cell, "This html.th has no text, so it names nothing. Write html.td([]) for a corner without a name.".into());
                    }
                }
            }
        }
        if !data {
            self.say("Y006", "empty-table", table, "html.table has no row of data, so nobody can tell whether there is nothing or something is missing. When there are no rows, write a sentence in its place, as html.p(\"No results\").".into());
        } else if !heads {
            self.say("Y006", "no-heads", table, "html.table has no html.th, so nothing says what a cell means, and a browser can read it as no table. Put a row of html.th in html.thead, or make the first cell of each row html.th.".into());
        }
    }

    fn landmarks(&mut self) {
        let page = self.page;
        let mut seen: HashMap<(&str, String), usize> = HashMap::new();
        for at in self.each("header footer nav aside section") {
            let node = &page.nodes[at];
            if node.role == "group" && blank(&page.name(at)) {
                self.say("Y007", "blank-name", at, "The name of this html.group is blank, so nobody hears what belongs together. Give it a name, as in html.group(\"Days\", [...]).".into());
            }
            if matches!(node.tag, "nav" | "aside") && blank(&page.name(at)) {
                self.say("Y007", "blank-name", at, format!("The name of this html.{} is blank, so a person who jumps to it does not hear what it is. Give it a name, as in html.{}(\"Contents\", [...]).", node.tag, node.tag));
                continue;
            }
            // Inside a part of the page a header or a footer is no landmark.
            let whole = match node.role {
                "banner" | "contentinfo" => true,
                "navigation" | "complementary" => false,
                _ => continue,
            };
            let name = page.name(at);
            let count = seen.entry((node.role, name.clone())).or_default();
            *count += 1;
            if *count != 2 {
                continue;
            }
            let tag = node.tag;
            self.say("Y007", "same-landmark", at, match whole {
                true => format!("The page has a second html.{tag}, and a person who jumps from one to the next cannot tell them apart. Put both in one, or this one in the html.article or html.section that it belongs to."),
                false => format!("The page has two html.{tag} with the name {}, and a person who jumps from one to the next cannot tell them apart. Give each a name of its own.", named(&name)),
            });
        }
    }

    /// What a person typed, opened or plays, inside one of several parts that nothing names.
    /// The browser script pairs the parts of the open page with those of the next one. Cells go
    /// by their column and the only child with its tag is the same one. A link is not enough
    /// for the others, because it can lead to something that a row only mentions.
    fn kept(&mut self, state: &str) {
        let page = self.page;
        let (mut several, mut named) =
            (vec![false; page.nodes.len()], vec![false; page.nodes.len()]);
        for parent in 0..page.nodes.len() {
            let mut seen: HashMap<&str, usize> = HashMap::new();
            for child in page.children(parent) {
                let tag = page.nodes[child].tag;
                // A single row has neighbours with other data.
                several[child] = matches!(tag, "li" | "tr" | "dt" | "dd");
                if let Some(first) = seen
                    .insert(tag, child)
                    .filter(|_| !matches!(tag, "" | "td" | "th"))
                {
                    several[first] = true;
                    several[child] = true;
                }
            }
            let mut at = parent;
            while page.nodes[parent].get("id").is_some() && !std::mem::replace(&mut named[at], true)
            {
                at = page.nodes[at].parent;
            }
        }
        for (at, node) in page.nodes.iter().enumerate() {
            let held = node.get("type") != Some("hidden");
            if node.tag.is_empty() || !held || !state.split(' ').any(|tag| tag == node.tag) {
                continue;
            }
            let mut part = at;
            // A choice belongs to its group, and the group has an id.
            let mut group = node.parent;
            while group > 0 && !offers(page, group) {
                group = page.nodes[group].parent;
            }
            if matches!(node.role, "radio" | "checkbox") && node.get("id").is_none() && group > 0 {
                part = group;
            }
            while !several[part] && part > 0 {
                part = page.nodes[part].parent;
            }
            if several[part] && !named[part] {
                self.say("Y009", "no-identity", part, format!("This html.{} holds what a person typed, opened or plays, and nothing in it says which one it is. When the page changes, that is lost or goes to another one. Give each an id from its data, as html.id(f\"item-$id:d\").", page.nodes[part].tag));
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn kept<'a>(page: &Page<'a>, state: &str) -> Vec<Finding<'a>> {
    let mut judge = Judge {
        page,
        found: Vec::new(),
    };
    judge.kept(state);
    judge.found
}
