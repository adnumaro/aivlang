//! What a person with a screen reader or a keyboard gets from a page: roles, names and
//! order. It comes from the text that aiv/html wrote, so the judge and a browser read the
//! same page. The roles and the names follow the HTML Accessibility API Mappings.
use std::{borrow::Cow, fmt::Write};

/// The class that the build of the judge puts first in each list of parts, before the module
/// and the offset of the call. See `aiv_core::erlang::PLACE`.
const PLACE: &str = aiv_core::erlang::PLACE;
const VOID: &str = "meta link img br hr input";
/// Whether a browser puts it on lines of its own.
fn block(tag: &str) -> bool {
    matches!(
        tag,
        "body"
            | "main"
            | "header"
            | "nav"
            | "section"
            | "article"
            | "aside"
            | "footer"
            | "div"
            | "blockquote"
            | "details"
            | "summary"
            | "figure"
            | "figcaption"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "p"
            | "pre"
            | "hr"
            | "ul"
            | "ol"
            | "li"
            | "dl"
            | "dt"
            | "dd"
            | "table"
            | "caption"
            | "thead"
            | "tbody"
            | "tfoot"
            | "tr"
            | "th"
            | "td"
            | "form"
            | "fieldset"
            | "legend"
    )
}

/// Chromium leaves the text of these roles out of the name of a link or a cell around them, and
/// takes only the name that they have themselves, such as the caption of a table.
const APART: &str = "article banner blockquote complementary figure navigation sectionheader table";

fn is(tag: &str, list: &str) -> bool {
    list.split(' ').any(|word| word == tag)
}

/// Chromium keeps no more elements open than this, and puts what is deeper beside them.
pub(crate) const DEPTH: usize = 512;

/// An element, or a text if it has no tag.
#[derive(Default)]
pub(crate) struct Node<'a> {
    pub tag: &'a str,
    pub text: Cow<'a, str>,
    attributes: Vec<(&'a str, Cow<'a, str>)>,
    pub parent: usize,
    /// The first node after this one and everything in it.
    pub end: usize,
    pub depth: usize,
    /// The module and the offset of the call that built it.
    pub place: Option<(&'a str, u32)>,
    pub role: &'static str,
    /// The run of text that it starts in. Each start and each end of a block begins another.
    run: usize,
}

/// What stands before the next part of a name.
struct Before {
    from: usize,
    /// The run of the part before, and whether it is an image that says nothing.
    part: Option<(usize, bool)>,
    /// Whether the last words are a label, such as the text of an image.
    label: bool,
}
impl Before {
    fn nothing(out: &str) -> Before {
        Before {
            from: out.len(),
            part: None,
            label: false,
        }
    }
}

impl Node<'_> {
    pub fn get(&self, name: &str) -> Option<&str> {
        let found = self.attributes.iter().find(|(key, _)| *key == name);
        found.map(|(_, value)| &**value)
    }
}

/// The nodes in the order of the text. The first one is `html`.
pub(crate) struct Page<'a> {
    pub nodes: Vec<Node<'a>>,
}

/// A text without the references that aiv/html writes.
fn plain(text: &str) -> Option<Cow<'_, str>> {
    let Some(first) = text.find('&') else {
        return Some(text.into());
    };
    let mut out = text[..first].to_owned();
    let mut rest = &text[first..];
    while let Some(after) = rest.strip_prefix('&') {
        let (name, more) = after.split_once(';')?;
        out.push(match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "#13" => '\r',
            _ => return None,
        });
        let end = more.find('&').unwrap_or(more.len());
        out += &more[..end];
        rest = &more[end..];
    }
    Some(out.into())
}

/// Read the text of a page. aiv/html writes each thing in one way, so whatever is written in
/// another way gives None, and the Kit is at fault.
pub(crate) fn read(html: &str) -> Option<Page<'_>> {
    let mut rest = html.strip_prefix("<!doctype html>")?;
    let mut nodes: Vec<Node> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("</") {
            let (tag, more) = after.split_once('>')?;
            let at = open.pop().filter(|at| nodes[*at].tag == tag)?;
            nodes[at].end = nodes.len();
            rest = more;
            continue;
        }
        let at = nodes.len();
        let mut node = Node {
            end: at + 1,
            depth: open.len() + 1,
            ..Node::default()
        };
        match open.last() {
            Some(parent) => node.parent = *parent,
            None if at > 0 => return None,
            None => {}
        }
        let Some(after) = rest.strip_prefix('<') else {
            let (text, more) = rest.split_at(rest.find('<')?);
            node.text = plain(text)?;
            nodes.push(node);
            rest = more;
            continue;
        };
        let (tag, mut more) = after.split_at(after.find([' ', '>'])?);
        node.tag = tag;
        while let Some(attribute) = more.strip_prefix(' ') {
            let (name, value) = attribute.split_once("=\"")?;
            let (value, next) = value.split_once('"')?;
            more = next;
            if name == "class" {
                // Nothing here depends on the look of a part.
                let mut marks = value.split(' ').filter_map(|word| word.strip_prefix(PLACE));
                if let Some((module, offset)) = marks.next().and_then(|mark| mark.rsplit_once(':'))
                {
                    node.place = Some((module, offset.parse().ok()?));
                }
                continue;
            }
            node.attributes.push((name, plain(value)?));
        }
        rest = more.strip_prefix('>')?;
        if matches!(tag, "pre" | "textarea") {
            rest = rest.strip_prefix('\n')?;
        }
        if !is(tag, VOID) {
            open.push(at);
        }
        nodes.push(node);
    }
    if !open.is_empty() || nodes.first()?.tag != "html" {
        return None;
    }
    let mut page = Page { nodes };
    page.roles()?;
    page.runs();
    Some(page)
}

/// The elements that make a header, a footer or an aside a part of themselves and not of the
/// page.
const SECTIONS: &str = "article aside nav section";

impl<'a> Page<'a> {
    fn roles(&mut self) -> Option<()> {
        // Whether a node stands in one of SECTIONS, or in one of them or main.
        let mut inside = vec![(false, false); self.nodes.len()];
        for at in 0..self.nodes.len() {
            let Node { tag, parent, .. } = self.nodes[at];
            let (section, part) = inside[parent];
            let own = is(tag, SECTIONS);
            inside[at] = (section || own, part || own || tag == "main");
            let role = match tag {
                "" => "text",
                "html" | "head" | "title" | "meta" | "link" | "body" => "",
                "main" => "main",
                "header" if part => "sectionheader",
                "header" => "banner",
                "footer" if part => "sectionfooter",
                "footer" => "contentinfo",
                "nav" => "navigation",
                "article" => "article",
                "aside" if section && self.nodes[at].get("aria-label").is_none() => "",
                "aside" => "complementary",
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "heading",
                "p" if self.nodes[at].get("role") == Some("alert") => "alert",
                "p" => "paragraph",
                "form" => "form",
                "fieldset" if self.nodes[at].get("role") == Some("radiogroup") => "radiogroup",
                "fieldset" => "group",
                "button" => "button",
                "textarea" => "textbox",
                "select" => "combobox",
                "option" => "option",
                "input" => match self.nodes[at].get("type")? {
                    "text" | "email" | "tel" | "url" | "password" => "textbox",
                    "date" => "date",
                    "checkbox" => "checkbox",
                    "radio" => "radio",
                    "hidden" => "",
                    _ => return None,
                },
                "blockquote" => "blockquote",
                "details" => "group",
                "summary" => "summary",
                "figure" => "figure",
                "figcaption" => "figcaption",
                "ul" | "ol" => "list",
                "li" => "listitem",
                "dl" => "terms",
                "dt" => "term",
                "dd" => "definition",
                "table" => "table",
                "caption" => "caption",
                "tr" => "row",
                "td" => "cell",
                "th" => match self.nodes[at].get("scope")? {
                    "col" => "columnheader",
                    "row" => "rowheader",
                    _ => return None,
                },
                "a" => "link",
                // A blank text says that there is nothing to know. No text at all does not.
                "img"
                    if self.nodes[at]
                        .get("alt")
                        .is_some_and(|alt| alt.trim().is_empty()) =>
                {
                    ""
                }
                "img" => "image",
                "br" => "break",
                "hr" => "separator",
                "strong" => "strong",
                "em" => "emphasis",
                "code" => "code",
                "mark" => "mark",
                "sub" => "subscript",
                "sup" => "superscript",
                "time" => "time",
                // Nothing tells a person that these are there.
                "div" | "section" | "thead" | "tbody" | "tfoot" | "pre" | "span" | "small"
                | "cite" | "q" | "kbd" | "label" | "legend" => "",
                _ => return None,
            };
            self.nodes[at].role = role;
        }
        Some(())
    }

    /// Number the runs of text, and drop the spaces that a browser drops at their edges.
    fn runs(&mut self) {
        let (mut blocks, mut run) = (vec![0], 0);
        // The last text of this run, once something in it shows.
        let mut shown: Option<Option<usize>> = None;
        for at in 0..self.nodes.len() {
            let tag = self.nodes[at].tag;
            let open = blocks.len();
            let kept = self.nodes[blocks[open - 1]].tag == "pre";
            while self.nodes[blocks[blocks.len() - 1]].end <= at {
                blocks.pop();
            }
            let ended = blocks.len() < open;
            let block = block(tag);
            if block {
                blocks.push(at);
            }
            if ended || block {
                if let Some(Some(last)) = shown.take().filter(|_| !kept) {
                    trim(&mut self.nodes[last].text, |text| {
                        text.trim_end_matches(SPACE)
                    });
                }
                run += 1;
            }
            let node = &mut self.nodes[at];
            node.run = run;
            if tag.is_empty() {
                if shown.is_none() && self.nodes[blocks[blocks.len() - 1]].tag != "pre" {
                    trim(&mut self.nodes[at].text, |text| {
                        text.trim_start_matches(SPACE)
                    });
                }
                if !self.nodes[at].text.is_empty() {
                    shown = Some(Some(at));
                }
            } else if matches!(tag, "img" | "q" | "input" | "select" | "textarea") {
                shown = Some(None);
            }
        }
    }

    pub fn children(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        let end = self.nodes[at].end;
        let mut next = at + 1;
        std::iter::from_fn(move || {
            let child = (next < end).then_some(next)?;
            next = self.nodes[child].end;
            Some(child)
        })
    }

    pub fn find(&self, tag: &str) -> Option<usize> {
        self.nodes.iter().position(|node| node.tag == tag)
    }

    /// The first element that a browser puts somewhere else, because it is too deep.
    pub fn cut(&self) -> Option<usize> {
        let deep = |node: &Node| !node.tag.is_empty() && node.depth > DEPTH;
        self.nodes.iter().position(deep)
    }

    /// The title and the language of the page.
    pub fn title(&self) -> String {
        self.find("title")
            .map(|at| self.words(at))
            .unwrap_or_default()
    }
    pub fn lang(&self) -> &str {
        self.nodes[0].get("lang").unwrap_or_default()
    }

    /// What nobody gets until something shows it.
    pub fn hidden(&self, at: usize) -> bool {
        self.nodes[at].get("hidden").is_some()
    }

    /// The parts of this form, in the order of the page.
    pub fn inside(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        at + 1..self.nodes[at].end
    }

    /// The label of a control: the one that names its id, or the one around it.
    fn label(&self, at: usize) -> Option<usize> {
        let own = self.nodes[at].get("id");
        let named = |node: &&Node| node.tag == "label" && own.is_some() && node.get("for") == own;
        let named = self.nodes.iter().position(|node| named(&node));
        let mut around = self.nodes[at].parent;
        while around > 0 && self.nodes[around].tag != "label" {
            around = self.nodes[around].parent;
        }
        named.or((around > 0).then_some(around))
    }

    /// The words that belong to a control or a group and stand beside it: its hint and what is
    /// wrong with it.
    pub fn described(&self, at: usize) -> String {
        let ids = self.nodes[at].get("aria-describedby").unwrap_or_default();
        let part = |id: &str| {
            self.nodes
                .iter()
                .position(|node| node.get("id") == Some(id))
        };
        let words = ids.split(' ').filter_map(part).map(|at| self.words(at));
        words.collect::<Vec<_>>().join(" ")
    }

    /// Whether these words are said with a control, and not by themselves.
    fn noted(&self, at: usize) -> bool {
        let node = &self.nodes[at];
        let Some(id) = node
            .get("id")
            .filter(|_| matches!(node.tag, "small" | "strong"))
        else {
            return false;
        };
        let says = |at: usize| {
            let ids = self.nodes[at].get("aria-describedby").unwrap_or_default();
            ids.split(' ').any(|own| own == id)
        };
        says(node.parent) || self.children(node.parent).any(says)
    }

    /// The text in a part, with one space for each gap.
    pub fn words(&self, at: usize) -> String {
        let mut out = String::new();
        self.gather(at, false, &mut Before::nothing(""), &mut out);
        collapsed(&out)
    }

    /// Add the text in a part, or what a name takes of it.
    fn gather(&self, at: usize, naming: bool, before: &mut Before, out: &mut String) {
        let node = &self.nodes[at];
        let own = node.get("lang").is_some() || node.get("id").is_some() && node.tag != "img";
        if node.role.is_empty() && !own {
            // Nobody notices this part, so what is in it stands beside it.
            return self.within(at, naming, before, out);
        }
        let apart = naming && is(node.role, APART);
        let label = apart || node.role == "image";
        join(node, label, before, out, |out| match node.role {
            "text" => *out += &node.text,
            "break" => out.push('\n'),
            "image" => *out += node.get("alt").unwrap_or_default(),
            _ if apart => *out += &self.name(at),
            _ => self.within(at, naming, &mut Before::nothing(out), out),
        });
    }

    fn within(&self, at: usize, naming: bool, before: &mut Before, out: &mut String) {
        let node = &self.nodes[at];
        // What a control holds is its value and no text of the page.
        if matches!(node.tag, "textarea" | "select") || self.hidden(at) {
            return;
        }
        // The browser writes these around the text.
        let mark = |mark: &str, before: &mut Before, out: &mut String| {
            if node.tag == "q" {
                join(node, false, before, out, |out| *out += mark);
            }
        };
        mark("“", before, out);
        self.children(at)
            .for_each(|child| self.gather(child, naming, before, out));
        mark("”", before, out);
    }

    /// The name that a screen reader says with the role.
    pub fn name(&self, at: usize) -> String {
        let node = &self.nodes[at];
        if let Some(label) = node.get("aria-label") {
            return collapsed(label);
        }
        match node.role {
            "link" | "heading" | "term" | "cell" | "columnheader" | "rowheader" | "button"
            | "option" | "summary" => {
                let mut out = String::new();
                self.gather(at, true, &mut Before::nothing(""), &mut out);
                collapsed(&out)
            }
            "image" => collapsed(node.get("alt").unwrap_or_default()),
            "textbox" | "date" | "combobox" | "checkbox" | "radio" => {
                let label = self.label(at);
                label.map(|label| self.words(label)).unwrap_or_default()
            }
            "radiogroup" | "group" => {
                let legend = self
                    .children(at)
                    .find(|child| self.nodes[*child].tag == "legend");
                legend.map(|legend| self.words(legend)).unwrap_or_default()
            }
            "table" => {
                let caption = self
                    .children(at)
                    .find(|child| self.nodes[*child].tag == "caption");
                caption
                    .map(|caption| self.words(caption))
                    .unwrap_or_default()
            }
            _ => String::new(),
        }
    }

    /// The tree as text, for a reader who acts on the page. Each line is a part with its role
    /// and its name, or a text. What says nothing to a person is left out.
    pub fn print(&self) -> String {
        let mut out = format!("page {} {}", quoted(&self.title()), self.lang());
        // A page of a site has its address in the head.
        let canonical = |node: &&Node| node.get("rel") == Some("canonical");
        let address = self.nodes.iter().find(canonical);
        if let Some(address) = address.and_then(|node| node.get("href")) {
            write!(out, " {address}").unwrap();
        }
        out.push('\n');
        // Of a page that a browser cuts nobody knows the rest.
        if let Some(body) = self.find("body").filter(|_| self.cut().is_none()) {
            self.lines(body, 1, &mut out);
        }
        out
    }

    /// Whether a part stands in a line of text.
    fn inline(&self, at: usize) -> bool {
        let tag = self.nodes[at].tag;
        match tag {
            "a" => self.children(at).all(|child| self.inline(child)),
            _ => !block(tag),
        }
    }

    fn lines(&self, at: usize, depth: usize, out: &mut String) {
        let children: Vec<_> = self.children(at).collect();
        for group in children.chunk_by(|a, b| self.inline(*a) && self.inline(*b)) {
            if self.inline(group[0]) {
                let run = self.run(group);
                if !run.is_empty() {
                    writeln!(out, "{:depth$}{run}", "").unwrap();
                }
            } else {
                self.block(group[0], depth, out);
            }
        }
    }

    fn block(&self, at: usize, depth: usize, out: &mut String) {
        let node = &self.nodes[at];
        // The group has said its legend, and a hidden part says nothing.
        if node.tag == "legend" || self.hidden(at) {
            return;
        }
        let children: Vec<_> = self.children(at).collect();
        let label = match node.role {
            "" | "paragraph" | "list" | "sectionheader" | "sectionfooter" => {
                return self.lines(at, depth, out);
            }
            // The table has said it.
            "caption" => return,
            "listitem" => {
                let mut own = String::new();
                self.lines(at, depth + 2, &mut own);
                let own = own.get(depth + 2..).unwrap_or("\n");
                return write!(out, "{:depth$}- {own}", "").unwrap();
            }
            "row" => {
                let heads = self.nodes[node.parent].tag == "thead";
                let cells: Vec<_> = children.iter().map(|cell| self.cell(*cell)).collect();
                let role = if heads { "columns" } else { "row" };
                return writeln!(out, "{:depth$}{role} {}", "", cells.join(" | ")).unwrap();
            }
            "heading" => format!("heading {}", &node.tag[1..]),
            "link" => {
                writeln!(out, "{:depth$}{}", "", self.link(at)).unwrap();
                return self.lines(at, depth + 1, out);
            }
            role => role.to_owned(),
        };
        let name = match node.role {
            "heading" | "term" | "summary" => String::new(),
            _ => self.name(at),
        };
        let mut line = label;
        if !name.is_empty() {
            line += &format!(" {}", quoted(&name));
        }
        line += &self.state(at);
        if children.iter().all(|child| self.inline(*child)) {
            let run = self.run(&children);
            line += if run.is_empty() { "" } else { " " };
            writeln!(out, "{:depth$}{line}{run}", "").unwrap();
        } else {
            writeln!(out, "{:depth$}{line}", "").unwrap();
            self.lines(at, depth + 1, out);
        }
    }

    /// Text, links and images that follow each other, on one line.
    fn run(&self, parts: &[usize]) -> String {
        let (mut items, mut text) = (Vec::new(), String::new());
        parts
            .iter()
            .for_each(|part| self.item(*part, &mut items, &mut text));
        said(&mut items, &mut text);
        items.join(" ")
    }

    fn item(&self, at: usize, items: &mut Vec<String>, text: &mut String) {
        let node = &self.nodes[at];
        match node.role {
            "link" => {
                said(items, text);
                items.push(self.link(at));
            }
            "image" => {
                said(items, text);
                items.push(format!("image {}", quoted(&self.name(at))));
            }
            "textbox" | "date" | "combobox" | "checkbox" | "radio" | "button" => {
                said(items, text);
                items.push(self.control(at));
            }
            // A control says its label and its notes itself.
            _ if node.tag == "label" => {
                let inputs = self.inside(at).filter(|at| self.nodes[*at].tag == "input");
                inputs.for_each(|input| self.item(input, items, text));
            }
            _ if self.noted(at) || node.tag == "input" => {}
            _ if node.tag == "q" || node.end == at + 1 => {
                self.gather(at, false, &mut Before::nothing(text), text);
            }
            _ => {
                let gap = if block(node.tag) { " " } else { "" };
                *text += gap;
                self.children(at)
                    .for_each(|child| self.item(child, items, text));
                *text += gap;
            }
        }
    }

    /// Whether a person hears that a control needs a value. Chromium does not say it of a
    /// select and of a date, and with the attribute of HTML it would call one wrong that
    /// nobody touched.
    pub fn required(&self, at: usize) -> bool {
        let node = &self.nodes[at];
        let silent = node.tag == "select" || node.role == "date";
        node.get("aria-required").is_some() && !silent
    }

    /// What a screen reader says of a control after its name.
    fn state(&self, at: usize) -> String {
        let node = &self.nodes[at];
        let mut out = String::new();
        if self.required(at) {
            out += " required";
        }
        for (name, word) in [("checked", " checked"), ("aria-invalid", " wrong")] {
            out += if node.get(name).is_some() { word } else { "" };
        }
        let described = self.described(at);
        if !described.is_empty() {
            out += &format!(" {}", quoted(&described));
        }
        out
    }

    fn control(&self, at: usize) -> String {
        let node = &self.nodes[at];
        let mut out = format!("{} {}{}", node.role, quoted(&self.name(at)), self.state(at));
        if node.tag == "select" {
            let options = self.children(at).map(|option| {
                let chosen = self.nodes[option].get("selected").map_or("", |_| " chosen");
                format!("{}{chosen}", quoted(&self.name(option)))
            });
            out += &format!(" ({})", options.collect::<Vec<_>>().join(" | "));
        }
        out
    }

    fn link(&self, at: usize) -> String {
        let to = self.nodes[at].get("href").unwrap_or_default();
        format!("link {} {to}", quoted(&self.name(at)))
    }

    fn cell(&self, at: usize) -> String {
        let run = self.run(&self.children(at).collect::<Vec<_>>());
        let mut out = if run.is_empty() { "\"\"".into() } else { run };
        for (name, what) in [("colspan", "columns"), ("rowspan", "rows")] {
            if let Some(count) = self.nodes[at].get(name) {
                out += &format!(" over {count} {what}");
            }
        }
        out
    }
}

/// Add what a part says, after a space if a browser hears it apart from what stands before.
fn join(
    node: &Node,
    label: bool,
    before: &mut Before,
    out: &mut String,
    write: impl FnOnce(&mut String),
) {
    let apart = |(run, silent)| run != node.run || silent || before.label || label;
    let start = out.len();
    if start > before.from && before.part.is_some_and(apart) {
        out.push(' ');
    }
    let own = out.len();
    write(out);
    let silent = out.len() == own;
    if silent {
        out.truncate(start);
    } else {
        before.label = label;
    }
    before.part = Some((node.run, silent && node.tag == "img"));
}

fn said(items: &mut Vec<String>, text: &mut String) {
    let words = collapsed(&std::mem::take(text));
    if !words.is_empty() {
        items.push(quoted(&words));
    }
}

const SPACE: [char; 5] = [' ', '\n', '\t', '\r', '\u{c}'];

fn trim<'a>(text: &mut Cow<'a, str>, cut: impl Fn(&str) -> &str) {
    match text {
        Cow::Borrowed(own) => *own = cut(own),
        Cow::Owned(own) => *own = cut(own).to_owned(),
    }
}

/// One space for each gap, as a browser shows a text.
pub(crate) fn collapsed(text: &str) -> String {
    let words = text.split(SPACE).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}

/// A text of the page between quotes, so that it never looks like a part.
pub(crate) fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}
