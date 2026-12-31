//! What a person with a screen reader or a keyboard gets from a page: roles, names and
//! order. The reader in packages/core/html.gleam works it out in the program of the judge or
//! of the walk, and here is only the way through what it found.

use aiv_core::erlang::PLACE;

/// In the judge's HTML this word stands immediately before the class of html.look.
/// See shared in aiv/html. No module name contains an equals sign.
const LOOK_MARK: &str = "aiv-part:look=";

/// Chromium keeps no more elements open than this, and puts what is deeper beside them.
pub(crate) const DEPTH: usize = 512;

/// An element, or a text if it has no tag.
pub(crate) struct Node<'a> {
    pub tag: &'a str,
    pub role: &'a str,
    /// The text in it, for the elements that `words` names.
    pub text: &'a str,
    name: &'a str,
    /// The words that belong to a control or a group and stand beside it: its hint and what is
    /// wrong with it.
    #[cfg_attr(not(test), expect(dead_code))]
    pub notes: &'a str,
    /// Whether a person hears that a control needs a value.
    #[cfg_attr(not(test), expect(dead_code))]
    pub required: bool,
    attributes: Vec<(&'a str, &'a str)>,
    /// Its classes, with the places that the build of the judge puts among them.
    look: &'a str,
    pub parent: usize,
    /// The first node after this one and everything in it.
    pub end: usize,
    pub depth: usize,
    /// The module and the offset of the call that built it.
    pub place: Option<(&'a str, u32)>,
}

impl<'a> Node<'a> {
    /// Only a form field has a name for submission.
    pub fn toggle(&self) -> bool {
        self.tag == "input" && self.get("type") == Some("checkbox") && self.get("name").is_none()
    }

    /// A form that asks nobody. The method says so to the browser too.
    pub fn local(&self) -> bool {
        self.tag == "form" && self.get("method") == Some("dialog")
    }

    pub fn get(&self, name: &str) -> Option<&'a str> {
        let found = self.attributes.iter().find(|(key, _)| *key == name);
        found.map(|(_, value)| *value)
    }

    pub fn classes(&self) -> impl Iterator<Item = &'a str> + use<'a> {
        let mut generated = false;
        self.look.split_ascii_whitespace().filter(move |word| {
            let own = !generated && !word.starts_with(PLACE);
            generated = word.starts_with(LOOK_MARK);
            own
        })
    }

    /// One name for each look, even if the same part occurs twice.
    pub fn looks(&self) -> impl Iterator<Item = &'a str> + use<'a> {
        self.look.split_ascii_whitespace().filter_map(|word| word.strip_prefix(LOOK_MARK))
    }

    /// The names of its values for the stylesheet.
    pub fn values(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.attributes
            .iter()
            .filter_map(|(name, _)| name.strip_prefix("data-"))
    }

    /// Whether it is a popover or a dialog. Nobody meets what it holds before opening it.
    pub fn opens(&self) -> bool {
        self.role == "dialog" || self.tag == "div" && self.role == "group"
    }
}

/// The nodes in the order of the text. The first one is `html`.
pub(crate) struct Page<'a> {
    pub nodes: Vec<Node<'a>>,
    /// The tree as text, for a reader who acts on the page and for the author of a case.
    pub lines: &'a str,
}

/// Read what `read` of aiv/html has written: the lines, and each part before those in it.
/// Without them aiv/html could not read the page, and the Kit is at fault.
pub(crate) fn read(text: &str) -> Option<Page<'_>> {
    let mut rest = text.split('\0');
    let lines = rest.next()?;
    let mut nodes: Vec<Node> = Vec::new();
    // The parts that have not ended, with how many are still to come in each.
    let mut open: Vec<(usize, usize)> = vec![(0, 1)];
    while let Some((parent, left)) = open.last_mut() {
        if *left == 0 {
            let ended = open.pop()?.0;
            if !open.is_empty() {
                nodes[ended].end = nodes.len();
            }
            continue;
        }
        *left -= 1;
        let parent = *parent;
        let at = nodes.len();
        let mut next = || rest.next();
        let (tag, role, text, name) = (next()?, next()?, next()?, next()?);
        let (notes, required) = (next()?, !next()?.is_empty());
        let count: usize = next()?.parse().ok()?;
        let mut attributes = Vec::with_capacity(count);
        let (mut place, mut look) = (None, "");
        for _ in 0..count {
            let (name, value) = (next()?, next()?);
            if name == "class" {
                look = value;
                let mut marks = value
                    .split(' ')
                    .filter(|word| !word.starts_with(LOOK_MARK))
                    .filter_map(|word| word.strip_prefix(PLACE));
                if let Some((module, offset)) = marks.next().and_then(|mark| mark.rsplit_once(':'))
                {
                    place = Some((module, offset.parse().ok()?));
                }
                continue;
            }
            attributes.push((name, value));
        }
        let children = next()?.parse().ok()?;
        nodes.push(Node {
            tag,
            role,
            text,
            name,
            notes,
            required,
            attributes,
            look,
            parent,
            end: at + 1,
            depth: open.len(),
            place,
        });
        open.push((at, children));
    }
    Some(Page { nodes, lines })
}

impl<'a> Page<'a> {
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
    #[cfg(test)]
    pub fn hidden(&self, at: usize) -> bool {
        self.nodes[at].get("hidden").is_some()
    }

    /// The nearest popover or dialog around a part, or the page.
    pub fn around(&self, at: usize) -> usize {
        let mut around = self.nodes[at].parent;
        while around > 0 && !self.nodes[around].opens() {
            around = self.nodes[around].parent;
        }
        around
    }

    /// The parts of this form, in the order of the page.
    pub fn inside(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        at + 1..self.nodes[at].end
    }

    /// The text in a part, with one space for each gap. aiv/html gives it for these elements.
    pub fn words(&self, at: usize) -> String {
        let node = &self.nodes[at];
        debug_assert!(matches!(
            node.tag,
            "title" | "a" | "button" | "summary" | "figcaption" | "dt" | "dd" | "li" | "td" | "h2"
        ));
        node.text.to_owned()
    }

    /// The name that a screen reader says with the role.
    pub fn name(&self, at: usize) -> String {
        self.nodes[at].name.to_owned()
    }
}

const SPACE: [char; 5] = [' ', '\n', '\t', '\r', '\u{c}'];

/// One space for each gap, as a browser shows a text.
pub(crate) fn collapsed(text: &str) -> String {
    let words = text.split(SPACE).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}

/// A text of the page between quotes, so that it never looks like a part.
pub(crate) fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}
