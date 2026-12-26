//! What is wrong in a page for a person who hears it or uses a keyboard. Each finding is
//! certain from the page alone and names its repair in the words of aiv/html. What a style
//! can change, such as contrast or whether a part shows, is not here.
use super::tree::{DEPTH, Node, Page, collapsed, quoted};
use std::collections::{HashMap, HashSet};

pub(crate) struct Finding<'a> {
    pub code: &'static str,
    /// What is wrong, the same for every page.
    pub rule: &'static str,
    pub place: Option<(&'a str, u32)>,
    pub message: String,
}

/// The elements that hold what a person typed, opened or plays. aiv/html has none of them yet,
/// and each one counts from the day on which it has a row in `Page::roles`.
const STATE: &str = "details dialog video audio input select textarea";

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
fn decoded(text: &str) -> String {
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

pub(crate) fn judge<'a>(page: &Page<'a>) -> Vec<Finding<'a>> {
    let mut judge = Judge {
        page,
        found: Vec::new(),
    };
    // Another tree than that of the browser would be judged from here on.
    if judge.depth() {
        judge.document();
        judge.headings();
        judge.links();
        judge.parts();
        judge.landmarks();
        judge.kept(STATE);
    }
    judge.found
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
        let mut seen: HashMap<String, (&str, bool)> = HashMap::new();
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
            match seen.get_mut(&name) {
                None => drop(seen.insert(name, (to, false))),
                Some((other, said)) if *other != to && !*said => {
                    *said = true;
                    let other = *other;
                    self.say("Y003", "same-link-text", at, format!("Two links say {} and lead to {} and {}. In a list of links nobody can tell them apart. Put in each text what the link is about, such as the name of the item.", named(&name), named(other), named(to)));
                }
                Some(_) => {}
            }
        }
    }

    /// Images, ids, lists, tables and figures, each by itself.
    fn parts(&mut self) {
        let page = self.page;
        let mut ids: HashMap<&str, usize> = HashMap::new();
        for at in 0..page.nodes.len() {
            let node = &page.nodes[at];
            if let Some(id) = node.get("id") {
                if let Some(first) = ids.get(id) {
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
                "ul" | "ol" | "dl" if page.children(at).next().is_none() => {
                    self.say("Y008", "empty-list", at, format!("html.{} is empty, so nobody can tell whether there is nothing or something is missing. When the list has no items, write a sentence in its place, as html.p([html.text(\"No results\")]).", node.tag));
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
                _ => {}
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
            for row in page.children(part) {
                let cells: Vec<_> = page.children(row).collect();
                let named = cells.iter().filter(|cell| tag(**cell) == "th").count();
                heads |= named > 0;
                data |= tag(part) != "thead";
                let first = *wide.get_or_insert(cells.len());
                if cells.len() != first {
                    self.say("Y006", "uneven-rows", row, format!("The number of cells in this html.tr is {} and in the first one of the table {first}, so cells stand under the wrong column. Give each row {first}. An empty cell is html.td([]).", cells.len()));
                }
                if named == cells.len() && named > 0 && tag(part) != "thead" {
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
            self.say("Y006", "empty-table", table, "html.table has no row of data, so nobody can tell whether there is nothing or something is missing. When there are no rows, write a sentence in its place, as html.p([html.text(\"No results\")]).".into());
        } else if !heads {
            self.say("Y006", "no-heads", table, "html.table has no html.th, so nothing says what a cell means, and a browser can read it as no table. Put a row of html.th in html.thead, or make the first cell of each row html.th.".into());
        }
    }

    fn landmarks(&mut self) {
        let page = self.page;
        let mut seen: HashMap<(&str, String), usize> = HashMap::new();
        for at in self.each("header footer nav aside") {
            let node = &page.nodes[at];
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
            if node.tag.is_empty() || !state.split(' ').any(|tag| tag == node.tag) {
                continue;
            }
            let mut part = at;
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
